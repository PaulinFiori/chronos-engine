//! WebSocket, para quem está no navegador. Uma thread por conexão. O primeiro
//! byte de cada mensagem é o canal; sobre TCP os dois chegam em ordem.

use std::{
    io::{Read, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, SyncSender, channel, sync_channel},
    },
    time::Duration,
};

use rustls::{
    ClientConnection, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivateKeyDer, ServerName, pem::PemObject},
};
use tungstenite::{Message, WebSocket, protocol::WebSocketConfig};

use crate::{
    protocolo::MAXIMO_DO_SERVIDOR,
    transporte::{Canal, Con, Evento, Ponta},
};

const CONEXOES_MAXIMAS: usize = 256;
const FILA: usize = 4096;
const ESPERA: Duration = Duration::from_millis(4);

trait Fluxo: Read + Write + Send {}
impl<T: Read + Write + Send> Fluxo for T {}

type Saida = SyncSender<Option<(Canal, Vec<u8>)>>;
type Saidas = Arc<Mutex<std::collections::HashMap<Con, Saida>>>;

pub struct PontaWs {
    saidas: Saidas,
    eventos: Mutex<Receiver<Evento>>,
    parar: Arc<AtomicBool>,
    pub endereco: Option<SocketAddr>,
}

impl Ponta for PontaWs {
    fn eventos(&mut self, _: f64) -> Vec<Evento> {
        self.eventos
            .lock()
            .map_or_else(|_| Vec::new(), |e| e.try_iter().collect())
    }

    fn enviar(&mut self, con: Con, canal: Canal, dados: Vec<u8>) {
        if let Ok(mut s) = self.saidas.lock()
            && s.get(&con)
                .is_some_and(|f| f.try_send(Some((canal, dados))).is_err())
        {
            s.remove(&con);
        }
    }

    fn fechar(&mut self, con: Con) {
        if let Ok(mut s) = self.saidas.lock()
            && let Some(fila) = s.remove(&con)
        {
            let _ = fila.try_send(None);
        }
    }
}

impl Drop for PontaWs {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
        if let Ok(mut s) = self.saidas.lock() {
            s.clear();
        }
    }
}

fn config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(MAXIMO_DO_SERVIDOR + 1024))
        .max_frame_size(Some(MAXIMO_DO_SERVIDOR + 1024))
        // Quem não lê o que recebe é desligado em vez de acumular memória.
        .max_write_buffer_size(4 * MAXIMO_DO_SERVIDOR)
}

/// Roda até a conexão cair ou a fila de saída ser solta. O socket não bloqueia:
/// um prazo curto de leitura o Windows arredonda para cerca de meio segundo.
fn conversar(
    mut ws: WebSocket<Box<dyn Fluxo>>,
    con: Con,
    fila: Receiver<Option<(Canal, Vec<u8>)>>,
    eventos: Sender<Evento>,
) {
    let motivo = 'fora: loop {
        loop {
            match fila.try_recv() {
                Ok(Some((canal, dados))) => {
                    let mut pacote = Vec::with_capacity(dados.len() + 1);
                    pacote.push(u8::from(canal == Canal::Solto));
                    pacote.extend(dados);
                    if let Err(e) = ws.write(Message::Binary(pacote.into()))
                        && !e_espera(&e)
                    {
                        break 'fora "conexão perdida";
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                // Pediram para fechar.
                Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    let _ = ws.close(None);
                    // O socket não bloqueia: insiste um pouco para sair tudo.
                    for _ in 0..100 {
                        match ws.flush() {
                            Err(e) if e_espera(&e) => std::thread::sleep(ESPERA),
                            _ => break,
                        }
                    }
                    break 'fora "fechada";
                }
            }
        }
        if let Err(e) = ws.flush()
            && !e_espera(&e)
        {
            break "conexão perdida";
        }
        match ws.read() {
            Ok(Message::Binary(b)) => {
                if let Some((canal, dados)) = b.split_first() {
                    let canal = if *canal == 1 {
                        Canal::Solto
                    } else {
                        Canal::Confiavel
                    };
                    if eventos
                        .send(Evento::Dados(con, canal, dados.to_vec()))
                        .is_err()
                    {
                        break "fechada";
                    }
                }
            }
            Ok(Message::Close(_)) => break "o outro lado fechou",
            Ok(_) => {}
            Err(e) if e_espera(&e) => std::thread::sleep(ESPERA),
            Err(_) => break "conexão perdida",
        }
    };
    let _ = eventos.send(Evento::Caiu(con, motivo.into()));
}

fn e_espera(erro: &tungstenite::Error) -> bool {
    matches!(erro, tungstenite::Error::Io(e) if matches!(
        e.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    ))
}

/// Certificado e chave em PEM, para `wss://`.
pub fn tls_do_servidor(
    certificado: &std::path::Path,
    chave: &std::path::Path,
) -> Result<Arc<rustls::ServerConfig>, String> {
    let certificados = CertificateDer::pem_file_iter(certificado)
        .and_then(Iterator::collect)
        .map_err(|e| format!("certificado: {e}"))?;
    let chave = PrivateKeyDer::from_pem_file(chave).map_err(|e| format!("chave: {e}"))?;
    let provedor = crate::quic::provedor();
    let config = rustls::ServerConfig::builder_with_provider(provedor)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(certificados, chave)
        .map_err(|e| e.to_string())?;
    Ok(Arc::new(config))
}

