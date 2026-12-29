//! Salas na rede local: quem procura pergunta por broadcast UDP, quem hospeda
//! responde.

use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use crate::protocolo::{escrever, ler, limpar_nome};

/// Uma porta por anfitrião na mesma máquina.
pub const PORTAS: std::ops::Range<u16> = 41801..41809;
const PERGUNTA: &[u8] = b"CHRONOS?";
const RESPOSTA: &[u8] = b"CHRONOS!";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Anuncio {
    pub jogo: [u8; 32],
    pub nome: String,
    pub jogadores: u8,
    pub maximo: u8,
    pub com_senha: bool,
    pub porta: u16,
    /// Impressão do certificado, para conferir a conexão.
    pub impressao: [u8; 32],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Achada {
    pub ip: IpAddr,
    pub anuncio: Anuncio,
}

impl Achada {
    /// O texto que o `entrar()` entende.
    pub fn endereco(&self) -> String {
        let porta = self.anuncio.porta;
        let impressao = crate::hex(&self.anuncio.impressao);
        match self.ip {
            IpAddr::V4(ip) => format!("{ip}:{porta}#{impressao}"),
            IpAddr::V6(ip) => format!("[{ip}]:{porta}#{impressao}"),
        }
    }
}

/// Responde às perguntas enquanto existir.
pub struct Anunciante {
    anuncio: Arc<Mutex<Anuncio>>,
    parar: Arc<AtomicBool>,
}

impl Anunciante {
    pub fn abrir(anuncio: Anuncio) -> Result<Self, String> {
        let soquete = PORTAS
            .clone()
            .find_map(|p| UdpSocket::bind((Ipv4Addr::UNSPECIFIED, p)).ok())
            .ok_or("não há porta livre para anunciar a sala")?;
        soquete
            .set_read_timeout(Some(Duration::from_millis(200)))
            .map_err(|e| e.to_string())?;
        let anuncio = Arc::new(Mutex::new(anuncio));
        let parar = Arc::new(AtomicBool::new(false));
        let (atual, fim) = (anuncio.clone(), parar.clone());
        std::thread::Builder::new()
            .name("chronos-anuncio".into())
            .spawn(move || {
                let mut buffer = [0; 64];
                while !fim.load(Ordering::Relaxed) {
                    let Ok((n, de)) = soquete.recv_from(&mut buffer) else {
                        continue;
                    };
                    if &buffer[..n] != PERGUNTA {
                        continue;
                    }
                    let Ok(anuncio) = atual.lock().map(|a| a.clone()) else {
                        break;
                    };
                    let mut resposta = RESPOSTA.to_vec();
                    resposta.extend(escrever(&anuncio));
                    let _ = soquete.send_to(&resposta, de);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { anuncio, parar })
    }

    pub fn mudar(&self, jogadores: u8) {
        if let Ok(mut a) = self.anuncio.lock() {
            a.jogadores = jogadores;
        }
    }
}

impl Drop for Anunciante {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
    }
}

/// Pergunta e junta as respostas por um tempo. Bloqueia: rode numa thread.
pub fn procurar(jogo: [u8; 32], espera: Duration) -> Vec<Achada> {
    let Ok(soquete) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
        return Vec::new();
    };
    let _ = soquete.set_broadcast(true);
    let _ = soquete.set_read_timeout(Some(Duration::from_millis(100)));
    for porta in PORTAS {
        for ip in [Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST] {
            let _ = soquete.send_to(PERGUNTA, SocketAddr::from((ip, porta)));
        }
    }
    let mut achadas: Vec<Achada> = Vec::new();
    let inicio = Instant::now();
    let mut buffer = [0; 512];
    while inicio.elapsed() < espera && achadas.len() < 64 {
        let Ok((n, de)) = soquete.recv_from(&mut buffer) else {
            continue;
        };
        let Some(resto) = buffer[..n].strip_prefix(RESPOSTA) else {
            continue;
        };
        let Some(mut anuncio) = ler::<Anuncio>(resto, 400) else {
            continue;
        };
        anuncio.nome = limpar_nome(&anuncio.nome);
        // A mesma sala responde pelo broadcast e pelo localhost.
        if anuncio.jogo == jogo
            && !achadas
                .iter()
                .any(|a| a.anuncio.impressao == anuncio.impressao)
        {
            achadas.push(Achada {
                ip: de.ip(),
                anuncio,
            });
        }
    }
    achadas
}
