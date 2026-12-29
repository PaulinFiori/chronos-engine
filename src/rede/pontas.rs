//! Abre os transportes: o que o anfitrião ouve e como quem entra chega lá.

use std::sync::{Arc, Mutex};

use chronos_rede::{
    Ponta,
    cliente::Fabrica,
    encontro::{AnfitriaoPeloEncontro, ConvidadoPeloEncontro},
    endereco::{Destino, interpretar},
    transporte::{Controle, Juntas, Simulada},
};

/// O código de sala, quando o encontro responder.
pub type Codigo = Arc<Mutex<Option<Result<String, String>>>>;

#[derive(Default)]
pub struct Abertura {
    pub porta: u16,
    /// Impressão do certificado, para os convites.
    pub impressao: [u8; 32],
    pub codigo: Option<Codigo>,
}

#[cfg(not(target_arch = "wasm32"))]
fn ligar(destino: &Destino, do_encontro: bool) -> Result<Box<dyn Ponta>, String> {
    use chronos_rede::{quic, ws};
    Ok(match destino {
        Destino::Ws(url) => Box::new(ws::cliente(url)?),
        Destino::Quic {
            host,
            porta,
            impressao,
        } => {
            // Um servidor de encontro com nome na internet tem certificado de
            // verdade; um jogo aberto em casa, não.
            let nome_publico =
                do_encontro && host != "localhost" && host.parse::<std::net::IpAddr>().is_err();
            let verificacao = match impressao {
                Some(i) => quic::Verificacao::Impressao(*i),
                None if nome_publico => quic::Verificacao::Dominio,
                None => quic::Verificacao::Qualquer,
            };
            Box::new(quic::cliente(host, *porta, verificacao)?)
        }
        Destino::Codigo(_) => return Err("o servidor de encontro não pode ser um código".into()),
    })
}

#[cfg(target_arch = "wasm32")]
fn ligar(destino: &Destino, _: bool) -> Result<Box<dyn Ponta>, String> {
    match destino {
        Destino::Ws(url) => Ok(Box::new(chronos_rede::ws_web::cliente(url)?)),
        // O navegador não fala QUIC: o mesmo jogo ouve WebSocket na mesma porta.
        Destino::Quic { host, porta, .. } => {
            let host = if host.contains(':') {
                format!("[{host}]")
            } else {
                host.clone()
            };
            let url = format!("ws://{host}:{porta}");
            Ok(Box::new(chronos_rede::ws_web::cliente(&url)?))
        }
        Destino::Codigo(_) => Err("o servidor de encontro não pode ser um código".into()),
    }
}

fn ao_encontro(encontro: &str) -> Result<Destino, String> {
    if encontro.trim().is_empty() {
        return Err("o projeto não tem um servidor de encontro configurado".into());
    }
    interpretar(encontro)
}

/// Como chegar ao endereço (ou código) digitado.
pub fn para_entrar(texto: &str, encontro: &str, controle: Controle) -> Result<Fabrica, String> {
    let destino = interpretar(texto)?;
    let (destino, codigo) = match destino {
        Destino::Codigo(codigo) => (ao_encontro(encontro)?, Some(codigo)),
        outro => (outro, None),
    };
    Ok(Box::new(move || {
        let ponta = ligar(&destino, codigo.is_some())?;
        let ponta: Box<dyn Ponta> = match &codigo {
            Some(codigo) => Box::new(ConvidadoPeloEncontro::novo(ponta, codigo)),
            None => ponta,
        };
        Ok(Box::new(Simulada::nova(ponta, controle.clone())) as Box<dyn Ponta>)
    }))
}

/// Ouve na porta (UDP e TCP) e, se pedido, também pelo encontro.
pub fn para_hospedar(
    porta: u16,
    encontro: Option<&str>,
    controle: Controle,
) -> Result<(Box<dyn Ponta>, Abertura), String> {
    let mut pontas: Vec<Box<dyn Ponta>> = Vec::new();
    let mut abertura = Abertura::default();
    #[cfg(not(target_arch = "wasm32"))]
    {
        use chronos_rede::{quic, ws};
        use std::net::{Ipv4Addr, SocketAddr};
        let identidade = quic::Identidade::nova()?;
        let endereco = SocketAddr::from((Ipv4Addr::UNSPECIFIED, porta));
        let quic = quic::servidor(endereco, &identidade)?;
        abertura.porta = quic.endereco.map_or(porta, |e| e.port());
        abertura.impressao = identidade.impressao();
        pontas.push(Box::new(quic));
        let endereco = SocketAddr::from((Ipv4Addr::UNSPECIFIED, abertura.porta));
        pontas.push(Box::new(ws::servidor(endereco, None)?));
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = porta;
        if encontro.is_none() {
            return Err("no navegador só dá para hospedar pelo servidor de encontro".into());
        }
    }
    if let Some(encontro) = encontro {
        let ponta = ligar(&ao_encontro(encontro)?, true)?;
        let pelo = AnfitriaoPeloEncontro::novo(ponta);
        abertura.codigo = Some(pelo.codigo.clone());
        pontas.push(Box::new(pelo));
    }
    let juntas = Box::new(Juntas(pontas));
    Ok((Box::new(Simulada::nova(juntas, controle)), abertura))
}
