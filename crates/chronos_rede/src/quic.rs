//! QUIC sobre UDP (quinn): criptografado, com um fluxo confiável e datagramas.
//! Roda numa thread própria; quem usa só esvazia e enche filas.

use std::{
    collections::HashMap,
    net::{SocketAddr, ToSocketAddrs},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

use quinn::{
    Connection, Endpoint, RecvStream, SendStream,
    crypto::rustls::{QuicClientConfig, QuicServerConfig},
    rustls::{
        self, DigitallySignedStruct, SignatureScheme,
        client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime},
    },
};
use tokio::sync::mpsc;

use crate::{
    protocolo::MAXIMO_DO_SERVIDOR,
    sha256,
    transporte::{Canal, Con, Evento, Ponta},
};

const ALPN: &[u8] = b"chronos/1";
const QUADRO_MAXIMO: usize = MAXIMO_DO_SERVIDOR + 1024;
const CONEXOES_MAXIMAS: usize = 2048;
/// Mensagens esperando para sair; uma conexão que não escoa é derrubada.
const FILA: usize = 4096;

enum Comando {
    Enviar(Con, Canal, Vec<u8>),
    Fechar(Con),
}

pub struct PontaQuic {
    comandos: mpsc::UnboundedSender<Comando>,
    eventos: Mutex<Receiver<Evento>>,
    pub endereco: Option<SocketAddr>,
}

impl Ponta for PontaQuic {
    fn eventos(&mut self, _: f64) -> Vec<Evento> {
        self.eventos
            .lock()
            .map_or_else(|_| Vec::new(), |e| e.try_iter().collect())
    }

    fn enviar(&mut self, con: Con, canal: Canal, dados: Vec<u8>) {
        let _ = self.comandos.send(Comando::Enviar(con, canal, dados));
    }

    fn fechar(&mut self, con: Con) {
        let _ = self.comandos.send(Comando::Fechar(con));
    }
}

/// O certificado de um servidor: para quem entra conferir, pela impressão.
pub struct Identidade {
    certificado: CertificateDer<'static>,
    chave: Vec<u8>,
}

impl Identidade {
    /// Um certificado próprio, novo a cada vez.
    pub fn nova() -> Result<Self, String> {
        let gerado = rcgen::generate_simple_self_signed(vec!["chronos".to_string()])
            .map_err(|e| e.to_string())?;
        Ok(Self {
            certificado: gerado.cert.der().clone(),
            chave: gerado.signing_key.serialize_der(),
        })
    }

    /// De arquivos PEM (um certificado de verdade, como o do Let's Encrypt).
    pub fn de_pem(certificado: &std::path::Path, chave: &std::path::Path) -> Result<Self, String> {
        use rustls::pki_types::pem::PemObject;
        let certificado =
            CertificateDer::from_pem_file(certificado).map_err(|e| format!("certificado: {e}"))?;
        let chave = PrivateKeyDer::from_pem_file(chave).map_err(|e| format!("chave: {e}"))?;
        Ok(Self {
            certificado,
            chave: chave.secret_der().to_vec(),
        })
    }

