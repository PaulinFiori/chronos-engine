//! Fonte de áudio: toca no Play, quando o objeto pede ao iniciar ou quando um
//! script usa `obj.tocar_som = true`. O som não é espacial.

use std::{
    collections::HashMap,
    panic::{AssertUnwindSafe, catch_unwind},
};

use bevy::{
    audio::{Decodable, PlaybackMode, Volume},
    prelude::*,
};
use serde::{Deserialize, Serialize};

use crate::{
    console::Console,
    fisica::Mundo,
    jogo::{Jogo, Modo},
    projeto::Projeto,
    scripts::{Pedido, Scripts},
    vigia::{Mudanca, MudouFora},
};

#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Audio {
    /// Relativo a `assets/`. Vazio enquanto não se escolhe.
    pub arquivo: String,
    pub volume: f32,
    pub repetir: bool,
    pub ao_iniciar: bool,
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            arquivo: String::new(),
            volume: 1.0,
            repetir: false,
            ao_iniciar: true,
        }
    }
}

/// Um som tocando, ligado ao objeto da cena que o pediu.
#[derive(Component)]
struct Som(Entity);

#[derive(Default)]
struct Estado {
    tocando_o_jogo: bool,
    cenas_trocadas: u32,
    carregados: HashMap<String, Option<Handle<AudioSource>>>,
}

pub struct SomPlugin;

impl Plugin for SomPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<MudouFora>().add_systems(Update, tocar);
    }
}

/// Lê o arquivo e confere se dá para decodificar: o Bevy quebraria no meio do
/// jogo com um arquivo estragado.
fn carregar(projeto: &Projeto, arquivo: &str) -> Result<AudioSource, String> {
    let bytes = std::fs::read(projeto.raiz.join(arquivo)).map_err(|e| e.to_string())?;
    let fonte = AudioSource {
        bytes: bytes.into(),
    };
    catch_unwind(AssertUnwindSafe(|| {
        fonte.decoder();
    }))
    .map_err(|_| "não é um áudio .ogg válido".to_string())?;
    Ok(fonte)
}

#[allow(clippy::too_many_arguments)]
fn tocar(
    mut commands: Commands,
    jogo: Res<Jogo>,
    projeto: Res<Projeto>,
    mut mundo: ResMut<Mundo>,
    mut console: ResMut<Console>,
    mut fontes: ResMut<Assets<AudioSource>>,
    objetos: Query<(Entity, &Audio)>,
    sons: Query<(Entity, &Som, Option<&AudioSink>)>,
    scripts: Res<Scripts>,
    mut estado: Local<Estado>,
    mut de_fora: MessageReader<MudouFora>,
) {
    // Um áudio mudado por outro programa: relê, se der para tocar.
    for mudanca in de_fora.read() {
        let arquivo = projeto.relativo(&mudanca.caminho);
        if !arquivo.ends_with(".ogg") && !arquivo.ends_with(".oga") {
            continue;
        }
        if mudanca.mudanca == Mudanca::Excluido {
            console.escrever(format!("Áudio excluído do disco: {arquivo}"));
            continue;
        }
        match carregar(&projeto, &arquivo) {
            Ok(fonte) => {
                if let Some(carregado) = estado.carregados.get_mut(&arquivo) {
                    *carregado = Some(fontes.add(fonte));
                }
                console.escrever(format!("Áudio relido do disco: {arquivo}"));
            }
            Err(erro) => console.escrever(format!(
                "Aviso: {arquivo} mudou no disco, mas não deu para ler: {erro}"
            )),
        }
    }
    if !jogo.rodando() {
        for (som, ..) in &sons {
            commands.entity(som).despawn();
        }
        // Relê os arquivos no próximo Play.
        *estado = Estado::default();
        return;
    }
    for (_, _, saida) in &sons {
        if let Some(saida) = saida {
            if jogo.modo == Modo::Pausado {
                saida.pause();
            } else {
                saida.play();
            }
        }
    }

    // Na cena nova, o que era da antiga cala e o "ao iniciar" vale de novo.
    if std::mem::replace(&mut estado.cenas_trocadas, jogo.cenas_trocadas) != jogo.cenas_trocadas {
        for (som, ..) in &sons {
            commands.entity(som).despawn();
        }
        estado.tocando_o_jogo = false;
        return;
    }

    let inicio = !std::mem::replace(&mut estado.tocando_o_jogo, true);
    for (objeto, audio) in &objetos {
        let pedido = mundo.estados.get_mut(&objeto).and_then(|e| e.som.take());
        let comecar = pedido.unwrap_or(inicio && audio.ao_iniciar);
        // Parar, ou recomeçar do zero.
        if pedido.is_some() {
            for (som, dono, _) in &sons {
                if dono.0 == objeto {
                    commands.entity(som).despawn();
                }
            }
        } else {
            // Só o fim natural avisa: `parar_som` passa pelo caso de cima.
            for (som, dono, saida) in &sons {
                if dono.0 == objeto && saida.is_some_and(AudioSinkPlayback::empty) {
                    commands.entity(som).despawn();
                    scripts.pedir(Pedido::SomTerminou(objeto));
                }
            }
        }
        if !comecar || audio.arquivo.is_empty() {
            continue;
        }
        let fonte = estado
            .carregados
            .entry(audio.arquivo.clone())
            .or_insert_with(|| match carregar(&projeto, &audio.arquivo) {
                Ok(fonte) => Some(fontes.add(fonte)),
                Err(erro) => {
                    console.escrever(format!("Erro no áudio {}: {erro}", audio.arquivo));
                    None
                }
            });
        let Some(fonte) = fonte.clone() else {
            continue;
        };
        let modo = if audio.repetir {
            PlaybackMode::Loop
        } else {
            // Quem descarta é este sistema, para avisar que terminou.
            PlaybackMode::Once
        };
        commands.spawn((
            Som(objeto),
            AudioPlayer(fonte),
            PlaybackSettings {
                mode: modo,
                volume: Volume::Linear(audio.volume),
                ..default()
            },
        ));
    }
}
