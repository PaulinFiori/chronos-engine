//! "Gerar colisores": monta os colisores de um Modelo 3D a partir das malhas,
//! quando ele chega à cena ou quando se pede no Inspetor.

use std::path::Path;

use bevy::{math::Affine3A, prelude::*};
use serde::{Deserialize, Serialize};

use super::{Colisor, Fisica, Forma, Malhas, Modelo, Triangulos};
use crate::{cena::Tipo, console::Console};

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GerarColisor {
    /// Uma caixa em volta de tudo.
    Caixa,
    /// Uma caixa em volta de cada parte do arquivo.
    CaixaPorParte,
    /// A malha exata: cenário parado.
    Malha,
    /// O casco em volta de tudo.
    Convexo,
    /// Decomposição em partes convexas, para corpos dinâmicos côncavos.
    Partes,
}

impl GerarColisor {
    pub const TODOS: [Self; 5] = [
        Self::Caixa,
        Self::CaixaPorParte,
        Self::Malha,
        Self::Convexo,
        Self::Partes,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Caixa => "Uma caixa",
            Self::CaixaPorParte => "Uma caixa por parte",
            Self::Malha => "Malha exata (cenário)",
            Self::Convexo => "Casco convexo",
            Self::Partes => "Várias partes convexas",
        }
    }
}

/// Fica no objeto até o modelo carregar; não vai para a cena.
#[derive(Component)]
pub struct PedeColisor(pub GerarColisor);

/// A caixa que contém os pontos, como colisor.
fn caixa(t: &Triangulos) -> Option<Colisor> {
    let primeiro = *t.vertices.first()?;
    let (min, max) = t
        .vertices
        .iter()
        .fold((primeiro, primeiro), |(a, b), &v| (a.min(v), b.max(v)));
    let tamanho = (max - min).max(Vec3::splat(0.01));
    let mut colisor = Colisor::novo(Forma::Caixa {
        tamanho: tamanho.into(),
    });
    colisor.centro = ((min + max) / 2.0).into();
    Some(colisor)
}

/// Os colisores sólidos que a escolha dá; os gatilhos já postos ficam.
pub fn colisores(escolha: GerarColisor, partes: &[Triangulos], tudo: &Triangulos) -> Vec<Colisor> {
    match escolha {
        GerarColisor::Caixa => caixa(tudo).into_iter().collect(),
        GerarColisor::CaixaPorParte => partes.iter().filter_map(caixa).collect(),
        GerarColisor::Malha => vec![Colisor::novo(Forma::Malha { convexa: false })],
        GerarColisor::Convexo => vec![Colisor::novo(Forma::Malha { convexa: true })],
        GerarColisor::Partes => vec![Colisor::novo(Forma::Decomposta)],
    }
}

/// O mesmo, lendo a geometria direto do arquivo, sem esperar o modelo chegar à
/// tela: serve a quem precisa da resposta na hora (o MCP).
pub fn do_arquivo(caminho: &Path, escolha: GerarColisor) -> Result<Vec<Colisor>, String> {
    let partes = partes_do_arquivo(caminho)?;
    if partes.is_empty() {
        return Err("o modelo não tem malha para o colisor".into());
    }
    Ok(colisores(escolha, &partes, &Triangulos::juntos(&partes)))
}

/// Cada malha da cena 0 do arquivo, no espaço do modelo.
fn partes_do_arquivo(caminho: &Path) -> Result<Vec<Triangulos>, String> {
    let bytes = crate::arquivos::ler_bytes(caminho).map_err(|e| e.to_string())?;
    let documento = gltf::Gltf::from_slice(&bytes).map_err(|e| e.to_string())?;
    let pasta = caminho.parent().unwrap_or(Path::new("."));
    let buffers = crate::animacao::ler_buffers(&documento, pasta)?;
    let mut partes = Vec::new();
    let mut fila: Vec<_> = documento
        .scenes()
        .next()
        .into_iter()
        .flat_map(|cena| cena.nodes())
        .map(|no| (no, Affine3A::IDENTITY))
        .collect();
    while let Some((no, acima)) = fila.pop() {
        let matriz = Mat4::from_cols_array_2d(&no.transform().matrix());
        let aqui = acima * Affine3A::from_mat4(matriz);
        for primitiva in no.mesh().iter().flat_map(|m| m.primitives()) {
            if primitiva.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let leitor = primitiva.reader(|b| buffers.get(b.index()).map(Vec::as_slice));
            let Some(posicoes) = leitor.read_positions() else {
                continue;
            };
            let vertices: Vec<Vec3> = posicoes
                .map(|p| aqui.transform_point3(Vec3::from(p)))
                .collect();
            let indices: Vec<u32> = match leitor.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..vertices.len() as u32).collect(),
            };
            let indices = indices.as_chunks::<3>().0.to_vec();
            if !indices.is_empty() {
                partes.push(Triangulos { vertices, indices });
            }
        }
        fila.extend(no.children().map(|filho| (filho, aqui)));
    }
    Ok(partes)
}

pub fn atender(
    mut commands: Commands,
    pedidos: Query<(Entity, &Name, &Tipo, &PedeColisor, Option<&Fisica>)>,
    malhas: Malhas,
    mut console: ResMut<Console>,
) {
    for (objeto, nome, tipo, pedido, atual) in &pedidos {
        let desistir = |commands: &mut Commands| {
            commands.entity(objeto).remove::<PedeColisor>();
        };
        if !matches!(tipo, Tipo::Modelo { .. }) {
            desistir(&mut commands);
            continue;
        }
        let partes = match malhas.partes_do_modelo(objeto) {
            Ok(partes) => partes,
            Err(Modelo::Carregando) => continue,
            Err(_) => {
                console.escrever(format!("{nome}: o modelo não tem malha para o colisor"));
                desistir(&mut commands);
                continue;
            }
        };
        let tudo = Triangulos::juntos(&partes);
        let mut fisica = atual.cloned().unwrap_or_default();
        fisica.colisores.retain(|c| c.gatilho);
        fisica.colisores.extend(colisores(pedido.0, &partes, &tudo));
        console.escrever(format!(
            "{nome}: colisor gerado ({})",
            pedido.0.nome().to_lowercase()
        ));
        commands.entity(objeto).insert(fisica);
        desistir(&mut commands);
    }
}