    /// Lê o certificado guardado, ou cria um e guarda: a impressão não muda a
    /// cada reinício.
    pub fn guardada(arquivo: &std::path::Path) -> Result<Self, String> {
        if let Ok(bytes) = std::fs::read(arquivo) {
            let (certificado, chave): (Vec<u8>, Vec<u8>) =
                postcard::from_bytes(&bytes).map_err(|e| format!("{}: {e}", arquivo.display()))?;
            return Ok(Self {
                certificado: certificado.into(),
                chave,
            });
        }
        let nova = Self::nova()?;
        let bytes = postcard::to_stdvec(&(nova.certificado.as_ref(), &nova.chave))
            .map_err(|e| e.to_string())?;
        std::fs::write(arquivo, bytes).map_err(|e| format!("{}: {e}", arquivo.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(arquivo, std::fs::Permissions::from_mode(0o600));
        }
        Ok(nova)
    }

    pub fn impressao(&self) -> [u8; 32] {
        sha256(&[self.certificado.as_ref()])
    }
}

fn transporte() -> Arc<quinn::TransportConfig> {
    let mut t = quinn::TransportConfig::default();
    t.keep_alive_interval(Some(Duration::from_secs(2)));
    t.max_idle_timeout(Some(
        Duration::from_secs(10).try_into().expect("prazo válido"),
    ));
    t.max_concurrent_bidi_streams(1u8.into());
    t.max_concurrent_uni_streams(0u8.into());
    t.datagram_receive_buffer_size(Some(256 * 1024));
    Arc::new(t)
}

/// O `ring` compila em todos os alvos (Android, Windows cruzado) sem cadeia de
/// ferramentas em C++; a alternativa sugerida pelo rustls (aws-lc) não.
#[allow(deprecated)]
pub(crate) fn provedor() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Ouve em `endereco` (porta 0 escolhe uma).
pub fn servidor(endereco: SocketAddr, identidade: &Identidade) -> Result<PontaQuic, String> {
    let chave =
        PrivateKeyDer::try_from(identidade.chave.clone()).map_err(|e| format!("chave: {e}"))?;
    let mut tls = rustls::ServerConfig::builder_with_provider(provedor())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(vec![identidade.certificado.clone()], chave)
        .map_err(|e| e.to_string())?;
    tls.alpn_protocols = vec![ALPN.to_vec()];
    let mut config = quinn::ServerConfig::with_crypto(Arc::new(
        QuicServerConfig::try_from(tls).map_err(|e| e.to_string())?,
    ));
    config.transport_config(transporte());
    // O socket é aberto aqui, para o erro de porta ocupada aparecer na hora.
    let socket = std::net::UdpSocket::bind(endereco)
        .map_err(|e| format!("não foi possível ouvir em {endereco} (UDP): {e}"))?;
    let local = socket.local_addr().map_err(|e| e.to_string())?;
    let mut ponta = rodar(move |comandos, eventos| async move {
        let runtime = Arc::new(quinn::TokioRuntime);
        let endpoint = match Endpoint::new(Default::default(), Some(config), socket, runtime) {
            Ok(e) => e,
            Err(e) => {
                let _ = eventos.send(Evento::Caiu(0, e.to_string()));
                return;
            }
        };
        servir(endpoint, comandos, eventos).await;
    })?;
    ponta.endereco = Some(local);
    Ok(ponta)
}

/// Como conferir quem está do outro lado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verificacao {
    /// O certificado tem de ter esta impressão.
    Impressao([u8; 32]),
    /// Certificado de uma autoridade conhecida, para o nome do endereço.
    Dominio,
    /// Aceita qualquer um: a conexão é cifrada, mas não se sabe com quem.
    Qualquer,
}

pub fn cliente(host: &str, porta: u16, verificacao: Verificacao) -> Result<PontaQuic, String> {
    let host = host.to_string();
    rodar(move |comandos, eventos| async move {
        if let Err(motivo) = ligar(&host, porta, verificacao, comandos, eventos.clone()).await {
            let _ = eventos.send(Evento::Caiu(0, motivo));
        }
    })
}

fn rodar<F, Fut>(tarefa: F) -> Result<PontaQuic, String>
where
    F: FnOnce(mpsc::UnboundedReceiver<Comando>, Sender<Evento>) -> Fut + Send + 'static,
    Fut: Future<Output = ()>,
{
    let (comandos, receber) = mpsc::unbounded_channel();
    let (mandar, eventos) = channel();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    std::thread::Builder::new()
        .name("chronos-quic".into())
        .spawn(move || runtime.block_on(tarefa(receber, mandar)))
        .map_err(|e| e.to_string())?;
    Ok(PontaQuic {
        comandos,
        eventos: Mutex::new(eventos),
        endereco: None,
    })
}

/// O que sai de uma conexão.
#[derive(Clone)]
struct Saida {
    conexao: Connection,
    fluxo: mpsc::Sender<Vec<u8>>,
}

