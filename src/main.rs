//! Chronos Engine: carrega a cena de um arquivo e abre o editor por cima.

mod cena;
mod console;
mod editor;
mod fisica;
mod jogo;
mod parentesco;
mod projeto;
mod scripts;

use std::path::PathBuf;

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use cena::CenaPlugin;
use editor::EditorPlugin;
use fisica::FisicaPlugin;
use jogo::JogoPlugin;

fn main() {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Chronos Engine".into(),
            ..default()
        }),
        ..default()
    }))
    .add_plugins((CenaPlugin, JogoPlugin, FisicaPlugin, EditorPlugin));

    // `CHRONOS_SCREENSHOT=cena.png cargo run` salva uma imagem e fecha.
    if let Some(caminho) = std::env::var_os("CHRONOS_SCREENSHOT") {
        app.insert_resource(Captura(caminho.into()))
            .add_systems(Update, capturar_e_sair);
    }

    app.run();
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
