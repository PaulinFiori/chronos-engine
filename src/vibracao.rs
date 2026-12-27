//! Vibração do controle pedida pelos scripts e pelas ações de eventos. Para na
//! pausa, num ponto de parada e no Parar.

use std::time::Duration;

use bevy::{
    input::gamepad::{GamepadRumbleIntensity, GamepadRumbleRequest},
    prelude::*,
};

use crate::{
    entrada::Entradas,
    jogo::{Jogo, Modo},
};

/// A vibração mais longa que se pede de uma vez.
const MAXIMA: f32 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vibracao {
    /// 1 a 4; 0 vale para todos.
    pub jogador: u8,
    /// De 0 a 1.
    pub forca: f32,
    pub segundos: f32,
}

#[derive(Resource, Default)]
pub struct Vibracoes {
    pedidas: Vec<Vibracao>,
    parar: bool,
    /// Há vibração do jogo que pode estar tocando.
    tocando: bool,
}

impl Vibracoes {
    pub fn pedir(&mut self, vibracao: Vibracao) {
        self.pedidas.push(vibracao);
    }

    /// Para o que está tocando e esquece o que ainda ia tocar.
    pub fn parar(&mut self) {
        self.pedidas.clear();
        self.parar = true;
    }
}

pub fn atender(
    mut vibracoes: ResMut<Vibracoes>,
    jogo: Res<Jogo>,
    entradas: Res<Entradas>,
    controles: Query<Entity, With<Gamepad>>,
    mut pedidos: MessageWriter<GamepadRumbleRequest>,
) {
    // Fora do jogo correndo (salvo um quadro avançado) nada vibra.
    let parado = jogo.modo != Modo::Jogando && !jogo.avancando();
    if parado && vibracoes.tocando {
        vibracoes.parar();
    } else if parado {
        vibracoes.pedidas.clear();
    }
    if std::mem::take(&mut vibracoes.parar) {
        for gamepad in &controles {
            pedidos.write(GamepadRumbleRequest::Stop { gamepad });
        }
        vibracoes.tocando = false;
    }
    for v in std::mem::take(&mut vibracoes.pedidas) {
        let forca = v.forca.clamp(0.0, 1.0);
        let segundos = v.segundos.clamp(0.0, MAXIMA);
        if !(forca > 0.0 && segundos > 0.0) {
            continue;
        }
        for gamepad in &controles {
            let dele = entradas.vaga(gamepad).map(|vaga| vaga as u8 + 1);
            if v.jogador == 0 || dele == Some(v.jogador) {
                pedidos.write(GamepadRumbleRequest::Add {
                    gamepad,
                    duration: Duration::from_secs_f32(segundos),
                    intensity: GamepadRumbleIntensity {
                        weak_motor: forca,
                        strong_motor: forca,
                    },
                });
                vibracoes.tocando = true;
            }
        }
    }
}
