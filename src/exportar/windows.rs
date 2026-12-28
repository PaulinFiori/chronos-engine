//! Validação de modelo Windows, resolução de executável e compilação nativa ou via `cargo-xwin`.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

use super::{
    ALVO_ANDROID, ALVO_WEB, ALVO_WINDOWS, DescricaoEditor, PACOTE_WINDOWS, Plataforma,
    URL_RELEASES, pasta_modelo_windows, pasta_tem_arquivos,
};
use crate::inicio::{ARQUIVO_DO_EDITOR, VERSAO};

pub(super) fn dica_baixar_modelo(pasta_padrao: Option<&Path>) -> String {
    let pacote = format!("chronos-editor-{VERSAO}-{PACOTE_WINDOWS}.tar.gz");
    let onde = pasta_padrao.map_or_else(
        || format!("~/.config/chronos-engine/modelos/{VERSAO}/{PACOTE_WINDOWS}"),
        |p| p.display().to_string(),
    );
    format!(
        "use o botão \"Baixar modelo\" em Arquivo > Build do jogo ou baixe {pacote} \
         (listado no versoes.ron) em {URL_RELEASES} e extraia (com {ARQUIVO_DO_EDITOR} \
         e chronos_engine.exe) em {onde}"
    )
}

/// Confere uma pasta ou `.exe` de modelo Windows: exige `editor.ron` da mesma
/// versão deste editor e um executável PE válido (`MZ`).
pub fn conferir_modelo_windows(caminho: &Path) -> Result<PathBuf, String> {
    if !caminho.exists() {
        return Err(format!(
            "modelo Windows não encontrado em {}: {}",
            caminho.display(),
            dica_baixar_modelo(None)
        ));
    }
    let (pasta, exe_escolhido) = if caminho.is_dir() {
        (caminho.to_path_buf(), None)
    } else {
        let pai = caminho
            .parent()
            .ok_or_else(|| format!("caminho inválido para o modelo: {}", caminho.display()))?;
        (pai.to_path_buf(), Some(caminho.to_path_buf()))
    };
    let arquivo_editor = pasta.join(ARQUIVO_DO_EDITOR);
    let texto = fs::read_to_string(&arquivo_editor).map_err(|_| {
        format!(
            "falta {ARQUIVO_DO_EDITOR} em {} para confirmar a versão {VERSAO}: {}",
            pasta.display(),
            dica_baixar_modelo(None)
        )
    })?;
    let descricao: DescricaoEditor = ron::from_str(&texto).map_err(|e| {
        format!(
            "{ARQUIVO_DO_EDITOR} inválido em {}: {e}",
            arquivo_editor.display()
        )
    })?;
    if descricao.versao != VERSAO {
        return Err(format!(
            "modelo Windows da versão {}, mas este editor é {VERSAO}: {}",
            descricao.versao,
            dica_baixar_modelo(None)
        ));
    }
    let executavel = exe_escolhido.unwrap_or_else(|| pasta.join(&descricao.executavel));
    if !executavel.is_file() {
        return Err(format!(
            "executável Windows não encontrado em {}: {}",
            executavel.display(),
            dica_baixar_modelo(None)
        ));
    }
    if !parece_pe_windows(&executavel)? {
        return Err(format!(
            "{} não é um executável do Windows (.exe válido): {}",
            executavel.display(),
            dica_baixar_modelo(None)
        ));
    }
    Ok(executavel)
}

