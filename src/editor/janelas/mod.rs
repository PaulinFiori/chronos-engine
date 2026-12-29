//! Janelas abertas pelos menus.

mod build;
mod config;
mod dialogos;
mod doc;
mod mcp;

use std::path::PathBuf;

use bevy_egui::egui;

use super::{seletor, seletor::Alvo, tema};
use crate::{
    config::{ConfigDoProjeto, Preferencias},
    console::Console,
    entrada::Entradas,
    exportar,
    fisica::GerarColisor,
    mcp::Mcp,
    projeto::{Item, Projeto},
    versionamento::TipoDeProvedor,
};

pub use dialogos::{alterar_as_outras, cena_mudou_fora};
pub(crate) use doc::api_dos_scripts;

#[derive(Default)]
pub enum Janela {
    #[default]
    Nenhuma,
    /// Nome, pasta mãe e qual dos projetos-modelo.
    NovoProjeto {
        nome: String,
        onde: String,
        modelo: usize,
        versionamento: Option<TipoDeProvedor>,
    },
    /// O nome digitado.
    NovaCena(String),
    AbrirCena,
    SalvarComo(String),
    /// O caminho digitado.
    Importar(String),
    ConfirmarSaida,
    Sobre,
    Documentacao,
    ApiDosScripts,
    /// Rascunhos: só valem ao salvar.
    Preferencias(Preferencias),
    Configuracoes(Box<ConfigDoProjeto>),
    /// Pasta de saída, plataforma alvo, nome do projeto e modelo opcional.
    Build {
        pasta: String,
        plataforma: exportar::Plataforma,
        nome: String,
        modelo: String,
        servidor: bool,
    },
    /// Acesso para IAs.
    Mcp,
}

impl Janela {
    pub fn aberta(&self) -> bool {
        !matches!(self, Self::Nenhuma)
    }

    fn largura(&self) -> f32 {
        match self {
            Self::Nenhuma => 360.0,
            Self::NovoProjeto { .. } => 440.0,
            Self::NovaCena(_) | Self::SalvarComo(_) => 380.0,
            Self::AbrirCena => 420.0,
            Self::Importar(_) => 480.0,
            Self::ConfirmarSaida => 430.0,
            Self::Preferencias(_) => 480.0,
            Self::Configuracoes(_) => 620.0,
            Self::Build { .. } => 540.0,
            Self::Mcp => 540.0,
            Self::Sobre => 400.0,
            Self::Documentacao => 760.0,
            Self::ApiDosScripts => 880.0,
        }
    }
}

pub enum Resposta {
    /// O modelo que entrou e o colisor que ele deve ganhar na cena.
    ImportouModelo(String, Option<GerarColisor>),
    Abrir(PathBuf),
    SalvarComo(PathBuf),
    SalvarESair,
    Sair,
    Preferencias(Preferencias),
    Configuracoes(Box<ConfigDoProjeto>),
    Build {
        destino: PathBuf,
        plataforma: exportar::Plataforma,
        modelo: Option<PathBuf>,
        servidor: bool,
    },
}

/// Campo de texto (sem botões). Devolve `(campo_respondeu_enter, preenchido)`.
/// Com um `alvo`, o campo é um caminho e ganha o seletor do sistema.
pub(super) fn campo_de_texto(
    ui: &mut egui::Ui,
    texto: &mut String,
    dica: &str,
    alvo: Option<Alvo>,
) -> (bool, bool) {
    let campo = match alvo {
        Some(alvo) => {
            let alvos = [("Escolher...", alvo)];
            seletor::campo(ui, texto, dica, &alvos, crate::config::casa()).0
        }
        None => ui.add_sized(
            [ui.available_width(), 26.0],
            egui::TextEdit::singleline(texto)
                .hint_text(dica)
                .margin(egui::Margin::symmetric(8, 4)),
        ),
    };
    let preenchido = !texto.trim().is_empty();
    let enter = preenchido && campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if !enter && !campo.has_focus() && texto.is_empty() {
        campo.request_focus();
    }
    (enter, preenchido)
}

