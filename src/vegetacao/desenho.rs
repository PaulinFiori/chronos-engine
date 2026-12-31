//! As mudas como malhas, filhas do objeto de Vegetação. Malha e material são
//! um só por espécie, e o Bevy as desenha em lotes.

use bevy::{
    camera::visibility::VisibilityRange,
    light::NotShadowCaster,
    math::Affine3A,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    world_serialization::WorldAssetRoot,
};

use super::{Especie, Forma, Plantios, Sorte};
use crate::{
    cena::{NaCena, Tipo, VersaoDosMateriais},
    projeto::{Material, Projeto},
    visual::Texturas,
};

pub struct VegetacaoPlugin;

impl Plugin for VegetacaoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Plantios>()
            .add_systems(PreUpdate, (reler, preparar, aplicar).chain())
            .add_systems(Update, balancar_com_vento);
    }
}

fn reler(versao: Res<VersaoDosMateriais>, plantios: Res<Plantios>, projeto: Res<Projeto>) {
    if versao.is_changed() {
        plantios.reler_mudados(&projeto.raiz);
    }
}

/// Uma cópia escondida de um modelo, de onde saem as malhas das mudas.
#[derive(Component)]
struct Molde(String);

/// Uma peça de uma muda: malha, material e onde ela fica na muda.
struct Peca {
    malha: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    onde: Affine3A,
}

/// Uma muda desenhada, com rotação-base e fase para balanço orgânico pelo vento global (G22).
#[derive(Component, Clone, Copy)]
struct Desenhada {
    rotacao_base: Quat,
    fase: f32,
}

/// O que os filhos do objeto refletem.
#[derive(Component, PartialEq)]
struct Plantado(String, u64, u32, usize);

/// Põe na cena um molde para cada modelo pedido por algum plantio.
fn preparar(
    mut commands: Commands,
    objetos: Query<&Tipo, With<NaCena>>,
    moldes: Query<&Molde>,
    plantios: Res<Plantios>,
    projeto: Res<Projeto>,
    servidor: Option<Res<AssetServer>>,
) {
    let Some(servidor) = servidor else {
        return;
    };
    let mut postos: Option<Vec<String>> = None;
    for tipo in &objetos {
        let Tipo::Vegetacao { arquivo } = tipo else {
            continue;
        };
        let Some((plantio, _)) = plantios.obter(&projeto.raiz, arquivo) else {
            continue;
        };
        let postos = postos.get_or_insert_with(|| moldes.iter().map(|m| m.0.clone()).collect());
        for especie in &plantio.especies {
            let modelo = &especie.modelo;
            if modelo.is_empty() || postos.contains(modelo) {
                continue;
            }
            postos.push(modelo.clone());
            let cena = crate::cena::carregar_cena_do_modelo(&servidor, modelo);
            commands.spawn((
                Molde(modelo.clone()),
                WorldAssetRoot(cena),
                Transform::default(),
                Visibility::Hidden,
            ));
        }
    }
}

type PartesDoMolde<'w, 's> = Query<
    'w,
    's,
    (
        &'static Transform,
        Option<&'static Mesh3d>,
        Option<&'static MeshMaterial3d<StandardMaterial>>,
    ),
    Without<Desenhada>,
>;

/// As malhas de um molde, com a posição de cada uma dentro dele.
fn pecas_do_molde(raiz: Entity, filhos: &Query<&Children>, partes: &PartesDoMolde) -> Vec<Peca> {
    let mut pecas = Vec::new();
    let mut fila = vec![(raiz, Affine3A::IDENTITY)];
    while let Some((pai, acima)) = fila.pop() {
        for &filho in filhos.get(pai).into_iter().flatten() {
            let Ok((transform, malha, material)) = partes.get(filho) else {
                continue;
            };
            let onde = acima * transform.compute_affine();
            if let (Some(malha), Some(material)) = (malha, material) {
                pecas.push(Peca {
                    malha: malha.0.clone(),
                    material: material.0.clone(),
                    onde,
                });
            }
            fila.push((filho, onde));
        }
    }
    pecas
}

