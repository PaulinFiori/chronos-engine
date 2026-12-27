//! Build do jogo: junta um executável em release com os `assets/`. O editor
//! rodando pelo código-fonte compila um (ou usa `cargo-xwin` para Windows no
//! Linux); um editor instalado copia a si mesmo para o sistema atual e usa um
//! modelo `.exe` da mesma versão para Windows. O executável que encontra o
//! marcador ao lado abre como jogo, sem editor.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    thread::JoinHandle,
};

use bevy::prelude::Resource;
use serde::Deserialize;

use crate::inicio::{ARQUIVO_DO_EDITOR, VERSAO};

pub const MARCADOR: &str = "chronos_jogo";
pub const ALVO_WINDOWS: &str = "x86_64-pc-windows-msvc";
pub const PACOTE_WINDOWS: &str = "windows-x86_64";
pub const ALVO_WEB: &str = "wasm32-unknown-unknown";
pub const PACOTE_WEB: &str = "web";
pub const ALVO_ANDROID: &str = "aarch64-linux-android";
pub const PACOTE_ANDROID: &str = "android";
pub const ANDROID_API_MINIMA: u32 = 26;
pub const WASM_BINDGEN_VERSAO: &str = "0.2.131";
pub const URL_RELEASES: &str = "https://github.com/PaulinFiori/chronos-engine/releases";

pub type Build = JoinHandle<Result<PathBuf, String>>;

/// Plataforma de destino do build do jogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Plataforma {
    #[default]
    EsteSistema,
    Windows,
    Web,
    Android,
}

impl Plataforma {
    pub fn rotulo(self) -> &'static str {
        match self {
            Self::EsteSistema => "Este sistema",
            Self::Windows => "Windows (x86_64)",
            Self::Web => "Web (WASM)",
            Self::Android => "Android (APK)",
        }
    }

    pub fn chave(self) -> &'static str {
        match self {
            Self::EsteSistema => "nativo",
            Self::Windows => "windows",
            Self::Web => "web",
            Self::Android => "android",
        }
    }

    pub fn de_chave(texto: &str) -> Result<Self, String> {
        match texto {
            "nativo" | "este_sistema" => Ok(Self::EsteSistema),
            "windows" => Ok(Self::Windows),
            "web" => Ok(Self::Web),
            "android" => Ok(Self::Android),
            outro => Err(format!(
                "plataforma desconhecida \"{outro}\": use \"nativo\", \"windows\", \"web\" ou \"android\""
            )),
        }
    }

    /// A extensão do executável depende do alvo, não do sistema onde o editor roda.
    pub fn extensao(self) -> &'static str {
        match self {
            Self::EsteSistema => std::env::consts::EXE_SUFFIX,
            Self::Windows => ".exe",
            Self::Web => ".wasm",
            Self::Android => ".apk",
        }
    }

    /// Verdadeiro ao exportar para Windows fora do Windows.
    pub fn e_windows_cruzado(self) -> bool {
        matches!(self, Self::Windows) && !cfg!(windows)
    }

    /// Verdadeiro quando o alvo é Web (`wasm32`).
    pub fn e_web(self) -> bool {
        matches!(self, Self::Web)
    }

    /// Verdadeiro quando o alvo é Android (APK ARM64).
    pub fn e_android(self) -> bool {
        matches!(self, Self::Android)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SituacaoDoBuild {
    EmAndamento,
    Concluido(PathBuf),
    Erro(String),
}

#[derive(Debug, Clone)]
pub struct RegistroDoBuild {
    pub plataforma: Plataforma,
    pub destino_exibicao: String,
    pub situacao: SituacaoDoBuild,
}

/// Estado compartilhado entre o editor e o MCP; impede dois builds ao mesmo tempo.
#[derive(Resource, Default)]
pub struct EstadoDoBuild {
    tarefa: Option<Build>,
    ultimo: Option<RegistroDoBuild>,
    avisado: bool,
    /// Sobrescreve a pasta de modelos (usado em testes sem tocar em `~/.config`).
    #[cfg(test)]
    pub modelos_raiz: Option<PathBuf>,
    /// Nos testes, permite exercitar o caminho cruzado também no CI do Windows.
    #[cfg(test)]
    pub forcar_cruzado: bool,
}

impl EstadoDoBuild {
    pub fn em_andamento(&self) -> bool {
        self.tarefa.is_some()
    }

    pub fn ultimo(&self) -> Option<&RegistroDoBuild> {
        self.ultimo.as_ref()
    }

    /// Inicia o build em segundo plano. Valida o destino (e modelo explícito) antes.
    #[allow(clippy::too_many_arguments)]
    pub fn iniciar(
        &mut self,
        assets: PathBuf,
        destino: PathBuf,
        destino_exibicao: String,
        nome: String,
        icone: String,
        orientacao_android: crate::config::OrientacaoAndroid,
        plataforma: Plataforma,
        modelo: Option<PathBuf>,
    ) -> Result<(), String> {
        self.atualizar();
        if self.em_andamento() {
            return Err("um build já está em andamento".into());
        }
        conferir_destino(&destino, &assets)?;
        #[cfg(test)]
        let cruzado = plataforma.e_windows_cruzado()
            || (self.forcar_cruzado && plataforma == Plataforma::Windows);
        #[cfg(not(test))]
        let cruzado = plataforma.e_windows_cruzado();
        if let Some(ref caminho) = modelo {
            if plataforma.e_web() {
                conferir_modelo_web(caminho)?;
            } else if plataforma.e_android() {
                conferir_modelo_android(caminho)?;
            } else if cruzado {
                conferir_modelo_windows(caminho)?;
            }
        }
        #[cfg(test)]
        let modelos_raiz = self.modelos_raiz.clone();
        #[cfg(not(test))]
        let modelos_raiz: Option<PathBuf> = None;

        let tarefa = iniciar_com(
            assets,
            destino,
            nome,
            icone,
            orientacao_android,
            plataforma,
            cruzado,
            modelo,
            modelos_raiz,
        );
        self.tarefa = Some(tarefa);
        self.avisado = false;
        self.ultimo = Some(RegistroDoBuild {
            plataforma,
            destino_exibicao,
            situacao: SituacaoDoBuild::EmAndamento,
        });
        Ok(())
    }

    /// Recolhe o resultado se a thread do build já terminou.
    pub fn atualizar(&mut self) {
        if !self.tarefa.as_ref().is_some_and(|b| b.is_finished()) {
            return;
        }
        let resultado = self.tarefa.take().map(|b| b.join());
        let situacao = match resultado {
            Some(Ok(Ok(jogo))) => SituacaoDoBuild::Concluido(jogo),
            Some(Ok(Err(erro))) => SituacaoDoBuild::Erro(erro),
            _ => SituacaoDoBuild::Erro("a tarefa do build parou inesperadamente".into()),
        };
        if let Some(ref mut reg) = self.ultimo {
            reg.situacao = situacao;
        }
    }

    /// Para o editor: devolve a mensagem final uma única vez para o Console.
    pub fn recolher_aviso(&mut self) -> Option<String> {
        self.atualizar();
        if self.avisado {
            return None;
        }
        let reg = self.ultimo.as_ref()?;
        let mensagem = match &reg.situacao {
            SituacaoDoBuild::EmAndamento => return None,
            SituacaoDoBuild::Concluido(jogo) => format!("Build pronto: {}", jogo.display()),
            SituacaoDoBuild::Erro(erro) => format!("Erro no build: {erro}"),
        };
        self.avisado = true;
        Some(mensagem)
    }
}

/// A pasta do jogo, se este executável for de um build.
pub fn pasta_do_jogo() -> Option<PathBuf> {
    let pasta = std::env::current_exe().ok()?.parent()?.to_path_buf();
    pasta.join(MARCADOR).is_file().then_some(pasta)
}

/// Pasta padrão do modelo Windows desta versão:
/// `~/.config/chronos-engine/modelos/<versão>/windows-x86_64`.
/// `CHRONOS_MODELOS` troca a raiz (útil para testes).
pub fn pasta_modelo_windows(modelos_raiz: Option<&Path>) -> Option<PathBuf> {
    pasta_modelo(modelos_raiz, PACOTE_WINDOWS)
}

/// Pasta padrão do modelo Web desta versão:
/// `~/.config/chronos-engine/modelos/<versão>/web`.
pub fn pasta_modelo_web(modelos_raiz: Option<&Path>) -> Option<PathBuf> {
    pasta_modelo(modelos_raiz, PACOTE_WEB)
}

/// Pasta padrão do modelo Android desta versão:
/// `~/.config/chronos-engine/modelos/<versão>/android`.
pub fn pasta_modelo_android(modelos_raiz: Option<&Path>) -> Option<PathBuf> {
    pasta_modelo(modelos_raiz, PACOTE_ANDROID)
}

fn pasta_modelo(modelos_raiz: Option<&Path>, pacote: &str) -> Option<PathBuf> {
    let base = if let Some(raiz) = modelos_raiz {
        raiz.to_path_buf()
    } else if let Some(pasta) = std::env::var_os("CHRONOS_MODELOS") {
        PathBuf::from(pasta)
    } else {
        crate::config::Preferencias::caminho()?
            .parent()?
            .join("modelos")
    };
    Some(base.join(VERSAO).join(pacote))
}

/// Verdadeiro quando o editor está rodando a partir do código-fonte (`target/`).
pub fn rodando_do_codigo() -> bool {
    let Ok(atual) = std::env::current_exe() else {
        return false;
    };
    let engine = Path::new(env!("CARGO_MANIFEST_DIR"));
    let alvo = alvo_cargo(engine);
    esta_no_codigo(&atual, engine, &alvo)
}

fn alvo_cargo(engine: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| engine.join("target"), PathBuf::from)
}