pub fn servidor(
    endereco: SocketAddr,
    tls: Option<Arc<rustls::ServerConfig>>,
) -> Result<PontaWs, String> {
    let ouvinte = TcpListener::bind(endereco)
        .map_err(|e| format!("não foi possível ouvir em {endereco} (TCP): {e}"))?;
    ouvinte.set_nonblocking(true).map_err(|e| e.to_string())?;
    let local = ouvinte.local_addr().map_err(|e| e.to_string())?;
    let (mandar, eventos) = channel();
    let saidas: Saidas = Default::default();
    let parar = Arc::new(AtomicBool::new(false));
    let (filas, fim) = (saidas.clone(), parar.clone());
    let abertas = Arc::new(());
    std::thread::Builder::new()
        .name("chronos-ws".into())
        .spawn(move || {
            let mut proxima: Con = 0;
            while !fim.load(Ordering::Relaxed) {
                let Ok((tcp, _)) = ouvinte.accept() else {
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                };
                if Arc::strong_count(&abertas) > CONEXOES_MAXIMAS {
                    continue;
                }
                proxima += 1;
                let con = proxima;
                let (mandar, filas, tls) = (mandar.clone(), filas.clone(), tls.clone());
                let conta = abertas.clone();
                std::thread::spawn(move || {
                    let _conta = conta;
                    let _ = tcp.set_nonblocking(false);
                    let _ = tcp.set_read_timeout(Some(Duration::from_secs(5)));
                    let _ = tcp.set_write_timeout(Some(Duration::from_secs(5)));
                    let _ = tcp.set_nodelay(true);
                    let Ok(cru) = tcp.try_clone() else { return };
                    let fluxo: Box<dyn Fluxo> = match tls {
                        Some(tls) => match ServerConnection::new(tls) {
                            Ok(c) => Box::new(StreamOwned::new(c, tcp)),
                            Err(_) => return,
                        },
                        None => Box::new(tcp),
                    };
                    let Ok(ws) = tungstenite::accept_with_config(fluxo, Some(config())) else {
                        return;
                    };
                    let _ = cru.set_nonblocking(true);
                    let (saida, fila) = sync_channel(FILA);
                    if let Ok(mut f) = filas.lock() {
                        f.insert(con, saida);
                    }
                    let _ = mandar.send(Evento::Conectou(con));
                    conversar(ws, con, fila, mandar);
                    if let Ok(mut f) = filas.lock() {
                        f.remove(&con);
                    }
                });
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(PontaWs {
        saidas,
        eventos: Mutex::new(eventos),
        parar,
        endereco: Some(local),
    })
}

fn e_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(),
    }
}

/// `ws://` (só na rede local) ou `wss://`.
pub fn cliente(url: &str) -> Result<PontaWs, String> {
    let (seguro, resto) = match url.split_once("://") {
        Some(("ws", r)) => (false, r),
        Some(("wss", r)) => (true, r),
        _ => return Err("o endereço precisa começar com ws:// ou wss://".into()),
    };
    let autoridade = resto.split(['/', '?']).next().unwrap_or_default();
    let tem_porta = autoridade
        .rsplit_once(':')
        .is_some_and(|(_, p)| p.parse::<u16>().is_ok());
    let (host, alvo) = if tem_porta {
        let host = autoridade.rsplit_once(':').expect("há porta").0;
        (host.to_string(), autoridade.to_string())
    } else {
        let porta = if seguro { 443 } else { 80 };
        (autoridade.to_string(), format!("{autoridade}:{porta}"))
    };
    let host = host.trim_matches(['[', ']']).to_string();
    let url = url.to_string();
    let (mandar, eventos) = channel();
    let (saida, fila) = sync_channel(FILA);
    let saidas: Saidas = Default::default();
    if let Ok(mut s) = saidas.lock() {
        s.insert(0, saida);
    }
    let ligar = move |mandar: &Sender<Evento>| -> Result<WebSocket<Box<dyn Fluxo>>, String> {
        let endereco = alvo
            .to_socket_addrs()
            .map_err(|e| format!("endereço {host} não encontrado: {e}"))?
            .next()
            .ok_or("endereço não encontrado")?;
        if !seguro && !e_local(endereco.ip()) {
            return Err("pela internet use wss:// (conexão criptografada)".into());
        }
        let tcp = TcpStream::connect_timeout(&endereco, Duration::from_secs(5))
            .map_err(|e| format!("não foi possível conectar: {e}"))?;
        let _ = tcp.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = tcp.set_nodelay(true);
        let cru = tcp.try_clone().map_err(|e| e.to_string())?;
        let fluxo: Box<dyn Fluxo> = if seguro {
            let provedor = crate::quic::provedor();
            let config = rustls::ClientConfig::builder_with_provider(provedor)
                .with_safe_default_protocol_versions()
                .map_err(|e| e.to_string())?
                .with_root_certificates(crate::quic::raizes())
                .with_no_client_auth();
            let nome = ServerName::try_from(host.clone()).map_err(|e| e.to_string())?;
            let tls = ClientConnection::new(Arc::new(config), nome).map_err(|e| e.to_string())?;
            Box::new(StreamOwned::new(tls, tcp))
        } else {
            Box::new(tcp)
        };
        let (ws, _) = tungstenite::client::client_with_config(url.as_str(), fluxo, Some(config()))
            .map_err(|e| format!("o servidor recusou o WebSocket: {e}"))?;
        let _ = cru.set_nonblocking(true);
        let _ = mandar.send(Evento::Conectou(0));
        Ok(ws)
    };
    std::thread::Builder::new()
        .name("chronos-ws".into())
        .spawn(move || match ligar(&mandar) {
            Ok(ws) => conversar(ws, 0, fila, mandar),
            Err(motivo) => {
                let _ = mandar.send(Evento::Caiu(0, motivo));
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(PontaWs {
        saidas,
        eventos: Mutex::new(eventos),
        parar: Arc::new(AtomicBool::new(false)),
        endereco: None,
    })
}