impl Saida {
    /// Falso se a conexão não dá mais conta.
    fn enviar(&self, canal: Canal, dados: Vec<u8>) -> bool {
        let cabe = self
            .conexao
            .max_datagram_size()
            .is_some_and(|m| dados.len() <= m);
        if canal == Canal::Solto && cabe {
            let _ = self.conexao.send_datagram(dados.into());
            return true;
        }
        self.fluxo.try_send(dados).is_ok()
    }
}

/// Lê e escreve uma conexão já com o fluxo aberto, até ela cair.
fn atender(
    conexao: Connection,
    con: Con,
    mut envio: SendStream,
    mut recebimento: RecvStream,
    eventos: Sender<Evento>,
) -> Saida {
    let (fluxo, mut fila) = mpsc::channel::<Vec<u8>>(FILA);
    tokio::spawn(async move {
        while let Some(dados) = fila.recv().await {
            let tamanho = (dados.len() as u32).to_le_bytes();
            if envio.write_all(&tamanho).await.is_err() || envio.write_all(&dados).await.is_err() {
                break;
            }
        }
        let _ = envio.finish();
    });
    let datagramas = conexao.clone();
    let dos_datagramas = eventos.clone();
    tokio::spawn(async move {
        while let Ok(d) = datagramas.read_datagram().await {
            let _ = dos_datagramas.send(Evento::Dados(con, Canal::Solto, d.to_vec()));
        }
    });
    let lida = conexao.clone();
    tokio::spawn(async move {
        let motivo = loop {
            let mut tamanho = [0; 4];
            if recebimento.read_exact(&mut tamanho).await.is_err() {
                break "conexão perdida";
            }
            let tamanho = u32::from_le_bytes(tamanho) as usize;
            if tamanho > QUADRO_MAXIMO {
                break "pacote grande demais";
            }
            let mut dados = vec![0; tamanho];
            if recebimento.read_exact(&mut dados).await.is_err() {
                break "conexão perdida";
            }
            // O primeiro quadro vazio só abre o fluxo.
            if !dados.is_empty() {
                let _ = eventos.send(Evento::Dados(con, Canal::Confiavel, dados));
            }
        };
        lida.close(0u8.into(), b"fim");
        let _ = eventos.send(Evento::Caiu(con, motivo.into()));
    });
    Saida { conexao, fluxo }
}

/// Fecha depois de um instante, para a despedida chegar.
fn fechar_depois(saida: Saida) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(250)).await;
        saida.conexao.close(0u8.into(), b"fim");
    });
}

async fn servir(
    endpoint: Endpoint,
    mut comandos: mpsc::UnboundedReceiver<Comando>,
    eventos: Sender<Evento>,
) {
    let conexoes: Arc<Mutex<HashMap<Con, Saida>>> = Default::default();
    let mut proxima: Con = 0;
    loop {
        tokio::select! {
            chegada = endpoint.accept() => {
                let Some(chegada) = chegada else { break };
                if endpoint.open_connections() >= CONEXOES_MAXIMAS {
                    chegada.refuse();
                    continue;
                }
                proxima += 1;
                let (con, eventos, conexoes) = (proxima, eventos.clone(), conexoes.clone());
                tokio::spawn(async move {
                    let Ok(conexao) = chegada.await else { return };
                    let Ok((envio, recebimento)) = conexao.accept_bi().await else { return };
                    let _ = eventos.send(Evento::Conectou(con));
                    let saida = atender(conexao, con, envio, recebimento, eventos);
                    if let Ok(mut c) = conexoes.lock() {
                        c.insert(con, saida);
                    }
                });
            }
            comando = comandos.recv() => {
                let Ok(mut c) = conexoes.lock() else { break };
                match comando {
                    Some(Comando::Enviar(con, canal, dados)) => {
                        if c.get(&con).is_some_and(|s| !s.enviar(canal, dados))
                            && let Some(s) = c.remove(&con)
                        {
                            s.conexao.close(1u8.into(), b"lento");
                        }
                    }
                    Some(Comando::Fechar(con)) => {
                        if let Some(s) = c.remove(&con) {
                            fechar_depois(s);
                        }
                    }
                    // A ponta foi solta: despede e termina.
                    None => break,
                }
            }
        }
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    endpoint.close(0u8.into(), b"fim");
    let _ = tokio::time::timeout(Duration::from_secs(1), endpoint.wait_idle()).await;
}

#[derive(Debug)]
struct Confere {
    verificacao: Verificacao,
    provedor: Arc<rustls::crypto::CryptoProvider>,
}

impl ServerCertVerifier for Confere {
    fn verify_server_cert(
        &self,
        certificado: &CertificateDer,
        _: &[CertificateDer],
        _: &ServerName,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        match self.verificacao {
            Verificacao::Impressao(esperada) if sha256(&[certificado.as_ref()]) != esperada => Err(
                rustls::Error::General("o certificado do servidor não é o esperado".into()),
            ),
            _ => Ok(ServerCertVerified::assertion()),
        }
    }

    fn verify_tls12_signature(
        &self,
        mensagem: &[u8],
        certificado: &CertificateDer,
        assinatura: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            mensagem,
            certificado,
            assinatura,
            &self.provedor.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        mensagem: &[u8],
        certificado: &CertificateDer,
        assinatura: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            mensagem,
            certificado,
            assinatura,
            &self.provedor.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provedor
            .signature_verification_algorithms
            .supported_schemes()
    }
}

pub(crate) fn raizes() -> rustls::RootCertStore {
    rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    }
}

