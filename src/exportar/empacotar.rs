//! Cópia de assets e empacotamento genérico dos builds desktop.

use std::{
    fs,
    path::{Path, PathBuf},
};

use super::{MARCADOR, Plataforma, conferir_destino};

pub(super) fn nome_sanitizado(nome: &str) -> String {
    let limpo: String = nome
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    if limpo.trim_matches('_').is_empty() {
        "jogo".into()
    } else {
        limpo
    }
}

pub(super) fn empacotar(
    executavel: &Path,
    assets: &Path,
    destino: &Path,
    nome: &str,
    plataforma: Plataforma,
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
    let nome = nome_sanitizado(nome);
    let jogo = destino.join(format!("{nome}{}", plataforma.extensao()));
    fs::copy(executavel, &jogo).map_err(erro)?;
    Ok(jogo)
}

pub(super) fn copiar_pasta(de: &Path, para: &Path) -> std::io::Result<()> {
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
