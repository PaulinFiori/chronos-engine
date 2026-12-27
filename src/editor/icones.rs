//! Ícones na cena para o que não tem malha: sempre por cima, do mesmo tamanho
//! a qualquer distância, e clicáveis.

use bevy::prelude::*;
use bevy_egui::egui::{self, Stroke};

use super::{Objetos, hierarquia, tema};
use crate::cena::{Limites, Tipo};

const RAIO: f32 = 12.0;

pub struct Icone {
    pub entidade: Entity,
    /// Em pontos do egui.
    onde: egui::Pos2,
    distancia: f32,
}

/// Onde está cada ícone à vista, do mais longe para o mais perto.
pub fn achar(
    camera: (&Camera, &GlobalTransform),
    objetos: &Objetos,
    limites: &Query<&Limites>,
    zoom: f32,
) -> Vec<Icone> {
    let (camera, global) = camera;
    let mut icones: Vec<Icone> = objetos
        .iter()
        // Um modelo que ainda não carregou (ou falhou) também precisa de ícone.
        .filter(|item| {
            !item.4.tem_malha()
                && !item.4.e_interface()
                && !matches!(item.4, Tipo::Sprite { .. } | Tipo::MapaDeBlocos { .. })
                && !(matches!(item.4, Tipo::Modelo { .. }) && limites.contains(item.0))
        })
        .filter_map(|item| {
            // Atrás da câmera, a conta falha.
            let onde = camera.world_to_viewport(global, item.3.translation).ok()?;
            Some(Icone {
                entidade: item.0,
                onde: egui::pos2(onde.x, onde.y) / zoom,
                distancia: global.translation().distance(item.3.translation),
            })
        })
        .collect();
    icones.sort_by(|a, b| b.distancia.total_cmp(&a.distancia));
    icones
}

/// O ícone debaixo do ponto; o da frente, se houver mais de um.
pub fn em(icones: &[Icone], ponto: egui::Pos2) -> Option<Entity> {
    icones
        .iter()
        .rev()
        .find(|i| i.onde.distance(ponto) <= RAIO)
        .map(|i| i.entidade)
}

pub fn desenhar(
    pintor: &egui::Painter,
    icones: &[Icone],
    objetos: &Objetos,
    marcado: impl Fn(Entity) -> bool,
) {
    for icone in icones {
        let Ok(item) = objetos.get(icone.entidade) else {
            continue;
        };
        let cor = if marcado(icone.entidade) {
            tema::ESCURA.destaque
        } else {
            tema::ESCURA.texto
        };
        let fundo = tema::ESCURA.janela.gamma_multiply(0.8);
        pintor.circle(icone.onde, RAIO, fundo, Stroke::new(1.0, cor));
        hierarquia::icone(pintor, icone.onde, item.4, cor);
    }
}
