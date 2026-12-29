//! O lado de quem entra: apresentação, ping e nova tentativa depois de uma queda.

use crate::{
    protocolo::{DoCliente, DoServidor, MAXIMO_DO_SERVIDOR, PROTOCOLO, escrever, ler},
    sha256,
    transporte::{Canal, Evento, Ponta},
};

/// Abre uma conexão nova, na entrada e a cada tentativa de voltar.
pub type Fabrica = Box<dyn FnMut() -> Result<Box<dyn Ponta>, String> + Send + Sync>;

const PRAZO_PARA_ENTRAR: f64 = 8.0;
const SILENCIO_MAXIMO: f64 = 8.0;
const INTERVALO_DO_PING: f64 = 0.5;
const INTERVALO_DE_VOLTA: f64 = 2.0;
const TENTATIVAS_DE_VOLTA: u32 = 15;

#[derive(Debug, Clone, PartialEq)]
pub enum EventoDoCliente {
    Entrou {
        voltou: bool,
    },
    /// A conexão caiu e o cliente vai tentar voltar.
    Caiu(String),
    /// Acabou: recusado, expulso, sala encerrada ou sem resposta.
    Acabou(String),
    Recebido(DoServidor),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fase {
    Conectando,
    Dentro,
    Voltando,
    Fora,
}

pub struct Cliente {
    fabrica: Fabrica,
    ponta: Option<Box<dyn Ponta>>,
    jogo: [u8; 32],
    nome: String,
    senha: String,
    ficha: Option<[u8; 16]>,
    pub id: u8,
    pub fase: Fase,
    pub ping_ms: u16,
    desde: f64,
    ouvido_em: f64,
    ping_em: f64,
    tentativa_em: f64,
    tentativas: u32,
    ping_n: u32,
    pings: [f64; 16],
    erro: Option<String>,
}

impl Cliente {
    pub fn novo(mut fabrica: Fabrica, jogo: [u8; 32], nome: &str, senha: &str) -> Self {
        let (ponta, erro) = match fabrica() {
            Ok(p) => (Some(p), None),
            Err(e) => (None, Some(e)),
        };
        Self {
            fabrica,
            ponta,
            jogo,
            nome: nome.to_string(),
            senha: senha.to_string(),
            ficha: None,
            id: 0,
            fase: Fase::Conectando,
            ping_ms: 0,
            desde: -1.0,
            ouvido_em: 0.0,
            ping_em: 0.0,
            tentativa_em: 0.0,
            tentativas: 0,
            ping_n: 0,
            pings: [0.0; 16],
            erro,
        }
    }

    pub fn enviar(&mut self, mensagem: &DoCliente, canal: Canal) {
        if self.fase == Fase::Dentro
            && let Some(ponta) = &mut self.ponta
        {
            ponta.enviar(0, canal, escrever(mensagem));
        }
    }

    pub fn sair(&mut self) {
        self.enviar(&DoCliente::Sair, Canal::Confiavel);
        self.fase = Fase::Fora;
    }

    fn acabar(&mut self, motivo: String, eventos: &mut Vec<EventoDoCliente>) {
        self.fase = Fase::Fora;
        self.ponta = None;
        eventos.push(EventoDoCliente::Acabou(motivo));
    }

    fn perder(&mut self, motivo: String, agora: f64, eventos: &mut Vec<EventoDoCliente>) {
        self.ponta = None;
        match self.fase {
            // Quem já esteve dentro tenta voltar à mesma vaga.
            Fase::Dentro => {
                self.fase = Fase::Voltando;
                self.tentativas = 0;
                self.tentativa_em = agora + INTERVALO_DE_VOLTA;
                eventos.push(EventoDoCliente::Caiu(motivo));
            }
            Fase::Voltando => self.tentativa_em = agora + INTERVALO_DE_VOLTA,
            _ => self.acabar(motivo, eventos),
        }
    }