pub(super) fn parece_pe_windows(caminho: &Path) -> Result<bool, String> {
    let mut arquivo = fs::File::open(caminho).map_err(|e| e.to_string())?;
    let mut inicio = [0u8; 2];
    match arquivo.read_exact(&mut inicio) {
        Ok(()) => Ok(&inicio == b"MZ"),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

/// Se a pasta padrão do modelo Windows desta versão já tem um modelo válido.
pub fn modelo_windows_padrao_valido(modelos_raiz: Option<&Path>) -> bool {
    pasta_modelo_windows(modelos_raiz).is_some_and(|p| conferir_modelo_windows(&p).is_ok())
}

pub(super) fn caminho_compilado(alvo: &Path, plataforma: Plataforma, cruzado: bool) -> PathBuf {
    if plataforma.e_web() {
        alvo.join(ALVO_WEB)
            .join("release")
            .join("chronos_engine.wasm")
    } else if plataforma.e_android() {
        alvo.join(ALVO_ANDROID)
            .join("release")
            .join("libchronos_engine.so")
    } else if cruzado {
        alvo.join(ALVO_WINDOWS)
            .join("release")
            .join(format!("chronos_engine{}", plataforma.extensao()))
    } else {
        alvo.join("release")
            .join(format!("chronos_engine{}", plataforma.extensao()))
    }
}

pub(super) struct PedidoExecutavel<'a> {
    pub atual: &'a Path,
    pub engine: &'a Path,
    pub alvo: &'a Path,
    pub do_codigo: bool,
    pub plataforma: Plataforma,
    pub cruzado: bool,
    pub modelo: Option<&'a Path>,
    pub pasta_padrao: Option<&'a Path>,
}

pub(super) fn resolver_executavel<F>(
    pedido: PedidoExecutavel<'_>,
    compilador: F,
) -> Result<PathBuf, String>
where
    F: FnOnce(&Path, &Path, Plataforma, bool) -> Result<PathBuf, String>,
{
    let PedidoExecutavel {
        atual,
        engine,
        alvo,
        do_codigo,
        plataforma,
        cruzado,
        modelo,
        pasta_padrao,
    } = pedido;
    if !cruzado {
        return if do_codigo {
            compilador(engine, alvo, plataforma, false)
        } else {
            Ok(atual.to_path_buf())
        };
    }

    // Alvo Windows fora do Windows: nunca copia o executável do sistema atual.
    if let Some(caminho) = modelo {
        return conferir_modelo_windows(caminho);
    }
    if let Some(padrao) = pasta_padrao
        && pasta_tem_arquivos(padrao)
    {
        return conferir_modelo_windows(padrao);
    }
    if do_codigo {
        return compilador(engine, alvo, plataforma, true);
    }
    Err(format!(
        "falta o modelo Windows da versão {VERSAO} para exportar fora do código-fonte: {}",
        dica_baixar_modelo(pasta_padrao)
    ))
}

pub(super) fn compilar(
    engine: &Path,
    alvo: &Path,
    plataforma: Plataforma,
    cruzado: bool,
) -> Result<PathBuf, String> {
    let mut cmd = Command::new("cargo");
    if cruzado {
        cmd.args(["xwin", "build", "--release", "--target", ALVO_WINDOWS]);
    } else {
        cmd.args(["build", "--release"]);
    }
    let saida = cmd
        .arg("--manifest-path")
        .arg(engine.join("Cargo.toml"))
        .output()
        .map_err(|e| format!("não foi possível rodar o cargo: {e}"))?;
    if !saida.status.success() {
        let erros = String::from_utf8_lossy(&saida.stderr);
        if cruzado && (erros.contains("no such command") || erros.contains("cargo-xwin")) {
            return Err(format!(
                "cargo-xwin não está instalado. Instale com \
                 `rustup target add {ALVO_WINDOWS}` e `cargo install cargo-xwin`, ou {}",
                dica_baixar_modelo(pasta_modelo_windows(None).as_deref())
            ));
        }
        let fim: Vec<&str> = erros.lines().rev().take(8).collect();
        let fim: Vec<&str> = fim.into_iter().rev().collect();
        return Err(fim.join("\n"));
    }
    let binario = caminho_compilado(alvo, plataforma, cruzado);
    if !binario.is_file() {
        return Err(format!(
            "compilação terminou, mas o executável não apareceu em {}",
            binario.display()
        ));
    }
    Ok(binario)
}
