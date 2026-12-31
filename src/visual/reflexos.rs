//! Reflexos no espaço da tela (SSR), ligados na câmera da cena (G28).
//!
//! O SSR do Bevy só vale para o que é desenhado em modo *deferred*. Enquanto
//! está ligado, os materiais comuns (opacos e com luz) passam para esse modo;
//! materiais com shader do projeto continuam como são e não recebem o efeito.
//! O que sai da tela não aparece no reflexo: para isso há o céu e as sondas.

use std::collections::{HashMap, HashSet};

use bevy::{
    core_pipeline::prepass::{DeferredPrepass, DepthPrepass},
    material::OpaqueRendererMethod,
    pbr::ScreenSpaceReflections,
    prelude::*,
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::{NaCena, Tipo},
    visual::Visual,
};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigReflexos {
    pub ligado: bool,
    /// Superfícies mais ásperas que isto não refletem.
    pub rugosidade_maxima: f32,
    /// Quanto se supõe que as coisas tenham de fundo, em metros.
    pub espessura: f32,
    /// Passos da busca: mais acerta melhor e custa mais.
    pub passos: u32,
}

impl Default for ConfigReflexos {
    fn default() -> Self {
        Self {
            ligado: true,
            rugosidade_maxima: 0.55,
            espessura: 0.25,
            passos: 16,
        }
    }
}

impl ConfigReflexos {
    pub fn conferir(&self) -> Result<(), String> {
        let dentro = |nome: &str, v: f32, min: f32, max: f32| {
            (v.is_finite() && (min..=max).contains(&v))
                .then_some(())
                .ok_or_else(|| format!("{nome} precisa ficar entre {min} e {max}"))
        };
        dentro(
            "reflexos.rugosidade_maxima",
            self.rugosidade_maxima,
            0.05,
            1.0,
        )?;
        dentro("reflexos.espessura", self.espessura, 0.01, 10.0)?;
        if !(4..=128).contains(&self.passos) {
            return Err("reflexos.passos precisa ficar entre 4 e 128".into());
        }
        Ok(())
    }

    fn para_bevy(&self) -> ScreenSpaceReflections {
        let fim = self.rugosidade_maxima;
        ScreenSpaceReflections {
            min_perceptual_roughness: 0.0..0.001,
            max_perceptual_roughness: (fim * 0.8)..fim,
            thickness: self.espessura,
            linear_steps: self.passos,
            ..default()
        }
    }
}

/// O WebGL 2 não lê a profundidade como o SSR precisa.
const SUPORTADO: bool = !cfg!(target_arch = "wasm32");

/// Se esta câmera pede reflexos e a plataforma os desenha.
pub fn ligado(visual: &Visual) -> bool {
    SUPORTADO && visual.reflexos.as_ref().is_some_and(|c| c.ligado)
}

#[derive(Resource, Default)]
struct Estado {
    /// Materiais passados para *deferred*, para voltarem depois.
    materiais: HashSet<AssetId<StandardMaterial>>,
    /// A suavização de cada câmera antes dos reflexos.
    cameras: HashMap<Entity, Msaa>,
}

fn aplicar(
    mut commands: Commands,
    mut estado: ResMut<Estado>,
    cena: Query<(&Tipo, &Visual), With<NaCena>>,
    mut cameras: Query<
        (
            Entity,
            &mut Msaa,
            Has<DepthPrepass>,
            Has<DeferredPrepass>,
            Has<NaCena>,
        ),
        With<Camera3d>,
    >,
    mut materiais: ResMut<Assets<StandardMaterial>>,
) {
    let config = cena
        .iter()
        .find(|(tipo, _)| **tipo == Tipo::Camera)
        .filter(|(_, v)| ligado(v))
        .and_then(|(_, v)| v.reflexos.as_ref());
    let Some(config) = config else {
        if estado.cameras.is_empty() && estado.materiais.is_empty() {
            return;
        }
        for (camera, antes) in estado.cameras.drain() {
            if let Ok((_, mut msaa, ..)) = cameras.get_mut(camera) {
                *msaa = antes;
                commands
                    .entity(camera)
                    .remove::<(ScreenSpaceReflections, DeferredPrepass)>();
            }
        }
        for id in estado.materiais.drain() {
            if let Some(mut m) = materiais.get_mut(id) {
                m.opaque_render_method = OpaqueRendererMethod::Auto;
            }
        }
        return;
    };
    // Todas as câmeras 3D: um material *deferred* some numa que não o desenhe.
    for (camera, mut msaa, profundidade, adiado, da_cena) in &mut cameras {
        let nova = !estado.cameras.contains_key(&camera);
        estado.cameras.entry(camera).or_insert(*msaa);
        if *msaa != Msaa::Off {
            *msaa = Msaa::Off;
        }
        // Os outros efeitos tiram a profundidade quando não a usam.
        if nova || !profundidade || !adiado {
            commands
                .entity(camera)
                .insert((DepthPrepass, DeferredPrepass));
        }
        // O efeito só na câmera da cena: a do editor desenha num recorte, onde
        // o SSR do Bevy erra.
        if da_cena {
            commands.entity(camera).insert(config.para_bevy());
        }
    }
    let novos: Vec<_> = materiais
        .iter()
        .filter(|(_, m)| {
            !m.unlit
                && m.alpha_mode == AlphaMode::Opaque
                && m.opaque_render_method == OpaqueRendererMethod::Auto
        })
        .map(|(id, _)| id)
        .collect();
    for id in novos {
        if let Some(mut m) = materiais.get_mut(id) {
            m.opaque_render_method = OpaqueRendererMethod::Deferred;
            estado.materiais.insert(id);
        }
    }
}

pub struct ReflexosPlugin;

impl Plugin for ReflexosPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Estado>().add_systems(
            PostUpdate,
            aplicar.run_if(resource_exists::<Assets<StandardMaterial>>),
        );
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn limites_e_conversao() {
        let c = ConfigReflexos::default();
        assert!(c.conferir().is_ok());
        assert_eq!(c.para_bevy().linear_steps, 16);
        assert!(ConfigReflexos { passos: 1, ..c }.conferir().is_err());
    }
}
