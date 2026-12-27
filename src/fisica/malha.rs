//! A malha de um Modelo 3D para o Mesh Collider: os triângulos de todas as
//! partes, nas medidas do objeto e sem a escala dele.

use bevy::{asset::RecursiveDependencyLoadState, world_serialization::WorldAssetRoot};
use bevy::{ecs::system::SystemParam, math::Affine3A, mesh::PrimitiveTopology, prelude::*};

use crate::{
    cena::{NaCena, Tipo},
    projeto::Projeto,
    terreno::Relevos,
    vegetacao::Plantios,
};

#[derive(Default)]
pub struct Triangulos {
    pub vertices: Vec<Vec3>,
    pub indices: Vec<[u32; 3]>,
}

pub enum Modelo {
    /// O arquivo ainda não virou objetos: o Play espera.
    Carregando,
    /// Não há o que colidir (arquivo com problema ou sem malhas).
    Vazio,
    Pronto(Triangulos),
}

#[derive(SystemParam)]
pub struct Malhas<'w, 's> {
    filhos: Query<'w, 's, &'static Children>,
    partes: Query<'w, 's, (&'static Transform, Option<&'static Mesh3d>), Without<NaCena>>,
    malhas: Option<Res<'w, Assets<Mesh>>>,
    raizes: Query<'w, 's, &'static WorldAssetRoot>,
    servidor: Option<Res<'w, AssetServer>>,
    relevos: Option<Res<'w, Relevos>>,
    plantios: Option<Res<'w, Plantios>>,
    projeto: Option<Res<'w, Projeto>>,
}

impl Malhas<'_, '_> {
    /// Os triângulos do que vem de um arquivo de dados (terreno e
    /// vegetação), sem a escala do objeto.
    pub fn dos_dados(&self, tipo: &Tipo) -> Option<Triangulos> {
        let raiz = &self.projeto.as_ref()?.raiz;
        let triangulos = match tipo {
            Tipo::Terreno { arquivo } => {
                self.relevos.as_ref()?.obter(raiz, arquivo)?.0.triangulos()
            }
            Tipo::Vegetacao { arquivo } => {
                self.plantios.as_ref()?.obter(raiz, arquivo)?.0.triangulos()
            }
            _ => return None,
        };
        (!triangulos.indices.is_empty()).then_some(triangulos)
    }

    pub fn do_modelo(&self, objeto: Entity) -> Modelo {
        match self.partes_do_modelo(objeto) {
            Ok(partes) => Modelo::Pronto(Triangulos::juntos(&partes)),
            Err(motivo) => motivo,
        }
    }

    /// Cada malha do arquivo em separado, já no espaço do objeto. No `Err` vai
    /// o porquê: carregando ou sem malha.
    pub fn partes_do_modelo(&self, objeto: Entity) -> Result<Vec<Triangulos>, Modelo> {
        // O arquivo cria todos os filhos de uma vez.
        if !self.filhos.contains(objeto) {
            let falhou = self.servidor.as_ref().is_some_and(|s| {
                self.raizes.get(objeto).is_ok_and(|raiz| {
                    matches!(
                        s.recursive_dependency_load_state(&raiz.0),
                        RecursiveDependencyLoadState::Failed(_)
                    )
                })
            });
            return Err(if falhou {
                Modelo::Vazio
            } else {
                Modelo::Carregando
            });
        }
        let Some(malhas) = &self.malhas else {
            return Err(Modelo::Vazio);
        };
        let mut partes = Vec::new();
        let mut fila = vec![(objeto, Affine3A::IDENTITY)];
        while let Some((pai, acima)) = fila.pop() {
            for &filho in self.filhos.get(pai).into_iter().flatten() {
                let Ok((transform, malha)) = self.partes.get(filho) else {
                    continue;
                };
                let aqui = acima * transform.compute_affine();
                if let Some(malha) = malha.and_then(|m| malhas.get(&m.0)) {
                    let mut parte = Triangulos::default();
                    juntar(&mut parte, malha, aqui);
                    if !parte.indices.is_empty() {
                        partes.push(parte);
                    }
                }
                fila.push((filho, aqui));
            }
        }
        if partes.is_empty() {
            Err(Modelo::Vazio)
        } else {
            Ok(partes)
        }
    }
}

impl Triangulos {
    pub fn juntos(partes: &[Triangulos]) -> Self {
        let mut tudo = Self::default();
        for parte in partes {
            let base = tudo.vertices.len() as u32;
            tudo.vertices.extend(&parte.vertices);
            tudo.indices
                .extend(parte.indices.iter().map(|t| t.map(|i| i + base)));
        }
        tudo
    }
}

pub fn juntar(tudo: &mut Triangulos, malha: &Mesh, onde: Affine3A) {
    if malha.primitive_topology() != PrimitiveTopology::TriangleList {
        return;
    }
    let Some(posicoes) = malha
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(|a| a.as_float3())
    else {
        return;
    };
    let base = tudo.vertices.len() as u32;
    tudo.vertices.extend(
        posicoes
            .iter()
            .map(|&p| onde.transform_point3(Vec3::from(p))),
    );
    let indices: Vec<u32> = match malha.indices() {
        Some(i) => i.iter().map(|i| base + i as u32).collect(),
        None => (base..base + posicoes.len() as u32).collect(),
    };
    tudo.indices
        .extend(indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]]));
}
