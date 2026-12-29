//! Servidor de encontro: dá códigos de sala e repassa os pacotes entre quem
//! hospeda e quem entra. Ouve QUIC (UDP) e WebSocket (TCP) na mesma porta.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    match nativo::rodar() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(erro) => {
            eprintln!("Erro: {erro}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
mod nativo {
    use std::{
        net::{Ipv4Addr, SocketAddr},
        path::PathBuf,
        time::{Duration, Instant},
    };

    use chronos_rede::{PORTA_PADRAO, encontro::Encontro, hex, quic, transporte::Juntas, ws};

    const AJUDA: &str = "uso: chronos_encontro [--porta N] [--certificado c.pem --chave k.pem]
  --porta        porta UDP (QUIC) e TCP (WebSocket); padrão 41800
  --certificado  certificado PEM, para wss:// e para o QUIC
  --chave        chave PEM do certificado
  --identidade   onde guardar o certificado próprio (padrão chronos_encontro.id)";

    pub fn rodar() -> Result<(), String> {
        let mut porta = PORTA_PADRAO;
        let (mut certificado, mut chave) = (None::<PathBuf>, None::<PathBuf>);
        let mut identidade = PathBuf::from("chronos_encontro.id");
        let mut argumentos = std::env::args().skip(1);
        while let Some(argumento) = argumentos.next() {
            let mut valor = || {
                argumentos
                    .next()
                    .ok_or_else(|| format!("falta o valor de {argumento}"))
            };
            match argumento.as_str() {
                "--porta" => porta = valor()?.parse().map_err(|_| "porta inválida")?,
                "--certificado" => certificado = Some(valor()?.into()),
                "--chave" => chave = Some(valor()?.into()),
                "--identidade" => identidade = valor()?.into(),
                "--ajuda" | "-h" => {
                    println!("{AJUDA}");
                    return Ok(());
                }
                _ => return Err(AJUDA.into()),
            }
        }
        let endereco = SocketAddr::from((Ipv4Addr::UNSPECIFIED, porta));
        let (identidade, tls) = match (certificado, chave) {
            (Some(c), Some(k)) => (
                quic::Identidade::de_pem(&c, &k)?,
                Some(ws::tls_do_servidor(&c, &k)?),
            ),
            (None, None) => (quic::Identidade::guardada(&identidade)?, None),
            _ => return Err("use --certificado e --chave juntos".into()),
        };
        let seguro = tls.is_some();
        let pontas = Juntas(vec![
            Box::new(quic::servidor(endereco, &identidade)?),
            Box::new(ws::servidor(endereco, tls)?),
        ]);
        println!("Encontro ouvindo na porta {porta} (UDP e TCP).");
        println!("Impressão do certificado: {}", hex(&identidade.impressao()));
        if !seguro {
            println!(
                "Sem certificado: o WebSocket só serve na rede local (ws://) \
                 ou atrás de um proxy com TLS (wss://)."
            );
        }
        let mut encontro = Encontro::novo(Box::new(pontas));
        let inicio = Instant::now();
        let mut salas = 0;
        loop {
            encontro.atualizar(inicio.elapsed().as_secs_f64());
            if encontro.salas() != salas {
                salas = encontro.salas();
                println!("Salas abertas: {salas}");
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}
