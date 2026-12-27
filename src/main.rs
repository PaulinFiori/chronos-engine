//! Chronos Engine: carrega a cena de um arquivo e abre o editor por cima.
// Sem uma janela de terminal junto, no Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod acoes;
mod animacao;
mod audio;
mod cena;
mod config;
mod console;
mod cursor;
mod editor;
mod entrada;
mod exportar;
mod fisica;
mod guardados;
mod idioma;
mod inicio;
mod jogo;
mod logica;
mod luz;
mod mapa;
mod mcp;
mod navegacao;
mod obj;
mod opcoes;
mod parentesco;
mod particulas;
mod projeto;
mod registro;
mod salvar;
mod scripts;
mod sprite;
mod terreno;
#[cfg(test)]
mod testes_menus;
mod trechos;
mod ui;
mod vegetacao;
mod vibracao;
mod vigia;
mod visual;

use std::{path::PathBuf, process::ExitCode};

use animacao::AnimacaoPlugin;
use audio::SomPlugin;
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::WindowMode,
};
use cena::{CenaPlugin, DadosDaCena, capturar};
use config::ConfigDoProjeto;
use cursor::CursorPlugin;
use editor::EditorPlugin;
use fisica::FisicaPlugin;
use inicio::Comando;
use jogo::{Jogo, JogoPlugin};
use luz::LuzPlugin;
use mcp::McpPlugin;
use navegacao::NavegacaoPlugin;
use opcoes::OpcoesPlugin;
use particulas::ParticulasPlugin;
use projeto::Projeto;
use registro::RegistroPlugin;
use terreno::TerrenoPlugin;
use trechos::TrechosPlugin;
use ui::InterfacePlugin;
use vegetacao::VegetacaoPlugin;
use vigia::VigiaPlugin;
use visual::VisualPlugin;

fn main() -> ExitCode {
    match preparar() {
        Ok(true) => rodar(),
        Ok(false) => {}
        Err(erro) => {
            eprintln!("Erro: {erro}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// Atende a linha de comando. Devolve se é para abrir a janela.
fn preparar() -> Result<bool, String> {
    // O jogo exportado não tem comandos: ignora o que vier.
    if exportar::pasta_do_jogo().is_some() {
        return Ok(true);
    }
    match inicio::interpretar(std::env::args().skip(1))? {
        Comando::Editor { projeto: None } => return Ok(true),
        Comando::Editor {
            projeto: Some(pasta),
        } => {
            projeto::abrir_pasta(&pasta)?;
            let aberto = Projeto::default();
            if let Err(erro) = ConfigDoProjeto::registrar_versao(&aberto, inicio::VERSAO) {
                eprintln!("Aviso: versão do editor não anotada no projeto: {erro}");
            }
            return Ok(true);
        }
        Comando::Versao => println!("{}", inicio::VERSAO),
        Comando::NovoProjeto {
            pasta,
            nome,
            modo_2d,
        } => projeto::criar_projeto(&pasta, nome.as_deref(), modo_2d)?,
        Comando::Instalar(destino) => {
            let atual = std::env::current_exe().map_err(|e| e.to_string())?;
            let pasta = inicio::instalar(&atual, &destino)?;
            println!("Editor instalado em {}", pasta.display());
        }
    }
    Ok(false)
}

fn rodar() {
    // Ao lado de um build há o marcador: abre o jogo, sem editor.
    let e_jogo = exportar::pasta_do_jogo().is_some();
    let config = ConfigDoProjeto::carregar(&Projeto::default());
    let janela = if e_jogo {
        Window {
            title: config.nome.clone(),
            resolution: (config.largura, config.altura).into(),
            mode: if config.tela_cheia {
                WindowMode::BorderlessFullscreen(MonitorSelection::Current)
            } else {
                WindowMode::Windowed
            },
            ..default()
        }
    } else {
        Window {
            title: format!("{} - Chronos Engine", config.nome),
            ..default()
        }
    };

    let mut app = App::new();
    app.insert_resource(config)
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(janela),
                    ..default()
                })
                // Os modelos são lidos da pasta do projeto, como o resto.
                .set(AssetPlugin {
                    file_path: Projeto::default().raiz.to_string_lossy().into_owned(),
                    ..default()
                }),
        )
        .add_plugins((
            CenaPlugin,
            JogoPlugin,
            CursorPlugin,
            FisicaPlugin,
            SomPlugin,
            AnimacaoPlugin,
            ParticulasPlugin,
            NavegacaoPlugin,
            InterfacePlugin,
            RegistroPlugin,
            OpcoesPlugin { janela: e_jogo },
            VisualPlugin,
        ))
        // O mundo: o Bevy aceita no máximo 15 plugins por vez.
        .add_plugins((
            TerrenoPlugin,
            VegetacaoPlugin,
            TrechosPlugin,
            LuzPlugin,
            sprite::SpritePlugin,
            mapa::MapaPlugin,
            idioma::IdiomaPlugin,
        ));
    if e_jogo {
        app.add_systems(Update, (comecar_o_jogo, medir_a_vista, sair_do_jogo));
    } else {
        app.add_plugins((EditorPlugin, McpPlugin, VigiaPlugin));
    }

    if std::env::var_os("CHRONOS_CONTROLE").is_some() {
        app.add_systems(First, entrada::controles_de_mentira);
    }

    // `CHRONOS_SCREENSHOT=cena.png cargo run` salva uma imagem e fecha.
    if let Some(caminho) = std::env::var_os("CHRONOS_SCREENSHOT") {
        app.insert_resource(Captura(caminho.into()))
            .add_systems(Update, capturar_e_sair);
    }

    app.run();
}

/// No build, dá Play assim que a cena inicial carrega.
fn comecar_o_jogo(mut jogo: ResMut<Jogo>, objetos: DadosDaCena) {
    if jogo.rodando() {
        return;
    }
    let cena = capturar(&objetos);
    if !cena.0.is_empty() {
        jogo.teclado_livre = true;
        jogo.mouse_livre = true;
        jogo.iniciar(cena);
    }
}

/// No build a vista do jogo é a janela inteira.
fn medir_a_vista(mut jogo: ResMut<Jogo>, janela: Single<&Window>) {
    jogo.area_do_jogo = Some(Rect::from_corners(Vec2::ZERO, janela.size()));
}

/// O "Sair" do jogo fecha o programa.
fn sair_do_jogo(jogo: Res<Jogo>, mut sair: MessageWriter<AppExit>) {
    if jogo.quer_sair {
        sair.write(AppExit::Success);
    }
}

#[derive(Resource)]
struct Captura(PathBuf);

/// Espera a cena carregar, tira a captura e fecha quando o arquivo existir.
fn capturar_e_sair(
    mut commands: Commands,
    captura: Res<Captura>,
    mut quadro: Local<u32>,
    mut sair: MessageWriter<AppExit>,
) {
    *quadro += 1;
    if *quadro == 180 {
        let _ = std::fs::remove_file(&captura.0);
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(captura.0.clone()));
    } else if *quadro > 210 && captura.0.exists() {
        sair.write(AppExit::Success);
    } else if *quadro > 600 {
        error!("a captura não foi salva em {}", captura.0.display());
        sair.write(AppExit::error());
    }
}
