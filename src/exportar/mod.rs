//! Build do jogo: junta um executável em release com os `assets/`. O editor
//! rodando pelo código-fonte compila um (ou usa `cargo-xwin` para Windows no
//! Linux); um editor instalado copia a si mesmo para o sistema atual e usa um
//! modelo `.exe` da mesma versão para Windows. O executável que encontra o
//! marcador ao lado abre como jogo, sem editor.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering},
    thread::JoinHandle,
};

use bevy::prelude::Resource;
use serde::Deserialize;

mod android;
mod empacotar;
mod modelos;
#[cfg(test)]
mod testes;
mod web;
mod windows;

use crate::inicio::VERSAO;

use android::exportar_android;
pub use android::{conferir_modelo_android, modelo_android_padrao_valido};
use empacotar::{empacotar, nome_sanitizado};
use modelos::{ProgressoModelo, baixar_e_instalar_modelo, indice_url};
use web::exportar_web;
pub use web::{conferir_modelo_web, modelo_web_padrao_valido};
use windows::{compilar, resolver_executavel};
pub use windows::{conferir_modelo_windows, modelo_windows_padrao_valido};

pub const MARCADOR: &str = "chronos_jogo";
/// Ao lado do jogo: este build é um servidor dedicado.
pub const MARCADOR_DE_SERVIDOR: &str = "chronos_servidor";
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

    /// Só os alvos de computador rodam como servidor dedicado.
    pub fn tem_servidor(self) -> bool {
        matches!(self, Self::EsteSistema | Self::Windows)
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

struct DownloadModelo {
    plataforma: Plataforma,
    progresso: Arc<ProgressoModelo>,
    tarefa: JoinHandle<Result<PathBuf, String>>,
}

/// Estado compartilhado entre o editor e o MCP; impede dois builds ao mesmo tempo.
#[derive(Resource, Default)]
pub struct EstadoDoBuild {
    tarefa: Option<Build>,
    /// O build que começa quando o modelo terminar de baixar.
    depois_de_baixar: Option<BuildPedido>,
    ultimo: Option<RegistroDoBuild>,
    avisado: bool,
    download: Option<DownloadModelo>,
    ultimo_download: Option<Result<(Plataforma, PathBuf), (Plataforma, String)>>,
    aviso_download_lido: bool,
    /// Sobrescreve a pasta de modelos (usado em testes sem tocar em `~/.config`).
    #[cfg(test)]
    pub modelos_raiz: Option<PathBuf>,
    /// Outro índice, nos testes.
    #[cfg(test)]
    pub indice: Option<String>,
    /// Nos testes, permite exercitar o caminho cruzado também no CI do Windows.
    #[cfg(test)]
    pub forcar_cruzado: bool,
}

/// O que o build precisa saber.
#[derive(Clone)]
pub struct BuildPedido {
    pub assets: PathBuf,
    pub destino: PathBuf,
    pub destino_exibicao: String,
    pub nome: String,
    pub icone: String,
    pub orientacao_android: crate::config::OrientacaoAndroid,
    pub plataforma: Plataforma,
    /// Servidor dedicado, sem janela.
    pub servidor: bool,
}

impl EstadoDoBuild {
    pub fn em_andamento(&self) -> bool {
        self.tarefa.is_some() || self.depois_de_baixar.is_some()
    }

    /// Verdadeiro se a plataforma não usa modelo ou o desta versão já está bom.
    fn tem_modelo(&self, plataforma: Plataforma) -> bool {
        #[cfg(test)]
        let raiz = self.modelos_raiz.as_deref();
        #[cfg(not(test))]
        let raiz: Option<&Path> = None;
        modelos::nome_pacote(plataforma).is_none_or(|pacote| {
            pasta_modelo(raiz, pacote)
                .is_some_and(|pasta| modelos::validar_modelo(plataforma, &pasta).is_ok())
        })
    }

    /// Como `iniciar`, baixando antes o modelo desta versão se ele faltar.
    pub fn iniciar_baixando(&mut self, pedido: BuildPedido) -> Result<(), String> {
        self.atualizar();
        if self.em_andamento() {
            return Err("um build já está em andamento".into());
        }
        #[cfg(target_os = "windows")]
        let nativo = pedido.plataforma == Plataforma::Windows;
        #[cfg(not(target_os = "windows"))]
        let nativo = false;
        if nativo || self.tem_modelo(pedido.plataforma) {
            return self.iniciar_pedido(pedido);
        }
        if pedido.servidor && !pedido.plataforma.tem_servidor() {
            return Err("o servidor dedicado só é gerado para este sistema ou Windows".into());
        }
        conferir_destino(&pedido.destino, &pedido.assets)?;
        self.baixar_modelo(pedido.plataforma)?;
        self.avisado = false;
        self.ultimo = Some(RegistroDoBuild {
            plataforma: pedido.plataforma,
            destino_exibicao: pedido.destino_exibicao.clone(),
            situacao: SituacaoDoBuild::EmAndamento,
        });
        self.depois_de_baixar = Some(pedido);
        Ok(())
    }

    pub fn iniciar_pedido(&mut self, p: BuildPedido) -> Result<(), String> {
        self.iniciar(
            p.assets,
            p.destino,
            p.destino_exibicao,
            p.nome,
            p.icone,
            p.orientacao_android,
            p.plataforma,
            None,
            p.servidor,
        )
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
        servidor: bool,
    ) -> Result<(), String> {
        self.atualizar();
        if self.em_andamento() {
            return Err("um build já está em andamento".into());
        }
        if servidor && !plataforma.tem_servidor() {
            return Err("o servidor dedicado só é gerado para este sistema ou Windows".into());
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
            servidor,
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

    /// Inicia em segundo plano o download do modelo de exportação desta versão.
    pub fn baixar_modelo(&mut self, plataforma: Plataforma) -> Result<(), String> {
        self.atualizar();
        if self.download.is_some() {
            return Err("um download de modelo já está em andamento".into());
        }
        if modelos::nome_pacote(plataforma).is_none() {
            return Err("esta plataforma não usa modelo de exportação".into());
        }
        #[cfg(test)]
        let indice = self.indice.clone().unwrap_or_else(indice_url);
        #[cfg(not(test))]
        let indice = indice_url();
        #[cfg(test)]
        let modelos_raiz = self.modelos_raiz.clone();
        #[cfg(not(test))]
        let modelos_raiz: Option<PathBuf> = None;
        let progresso = Arc::new(ProgressoModelo::default());
        let dele = progresso.clone();
        let tarefa = std::thread::spawn(move || {
            baixar_e_instalar_modelo(plataforma, &indice, modelos_raiz.as_deref(), &dele)
        });
        self.ultimo_download = None;
        self.aviso_download_lido = false;
        self.download = Some(DownloadModelo {
            plataforma,
            progresso,
            tarefa,
        });
        Ok(())
    }

    pub fn cancelar_download_modelo(&self) {
        if let Some(d) = &self.download {
            d.progresso.cancelar.store(true, Ordering::Relaxed);
        }
    }

    /// `(plataforma, bytes_baixados, total_bytes)` enquanto um modelo está sendo baixado.
    pub fn download_em_andamento(&self) -> Option<(Plataforma, u64, u64)> {
        let d = self.download.as_ref()?;
        Some((
            d.plataforma,
            d.progresso.baixado.load(Ordering::Relaxed),
            d.progresso.total.load(Ordering::Relaxed),
        ))
    }

    pub fn erro_download_modelo(&self, plataforma: Plataforma) -> Option<&str> {
        match self.ultimo_download.as_ref()? {
            Err((p, erro)) if *p == plataforma => Some(erro.as_str()),
            _ => None,
        }
    }

    /// Recolhe o resultado se a thread do build ou download já terminou.
    pub fn atualizar(&mut self) {
        if self.tarefa.as_ref().is_some_and(|b| b.is_finished()) {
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
        if self
            .download
            .as_ref()
            .is_some_and(|d| d.tarefa.is_finished())
            && let Some(download) = self.download.take()
        {
            let plataforma = download.plataforma;
            let resultado = match download.tarefa.join() {
                Ok(Ok(pasta)) => Ok((plataforma, pasta)),
                Ok(Err(erro)) => Err((plataforma, erro)),
                Err(_) => Err((
                    plataforma,
                    "a tarefa de download parou inesperadamente".into(),
                )),
            };
            let erro = resultado.as_ref().err().map(|(_, erro)| erro.clone());
            self.ultimo_download = Some(resultado);
            self.aviso_download_lido = false;
            if let Some(pedido) = self.depois_de_baixar.take() {
                let comecou = match erro {
                    Some(erro) => Err(format!("não foi possível baixar o modelo: {erro}")),
                    None => self.iniciar_pedido(pedido),
                };
                if let (Err(erro), Some(registro)) = (comecou, &mut self.ultimo) {
                    registro.situacao = SituacaoDoBuild::Erro(erro);
                }
            }
        }
    }

    /// Para o editor: devolve a mensagem final uma única vez para o Console.
    pub fn recolher_aviso(&mut self) -> Option<String> {
        self.atualizar();
        if !self.avisado
            && let Some(reg) = self.ultimo.as_ref()
        {
            let mensagem = match &reg.situacao {
                SituacaoDoBuild::EmAndamento => None,
                SituacaoDoBuild::Concluido(jogo) => {
                    Some(format!("Build pronto: {}", jogo.display()))
                }
                SituacaoDoBuild::Erro(erro) => Some(format!("Erro no build: {erro}")),
            };
            if let Some(msg) = mensagem {
                self.avisado = true;
                return Some(msg);
            }
        }
        if !self.aviso_download_lido
            && let Some(resultado) = self.ultimo_download.as_ref()
        {
            self.aviso_download_lido = true;
            return Some(match resultado {
                Ok((plat, pasta)) => format!(
                    "Modelo {} (v{VERSAO}) instalado em {}",
                    plat.rotulo(),
                    pasta.display()
                ),
                Err((plat, erro)) => format!("Erro ao baixar modelo {}: {erro}", plat.rotulo()),
            });
        }
        None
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

pub(super) fn pasta_modelo(modelos_raiz: Option<&Path>, pacote: &str) -> Option<PathBuf> {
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

pub(super) fn alvo_cargo(engine: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| engine.join("target"), PathBuf::from)
}

pub(super) fn esta_no_codigo(atual: &Path, engine: &Path, alvo: &Path) -> bool {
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
pub(super) struct DescricaoEditor {
    pub(super) versao: String,
    pub(super) executavel: String,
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
    servidor: bool,
) -> Build {
    std::thread::spawn(move || {
        let atual = std::env::current_exe().map_err(|e| e.to_string())?;
        let engine = Path::new(env!("CARGO_MANIFEST_DIR"));
        let alvo = alvo_cargo(engine);
        let do_codigo = esta_no_codigo(&atual, engine, &alvo);
        if plataforma.e_web() {
            let pasta_padrao = pasta_modelo_web(modelos_raiz.as_deref());
            return exportar_web(web::PedidoWeb {
                engine,
                alvo: &alvo,
                do_codigo,
                assets: &assets,
                destino: &destino,
                nome: &nome,
                icone: &icone,
                modelo: modelo.as_deref(),
                pasta_padrao: pasta_padrao.as_deref(),
            });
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
            windows::PedidoExecutavel {
                atual: &atual,
                engine,
                alvo: &alvo,
                do_codigo,
                plataforma,
                cruzado,
                modelo: modelo.as_deref(),
                pasta_padrao: pasta_padrao.as_deref(),
            },
            compilar,
        )?;
        let jogo = empacotar(&executavel, &assets, &destino, &nome, plataforma)?;
        marcar_servidor(&destino, servidor)?;
        Ok(jogo)
    })
}

/// O marcador faz o executável abrir como servidor dedicado, sem janela. Um
/// build comum na mesma pasta o tira.
fn marcar_servidor(destino: &Path, servidor: bool) -> Result<(), String> {
    let marcador = destino.join(MARCADOR_DE_SERVIDOR);
    if servidor {
        fs::write(marcador, "").map_err(|e| e.to_string())
    } else if marcador.is_file() {
        fs::remove_file(marcador).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

pub(super) fn pasta_tem_arquivos(pasta: &Path) -> bool {
    fs::read_dir(pasta).is_ok_and(|mut itens| itens.next().is_some())
}
