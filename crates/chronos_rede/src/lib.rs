//! A rede da Chronos Engine, sem Bevy: valores, protocolo, salas, transportes,
//! descoberta na rede local e servidor de encontro.
//!
//! O transporte é uma [`Ponta`]: recebe e envia bytes por dois canais. Tudo o
//! que é entrada e saída roda em threads próprias; quem usa só esvazia filas.

pub mod cliente;
#[cfg(not(target_arch = "wasm32"))]
pub mod descoberta;
pub mod encontro;
pub mod endereco;
pub mod memoria;
pub mod protocolo;
#[cfg(not(target_arch = "wasm32"))]
pub mod quic;
pub mod sala;
pub mod transporte;
pub mod valor;
#[cfg(not(target_arch = "wasm32"))]
pub mod ws;
#[cfg(target_arch = "wasm32")]
pub mod ws_web;

pub use transporte::{Canal, Con, Evento, Ponta};
pub use valor::Valor;

/// Porta padrão do jogo (UDP para QUIC e TCP para WebSocket).
pub const PORTA_PADRAO: u16 = 41800;

/// Bytes aleatórios do sistema.
pub fn aleatorios<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    // Sem gerador do sistema não há segredo que valha: melhor parar.
    getrandom::fill(&mut bytes).expect("o sistema não forneceu números aleatórios");
    bytes
}

pub fn sha256(partes: &[&[u8]]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for parte in partes {
        h.update((parte.len() as u64).to_le_bytes());
        h.update(parte);
    }
    h.finalize().into()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn de_hex(texto: &str) -> Option<[u8; 32]> {
    let mut saida = [0; 32];
    if texto.len() != 64 || !texto.is_ascii() {
        return None;
    }
    for (i, byte) in saida.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&texto[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(saida)
}
