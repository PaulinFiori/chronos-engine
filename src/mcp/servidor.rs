//! HTTP em `127.0.0.1`: proteção, leitura do pedido e threads.

use std::{
    io::Read,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use serde_json::Value;
use tiny_http::{Header, Method, Request, Response};

use super::{
    NaoSalvos,
    ferramentas::Contexto,
    mundo::{Consulta, Pedido, Retorno},
    protocolo::{self, Cabecalhos},
};

/// Os pedidos das ferramentas são pequenos.
const MAIOR_CORPO: usize = 64 * 1024;
/// Acima disso, responde 503.
const AO_MESMO_TEMPO: usize = 8;
/// Quanto uma ferramenta espera o editor.
const PRAZO: Duration = Duration::from_secs(5);
/// `avancar` espera os quadros rodarem, o que demora com a janela lenta.
const PRAZO_DO_AVANCO: Duration = Duration::from_secs(30);

pub struct Servidor {
    http: Arc<tiny_http::Server>,
    ligado: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    pedidos: Mutex<mpsc::Receiver<Pedido>>,
    #[cfg(test)]
    pub porta: u16,
}

/// O que cada thread precisa para responder.
struct Compartilhado {
    token: String,
    porta: u16,
    raiz: PathBuf,
    nao_salvos: NaoSalvos,
    pedidos: mpsc::Sender<Pedido>,
    ligado: Arc<AtomicBool>,
}

impl Servidor {
    /// Porta 0 deixa o sistema escolher.
    pub fn iniciar(
        porta: u16,
        token: String,
        raiz: PathBuf,
        nao_salvos: NaoSalvos,
    ) -> Result<Self, String> {
        let http = tiny_http::Server::http(("127.0.0.1", porta))
            .map_err(|e| format!("não foi possível usar a porta {porta}: {e}"))?;
        let http = Arc::new(http);
        let porta = http
            .server_addr()
            .to_ip()
            .ok_or("endereço inesperado")?
            .port();
        let ligado = Arc::new(AtomicBool::new(true));
        let (envia, recebe) = mpsc::channel();
        let compartilhado = Arc::new(Compartilhado {
            token,
            porta,
            raiz,
            nao_salvos,
            pedidos: envia,
            ligado: ligado.clone(),
        });
        let (aceita, ativo) = (http.clone(), ligado.clone());
        let thread = std::thread::Builder::new()
            .name("mcp".into())
            .spawn(move || {
                let abertos = Arc::new(AtomicUsize::new(0));
                while ativo.load(Ordering::SeqCst) {
                    let Ok(pedido) = aceita.recv() else {
                        continue;
                    };
                    if abertos.fetch_add(1, Ordering::SeqCst) >= AO_MESMO_TEMPO {
                        abertos.fetch_sub(1, Ordering::SeqCst);
                        let _ = pedido.respond(Response::empty(503));
                        continue;
                    }
                    let (compartilhado, abertos) = (compartilhado.clone(), abertos.clone());
                    std::thread::spawn(move || {
                        compartilhado.responder(pedido);
                        abertos.fetch_sub(1, Ordering::SeqCst);
                    });
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            http,
            ligado,
            thread: Some(thread),
            pedidos: Mutex::new(recebe),
            #[cfg(test)]
            porta,
        })
    }

    /// Os que chegaram até agora; nunca espera.
    pub fn pedidos(&self) -> Vec<Pedido> {
        self.pedidos
            .lock()
            .map_or_else(|_| Vec::new(), |r| r.try_iter().collect())
    }
}

impl Drop for Servidor {
    fn drop(&mut self) {
        self.ligado.store(false, Ordering::SeqCst);
        self.http.unblock();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Os valores de um cabeçalho, que pode vir repetido.
fn valores<'a>(pedido: &'a Request, nome: &'static str) -> impl Iterator<Item = &'a str> {
    pedido
        .headers()
        .iter()
        .filter(move |h| h.field.equiv(nome))
        .map(|h| h.value.as_str().trim())
}

fn primeiro(pedido: &Request, nome: &'static str) -> Option<String> {
    valores(pedido, nome).next().map(str::to_string)
}

/// Compara sem parar na primeira diferença.
fn iguais(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |soma, (x, y)| soma | (x ^ y)) == 0
}

impl Compartilhado {
    /// Devolve o status da recusa, se o pedido não deve ser atendido.
    fn recusar(&self, pedido: &Request) -> Option<u16> {
        // Um nome qualquer apontado para 127.0.0.1 (DNS rebinding) não passa.
        let mut anfitrioes = valores(pedido, "Host");
        let aceitos = [
            format!("127.0.0.1:{}", self.porta),
            format!("localhost:{}", self.porta),
        ];
        let host = anfitrioes.next()?;
        if anfitrioes.next().is_some() || !aceitos.iter().any(|a| a.eq_ignore_ascii_case(host)) {
            return Some(403);
        }
        // Só navegadores mandam `Origin`, e nenhuma página pode usar o servidor.
        if valores(pedido, "Origin").next().is_some() {
            return Some(403);
        }
        let token = valores(pedido, "Authorization")
            .next()
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or_default();
        if !iguais(token.trim().as_bytes(), self.token.as_bytes()) {
            return Some(401);
        }
        if pedido.url() != "/mcp" {
            return Some(404);
        }
        if *pedido.method() != Method::Post {
            return Some(405);
        }
        let json = valores(pedido, "Content-Type")
            .next()
            .is_some_and(|v| v.to_ascii_lowercase().starts_with("application/json"));
        (!json).then_some(415)
    }

    fn responder(&self, mut pedido: Request) {
        if !self.ligado.load(Ordering::SeqCst) {
            let _ = pedido.respond(Response::empty(503));
            return;
        }
        // Sem `Host` também é recusa.
        let recusa = if valores(&pedido, "Host").next().is_none() {
            Some(403)
        } else {
            self.recusar(&pedido)
        };
        if let Some(status) = recusa {
            let mut resposta = Response::empty(status);
            if status == 405 {
                resposta.add_header(cabecalho("Allow", "POST"));
            }
            let _ = pedido.respond(resposta);
            return;
        }
        let mut corpo = Vec::new();
        let grande = pedido.body_length().is_some_and(|n| n > MAIOR_CORPO)
            || pedido
                .as_reader()
                .take(MAIOR_CORPO as u64 + 1)
                .read_to_end(&mut corpo)
                .is_err()
            || corpo.len() > MAIOR_CORPO;
        if grande {
            let _ = pedido.respond(Response::empty(413));
            return;
        }
        let cabecalhos = Cabecalhos {
            versao: primeiro(&pedido, "MCP-Protocol-Version"),
            metodo: primeiro(&pedido, "Mcp-Method"),
            nome: primeiro(&pedido, "Mcp-Name"),
        };
        let mundo = |consulta| self.consultar(consulta);
        let contexto = Contexto {
            raiz: &self.raiz,
            nao_salvos: &self.nao_salvos,
            mundo: &mundo,
        };
        let (status, resposta) = protocolo::responder(&cabecalhos, &corpo, &contexto);
        let _ = match resposta {
            Some(json) => pedido.respond(
                Response::from_string(Value::to_string(&json))
                    .with_status_code(status)
                    .with_header(cabecalho("Content-Type", "application/json")),
            ),
            None => pedido.respond(Response::empty(status)),
        };
    }

    /// Pede ao editor e espera o fim do quadro.
    fn consultar(&self, consulta: Consulta) -> Result<Retorno, String> {
        let limite = match &consulta {
            Consulta::Play { ferramenta, .. } if ferramenta == "avancar" => PRAZO_DO_AVANCO,
            _ => PRAZO,
        };
        let (envia, recebe) = mpsc::sync_channel(1);
        let pedido = Pedido {
            consulta,
            resposta: envia,
            // Com folga, para nada ser alterado depois do aviso de demora.
            prazo: Instant::now() + limite - Duration::from_secs(1),
        };
        let parado = || "o servidor foi desligado".to_string();
        self.pedidos.send(pedido).map_err(|_| parado())?;
        recebe.recv_timeout(limite).map_err(|_| {
            "o editor não respondeu a tempo (a janela pode estar minimizada)".to_string()
        })?
    }
}

fn cabecalho(nome: &str, valor: &str) -> Header {
    Header::from_bytes(nome.as_bytes(), valor.as_bytes()).expect("cabeçalho fixo")
}
