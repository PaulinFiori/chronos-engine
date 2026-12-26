//! Chronos Engine: carrega a cena de um arquivo e abre o editor por cima.

mod audio;
mod cena;
mod config;
mod console;
mod editor;
mod entrada;
mod exportar;
mod fisica;
mod jogo;
mod logica;
mod parentesco;
mod projeto;
mod scripts;

use std::path::PathBuf;

use audio::SomPlugin;
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::WindowMode,
};
use cena::{CenaPlugin, DadosDaCena, capturar};
use config::ConfigDoProjeto;
use editor::EditorPlugin;
use fisica::FisicaPlugin;
use jogo::{Jogo, JogoPlugin};
use projeto::Projeto;

fn main() {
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
            title: "Chronos Engine".into(),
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
        .add_plugins((CenaPlugin, JogoPlugin, FisicaPlugin, SomPlugin));
    if e_jogo {
        app.add_systems(Update, comecar_o_jogo);
    } else {
        app.add_plugins(EditorPlugin);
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