    pub fn atualizar(&mut self, agora: f64) -> Vec<EventoDoCliente> {
        let mut eventos = Vec::new();
        if self.fase == Fase::Fora && self.ponta.is_none() {
            if let Some(erro) = self.erro.take() {
                eventos.push(EventoDoCliente::Acabou(erro));
            }
            return eventos;
        }
        if self.desde < 0.0 {
            self.desde = agora;
            if let Some(erro) = self.erro.take() {
                self.acabar(erro, &mut eventos);
                return eventos;
            }
        }
        if self.fase == Fase::Voltando && self.ponta.is_none() && agora >= self.tentativa_em {
            self.tentativas += 1;
            if self.tentativas > TENTATIVAS_DE_VOLTA {
                self.acabar("não foi possível voltar".into(), &mut eventos);
                return eventos;
            }
            match (self.fabrica)() {
                Ok(p) => {
                    self.ponta = Some(p);
                    self.tentativa_em = agora + PRAZO_PARA_ENTRAR;
                }
                Err(_) => self.tentativa_em = agora + INTERVALO_DE_VOLTA,
            }
        }
        let Some(ponta) = &mut self.ponta else {
            return eventos;
        };
        for evento in ponta.eventos(agora) {
            if self.ponta.is_none() {
                break;
            }
            match evento {
                Evento::Conectou(_) => {
                    let ola = DoCliente::Ola {
                        protocolo: PROTOCOLO,
                        jogo: self.jogo,
                        nome: self.nome.clone(),
                        ficha: self.ficha,
                    };
                    self.cru(&ola);
                }
                Evento::Dados(_, _, dados) => {
                    let Some(mensagem) = ler::<DoServidor>(&dados, MAXIMO_DO_SERVIDOR) else {
                        continue;
                    };
                    self.ouvido_em = agora;
                    self.receber(mensagem, agora, &mut eventos);
                }
                Evento::Caiu(_, motivo) => self.perder(motivo, agora, &mut eventos),
            }
        }
        match self.fase {
            Fase::Conectando if agora - self.desde > PRAZO_PARA_ENTRAR => {
                self.acabar("o servidor não respondeu".into(), &mut eventos);
            }
            Fase::Voltando if self.ponta.is_some() && agora >= self.tentativa_em => {
                self.ponta = None;
                self.tentativa_em = agora;
            }
            Fase::Dentro if agora - self.ouvido_em > SILENCIO_MAXIMO => {
                self.perder("o servidor parou de responder".into(), agora, &mut eventos);
            }
            Fase::Dentro if agora - self.ping_em >= INTERVALO_DO_PING => {
                self.ping_em = agora;
                self.ping_n = self.ping_n.wrapping_add(1);
                self.pings[self.ping_n as usize % 16] = agora;
                let ping = DoCliente::Ping {
                    n: self.ping_n,
                    ping_ms: self.ping_ms,
                };
                self.enviar(&ping, Canal::Solto);
            }
            _ => {}
        }
        eventos
    }

    /// Envia mesmo antes de estar dentro (a apresentação).
    fn cru(&mut self, mensagem: &DoCliente) {
        if let Some(ponta) = &mut self.ponta {
            ponta.enviar(0, Canal::Confiavel, escrever(mensagem));
        }
    }

    fn receber(&mut self, mensagem: DoServidor, agora: f64, eventos: &mut Vec<EventoDoCliente>) {
        match mensagem {
            DoServidor::Desafio(desafio) => {
                let prova = sha256(&[&desafio, self.senha.as_bytes()]);
                self.cru(&DoCliente::Prova(prova));
            }
            DoServidor::BemVindo {
                id,
                ficha,
                voltou,
                sala,
            } => {
                self.id = id;
                self.ficha = Some(ficha);
                self.fase = Fase::Dentro;
                self.ouvido_em = agora;
                eventos.push(EventoDoCliente::Entrou { voltou });
                eventos.push(EventoDoCliente::Recebido(DoServidor::Sala(sala)));
            }
            DoServidor::Recusado(motivo) => self.acabar(motivo.to_string(), eventos),
            DoServidor::Expulso(motivo) => self.acabar(format!("expulso: {motivo}"), eventos),
            DoServidor::Encerrado(motivo) => self.acabar(motivo, eventos),
            DoServidor::Pong(n) => {
                if self.ping_n.wrapping_sub(n) < 16 {
                    let ms = (agora - self.pings[n as usize % 16]) * 1000.0;
                    self.ping_ms = ms.clamp(0.0, 9999.0) as u16;
                }
            }
            outra => eventos.push(EventoDoCliente::Recebido(outra)),
        }
    }
}
