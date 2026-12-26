//! Abre arquivos em um programa fora da engine.

use std::{
    path::Path,
    process::{Command, Stdio},
};

use crate::console::Console;

/// `comando` vem das preferências (pode ter argumentos, como `code -r`).
/// Vazio usa o programa padrão do sistema.
fn montar(comando: &str, arquivo: &Path) -> Command {
    let mut partes = comando.split_whitespace();
    let mut processo = match partes.next() {
        Some(programa) => {
            let mut processo = Command::new(programa);
            processo.args(partes);
            processo
        }
        None if cfg!(target_os = "windows") => Command::new("explorer"),
        None if cfg!(target_os = "macos") => {
            let mut processo = Command::new("open");
            processo.arg("-t");
            processo
        }
        None => Command::new("xdg-open"),
    };
    processo.arg(arquivo);
    processo
}

pub fn abrir_e_avisar(comando: &str, arquivo: &Path, console: &mut Console) {
    let resultado = montar(comando, arquivo)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match resultado {
        Ok(mut filho) => {
            // Sem esperar, o processo encerrado ficaria pendurado.
            std::thread::spawn(move || filho.wait());
        }
        Err(erro) => console.escrever(format!("Erro ao abrir o editor externo: {erro}")),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_comando_das_preferencias_recebe_o_arquivo_por_ultimo() {
        let processo = montar(" code  -r ", Path::new("/a b/x.rhai"));
        assert_eq!(processo.get_program(), "code");
        let argumentos: Vec<_> = processo.get_args().collect();
        assert_eq!(argumentos, ["-r", "/a b/x.rhai"]);
    }
}