/// Duas placas em cruz, com a base no chão.
fn placas(largura: f32, altura: f32) -> Mesh {
    let meia = largura / 2.0;
    let (mut posicoes, mut normais, mut uvs, mut indices) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for eixo in [Vec3::X, Vec3::Z] {
        let base = posicoes.len() as u32;
        for (lado, y, u, v) in [
            (-meia, 0.0, 0.0, 1.0),
            (meia, 0.0, 1.0, 1.0),
            (meia, altura, 1.0, 0.0),
            (-meia, altura, 0.0, 0.0),
        ] {
            posicoes.push((eixo * lado + Vec3::Y * y).to_array());
            // Para cima, para o capim receber a luz como o chão.
            normais.push(Vec3::Y.to_array());
            uvs.push([u, v]);
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, posicoes)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normais)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

/// Um tufo de lâminas pontudas, para capim sem textura.
fn tufo(largura: f32, altura: f32) -> Mesh {
    const LAMINAS: u32 = 7;
    let mut sorte = Sorte::nova(5);
    let (mut posicoes, mut normais, mut uvs, mut indices) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for i in 0..LAMINAS {
        let giro = i as f32 * 2.4;
        let lado = Vec3::new(giro.cos(), 0.0, giro.sin());
        let frente = Vec3::new(-giro.sin(), 0.0, giro.cos());
        let pe = frente * (sorte.proximo() - 0.5) * largura * 0.8;
        let ponta = pe + Vec3::Y * altura * (0.6 + 0.4 * sorte.proximo()) + frente * largura * 0.25;
        for (p, uv) in [
            (pe - lado * largura * 0.09, [0.0, 1.0]),
            (pe + lado * largura * 0.09, [1.0, 1.0]),
            (ponta, [0.5, 0.0]),
        ] {
            posicoes.push(p.to_array());
            normais.push(Vec3::Y.to_array());
            uvs.push(uv);
        }
        indices.extend([0, 1, 2].map(|v| i * 3 + v));
    }
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, posicoes)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normais)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

/// A malha de uma forma e quanto subir para ela ficar apoiada.
fn forma(especie: &Especie) -> (Mesh, f32) {
    let (largura, altura) = especie.tamanho;
    let raio = largura / 2.0;
    match especie.forma {
        Forma::Placas => (placas(largura, altura), 0.0),
        Forma::Cone => (Cone::new(raio, altura).into(), altura / 2.0),
        Forma::Caixa => (Cuboid::new(largura, altura, largura).into(), altura / 2.0),
        Forma::Esfera => (
            Sphere::new(0.5)
                .mesh()
                .uv(24, 12)
                .scaled_by(Vec3::new(largura, altura, largura)),
            altura / 2.0,
        ),
        Forma::Cilindro => (Cylinder::new(raio, altura).into(), altura / 2.0),
    }
}