async fn ligar(
    host: &str,
    porta: u16,
    verificacao: Verificacao,
    mut comandos: mpsc::UnboundedReceiver<Comando>,
    eventos: Sender<Evento>,
) -> Result<(), String> {
    let destino = (host, porta)
        .to_socket_addrs()
        .map_err(|e| format!("endereço {host} não encontrado: {e}"))?
        .next()
        .ok_or_else(|| format!("endereço {host} não encontrado"))?;
    let base = rustls::ClientConfig::builder_with_provider(provedor())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| e.to_string())?;
    let mut tls = if verificacao == Verificacao::Dominio {
        base.with_root_certificates(raizes()).with_no_client_auth()
    } else {
        base.dangerous()
            .with_custom_certificate_verifier(Arc::new(Confere {
                verificacao,
                provedor: provedor(),
            }))
            .with_no_client_auth()
    };
    tls.alpn_protocols = vec![ALPN.to_vec()];
    let mut config = quinn::ClientConfig::new(Arc::new(
        QuicClientConfig::try_from(tls).map_err(|e| e.to_string())?,
    ));
    config.transport_config(transporte());
    let local: SocketAddr = if destino.is_ipv6() {
        "[::]:0".parse().expect("endereço fixo")
    } else {
        "0.0.0.0:0".parse().expect("endereço fixo")
    };
    let mut endpoint = Endpoint::client(local).map_err(|e| e.to_string())?;
    endpoint.set_default_client_config(config);
    let nome = if verificacao == Verificacao::Dominio {
        host
    } else {
        "chronos"
    };
    let conexao = endpoint
        .connect(destino, nome)
        .map_err(|e| e.to_string())?
        .await
        .map_err(|e| format!("não foi possível conectar: {e}"))?;
    let (mut envio, recebimento) = conexao.open_bi().await.map_err(|e| e.to_string())?;
    // O outro lado só vê o fluxo quando algo passa por ele.
    envio.write_all(&[0; 4]).await.map_err(|e| e.to_string())?;
    let _ = eventos.send(Evento::Conectou(0));
    let saida = atender(conexao, 0, envio, recebimento, eventos);
    while let Some(comando) = comandos.recv().await {
        match comando {
            Comando::Enviar(_, canal, dados) => {
                if !saida.enviar(canal, dados) {
                    break;
                }
            }
            Comando::Fechar(_) => break,
        }
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    saida.conexao.close(0u8.into(), b"fim");
    let _ = tokio::time::timeout(Duration::from_secs(1), endpoint.wait_idle()).await;
    Ok(())
}