fn esta_no_codigo(atual: &Path, engine: &Path, alvo: &Path) -> bool {
    engine.join("Cargo.toml").is_file() && atual.starts_with(alvo)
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

/// Calcula a pasta de saída do MCP: sempre uma subpasta direta dentro de `<projeto>/build/`.
pub fn destino_mcp(
    assets: &Path,
    plataforma: Plataforma,
    nome_projeto: &str,
    pasta: Option<&str>,
) -> Result<(PathBuf, String), String> {
    let subpasta = match pasta {
        Some(nome) => {
            let limpo = nome.trim();
            if limpo.is_empty()
                || limpo.starts_with('.')
                || limpo.contains(['/', '\\', ':', '\0'])
                || limpo.contains("..")
                || limpo.chars().any(char::is_control)
            {
                return Err(
                    "nome de pasta inválido: use um nome simples sem caminhos ou pontos no início"
                        .into(),
                );
            }
            limpo.to_string()
        }
        None => {
            let base = nome_sanitizado(nome_projeto);
            match plataforma {
                Plataforma::EsteSistema => base,
                Plataforma::Windows => format!("{base}-windows"),
                Plataforma::Web => format!("{base}-web"),
                Plataforma::Android => format!("{base}-android"),
            }
        }
    };
    let raiz_build = assets.with_file_name("build");
    let destino = raiz_build.join(&subpasta);
    if !destino.starts_with(&raiz_build) || destino.starts_with(assets) {
        return Err("o build do MCP só pode gravar dentro de build/ do projeto".into());
    }
    Ok((destino, format!("build/{subpasta}")))
}

/// Nome de pasta sugerido para a janela de Build do editor.
pub fn pasta_sugerida(assets: &Path, nome: &str, plataforma: Plataforma) -> PathBuf {
    let base = assets.with_file_name("build");
    match plataforma {
        Plataforma::EsteSistema => base.join(nome),
        Plataforma::Windows => base.join(format!("{nome}-windows")),
        Plataforma::Web => base.join(format!("{nome}-web")),
        Plataforma::Android => base.join(format!("{nome}-android")),
    }
}

/// O que o `editor.ron` do pacote do Release descreve.
#[derive(Deserialize)]
struct DescricaoEditor {
    versao: String,
    executavel: String,
}

fn dica_baixar_modelo(pasta_padrao: Option<&Path>) -> String {
    let pacote = format!("chronos-editor-{VERSAO}-{PACOTE_WINDOWS}.tar.gz");
    let onde = pasta_padrao.map_or_else(
        || format!("~/.config/chronos-engine/modelos/{VERSAO}/{PACOTE_WINDOWS}"),
        |p| p.display().to_string(),
    );
    format!(
        "baixe {pacote} (listado no versoes.ron) em {URL_RELEASES} e extraia \
         (com {ARQUIVO_DO_EDITOR} e chronos_engine.exe) em {onde}"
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

fn parece_pe_windows(caminho: &Path) -> Result<bool, String> {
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

/// Se a pasta padrão do modelo Web desta versão já tem um modelo válido.
pub fn modelo_web_padrao_valido(modelos_raiz: Option<&Path>) -> bool {
    pasta_modelo_web(modelos_raiz).is_some_and(|p| conferir_modelo_web(&p).is_ok())
}

/// Se a pasta padrão do modelo Android desta versão já tem um modelo válido.
pub fn modelo_android_padrao_valido(modelos_raiz: Option<&Path>) -> bool {
    pasta_modelo_android(modelos_raiz).is_some_and(|p| conferir_modelo_android(&p).is_ok())
}

fn dica_modelo_android(pasta_padrao: Option<&Path>) -> String {
    let onde = pasta_padrao.map_or_else(
        || format!("~/.config/chronos-engine/modelos/{VERSAO}/{PACOTE_ANDROID}"),
        |p| p.display().to_string(),
    );
    format!(
        "coloque um modelo Android da versão {VERSAO} (com {ARQUIVO_DO_EDITOR} e \
         libchronos_engine.so ARM64) em {onde} ou compile pelo código-fonte com \
         `rustup target add {ALVO_ANDROID}`, `cargo install cargo-ndk` e o Android SDK/NDK em ~/Android/Sdk"
    )
}

/// Confere uma pasta ou `.so` de modelo Android: exige `editor.ron` da mesma
/// versão deste editor e um binário ELF 64-bit ARM64 (`EM_AARCH64`).
pub fn conferir_modelo_android(caminho: &Path) -> Result<PathBuf, String> {
    if !caminho.exists() {
        return Err(format!(
            "modelo Android não encontrado em {}: {}",
            caminho.display(),
            dica_modelo_android(None)
        ));
    }
    let (pasta, so_escolhido) = if caminho.is_dir() {
        (caminho.to_path_buf(), None)
    } else {
        let pai = caminho.parent().ok_or_else(|| {
            format!(
                "caminho inválido para o modelo Android: {}",
                caminho.display()
            )
        })?;
        (pai.to_path_buf(), Some(caminho.to_path_buf()))
    };
    let arquivo_editor = pasta.join(ARQUIVO_DO_EDITOR);
    let texto = fs::read_to_string(&arquivo_editor).map_err(|_| {
        format!(
            "falta {ARQUIVO_DO_EDITOR} em {} para confirmar a versão {VERSAO}: {}",
            pasta.display(),
            dica_modelo_android(None)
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
            "modelo Android da versão {}, mas este editor é {VERSAO}: {}",
            descricao.versao,
            dica_modelo_android(None)
        ));
    }
    let biblioteca = so_escolhido.unwrap_or_else(|| pasta.join(&descricao.executavel));
    if !biblioteca.is_file() {
        return Err(format!(
            "biblioteca Android (.so) não encontrada em {}: {}",
            biblioteca.display(),
            dica_modelo_android(None)
        ));
    }
    if !parece_elf_arm64(&biblioteca)? {
        return Err(format!(
            "{} não é uma biblioteca ELF ARM64 (aarch64) válida para Android",
            biblioteca.display()
        ));
    }
    Ok(biblioteca)
}

fn parece_elf_arm64(caminho: &Path) -> Result<bool, String> {
    let mut arquivo = fs::File::open(caminho).map_err(|e| e.to_string())?;
    let mut cabecalho = [0u8; 20];
    match arquivo.read_exact(&mut cabecalho) {
        Ok(()) => {
            let elf = &cabecalho[0..4] == b"\x7fELF";
            let bits64 = cabecalho[4] == 2;
            let maquina = u16::from_le_bytes([cabecalho[18], cabecalho[19]]);
            Ok(elf && bits64 && maquina == 183)
        }
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

fn dica_modelo_web(pasta_padrao: Option<&Path>) -> String {
    let onde = pasta_padrao.map_or_else(
        || format!("~/.config/chronos-engine/modelos/{VERSAO}/{PACOTE_WEB}"),
        |p| p.display().to_string(),
    );
    format!(
        "coloque um modelo Web da versão {VERSAO} (com {ARQUIVO_DO_EDITOR}, \
         chronos_jogo.js e chronos_jogo_bg.wasm) em {onde} ou compile pelo código-fonte \
         com `rustup target add {ALVO_WEB}` e `cargo install wasm-bindgen-cli --version {WASM_BINDGEN_VERSAO} --locked`"
    )
}

/// Confere uma pasta de modelo Web: exige `editor.ron` da mesma versão,
/// `chronos_jogo.js` e `chronos_jogo_bg.wasm` com cabeçalho WASM (`\0asm`).
pub fn conferir_modelo_web(caminho: &Path) -> Result<(PathBuf, PathBuf), String> {
    if !caminho.exists() {
        return Err(format!(
            "modelo Web não encontrado em {}: {}",
            caminho.display(),
            dica_modelo_web(None)
        ));
    }
    let pasta = if caminho.is_dir() {
        caminho.to_path_buf()
    } else {
        caminho
            .parent()
            .ok_or_else(|| format!("caminho inválido para o modelo Web: {}", caminho.display()))?
            .to_path_buf()
    };
    let arquivo_editor = pasta.join(ARQUIVO_DO_EDITOR);
    let texto = fs::read_to_string(&arquivo_editor).map_err(|_| {
        format!(
            "falta {ARQUIVO_DO_EDITOR} em {} para confirmar a versão {VERSAO}: {}",
            pasta.display(),
            dica_modelo_web(None)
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
            "modelo Web da versão {}, mas este editor é {VERSAO}: {}",
            descricao.versao,
            dica_modelo_web(None)
        ));
    }
    let js = pasta.join(&descricao.executavel);
    let wasm = pasta.join("chronos_jogo_bg.wasm");
    if !js.is_file() || !wasm.is_file() {
        return Err(format!(
            "modelo Web incompleto em {} (precisa de {} e chronos_jogo_bg.wasm)",
            pasta.display(),
            descricao.executavel
        ));
    }
    if !parece_wasm(&wasm)? {
        return Err(format!(
            "{} não é um arquivo WebAssembly válido",
            wasm.display()
        ));
    }
    Ok((js, wasm))
}

fn parece_wasm(caminho: &Path) -> Result<bool, String> {
    let mut arquivo = fs::File::open(caminho).map_err(|e| e.to_string())?;
    let mut inicio = [0u8; 4];
    match arquivo.read_exact(&mut inicio) {
        Ok(()) => Ok(&inicio == b"\0asm"),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

fn caminho_compilado(alvo: &Path, plataforma: Plataforma, cruzado: bool) -> PathBuf {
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

#[allow(clippy::too_many_arguments)]
fn iniciar_com(
    assets: PathBuf,
    destino: PathBuf,
    nome: String,
    icone: String,
    orientacao_android: crate::config::OrientacaoAndroid,
    plataforma: Plataforma,
    cruzado: bool,
    modelo: Option<PathBuf>,
    modelos_raiz: Option<PathBuf>,
) -> Build {
    std::thread::spawn(move || {
        let atual = std::env::current_exe().map_err(|e| e.to_string())?;
        let engine = Path::new(env!("CARGO_MANIFEST_DIR"));
        let alvo = alvo_cargo(engine);
        let do_codigo = esta_no_codigo(&atual, engine, &alvo);
        if plataforma.e_web() {
            let pasta_padrao = pasta_modelo_web(modelos_raiz.as_deref());
            return exportar_web(
                engine,
                &alvo,
                do_codigo,
                &assets,
                &destino,
                &nome,
                &icone,
                modelo.as_deref(),
                pasta_padrao.as_deref(),
            );
        }
        if plataforma.e_android() {
            let pasta_padrao = pasta_modelo_android(modelos_raiz.as_deref());
            return exportar_android(
                engine,
                &alvo,
                do_codigo,
                &assets,
                &destino,
                &nome,
                &icone,
                orientacao_android,
                modelo.as_deref(),
                pasta_padrao.as_deref(),
            );
        }
        let pasta_padrao = pasta_modelo_windows(modelos_raiz.as_deref());
        let executavel = resolver_executavel(
            &atual,
            engine,
            &alvo,
            do_codigo,
            plataforma,
            cruzado,
            modelo.as_deref(),
            pasta_padrao.as_deref(),
            compilar,
        )?;
        empacotar(&executavel, &assets, &destino, &nome, plataforma)
    })
}

#[allow(clippy::too_many_arguments)]
fn resolver_executavel<F>(
    atual: &Path,
    engine: &Path,
    alvo: &Path,
    do_codigo: bool,
    plataforma: Plataforma,
    cruzado: bool,
    modelo: Option<&Path>,
    pasta_padrao: Option<&Path>,
    compilador: F,
) -> Result<PathBuf, String>
where
    F: FnOnce(&Path, &Path, Plataforma, bool) -> Result<PathBuf, String>,
{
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

fn pasta_tem_arquivos(pasta: &Path) -> bool {
    fs::read_dir(pasta).is_ok_and(|mut itens| itens.next().is_some())
}

struct FerramentasAndroid {
    android_jar: PathBuf,
    api_alvo: u32,
    aapt2: PathBuf,
    zipalign: PathBuf,
    apksigner: PathBuf,
    ndk: Option<PathBuf>,
}

fn achar_sdk_android() -> Result<FerramentasAndroid, String> {
    let raiz = std::env::var_os("ANDROID_HOME")
        .or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))
        .map(PathBuf::from)
        .or_else(|| Some(crate::config::casa()?.join("Android").join("Sdk")))
        .filter(|p| p.is_dir())
        .ok_or_else(|| {
            "Android SDK não encontrado. Defina ANDROID_HOME ou instale o SDK em ~/Android/Sdk \
             (com platforms;android-34, build-tools;34.0.0 e ndk)."
                .to_string()
        })?;

    // Maior API instalada em platforms/android-*
    let (api_alvo, android_jar) = fs::read_dir(raiz.join("platforms"))
        .map_err(|_| {
            format!(
                "pasta platforms/ não encontrada no Android SDK ({})",
                raiz.display()
            )
        })?
        .flatten()
        .filter_map(|e| {
            let nome = e.file_name().to_string_lossy().into_owned();
            let api: u32 = nome.strip_prefix("android-")?.parse().ok()?;
            let jar = e.path().join("android.jar");
            jar.is_file().then_some((api, jar))
        })
        .max_by_key(|(api, _)| *api)
        .ok_or_else(|| {
            format!(
                "nenhum android.jar encontrado em {}/platforms (instale platforms;android-34)",
                raiz.display()
            )
        })?;

    // Maior versão de build-tools com aapt2, zipalign e apksigner.
    let exe_suf = if cfg!(windows) { ".exe" } else { "" };
    let bat_suf = if cfg!(windows) { ".bat" } else { "" };
    let mut build_tools: Vec<PathBuf> = fs::read_dir(raiz.join("build-tools"))
        .map_err(|_| {
            format!(
                "pasta build-tools/ não encontrada no Android SDK ({})",
                raiz.display()
            )
        })?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    build_tools.sort();
    let bt = build_tools
        .into_iter()
        .rev()
        .find(|p| {
            p.join(format!("aapt2{exe_suf}")).is_file()
                && p.join(format!("zipalign{exe_suf}")).is_file()
                && p.join(format!("apksigner{bat_suf}")).is_file()
        })
        .ok_or_else(|| {
            format!(
                "aapt2, zipalign ou apksigner não encontrados em {}/build-tools (instale build-tools;34.0.0)",
                raiz.display()
            )
        })?;

    let ndk = std::env::var_os("ANDROID_NDK_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| {
            let mut versoes: Vec<PathBuf> = fs::read_dir(raiz.join("ndk"))
                .ok()?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            versoes.sort();
            versoes.pop()
        });

    Ok(FerramentasAndroid {
        android_jar,
        api_alvo,
        aapt2: bt.join(format!("aapt2{exe_suf}")),
        zipalign: bt.join(format!("zipalign{exe_suf}")),
        apksigner: bt.join(format!("apksigner{bat_suf}")),
        ndk,
    })
}

/// Identificador de pacote Java/Android válido derivado do nome do projeto.
pub fn pacote_id_android(nome: &str) -> String {
    let mut limpo: String = nome
        .chars()
        .filter_map(|c| {
            if c.is_ascii_alphanumeric() {
                Some(c.to_ascii_lowercase())
            } else if c == '_' || c == '-' || c == ' ' {
                Some('_')
            } else {
                None
            }
        })
        .collect();
    while limpo.contains("__") {
        limpo = limpo.replace("__", "_");
    }
    let limpo = limpo.trim_matches('_');
    let sufixo = if limpo.is_empty() {
        "jogo".to_string()
    } else if limpo.starts_with(|c: char| c.is_ascii_digit()) {
        format!("j_{limpo}")
    } else {
        limpo.to_string()
    };
    format!("br.chronos.{sufixo}")
}

fn gerar_manifesto_android(
    nome: &str,
    pacote: &str,
    api_alvo: u32,
    orientacao: crate::config::OrientacaoAndroid,
    tem_icone: bool,
) -> String {
    let rotulo = escapar_html(if nome.trim().is_empty() {
        "Chronos Engine"
    } else {
        nome.trim()
    });
    let orient = orientacao.atributo();
    let icone_attr = if tem_icone {
        "\n        android:icon=\"@mipmap/ic_launcher\"\n        android:roundIcon=\"@mipmap/ic_launcher\""
    } else {
        ""
    };
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="{pacote}"
    android:versionCode="1"
    android:versionName="{VERSAO}">

    <uses-sdk
        android:minSdkVersion="{ANDROID_API_MINIMA}"
        android:targetSdkVersion="{api_alvo}" />

    <uses-feature
        android:glEsVersion="0x00030000"
        android:required="true" />

    <application
        android:label="{rotulo}"{icone_attr}
        android:hasCode="false"
        android:extractNativeLibs="false"
        android:resizeableActivity="false">
        <meta-data
            android:name="android.max_aspect"
            android:value="2.4" />
        <activity
            android:name="android.app.NativeActivity"
            android:label="{rotulo}"
            android:exported="true"
            android:screenOrientation="{orient}"
            android:theme="@android:style/Theme.NoTitleBar.Fullscreen"
            android:configChanges="orientation|screenSize|screenLayout|keyboardHidden|keyboard|navigation">
            <meta-data
                android:name="android.app.lib_name"
                android:value="chronos_engine" />
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
"#
    )
}

#[allow(clippy::too_many_arguments)]
fn exportar_android(
    engine: &Path,
    alvo: &Path,
    do_codigo: bool,
    assets: &Path,
    destino: &Path,
    nome: &str,
    icone: &str,
    orientacao: crate::config::OrientacaoAndroid,
    modelo: Option<&Path>,
    pasta_padrao: Option<&Path>,
) -> Result<PathBuf, String> {
    conferir_destino(destino, assets)?;

    let biblioteca_modelo = if let Some(caminho) = modelo {
        Some(conferir_modelo_android(caminho)?)
    } else if let Some(padrao) = pasta_padrao
        && pasta_tem_arquivos(padrao)
    {
        Some(conferir_modelo_android(padrao)?)
    } else {
        None
    };

    if biblioteca_modelo.is_none() && !do_codigo {
        return Err(format!(
            "falta o modelo Android da versão {VERSAO} para exportar fora do código-fonte: {}",
            dica_modelo_android(pasta_padrao)
        ));
    }

    let sdk = achar_sdk_android()?;
    let biblioteca = match biblioteca_modelo {
        Some(so) => so,
        None => compilar_android(engine, alvo, sdk.ndk.as_deref())?,
    };

    empacotar_apk(&sdk, &biblioteca, assets, destino, nome, icone, orientacao)
}

fn compilar_android(engine: &Path, alvo: &Path, ndk: Option<&Path>) -> Result<PathBuf, String> {
    let ndk = ndk.ok_or_else(|| {
        "Android NDK não encontrado. Instale `ndk;27.2.12479018` em ~/Android/Sdk ou defina ANDROID_NDK_HOME."
            .to_string()
    })?;
    let saida = Command::new("cargo")
        .args([
            "ndk",
            "-t",
            "arm64-v8a",
            "--platform",
            &ANDROID_API_MINIMA.to_string(),
            "rustc",
            "--lib",
            "--release",
            "--crate-type",
            "cdylib",
            "--manifest-path",
        ])
        .arg(engine.join("Cargo.toml"))
        .env("ANDROID_NDK_HOME", ndk)
        .output()
        .map_err(|e| format!("não foi possível rodar o cargo ndk: {e}"))?;
    if !saida.status.success() {
        let erros = String::from_utf8_lossy(&saida.stderr);
        if erros.contains("no such command") || erros.contains("cargo-ndk") {
            return Err(format!(
                "cargo-ndk não está instalado. Instale com `rustup target add {ALVO_ANDROID}` \
                 e `cargo install cargo-ndk`, ou {}",
                dica_modelo_android(pasta_modelo_android(None).as_deref())
            ));
        }
        let fim: Vec<&str> = erros.lines().rev().take(10).collect();
        let fim: Vec<&str> = fim.into_iter().rev().collect();
        return Err(fim.join("\n"));
    }
    let binario = caminho_compilado(alvo, Plataforma::Android, false);
    if !binario.is_file() {
        return Err(format!(
            "compilação Android terminou, mas a biblioteca não apareceu em {}",
            binario.display()
        ));
    }
    Ok(binario)
}

fn garantir_keystore_debug() -> Result<PathBuf, String> {
    let base = crate::config::Preferencias::caminho()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(std::env::temp_dir);
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let keystore = base.join("android-debug.keystore");
    if keystore.is_file() {
        return Ok(keystore);
    }
    let saida = Command::new("keytool")
        .args(["-genkeypair", "-keystore"])
        .arg(&keystore)
        .args([
            "-storepass",
            "android",
            "-alias",
            "androiddebugkey",
            "-keypass",
            "android",
            "-keyalg",
            "RSA",
            "-keysize",
            "2048",
            "-validity",
            "10000",
            "-dname",
            "CN=Chronos Debug,O=Chronos,C=BR",
        ])
        .output()
        .map_err(|e| {
            format!("keytool (JDK) não encontrado para gerar a chave de assinatura: {e}")
        })?;
    if !saida.status.success() {
        return Err(format!(
            "erro ao gerar keystore de debug: {}",
            String::from_utf8_lossy(&saida.stderr).trim()
        ));
    }
    Ok(keystore)
}

fn preparar_icone_android(
    sdk: &FerramentasAndroid,
    assets: &Path,
    icone: &str,
    staging: &Path,
) -> Result<Option<PathBuf>, String> {
    let icone = icone.trim();
    if icone.is_empty() {
        return Ok(None);
    }
    let origem = assets.join(icone);
    if !origem.is_file() {
        return Err(format!("ícone do jogo não encontrado em assets/{icone}"));
    }
    let img = image::open(&origem).map_err(|e| format!("ícone inválido ({icone}): {e}"))?;
    let res_dir = staging.join("res");
    for (pasta, lado) in [
        ("mipmap-mdpi", 48u32),
        ("mipmap-hdpi", 72),
        ("mipmap-xhdpi", 96),
        ("mipmap-xxhdpi", 144),
        ("mipmap-xxxhdpi", 192),
    ] {
        let dir = res_dir.join(pasta);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let redim = img.resize_exact(lado, lado, image::imageops::FilterType::Lanczos3);
        redim
            .save_with_format(dir.join("ic_launcher.png"), image::ImageFormat::Png)
            .map_err(|e| format!("erro ao gerar ícone {pasta}: {e}"))?;
    }
    let res_zip = staging.join("res.zip");
    let comp = Command::new(&sdk.aapt2)
        .args(["compile", "--dir"])
        .arg(&res_dir)
        .arg("-o")
        .arg(&res_zip)
        .output()
        .map_err(|e| format!("falha ao compilar ícone com aapt2: {e}"))?;
    if !comp.status.success() {
        return Err(format!(
            "erro no aapt2 compile: {}",
            String::from_utf8_lossy(&comp.stderr).trim()
        ));
    }
    Ok(Some(res_zip))
}

fn empacotar_apk(
    sdk: &FerramentasAndroid,
    biblioteca: &Path,
    assets: &Path,
    destino: &Path,
    nome: &str,
    icone: &str,
    orientacao: crate::config::OrientacaoAndroid,
) -> Result<PathBuf, String> {
    let erro = |e: std::io::Error| e.to_string();
    fs::create_dir_all(destino).map_err(erro)?;
    fs::write(destino.join(MARCADOR), "").map_err(erro)?;

    let staging = destino.join(".tmp-apk");
    let _ = fs::remove_dir_all(&staging);
    let resultado = montar_apk_em(
        sdk, biblioteca, assets, destino, &staging, nome, icone, orientacao,
    );
    let _ = fs::remove_dir_all(&staging);
    resultado
}

#[allow(clippy::too_many_arguments)]
fn montar_apk_em(
    sdk: &FerramentasAndroid,
    biblioteca: &Path,
    assets: &Path,
    destino: &Path,
    staging: &Path,
    nome: &str,
    icone: &str,
    orientacao: crate::config::OrientacaoAndroid,
) -> Result<PathBuf, String> {
    let erro = |e: std::io::Error| e.to_string();
    let pasta_assets = staging.join("assets");
    let pasta_lib = staging.join("lib").join("arm64-v8a");
    fs::create_dir_all(&pasta_lib).map_err(erro)?;
    copiar_pasta(assets, &pasta_assets).map_err(erro)?;
    let pacote_bytes = crate::arquivos::empacotar_pasta(assets)?;
    fs::write(pasta_assets.join("assets.pak"), pacote_bytes).map_err(erro)?;
    fs::copy(biblioteca, pasta_lib.join("libchronos_engine.so")).map_err(erro)?;

    let res_zip = preparar_icone_android(sdk, assets, icone, staging)?;

    let manifesto = staging.join("AndroidManifest.xml");
    let pacote_id = pacote_id_android(nome);
    fs::write(
        &manifesto,
        gerar_manifesto_android(
            nome,
            &pacote_id,
            sdk.api_alvo,
            orientacao,
            res_zip.is_some(),
        ),
    )
    .map_err(erro)?;

    let bruto = staging.join("bruto.apk");
    let alinhado = staging.join("alinhado.apk");

    // 1. Compila o manifesto, recursos (ícone) e empacota assets/ no APK base.
    let mut cmd_link = Command::new(&sdk.aapt2);
    cmd_link
        .args(["link", "-o"])
        .arg(&bruto)
        .arg("-I")
        .arg(&sdk.android_jar)
        .arg("--manifest")
        .arg(&manifesto)
        .arg("-A")
        .arg(&pasta_assets)
        .args([
            "--min-sdk-version",
            &ANDROID_API_MINIMA.to_string(),
            "--target-sdk-version",
            &sdk.api_alvo.to_string(),
            "--version-code",
            "1",
            "--version-name",
            VERSAO,
        ]);
    if let Some(ref zip_res) = res_zip {
        cmd_link.arg(zip_res);
    }
    let link = cmd_link
        .output()
        .map_err(|e| format!("falha ao rodar aapt2: {e}"))?;
    if !link.status.success() {
        return Err(format!(
            "erro no aapt2: {}",
            String::from_utf8_lossy(&link.stderr).trim()
        ));
    }

    // 2. Insere lib/arm64-v8a/libchronos_engine.so sem compressão (STORED) para mmap direto.
    let adicionou = Command::new("zip")
        .current_dir(staging)
        .args(["-0", "-r"])
        .arg(&bruto)
        .arg("lib")
        .output()
        .or_else(|_| {
            Command::new("jar")
                .current_dir(staging)
                .arg("uf0")
                .arg(&bruto)
                .arg("lib")
                .output()
        })
        .map_err(|e| {
            format!("precisa de `zip` ou `jar` para adicionar a biblioteca ao APK: {e}")
        })?;
    if !adicionou.status.success() {
        return Err(format!(
            "erro ao adicionar libchronos_engine.so ao APK: {}",
            String::from_utf8_lossy(&adicionou.stderr).trim()
        ));
    }

    // 3. Alinha em fronteiras de página de 4 KiB (obrigatório para extractNativeLibs="false").
    let alinhar = Command::new(&sdk.zipalign)
        .args(["-p", "-f", "4"])
        .arg(&bruto)
        .arg(&alinhado)
        .output()
        .map_err(|e| format!("falha ao rodar zipalign: {e}"))?;
    if !alinhar.status.success() {
        return Err(format!(
            "erro no zipalign: {}",
            String::from_utf8_lossy(&alinhar.stderr).trim()
        ));
    }

    // 4. Assina com keystore de debug (v2/v3).
    let keystore = garantir_keystore_debug()?;
    let apk_final = destino.join(format!("{}.apk", nome_sanitizado(nome)));
    let assinar = Command::new(&sdk.apksigner)
        .args(["sign", "--ks"])
        .arg(&keystore)
        .args([
            "--ks-pass",
            "pass:android",
            "--key-pass",
            "pass:android",
            "--ks-key-alias",
            "androiddebugkey",
            "--out",
        ])
        .arg(&apk_final)
        .arg(&alinhado)
        .output()
        .map_err(|e| format!("falha ao rodar apksigner: {e}"))?;
    if !assinar.status.success() {
        return Err(format!(
            "erro no apksigner: {}",
            String::from_utf8_lossy(&assinar.stderr).trim()
        ));
    }
    Ok(apk_final)
}

#[allow(clippy::too_many_arguments)]
fn exportar_web(
    engine: &Path,
    alvo: &Path,
    do_codigo: bool,
    assets: &Path,
    destino: &Path,
    nome: &str,
    icone: &str,
    modelo: Option<&Path>,
    pasta_padrao: Option<&Path>,
) -> Result<PathBuf, String> {
    conferir_destino(destino, assets)?;
    let erro = |e: std::io::Error| e.to_string();
    fs::create_dir_all(destino).map_err(erro)?;
    fs::write(destino.join(MARCADOR), "").map_err(erro)?;

    // Modelo explícito ou padrão -> copia direto sem compilar.
    let par_modelo = if let Some(caminho) = modelo {
        Some(conferir_modelo_web(caminho)?)
    } else if let Some(padrao) = pasta_padrao
        && pasta_tem_arquivos(padrao)
    {
        Some(conferir_modelo_web(padrao)?)
    } else {
        None
    };

    if let Some((js, wasm)) = par_modelo {
        fs::copy(js, destino.join("chronos_jogo.js")).map_err(erro)?;
        fs::copy(wasm, destino.join("chronos_jogo_bg.wasm")).map_err(erro)?;
    } else if do_codigo {
        let wasm = compilar_web(engine, alvo)?;
        gerar_bindgen(&wasm, destino)?;
    } else {
        return Err(format!(
            "falta o modelo Web da versão {VERSAO} para exportar fora do código-fonte: {}",
            dica_modelo_web(pasta_padrao)
        ));
    }

    empacotar_assets_web(assets, destino, nome, icone)
}

fn compilar_web(engine: &Path, alvo: &Path) -> Result<PathBuf, String> {
    let mut rustflags = std::env::var("RUSTFLAGS").unwrap_or_default();
    if !rustflags.contains("getrandom_backend") {
        if !rustflags.is_empty() {
            rustflags.push(' ');
        }
        rustflags.push_str("--cfg getrandom_backend=\"wasm_js\"");
    }
    let saida = Command::new("cargo")
        .args([
            "build",
            "--release",
            "--bin",
            "chronos_engine",
            "--target",
            ALVO_WEB,
            "--manifest-path",
        ])
        .arg(engine.join("Cargo.toml"))
        .env("RUSTFLAGS", rustflags)
        .output()
        .map_err(|e| format!("não foi possível rodar o cargo: {e}"))?;
    if !saida.status.success() {
        let erros = String::from_utf8_lossy(&saida.stderr);
        if erros.contains(ALVO_WEB) && erros.contains("target may not be installed") {
            return Err(format!(
                "alvo {ALVO_WEB} não instalado. Instale com `rustup target add {ALVO_WEB}` \
                 e `cargo install wasm-bindgen-cli --version {WASM_BINDGEN_VERSAO} --locked`"
            ));
        }
        let fim: Vec<&str> = erros.lines().rev().take(8).collect();
        let fim: Vec<&str> = fim.into_iter().rev().collect();
        return Err(fim.join("\n"));
    }
    let binario = caminho_compilado(alvo, Plataforma::Web, false);
    if !binario.is_file() {
        return Err(format!(
            "compilação Web terminou, mas o .wasm não apareceu em {}",
            binario.display()
        ));
    }
    Ok(binario)
}

fn gerar_bindgen(wasm: &Path, destino: &Path) -> Result<(), String> {
    let saida = Command::new("wasm-bindgen")
        .args([
            "--target",
            "web",
            "--no-typescript",
            "--out-name",
            "chronos_jogo",
            "--out-dir",
        ])
        .arg(destino)
        .arg(wasm)
        .output()
        .map_err(|e| {
            format!(
                "wasm-bindgen não encontrado ({e}). Instale com \
                 `cargo install wasm-bindgen-cli --version {WASM_BINDGEN_VERSAO} --locked`"
            )
        })?;
    if !saida.status.success() {
        let erros = String::from_utf8_lossy(&saida.stderr);
        return Err(format!(
            "erro no wasm-bindgen (confira a versão {WASM_BINDGEN_VERSAO}): {}",
            erros.trim()
        ));
    }
    Ok(())
}

fn empacotar_assets_web(
    assets: &Path,
    destino: &Path,
    nome: &str,
    icone: &str,
) -> Result<PathBuf, String> {
    let erro = |e: std::io::Error| e.to_string();
    let copia = destino.join("assets");
    if copia.exists() {
        fs::remove_dir_all(&copia).map_err(erro)?;
    }
    copiar_pasta(assets, &copia).map_err(erro)?;
    let pacote = crate::arquivos::empacotar_pasta(assets)?;
    fs::write(destino.join("assets.pak"), pacote).map_err(erro)?;
    let html = gerar_index_html(nome, icone);
    let index = destino.join("index.html");
    fs::write(&index, html).map_err(erro)?;
    Ok(index)
}

fn escapar_html(texto: &str) -> String {
    texto
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn gerar_index_html(nome: &str, icone: &str) -> String {
    let titulo = escapar_html(if nome.trim().is_empty() {
        "Chronos Engine"
    } else {
        nome.trim()
    });
    let favicon = if icone.trim().is_empty() {
        String::new()
    } else {
        format!(
            "\n  <link rel=\"icon\" href=\"./assets/{}\" />",
            escapar_html(icone.trim())
        )
    };
    format!(
        r#"<!DOCTYPE html>
<html lang="pt-BR">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>{titulo}</title>{favicon}
  <style>
    html, body {{
      margin: 0;
      padding: 0;
      width: 100%;
      height: 100%;
      overflow: hidden;
      background: #14161a;
      color: #e6e8ec;
      font-family: system-ui, -apple-system, sans-serif;
    }}
    #chronos-canvas {{
      width: 100vw;
      height: 100vh;
      display: block;
      outline: none;
    }}
    #estado {{
      position: fixed;
      inset: 0;
      display: flex;
      align-items: center;
      justify-content: center;
      padding: 24px;
      text-align: center;
      background: #14161a;
      z-index: 10;
    }}
  </style>
</head>
<body>
  <div id="estado">Carregando {titulo}...</div>
  <canvas id="chronos-canvas" tabindex="0"></canvas>
  <script type="module">
    const estado = document.getElementById('estado');
    if (location.protocol === 'file:') {{
      estado.textContent = 'Abra por um servidor HTTP (ex.: python3 -m http.server), não por file://.';
    }} else {{
      import('./chronos_jogo.js')
        .then(async (modulo) => {{
          const resp = await fetch('./assets.pak');
          if (!resp.ok) throw new Error('Falha ao baixar assets.pak (' + resp.status + ')');
          const pacote = new Uint8Array(await resp.arrayBuffer());
          await modulo.default();
          estado.style.display = 'none';
          try {{
            modulo.iniciar_jogo(pacote);
          }} catch (e) {{
            const msg = String(e || '');
            if (!msg.includes('Using exceptions for control flow')) throw e;
          }}
        }})
        .catch((erro) => {{
          estado.style.display = 'flex';
          estado.textContent = 'Erro ao iniciar o jogo: ' + erro;
          console.error(erro);
        }});
    }}
  </script>
</body>
</html>
"#
    )
}

fn compilar(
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

fn nome_sanitizado(nome: &str) -> String {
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

fn empacotar(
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
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn pasta_temp(tag: &str) -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let base = std::env::temp_dir().join(format!("chronos-{tag}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        base
    }

    fn gravar_modelo(pasta: &Path, versao: &str, bytes_exe: &[u8]) -> PathBuf {
        fs::create_dir_all(pasta).unwrap();
        let exe = pasta.join("chronos_engine.exe");
        fs::write(&exe, bytes_exe).unwrap();
        let desc =
            format!("(\n    versao: \"{versao}\",\n    executavel: \"chronos_engine.exe\",\n)\n");
        fs::write(pasta.join(ARQUIVO_DO_EDITOR), desc).unwrap();
        exe
    }

    #[test]
    fn o_build_nao_apaga_pasta_alheia_e_renova_os_assets() {
        let base = pasta_temp("build");
        let assets = base.join("assets");
        fs::create_dir_all(assets.join("cenas")).unwrap();
        fs::write(assets.join("cenas/a.ron"), "a").unwrap();
        fs::write(base.join("exe"), "MZbinario").unwrap();

        let ocupada = base.join("ocupada");
        fs::create_dir_all(&ocupada).unwrap();
        fs::write(ocupada.join("foto.png"), "x").unwrap();
        assert!(
            empacotar(
                &base.join("exe"),
                &assets,
                &ocupada,
                "Jogo",
                Plataforma::EsteSistema
            )
            .is_err()
        );
        assert!(
            empacotar(
                &base.join("exe"),
                &assets,
                &assets.join("b"),
                "Jogo",
                Plataforma::EsteSistema
            )
            .is_err()
        );

        let destino = base.join("saida");
        let jogo = empacotar(
            &base.join("exe"),
            &assets,
            &destino,
            "Meu Jogo",
            Plataforma::EsteSistema,
        )
        .unwrap();
        assert!(
            jogo.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("Meu_Jogo")
        );
        fs::rename(assets.join("cenas/a.ron"), assets.join("cenas/b.ron")).unwrap();
        empacotar(
            &base.join("exe"),
            &assets,
            &destino,
            "Meu Jogo",
            Plataforma::EsteSistema,
        )
        .unwrap();
        assert!(destino.join("assets/cenas/b.ron").exists());
        assert!(!destino.join("assets/cenas/a.ron").exists());

        // No alvo Windows, a extensão é sempre .exe independente do SO onde roda.
        let destino_win = base.join("saida_win");
        let jogo_win = empacotar(
            &base.join("exe"),
            &assets,
            &destino_win,
            "Meu Jogo",
            Plataforma::Windows,
        )
        .unwrap();
        assert_eq!(jogo_win.file_name().unwrap(), "Meu_Jogo.exe");
        assert!(destino_win.join(MARCADOR).is_file());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn caminho_compilado_usa_target_windows_no_build_cruzado() {
        let alvo = Path::new("alvo");
        let win = caminho_compilado(alvo, Plataforma::Windows, true);
        assert_eq!(
            win,
            alvo.join("x86_64-pc-windows-msvc")
                .join("release")
                .join("chronos_engine.exe")
        );
        let nativo = caminho_compilado(alvo, Plataforma::EsteSistema, false);
        assert_eq!(
            nativo,
            alvo.join("release")
                .join(format!("chronos_engine{}", std::env::consts::EXE_SUFFIX))
        );
    }

    #[test]
    fn modelo_windows_valida_versao_e_cabecalho_pe() {
        let base = pasta_temp("modelo");

        // Modelo válido da mesma versão (pasta ou arquivo .exe).
        let bom = base.join("bom");
        let exe_bom = gravar_modelo(&bom, VERSAO, b"MZ\x90\x00");
        assert_eq!(conferir_modelo_windows(&bom).unwrap(), exe_bom);
        assert_eq!(conferir_modelo_windows(&exe_bom).unwrap(), exe_bom);

        // Versão diferente é recusada com dica de onde baixar.
        let velho = base.join("velho");
        gravar_modelo(&velho, "0.0.1", b"MZ\x90\x00");
        let erro = conferir_modelo_windows(&velho).unwrap_err();
        assert!(erro.contains("0.0.1"));
        assert!(erro.contains(VERSAO));
        assert!(erro.contains(URL_RELEASES));

        // Sem editor.ron é recusado.
        let sem_ron = base.join("sem_ron");
        fs::create_dir_all(&sem_ron).unwrap();
        fs::write(sem_ron.join("chronos_engine.exe"), b"MZ\x90\x00").unwrap();
        assert!(conferir_modelo_windows(&sem_ron).is_err());

        // Executável ELF disfarçado de .exe é recusado.
        let elf = base.join("elf");
        gravar_modelo(&elf, VERSAO, b"\x7fELF");
        assert!(conferir_modelo_windows(&elf).is_err());

        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn editor_instalado_nunca_copia_a_si_mesmo_no_alvo_windows() {
        let base = pasta_temp("instalado");
        let atual_linux = base.join("chronos_engine");
        fs::write(&atual_linux, b"\x7fELF").unwrap();
        let padrao_vazia = base.join("modelos").join(VERSAO).join(PACOTE_WINDOWS);

        // Editor instalado, sem modelo: erro explicando onde baixar; nunca retorna atual_linux.
        let erro = resolver_executavel(
            &atual_linux,
            &base,
            &base.join("target"),
            false,
            Plataforma::Windows,
            true,
            None,
            Some(&padrao_vazia),
            |_, _, _, _| unreachable!("editor instalado não compila"),
        )
        .unwrap_err();
        assert!(erro.contains(VERSAO));
        assert!(erro.contains(URL_RELEASES));

        // Com modelo válido na pasta padrão: usa o modelo .exe.
        let exe_modelo = gravar_modelo(&padrao_vazia, VERSAO, b"MZ\x90\x00");
        let escolhido = resolver_executavel(
            &atual_linux,
            &base,
            &base.join("target"),
            false,
            Plataforma::Windows,
            true,
            None,
            Some(&padrao_vazia),
            |_, _, _, _| unreachable!("com modelo não precisa compilar"),
        )
        .unwrap();
        assert_eq!(escolhido, exe_modelo);

        // Editor do código-fonte sem modelo: chama o compilador cruzado.
        let padrao_ausente = base.join("vazio");
        let mut compilou_cruzado = false;
        let saida_compilada = base.join("target/x86_64-pc-windows-msvc/release/chronos_engine.exe");
        let res = resolver_executavel(
            &atual_linux,
            &base,
            &base.join("target"),
            true,
            Plataforma::Windows,
            true,
            None,
            Some(&padrao_ausente),
            |_, _, plat, cruzado| {
                compilou_cruzado = plat == Plataforma::Windows && cruzado;
                Ok(saida_compilada.clone())
            },
        )
        .unwrap();
        assert!(compilou_cruzado);
        assert_eq!(res, saida_compilada);

        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn destino_mcp_fica_preso_em_build() {
        let base = pasta_temp("mcp-dest");
        let assets = base.join("assets");
        let (dest, exib) = destino_mcp(&assets, Plataforma::Windows, "Meu Jogo", None).unwrap();
        assert_eq!(dest, base.join("build").join("Meu_Jogo-windows"));
        assert_eq!(exib, "build/Meu_Jogo-windows");

        let (dest2, exib2) =
            destino_mcp(&assets, Plataforma::EsteSistema, "Jogo", Some("demo")).unwrap();
        assert_eq!(dest2, base.join("build").join("demo"));
        assert_eq!(exib2, "build/demo");

        let (dest3, exib3) = destino_mcp(&assets, Plataforma::Web, "Meu Jogo", None).unwrap();
        assert_eq!(dest3, base.join("build").join("Meu_Jogo-web"));
        assert_eq!(exib3, "build/Meu_Jogo-web");

        for ruim in [
            "", " ", ".", ".oculto", "../fora", "a/b", "a\\b", "/tmp/x", "C:x",
        ] {
            assert!(
                destino_mcp(&assets, Plataforma::Windows, "Jogo", Some(ruim)).is_err(),
                "deveria recusar {ruim:?}"
            );
        }
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn exportar_web_valida_modelo_gera_index_e_assets_pak() {
        let base = pasta_temp("web");
        let assets = base.join("assets");
        fs::create_dir_all(assets.join("cenas")).unwrap();
        fs::write(assets.join("projeto.ron"), "(nome: \"Jogo <Web>\")").unwrap();
        fs::write(assets.join("cenas/principal.ron"), "(objetos: [])").unwrap();

        let modelo = base.join("modelo_web");
        fs::create_dir_all(&modelo).unwrap();
        fs::write(
            modelo.join("chronos_jogo.js"),
            "export default async () => {};",
        )
        .unwrap();
        fs::write(
            modelo.join("chronos_jogo_bg.wasm"),
            b"\0asm\x01\x00\x00\x00",
        )
        .unwrap();
        fs::write(
            modelo.join(ARQUIVO_DO_EDITOR),
            format!("(versao: \"{VERSAO}\", executavel: \"chronos_jogo.js\")\n"),
        )
        .unwrap();

        // Modelo válido da mesma versão gera index.html, assets.pak e assets/.
        let destino = base.join("saida_web");
        let index = exportar_web(
            &base,
            &base.join("target"),
            false,
            &assets,
            &destino,
            "Jogo <Web>",
            "imagens/icone.png",
            Some(&modelo),
            None,
        )
        .unwrap();
        assert_eq!(index, destino.join("index.html"));
        assert!(destino.join(MARCADOR).is_file());
        assert!(destino.join("chronos_jogo.js").is_file());
        assert!(destino.join("chronos_jogo_bg.wasm").is_file());
        assert!(destino.join("assets/cenas/principal.ron").is_file());
        let html = fs::read_to_string(&index).unwrap();
        assert!(html.contains("Jogo &lt;Web&gt;"));
        assert!(html.contains("./assets/imagens/icone.png"));
        let pak = fs::read(destino.join("assets.pak")).unwrap();
        let mapa = crate::arquivos::desempacotar(&pak).unwrap();
        assert!(mapa.contains_key("cenas/principal.ron"));
        assert!(mapa.contains_key("projeto.ron"));

        // Editor instalado sem modelo Web recusa com erro claro.
        let sem_modelo = base.join("saida_sem_modelo");
        assert!(
            exportar_web(
                &base,
                &base.join("target"),
                false,
                &assets,
                &sem_modelo,
                "Jogo",
                "",
                None,
                Some(&base.join("nao_existe")),
            )
            .is_err()
        );

        // WASM corrompido é recusado.
        fs::write(modelo.join("chronos_jogo_bg.wasm"), b"NAO_WASM").unwrap();
        assert!(conferir_modelo_web(&modelo).is_err());

        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn android_valida_modelo_elf_arm64_pacote_e_manifesto() {
        let base = pasta_temp("android");

        // Pacote Java válido para vários nomes.
        assert_eq!(pacote_id_android("Meu Jogo 2D"), "br.chronos.meu_jogo_2d");
        assert_eq!(pacote_id_android("123!"), "br.chronos.j_123");
        assert_eq!(pacote_id_android("!!!"), "br.chronos.jogo");

        // Manifesto escapa XML, trava horizontal em tela cheia e declara ícone quando há um.
        let xml = gerar_manifesto_android(
            "A & B <2D>",
            "br.chronos.a_b",
            34,
            crate::config::OrientacaoAndroid::Horizontal,
            true,
        );
        assert!(xml.contains("package=\"br.chronos.a_b\""));
        assert!(xml.contains("android:label=\"A &amp; B &lt;2D&gt;\""));
        assert!(xml.contains("android.app.NativeActivity"));
        assert!(xml.contains("android:value=\"chronos_engine\""));
        assert!(xml.contains("android:screenOrientation=\"sensorLandscape\""));
        assert!(xml.contains("Theme.NoTitleBar.Fullscreen"));
        assert!(xml.contains("android:icon=\"@mipmap/ic_launcher\""));
        let xml_sem_icone = gerar_manifesto_android(
            "Jogo",
            "br.chronos.jogo",
            34,
            crate::config::OrientacaoAndroid::Vertical,
            false,
        );
        assert!(xml_sem_icone.contains("android:screenOrientation=\"sensorPortrait\""));
        assert!(!xml_sem_icone.contains("android:icon="));

        // Cabeçalho ELF 64-bit ARM64 (EM_AARCH64 = 183 = 0xB7).
        let mut elf_arm64 = [0u8; 20];
        elf_arm64[0..4].copy_from_slice(b"\x7fELF");
        elf_arm64[4] = 2; // ELFCLASS64
        elf_arm64[18..20].copy_from_slice(&183u16.to_le_bytes());

        let modelo = base.join("modelo_android");
        fs::create_dir_all(&modelo).unwrap();
        let so = modelo.join("libchronos_engine.so");
        fs::write(&so, elf_arm64).unwrap();
        fs::write(
            modelo.join(ARQUIVO_DO_EDITOR),
            format!("(versao: \"{VERSAO}\", executavel: \"libchronos_engine.so\")\n"),
        )
        .unwrap();

        assert_eq!(conferir_modelo_android(&modelo).unwrap(), so);
        assert_eq!(conferir_modelo_android(&so).unwrap(), so);

        // ELF x86_64 (EM_X86_64 = 62) é recusado.
        let mut elf_x64 = elf_arm64;
        elf_x64[18..20].copy_from_slice(&62u16.to_le_bytes());
        fs::write(&so, elf_x64).unwrap();
        assert!(conferir_modelo_android(&modelo).is_err());

        // Versão errada é recusada.
        fs::write(&so, elf_arm64).unwrap();
        fs::write(
            modelo.join(ARQUIVO_DO_EDITOR),
            "(versao: \"0.0.1\", executavel: \"libchronos_engine.so\")\n",
        )
        .unwrap();
        assert!(conferir_modelo_android(&modelo).is_err());

        // Editor instalado sem modelo Android recusa antes mesmo de procurar SDK.
        let assets = base.join("assets");
        fs::create_dir_all(&assets).unwrap();
        assert!(
            exportar_android(
                &base,
                &base.join("target"),
                false,
                &assets,
                &base.join("saida"),
                "Jogo",
                "",
                crate::config::OrientacaoAndroid::Horizontal,
                None,
                Some(&base.join("vazio")),
            )
            .is_err()
        );

        let (dest, exib) = destino_mcp(&assets, Plataforma::Android, "Meu Jogo", None).unwrap();
        assert_eq!(dest, base.join("build").join("Meu_Jogo-android"));
        assert_eq!(exib, "build/Meu_Jogo-android");

        fs::remove_dir_all(base).unwrap();
    }
}