#[allow(clippy::too_many_arguments)]
fn aplicar(
    mut commands: Commands,
    objetos: Query<(Entity, &Tipo, Option<&Plantado>), With<NaCena>>,
    desenhadas: Query<(Entity, &ChildOf), With<Desenhada>>,
    moldes: Query<(Entity, &Molde)>,
    filhos: Query<&Children>,
    partes: PartesDoMolde,
    plantios: Res<Plantios>,
    projeto: Res<Projeto>,
    versao: Res<VersaoDosMateriais>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materiais: ResMut<Assets<StandardMaterial>>,
    mut imagens: Option<ResMut<Assets<Image>>>,
    mut texturas: Option<ResMut<Texturas>>,
) {
    for (entidade, tipo, plantado) in &objetos {
        let limpar = |commands: &mut Commands| {
            for (muda, pai) in &desenhadas {
                if pai.parent() == entidade {
                    commands.entity(muda).despawn();
                }
            }
        };
        let Tipo::Vegetacao { arquivo } = tipo else {
            if plantado.is_some() {
                limpar(&mut commands);
                commands.entity(entidade).remove::<Plantado>();
            }
            continue;
        };
        let Some((plantio, v)) = plantios.obter(&projeto.raiz, arquivo) else {
            continue;
        };
        let esperados = plantio
            .especies
            .iter()
            .filter(|e| !e.modelo.is_empty())
            .count();
        // Caminho rápido: todas as espécies de modelo já foram plantadas e nada mudou.
        if let Some(p) = plantado
            && p.0 == *arquivo
            && p.1 == v
            && p.2 == versao.0
            && p.3 == esperados
        {
            continue;
        }
        // Os modelos chegam depois: conta quantas espécies já têm peças.
        let prontos: Vec<Option<Vec<Peca>>> = plantio
            .especies
            .iter()
            .map(|e| {
                if e.modelo.is_empty() {
                    return None;
                }
                let molde = moldes.iter().find(|(_, m)| m.0 == e.modelo)?.0;
                Some(pecas_do_molde(molde, &filhos, &partes)).filter(|p| !p.is_empty())
            })
            .collect();
        let novo = Plantado(
            arquivo.clone(),
            v,
            versao.0,
            prontos.iter().flatten().count(),
        );
        if plantado == Some(&novo) {
            continue;
        }
        limpar(&mut commands);
        commands
            .entity(entidade)
            .insert((novo, Visibility::default()));
        for (indice, (especie, pecas)) in plantio.especies.iter().zip(prontos).enumerate() {
            let pecas = match pecas {
                Some(pecas) => pecas,
                None if !especie.modelo.is_empty() => continue,
                None => {
                    let dados = (!especie.material.is_empty())
                        .then(|| Material::ler_resolvido(&projeto.raiz, &especie.material).ok())
                        .flatten()
                        .unwrap_or(Material {
                            cor: especie.cor,
                            rugosidade: 0.9,
                            ..default()
                        });
                    let mut textura =
                        |arquivo: &str, e_cor: bool, amostragem: &crate::visual::Amostragem| {
                            texturas.as_mut()?.carregar_com(
                                &projeto.raiz,
                                arquivo,
                                e_cor,
                                amostragem,
                                imagens.as_mut()?,
                            )
                        };
                    let mut material = crate::cena::material_padrao(&dados, &mut textura);
                    if especie.forma == Forma::Placas {
                        material.double_sided = true;
                        material.cull_mode = None;
                    }
                    let (mut malha, subir) = forma(especie);
                    if especie.forma == Forma::Placas && dados.textura.is_empty() {
                        malha = tufo(especie.tamanho.0, especie.tamanho.1);
                    }
                    let _ = malha.generate_tangents();
                    vec![Peca {
                        malha: meshes.add(malha),
                        material: materiais.add(material),
                        onde: Affine3A::from_translation(Vec3::Y * subir),
                    }]
                }
            };
            for muda in plantio.mudas.iter().filter(|m| m.0 as usize == indice) {
                let base = muda.transform().compute_affine();
                for peca in &pecas {
                    let tr = Transform::from_matrix(Mat4::from(base * peca.onde));
                    let fase = tr.translation.x * 0.53 + tr.translation.z * 0.41;
                    let mut nova = commands.spawn((
                        Desenhada {
                            rotacao_base: tr.rotation,
                            fase,
                        },
                        ChildOf(entidade),
                        Mesh3d(peca.malha.clone()),
                        MeshMaterial3d(peca.material.clone()),
                        tr,
                    ));
                    if especie.distancia > 0.0 {
                        let longe = especie.distancia;
                        nova.insert(VisibilityRange {
                            start_margin: 0.0..0.0,
                            end_margin: longe..longe * 1.1,
                            use_aabb: false,
                        });
                    }
                    if !especie.sombra {
                        nova.insert(NotShadowCaster);
                    }
                }
            }
        }
    }
}

/// Inclina suavemente as mudas de vegetação acompanhando o vento global (`VentoAtivo`, G22).
fn balancar_com_vento(
    vento: Option<Res<crate::visual::clima::VentoAtivo>>,
    mut mudas: Query<(&Desenhada, &mut Transform)>,
    mut balancou_antes: Local<bool>,
) {
    let Some(vento) = vento else {
        return;
    };
    if vento.forca_efetiva <= 1e-3 {
        if *balancou_antes {
            for (d, mut tr) in &mut mudas {
                tr.rotation = d.rotacao_base;
            }
            *balancou_antes = false;
        }
        return;
    }
    *balancou_antes = true;
    // Eixo perpendicular à direção do vento no plano XZ.
    let eixo = Vec3::new(-vento.direcao.y, 0.0, vento.direcao.x).normalize_or_zero();
    if eixo.length_squared() < 1e-4 {
        return;
    }
    let freq = (vento.turbulencia * 1.1 + 1.4).clamp(0.5, 10.0);
    for (d, mut tr) in &mut mudas {
        let local = vento.amostrar(tr.translation).length();
        let amp = (local * 0.025).clamp(0.0, 0.28);
        let onda = (vento.tempo * freq + d.fase).sin() * 0.65
            + (vento.tempo * freq * 1.7 + d.fase * 1.9).cos() * 0.35;
        let incl = amp * (0.5 + 0.5 * onda);
        tr.rotation = Quat::from_axis_angle(eixo, incl) * d.rotacao_base;
    }
}
