//! HLOD: longe da câmera, um conjunto de objetos parados vira uma malha só.
//!
//! Marca-se o objeto de cima do conjunto (`visual.hlod`). No Play, as malhas
//! dele e dos filhos são juntadas, com a cor de cada material nos vértices
//! (sem texturas), e trocam de lugar com os originais na distância pedida.
//! Nada é gravado em arquivo.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::VisibilityRange,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::{NaCena, Tipo},
    jogo::Jogo,
    logica::Logica,
    parentesco::Pai,
    visual::Visual,
};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigHlod {
    /// A partir de quantos metros do centro do conjunto a malha juntada entra.
    pub distancia: f32,
    /// Folga para não ficar trocando na fronteira.
    pub folga: f32,
}

impl Default for ConfigHlod {
    fn default() -> Self {
        Self {
            distancia: 60.0,
            folga: 4.0,
        }
    }
}

impl ConfigHlod {
    pub fn conferir(&self) -> Result<(), String> {
        let dentro = |nome: &str, v: f32, min: f32, max: f32| {
            (v.is_finite() && (min..=max).contains(&v))
                .then_some(())
                .ok_or_else(|| format!("{nome} precisa ficar entre {min} e {max}"))
        };
        dentro("hlod.distancia", self.distancia, 1.0, 100_000.0)?;
        dentro("hlod.folga", self.folga, 0.0, 1_000.0)
    }
}

struct Conjunto {
    juntada: Entity,
    originais: Vec<Entity>,
    centro: Vec3,
    longe: bool,
}

#[derive(Resource, Default)]
struct Conjuntos {
    prontos: HashMap<Entity, Conjunto>,
    /// Quantos quadros cada conjunto ainda espera os modelos carregarem.
    esperando: HashMap<Entity, u32>,
}

const ESPERA: u32 = 90;

/// Um alcance que nunca mostra.
fn escondido() -> VisibilityRange {
    VisibilityRange::abrupt(f32::MAX, f32::MAX)
}

/// Junta malhas já no espaço do mundo, com a cor nos vértices.
pub fn juntar<'a>(partes: impl Iterator<Item = (&'a Mesh, Transform, LinearRgba)>) -> Option<Mesh> {
    let (mut posicoes, mut normais, mut cores, mut indices) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (malha, onde, cor) in partes {
        if malha.primitive_topology() != PrimitiveTopology::TriangleList {
            continue;
        }
        let Some(VertexAttributeValues::Float32x3(p)) = malha.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let n = match malha.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(n)) => Some(n),
            _ => None,
        };
        let base = posicoes.len() as u32;
        let matriz = onde.to_matrix();
        let das_normais = Mat3::from_mat4(matriz).inverse().transpose();
        for (i, v) in p.iter().enumerate() {
            posicoes.push(matriz.transform_point3(Vec3::from(*v)).to_array());
            let normal = n.and_then(|n| n.get(i)).map_or(Vec3::Y, |n| Vec3::from(*n));
            normais.push((das_normais * normal).normalize_or_zero().to_array());
            cores.push(cor.to_f32_array());
        }
        match malha.indices() {
            Some(lista) => indices.extend(lista.iter().map(|i| base + i as u32)),
            None => indices.extend(base..posicoes.len() as u32),
        }
    }
    if posicoes.is_empty() {
        return None;
    }
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, posicoes)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normais)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, cores)
        .with_inserted_indices(Indices::U32(indices)),
    )
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn montar(
    mut commands: Commands,
    jogo: Res<Jogo>,
    mut conjuntos: ResMut<Conjuntos>,
    raizes: Query<(Entity, &NaCena, &Visual)>,
    objetos: Query<(
        Entity,
        &NaCena,
        &Tipo,
        Option<&Pai>,
        Option<&Visual>,
        Option<&Logica>,
        Has<crate::cena::UsaScripts>,
        Has<crate::fisica::Fisica>,
        Has<crate::animacao::Animacao>,
    )>,
    filhos: Query<&Children>,
    desenhos: Query<
        (
            &Mesh3d,
            &GlobalTransform,
            Option<&MeshMaterial3d<StandardMaterial>>,
        ),
        Without<VisibilityRange>,
    >,
    mut malhas: ResMut<Assets<Mesh>>,
    materiais: Option<ResMut<Assets<StandardMaterial>>>,
) {
    if !jogo.rodando() {
        for (_, c) in conjuntos.prontos.drain() {
            commands.entity(c.juntada).despawn();
            for e in c.originais {
                if let Ok(mut ent) = commands.get_entity(e) {
                    ent.remove::<VisibilityRange>();
                }
            }
        }
        conjuntos.esperando.clear();
        return;
    }
    let Some(mut materiais) = materiais else {
        return;
    };
    for (raiz, numero, visual) in &raizes {
        if visual.hlod.is_none() || conjuntos.prontos.contains_key(&raiz) {
            continue;
        }
        let quadros = conjuntos.esperando.entry(raiz).or_insert(0);
        *quadros += 1;
        // Dá tempo dos modelos aparecerem e das posições valerem.
        if *quadros < ESPERA {
            continue;
        }
        // O conjunto: o marcado e quem tem ele acima.
        let mut membros = vec![numero.0];
        let mut i = 0;
        while i < membros.len() {
            let pai = membros[i];
            for o in &objetos {
                if o.3.is_some_and(|p| p.numero == pai) && !membros.contains(&o.1.0) {
                    membros.push(o.1.0);
                }
            }
            i += 1;
        }
        let parado = objetos.iter().filter(|o| {
            membros.contains(&o.1.0)
                && !o.6
                && !o.7
                && !o.8
                && o.5.is_none_or(|l| l.eventos.is_empty())
                && o.4
                    .is_none_or(|v| v.lod.is_none() && v.visibilidade.is_none())
                && !matches!(o.2, Tipo::Camera | Tipo::Sprite { .. })
        });
        let mut originais = Vec::new();
        let mut partes = Vec::new();
        for o in parado {
            let mut fila = vec![o.0];
            while let Some(e) = fila.pop() {
                if let Ok((malha, onde, material)) = desenhos.get(e)
                    && let Some(malha) = malhas.get(&malha.0)
                {
                    let cor = material
                        .and_then(|m| materiais.get(&m.0))
                        .map_or(LinearRgba::WHITE, |m| m.base_color.to_linear());
                    originais.push(e);
                    partes.push((malha, onde.compute_transform(), cor));
                }
                // Só os filhos de dentro do objeto (as malhas de um modelo).
                if let Ok(mais) = filhos.get(e) {
                    fila.extend(mais.iter());
                }
            }
        }
        let centro =
            partes.iter().map(|p| p.1.translation).sum::<Vec3>() / partes.len().max(1) as f32;
        let Some(mut malha) = juntar(partes.into_iter()) else {
            continue;
        };
        // Em torno do centro, para o descarte por câmera funcionar.
        if let Some(VertexAttributeValues::Float32x3(p)) =
            malha.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        {
            for v in p {
                *v = (Vec3::from(*v) - centro).to_array();
            }
        }
        let juntada = commands
            .spawn((
                Mesh3d(malhas.add(malha)),
                MeshMaterial3d(materiais.add(StandardMaterial {
                    perceptual_roughness: 0.85,
                    ..default()
                })),
                Transform::from_translation(centro),
                Visibility::Hidden,
            ))
            .id();
        conjuntos.prontos.insert(
            raiz,
            Conjunto {
                juntada,
                originais,
                centro,
                longe: false,
            },
        );
    }
}

