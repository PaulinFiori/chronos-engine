//! Execução das CLIs (`git` e `cm`): sem terminal, sem pergunta na tela e com
//! prazo, para nada ficar preso esperando.

use std::{
    io::{ErrorKind, Read},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// Comandos locais.
pub const PRAZO_LOCAL: Duration = Duration::from_secs(60);
/// Comandos que falam com um servidor.
pub const PRAZO_DE_REDE: Duration = Duration::from_secs(600);

pub struct Saida {
    pub ok: bool,
    pub saida: String,
    pub erros: String,
}

impl Saida {
    /// A saída de um comando que deu certo, ou a mensagem de erro dele.
    pub fn exigir(self) -> Result<String, String> {
        if self.ok {
            return Ok(self.saida);
        }
        Err(self.mensagem())
    }

    /// O que o programa disse, para mostrar à pessoa.
    pub fn mensagem(&self) -> String {
        let texto: Vec<&str> = [self.erros.trim(), self.saida.trim()]
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect();
        if texto.is_empty() {
            "o comando falhou sem mensagem".into()
        } else {
            texto.join("\n")
        }
    }
}

fn ausente(programa: &str) -> String {
    match programa {
        "git" => "O comando `git` não foi encontrado. Instale o Git \
                  (https://git-scm.com/downloads) e reabra o editor."
            .into(),
        "cm" => "O comando `cm` não foi encontrado. Instale o cliente do Unity Version Control \
                 (Plastic SCM), deixe o `cm` no PATH e reabra o editor."
            .into(),
        outro => format!("O comando `{outro}` não foi encontrado."),
    }
}

pub fn rodar(
    programa: &str,
    pasta: &Path,
    argumentos: &[&str],
    prazo: Duration,
) -> Result<Saida, String> {
    let mut comando = Command::new(programa);
    comando
        .args(argumentos)
        .current_dir(pasta)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Sem perguntar senha nem abrir editor de texto.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        // Um editor aberto de dentro de um gancho herdaria outro repositório.
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Sem piscar uma janela de terminal.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        comando.creation_flags(CREATE_NO_WINDOW);
    }
    let mut filho = comando.spawn().map_err(|e| match e.kind() {
        ErrorKind::NotFound if pasta.is_dir() => ausente(programa),
        _ => format!("não foi possível rodar `{programa}`: {e}"),
    })?;
    // Os dois canais são lidos à parte: um cheio travaria o programa.
    let leitor = |mut canal: Box<dyn Read + Send>| {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = canal.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let saida = filho.stdout.take().map(|c| leitor(Box::new(c)));
    let erros = filho.stderr.take().map(|c| leitor(Box::new(c)));
    let inicio = Instant::now();
    let mut espera = Duration::from_millis(2);
    let status = loop {
        if let Some(status) = filho.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if inicio.elapsed() > prazo {
            let _ = filho.kill();
            let _ = filho.wait();
            return Err(format!(
                "`{programa}` não respondeu em {} s e foi encerrado",
                prazo.as_secs()
            ));
        }
        thread::sleep(espera);
        espera = (espera * 2).min(Duration::from_millis(40));
    };
    let juntar = |fio: Option<thread::JoinHandle<String>>| {
        fio.and_then(|f| f.join().ok()).unwrap_or_default()
    };
    Ok(Saida {
        ok: status.success(),
        saida: juntar(saida),
        erros: juntar(erros),
    })
}