pub(super) fn criar_cena(projeto: &Projeto, nome: &str) -> Result<PathBuf, String> {
    let pasta = projeto.raiz.join("cenas");
    std::fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
    projeto.criar(&pasta, Item::Cena, nome)
}

/// `~/` vale como a pasta do usuário.
pub(super) fn expandir(caminho: &str) -> PathBuf {
    match (caminho.strip_prefix("~/"), crate::config::casa()) {
        (Some(resto), Some(casa)) => casa.join(resto),
        _ => PathBuf::from(caminho),
    }
}

pub struct Contexto<'a> {
    pub projeto: &'a Projeto,
    pub console: &'a mut Console,
    pub mcp: &'a mut Mcp,
    pub entradas: &'a Entradas,
    pub build: &'a mut exportar::EstadoDoBuild,
}

pub fn desenhar(ctx: &egui::Context, janela: &mut Janela, dados: Contexto<'_>) -> Option<Resposta> {
    let Contexto {
        projeto,
        console,
        mcp,
        entradas,
        build,
    } = dados;
    if !janela.aberta() {
        return None;
    }
    let mut resposta = None;
    let mut fechar = false;
    let mut trocar_para_api = false;
    // Esperando uma tecla: o Esc vai para ela, não fecha a janela.
    let mut capturando = false;
    let largura = tema::largura_modal(ctx, janela.largura());
    let modal = tema::modal("menu").show(ctx, |ui| {
        ui.set_width(largura);
        match janela {
            Janela::Nenhuma => {}
            Janela::NovoProjeto {
                nome,
                onde,
                modelo,
                versionamento,
            } => {
                let campos = dialogos::NovoProjeto {
                    nome,
                    onde,
                    modelo,
                    versionamento,
                };
                fechar |= dialogos::novo_projeto(ui, ctx, campos, console);
            }
            Janela::NovaCena(nome) => {
                let (f, r) = dialogos::nova_cena(ui, nome, projeto, console);
                fechar |= f;
                resposta = r;
            }
            Janela::SalvarComo(nome) => {
                let (f, r) = dialogos::salvar_como(ui, nome, projeto, console);
                fechar |= f;
                resposta = r;
            }
            Janela::AbrirCena => {
                let (f, r) = dialogos::abrir_cena(ui, ctx, projeto);
                fechar |= f;
                resposta = r;
            }
            Janela::Importar(caminho) => {
                let (f, r) = dialogos::importar(ui, ctx, caminho, projeto, console);
                fechar |= f;
                resposta = r;
            }
            Janela::ConfirmarSaida => {
                let (f, r) = dialogos::confirmar_saida(ui);
                fechar |= f;
                resposta = r;
            }
            Janela::Preferencias(p) => {
                let (f, r) = config::preferencias(ui, ctx, p);
                fechar |= f;
                resposta = r;
            }
            Janela::Configuracoes(c) => {
                let (f, r, cap) = config::configuracoes(ui, ctx, c, projeto, entradas);
                fechar |= f;
                resposta = r;
                capturando = cap;
            }
            Janela::Build {
                pasta,
                plataforma,
                nome,
                modelo,
                servidor,
            } => {
                let (f, r) = build::desenhar(
                    ui,
                    ctx,
                    &mut build::Estado {
                        pasta,
                        plataforma,
                        nome,
                        modelo,
                        servidor,
                    },
                    projeto,
                    console,
                    build,
                );
                fechar |= f;
                resposta = r;
            }
            Janela::Mcp => fechar |= mcp::acesso_para_ias(ui, ctx, mcp, projeto, console),
            Janela::Sobre => fechar |= dialogos::sobre(ui),
            Janela::Documentacao => {
                let (f, api) = doc::modal_documentacao(ui, ctx);
                fechar |= f;
                trocar_para_api = api;
            }
            Janela::ApiDosScripts => {
                fechar |= doc::modal_api_dos_scripts(ui, ctx);
            }
        }
    });
    if trocar_para_api {
        *janela = Janela::ApiDosScripts;
        return resposta;
    }
    if fechar || !capturando && modal.should_close() {
        *janela = Janela::Nenhuma;
        doc::limpar_estado_docs(ctx);
        config::limpar_captura(ctx);
    }
    resposta
}
