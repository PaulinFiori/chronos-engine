//! O que se digita para entrar: endereço, URL de WebSocket ou código de sala.

use crate::{PORTA_PADRAO, de_hex};

/// Letras e números que não se confundem (sem 0/O e 1/I).
pub const ALFABETO: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
pub const TAMANHO_DO_CODIGO: usize = 6;

#[derive(Debug, Clone, PartialEq)]
pub enum Destino {
    /// QUIC em `host:porta`, opcionalmente com a impressão do certificado.
    Quic {
        host: String,
        porta: u16,
        impressao: Option<[u8; 32]>,
    },
    /// `ws://` ou `wss://`.
    Ws(String),
    /// Código de sala, num servidor de encontro.
    Codigo(String),
}

pub fn e_codigo(texto: &str) -> bool {
    texto.len() == TAMANHO_DO_CODIGO
        && texto
            .bytes()
            .all(|b| ALFABETO.contains(&b.to_ascii_uppercase()))
}

/// `host`, `host:porta`, `host:porta#impressão`, `ws(s)://...` ou o código.
pub fn interpretar(texto: &str) -> Result<Destino, String> {
    let texto = texto.trim();
    if texto.is_empty() {
        return Err("endereço vazio".into());
    }
    if texto.starts_with("ws://") || texto.starts_with("wss://") {
        return Ok(Destino::Ws(texto.to_string()));
    }
    // Um nome de máquina com 6 letras se escreve com a porta.
    if e_codigo(texto) {
        return Ok(Destino::Codigo(texto.to_ascii_uppercase()));
    }
    let (resto, impressao) = match texto.split_once('#') {
        Some((resto, hex)) => (
            resto,
            Some(de_hex(hex).ok_or("a impressão tem de ter 64 dígitos")?),
        ),
        None => (texto, None),
    };
    let (host, porta) = if let Some(dentro) = resto.strip_prefix('[') {
        let (host, depois) = dentro.split_once(']').ok_or("falta o ] do IPv6")?;
        (host, depois.strip_prefix(':'))
    } else if resto.matches(':').count() == 1 {
        let (host, porta) = resto.split_once(':').expect("há um :");
        (host, Some(porta))
    } else {
        (resto, None)
    };
    let porta = match porta {
        Some(p) => p.parse().map_err(|_| format!("porta inválida: {p}"))?,
        None => PORTA_PADRAO,
    };
    Ok(Destino::Quic {
        host: host.to_string(),
        porta,
        impressao,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn os_enderecos_sao_entendidos() {
        let quic = |h: &str, p| Destino::Quic {
            host: h.into(),
            porta: p,
            impressao: None,
        };
        assert_eq!(
            interpretar("127.0.0.1"),
            Ok(quic("127.0.0.1", PORTA_PADRAO))
        );
        assert_eq!(interpretar("localhost:5"), Ok(quic("localhost", 5)));
        assert_eq!(
            interpretar("localhost"),
            Ok(quic("localhost", PORTA_PADRAO))
        );
        assert_eq!(interpretar("[::1]:7"), Ok(quic("::1", 7)));
        assert_eq!(interpretar("abc234"), Ok(Destino::Codigo("ABC234".into())));
        assert_eq!(
            interpretar("wss://x.com/a"),
            Ok(Destino::Ws("wss://x.com/a".into()))
        );
        assert!(interpretar("a:99999").is_err());
    }
}