fn trocar(
    mut commands: Commands,
    mut conjuntos: ResMut<Conjuntos>,
    cameras: Query<(&Camera, &GlobalTransform, &Tipo), With<NaCena>>,
    configuracoes: Query<&Visual>,
    mut visibilidades: Query<&mut Visibility>,
) {
    let Some((_, camera, _)) = cameras
        .iter()
        .find(|(c, _, t)| c.is_active && **t == Tipo::Camera)
    else {
        return;
    };
    for (raiz, c) in &mut conjuntos.prontos {
        let Some(config) = configuracoes.get(*raiz).ok().and_then(|v| v.hlod.as_ref()) else {
            continue;
        };
        let distancia = camera.translation().distance(c.centro);
        let limite = if c.longe {
            config.distancia - config.folga
        } else {
            config.distancia
        };
        let longe = distancia > limite;
        if longe == c.longe {
            continue;
        }
        c.longe = longe;
        if let Ok(mut v) = visibilidades.get_mut(c.juntada) {
            *v = if longe {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
        for &e in &c.originais {
            if let Ok(mut ent) = commands.get_entity(e) {
                if longe {
                    ent.insert(escondido());
                } else {
                    ent.remove::<VisibilityRange>();
                }
            }
        }
    }
}

pub struct HlodPlugin;

impl Plugin for HlodPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Conjuntos>().add_systems(
            Update,
            (montar, trocar)
                .chain()
                .run_if(resource_exists::<Jogo>)
                .run_if(resource_exists::<Assets<Mesh>>),
        );
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn junta_no_espaco_do_mundo_com_a_cor() {
        let caixa: Mesh = Cuboid::new(1.0, 1.0, 1.0).into();
        let vertices = caixa.count_vertices();
        let juntada = juntar(
            [
                (&caixa, Transform::from_xyz(-3.0, 0.0, 0.0), LinearRgba::RED),
                (
                    &caixa,
                    Transform::from_xyz(3.0, 0.0, 0.0).with_scale(Vec3::splat(2.0)),
                    LinearRgba::BLUE,
                ),
            ]
            .into_iter(),
        )
        .unwrap();
        assert_eq!(juntada.count_vertices(), vertices * 2);
        assert_eq!(juntada.indices().unwrap().len(), 72);
        let Some(VertexAttributeValues::Float32x3(p)) = juntada.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("sem posições");
        };
        let max = p.iter().map(|v| v[0]).fold(f32::MIN, f32::max);
        assert_eq!(max, 4.0);
        assert!(juntar(std::iter::empty()).is_none());
        assert!(ConfigHlod::default().conferir().is_ok());
    }
}
