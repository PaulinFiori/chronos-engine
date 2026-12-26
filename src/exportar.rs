//! Build do jogo: junta um executável em release com os `assets/`. O editor
//! rodando pelo código-fonte compila um; um editor instalado copia a si mesmo.
//! O executável que encontra o marcador ao lado abre como jogo, sem editor.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread::JoinHandle,
};

pub const MARCADOR: &str = "chronos_jogo";

pub type Build = JoinHandle<Result<PathBuf, String>>;

/// A pasta do jogo, se este executável for de um build.
pub fn pasta_do_jogo() -> Option<PathBuf> {
    let pasta = std::env::current_exe().ok()?.parent()?.to_path_buf();
    pasta.join(MARCADOR).is_file().then_some(pasta)
}

/// Só serve uma pasta nova, vazia ou de um build anterior: nada do usuário some.
pub fn conferir_destino(destino: &Path, assets: &Path) -> Result<(), String> {
    if destino.starts_with(assets) {
        return Err("o build não pode ficar dentro de assets/".into());
    }
    if !destino.exists() || destino.join(MARCADOR).is_file() {
        return Ok(());
    }
    let mut itens = fs::read_dir(destino).map_err(|e| e.to_string())?;
    match itens.next() {
        None => Ok(()),
        Some(_) => Err(format!("a pasta não está vazia: {}", destino.display())),
    }
}

/// Compila em outra thread, para o editor continuar respondendo.
pub fn iniciar(assets: PathBuf, destino: PathBuf, nome: String) -> Build {
    std::thread::spawn(move || {
        let atual = std::env::current_exe().map_err(|e| e.to_string())?;
        let engine = Path::new(env!("CARGO_MANIFEST_DIR"));
        let alvo = std::env::var_os("CARGO_TARGET_DIR")
            .map_or_else(|| engine.join("target"), PathBuf::from);
        let executavel = if engine.join("Cargo.toml").is_file() && atual.starts_with(&alvo) {
            compilar(engine, &alvo)?
        } else {
            atual
        };
        empacotar(&executavel, &assets, &destino, &nome)
    })
}

fn compilar(engine: &Path, alvo: &Path) -> Result<PathBuf, String> {
    let saida = Command::new("cargo")
        .args(["build", "--release", "--manifest-path"])
        .arg(engine.join("Cargo.toml"))
        .output()
        .map_err(|e| format!("não foi possível rodar o cargo: {e}"))?;
    if !saida.status.success() {
        let erros = String::from_utf8_lossy(&saida.stderr);
        let fim: Vec<&str> = erros.lines().rev().take(8).collect();
        let fim: Vec<&str> = fim.into_iter().rev().collect();
        return Err(fim.join("\n"));
    }
    Ok(alvo
        .join("release")
        .join(format!("chronos_engine{}", std::env::consts::EXE_SUFFIX)))
}

fn empacotar(
    executavel: &Path,
    assets: &Path,
    destino: &Path,
    nome: &str,
) -> Result<PathBuf, String> {
    conferir_destino(destino, assets)?;
    let erro = |e: std::io::Error| e.to_string();
    fs::create_dir_all(destino).map_err(erro)?;
    fs::write(destino.join(MARCADOR), "").map_err(erro)?;
    // Os assets do build anterior saem, para não sobrar arquivo excluído.
    let copia = destino.join("assets");
    if copia.exists() {
        fs::remove_dir_all(&copia).map_err(erro)?;
    }
    copiar_pasta(assets, &copia).map_err(erro)?;
    let nome: String = nome
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    let jogo = destino.join(format!("{nome}{}", std::env::consts::EXE_SUFFIX));
    fs::copy(executavel, &jogo).map_err(erro)?;
    Ok(jogo)
}

fn copiar_pasta(de: &Path, para: &Path) -> std::io::Result<()> {
    fs::create_dir_all(para)?;
    for item in fs::read_dir(de)? {
        let item = item?;
        let destino = para.join(item.file_name());
        if item.path().is_dir() {
            copiar_pasta(&item.path(), &destino)?;
        } else {
            fs::copy(item.path(), destino)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_build_nao_apaga_pasta_alheia_e_renova_os_assets() {
        let base = std::env::temp_dir().join(format!("chronos-build-{}", std::process::id()));
        let assets = base.join("assets");
        fs::create_dir_all(assets.join("cenas")).unwrap();
        fs::write(assets.join("cenas/a.ron"), "a").unwrap();
        fs::write(base.join("exe"), "binario").unwrap();

        let ocupada = base.join("ocupada");
        fs::create_dir_all(&ocupada).unwrap();
        fs::write(ocupada.join("foto.png"), "x").unwrap();
        assert!(empacotar(&base.join("exe"), &assets, &ocupada, "Jogo").is_err());
        assert!(empacotar(&base.join("exe"), &assets, &assets.join("b"), "Jogo").is_err());

        let destino = base.join("saida");
        let jogo = empacotar(&base.join("exe"), &assets, &destino, "Meu Jogo").unwrap();
        assert!(
            jogo.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("Meu_Jogo")
        );
        fs::rename(assets.join("cenas/a.ron"), assets.join("cenas/b.ron")).unwrap();
        empacotar(&base.join("exe"), &assets, &destino, "Meu Jogo").unwrap();
        assert!(destino.join("assets/cenas/b.ron").exists());
        assert!(!destino.join("assets/cenas/a.ron").exists());
        fs::remove_dir_all(base).unwrap();
    }
}
