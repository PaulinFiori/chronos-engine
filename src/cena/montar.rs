//! Criação de malhas, materiais PBR, shaders, luzes e modelos glTF a partir da cena.

use std::{collections::HashMap, path::PathBuf};

use bevy::{
    camera::primitives::Aabb,
    gltf::{GltfAssetLabel, GltfLoaderSettings},
    light::CascadeShadowConfigBuilder,
    math::Affine3A,
    prelude::*,
    world_serialization::WorldAssetRoot,
};

use super::{Limites, NaCena, Tipo, UsaMaterial, VersaoDosMateriais};
use crate::{
    projeto::{Material, Projeto},
    visual::{
        Visual,
        shader::{ComShader, DoProjeto, ParametrosDoArquivo, Shaders},
        texturas::Texturas,
    },
};

/// Material original de uma malha filha de um `Modelo` antes da sobrescrita por `UsaMaterial`.
#[derive(Component, Clone)]
pub(super) struct MaterialOriginalDoModelo(pub Handle<StandardMaterial>);

/// Material do projeto preparado na raiz de um `Modelo` para propagar às malhas filhas.
#[derive(Component, Clone)]
pub(crate) enum MaterialDoModelo {
    Padrao(Handle<StandardMaterial>),
    Shader(Handle<ComShader>),
}

/// Aplica `MaterialDoModelo` nas malhas filhas do glTF (inclusive quando carregam de forma
/// assíncrona ou após hot-reload) e restaura os materiais originais quando `UsaMaterial` sai.
#[allow(clippy::type_complexity)]
pub(super) fn aplicar_material_em_modelos(
    mut commands: Commands,
    modelos: Query<(Entity, &Tipo, Option<&MaterialDoModelo>), With<NaCena>>,
    filhos: Query<&Children>,
    malhas: Query<
        (
            Has<Mesh3d>,
            Option<&MeshMaterial3d<StandardMaterial>>,
            Option<&MeshMaterial3d<ComShader>>,
            Option<&MaterialOriginalDoModelo>,
        ),
        Without<NaCena>,
    >,
) {
    for (entidade, tipo, desejado) in &modelos {
        if !matches!(tipo, Tipo::Modelo { .. }) {
            continue;
        }
        let mut fila = vec![entidade];
        while let Some(pai) = fila.pop() {
            for &filho in filhos.get(pai).into_iter().flatten() {
                let Ok((tem_malha, atual_padrao, atual_shader, original)) = malhas.get(filho)
                else {
                    continue;
                };
                if tem_malha || atual_padrao.is_some() || atual_shader.is_some() {
                    match desejado {
                        Some(MaterialDoModelo::Padrao(novo)) => {
                            if original.is_none()
                                && let Some(atual) = atual_padrao
                            {
                                commands
                                    .entity(filho)
                                    .insert(MaterialOriginalDoModelo(atual.0.clone()));
                            }
                            if atual_padrao.is_none_or(|m| m.0 != *novo) || atual_shader.is_some() {
                                commands
                                    .entity(filho)
                                    .insert(MeshMaterial3d(novo.clone()))
                                    .remove::<MeshMaterial3d<ComShader>>();
                            }
                        }
                        Some(MaterialDoModelo::Shader(novo)) => {
                            if original.is_none()
                                && let Some(atual) = atual_padrao
                            {
                                commands
                                    .entity(filho)
                                    .insert(MaterialOriginalDoModelo(atual.0.clone()));
                            }
                            if atual_shader.is_none_or(|m| m.0 != *novo) || atual_padrao.is_some() {
                                commands
                                    .entity(filho)
                                    .insert(MeshMaterial3d(novo.clone()))
                                    .remove::<MeshMaterial3d<StandardMaterial>>();
                            }
                        }
                        None => {
                            if let Some(orig) = original {
                                commands
                                    .entity(filho)
                                    .insert(MeshMaterial3d(orig.0.clone()))
                                    .remove::<(
                                        MeshMaterial3d<ComShader>,
                                        MaterialOriginalDoModelo,
                                    )>();
                            }
                        }
                    }
                }
                fila.push(filho);
            }
        }
    }
}

pub(super) fn medir_modelos(
    mut commands: Commands,
    objetos: Query<(Entity, &Tipo, Option<&Limites>), With<NaCena>>,
    filhos: Query<&Children>,
    partes: Query<(&Transform, Option<&Aabb>), Without<NaCena>>,
) {
    for (entidade, tipo, atual) in &objetos {
        if !matches!(tipo, Tipo::Modelo { .. }) {
            continue;
        }
        let mut minimo = Vec3::MAX;
        let mut maximo = Vec3::MIN;
        let mut fila = vec![(entidade, Affine3A::IDENTITY)];
        while let Some((pai, acima)) = fila.pop() {
            for &filho in filhos.get(pai).into_iter().flatten() {
                let Ok((transform, aabb)) = partes.get(filho) else {
                    continue;
                };
                let aqui = acima * transform.compute_affine();
                if let Some(aabb) = aabb {
                    for n in 0..8u32 {
                        let sinal = |bit: u32| if n & bit == 0 { -1.0 } else { 1.0 };
                        let meia = Vec3::from(aabb.half_extents);
                        let canto = Vec3::from(aabb.center)
                            + meia * Vec3::new(sinal(1), sinal(2), sinal(4));
                        let canto = aqui.transform_point3(canto);
                        minimo = minimo.min(canto);
                        maximo = maximo.max(canto);
                    }
                }
                fila.push((filho, aqui));
            }
        }
        if minimo.x > maximo.x {
            continue;
        }
        let novo = Limites {
            centro: (minimo + maximo) / 2.0,
            meia: (maximo - minimo) / 2.0,
        };
        if atual != Some(&novo) {
            commands.entity(entidade).insert(novo);
        }
    }
}

pub(super) fn ajustar_gltf(ajustes: &mut GltfLoaderSettings) {
    ajustes.load_cameras = false;
    ajustes.load_lights = false;
}

/// O arquivo inteiro do modelo, com os mesmos ajustes da cena dele.
pub fn carregar_gltf(servidor: &AssetServer, arquivo: &str) -> Handle<bevy::gltf::Gltf> {
    servidor
        .load_builder()
        .with_settings(ajustar_gltf)
        .load(PathBuf::from(arquivo))
}

/// A cena 0 de um modelo, sem as câmeras e luzes dele.
pub fn carregar_cena_do_modelo(
    servidor: &AssetServer,
    arquivo: &str,
) -> Handle<bevy::world_serialization::WorldAsset> {
    servidor
        .load_builder()
        .with_settings(ajustar_gltf)
        .load(GltfAssetLabel::Scene(0).from_asset(PathBuf::from(arquivo)))
}

/// Cria ou atualiza malha, material e luz quando o `Tipo` ou o material mudam.
/// Assim o editor só precisa alterar os componentes.
type ObjetosParaMontar<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Ref<'static, Tipo>,
        Option<Ref<'static, UsaMaterial>>,
        Option<Ref<'static, Visual>>,
    ),
>;

#[allow(clippy::too_many_arguments)]
pub(super) fn aplicar_tipo(
    mut commands: Commands,
    objetos: ObjetosParaMontar,
    mut removidos: RemovedComponents<UsaMaterial>,
    mut sem_visual: RemovedComponents<Visual>,
    // Sem eles (nos testes), materiais saem sem textura nem shader.
    imagens: Option<ResMut<Assets<Image>>>,
    mut texturas: Option<ResMut<Texturas>>,
    mut shaders: Option<ResMut<Shaders>>,
    codigos: Option<ResMut<Assets<bevy::shader::Shader>>>,
    com_shader: Option<ResMut<Assets<ComShader>>>,
    versao: Res<VersaoDosMateriais>,
    projeto: Res<Projeto>,
    // Sem ele (nos testes), os modelos não carregam.
    servidor: Option<Res<AssetServer>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materiais: ResMut<Assets<StandardMaterial>>,
    // O último material bom de cada arquivo, enquanto outro programa o escreve.
    mut ultimos: Local<HashMap<String, Material>>,
) {
    let removidos: Vec<Entity> = removidos.read().collect();
    let sem_visual: Vec<Entity> = sem_visual.read().collect();
    let (mut imagens, mut codigos, mut com_shader) = (imagens, codigos, com_shader);
    for (entidade, tipo, usa, visual) in &objetos {
        // A sombra é do componente de luz, que se refaz junto.
        let luz_mudou = matches!(
            *tipo,
            Tipo::Sol { .. } | Tipo::LuzPontual { .. } | Tipo::Holofote { .. }
        ) && (sem_visual.contains(&entidade)
            || visual.as_ref().is_some_and(|v| v.is_changed()));
        let sombra = visual
            .as_ref()
            .and_then(|v| v.sombra.clone())
            .unwrap_or_default();
        let mudou = luz_mudou
            || tipo.is_changed()
            || removidos.contains(&entidade)
            || usa
                .as_ref()
                .is_some_and(|m| m.is_changed() || versao.is_changed());
        if !mudou {
            continue;
        }
        // Sem arquivo (ou com arquivo quebrado), vale a cor do `Tipo`.
        let do_arquivo = usa.as_ref().and_then(|m| {
            let caminho = projeto.raiz.join(&m.0);
            match Material::ler(&caminho) {
                Ok(lido) => {
                    ultimos.insert(m.0.clone(), lido.clone());
                    Some(lido)
                }
                Err(_) if caminho.exists() => ultimos.get(&m.0).cloned(),
                Err(_) => None,
            }
        });
        // O material pronto do objeto, comum ou com shader.
        if tipo.tem_malha() {
            let cor = match *tipo {
                Tipo::Plano { cor, .. }
                | Tipo::Capsula { cor, .. }
                | Tipo::Caixa { cor, .. }
                | Tipo::Esfera { cor, .. } => cor,
                _ => default(),
            };
            let dados = do_arquivo.unwrap_or(Material {
                cor,
                rugosidade: 0.5,
                ..default()
            });
            let mut textura = |arquivo: &str, e_cor: bool| {
                texturas
                    .as_mut()?
                    .carregar(&projeto.raiz, arquivo, e_cor, imagens.as_mut()?)
            };
            let base = material_padrao(&dados, &mut textura);
            let shader = (!dados.shader.is_empty())
                .then(|| {
                    shaders
                        .as_mut()?
                        .carregar(&projeto.raiz, &dados.shader, codigos.as_mut()?)
                })
                .flatten();
            let mut alvo = commands.entity(entidade);
            alvo.remove::<MaterialDoModelo>();
            match (shader, com_shader.as_mut()) {
                (Some(shader), Some(com_shader)) => {
                    let parametros = Vec4::from(<[f32; 4]>::from(dados.parametros));
                    let novo = com_shader.add(ComShader {
                        extension: DoProjeto {
                            parametros,
                            textura: textura(&dados.textura, true),
                            shader,
                        },
                        base,
                    });
                    alvo.insert((MeshMaterial3d(novo), ParametrosDoArquivo(parametros)));
                    alvo.remove::<MeshMaterial3d<StandardMaterial>>();
                }
                _ => {
                    alvo.insert(MeshMaterial3d(materiais.add(base)));
                    alvo.remove::<(MeshMaterial3d<ComShader>, ParametrosDoArquivo)>();
                }
            }
        } else if matches!(*tipo, Tipo::Modelo { .. }) {
            let mut alvo = commands.entity(entidade);
            if let Some(dados) = do_arquivo {
                let mut textura = |arquivo: &str, e_cor: bool| {
                    texturas
                        .as_mut()?
                        .carregar(&projeto.raiz, arquivo, e_cor, imagens.as_mut()?)
                };
                let base = material_padrao(&dados, &mut textura);
                let shader = (!dados.shader.is_empty())
                    .then(|| {
                        shaders
                            .as_mut()?
                            .carregar(&projeto.raiz, &dados.shader, codigos.as_mut()?)
                    })
                    .flatten();
                match (shader, com_shader.as_mut()) {
                    (Some(shader), Some(com_shader)) => {
                        let parametros = Vec4::from(<[f32; 4]>::from(dados.parametros));
                        let novo = com_shader.add(ComShader {
                            extension: DoProjeto {
                                parametros,
                                textura: textura(&dados.textura, true),
                                shader,
                            },
                            base,
                        });
                        alvo.insert((
                            MaterialDoModelo::Shader(novo),
                            ParametrosDoArquivo(parametros),
                        ));
                    }
                    _ => {
                        alvo.insert(MaterialDoModelo::Padrao(materiais.add(base)));
                        alvo.remove::<ParametrosDoArquivo>();
                    }
                }
            } else {
                alvo.remove::<(MaterialDoModelo, ParametrosDoArquivo)>();
            }
        }
        let mut entidade = commands.entity(entidade);
        match *tipo {
            Tipo::Modelo { ref arquivo } => {
                if tipo.is_changed()
                    && let Some(servidor) = &servidor
                {
                    let cena = carregar_cena_do_modelo(servidor, arquivo);
                    entidade.insert((WorldAssetRoot(cena), Visibility::default()));
                }
                &mut entidade
            }
            Tipo::Plano { tamanho, .. } => entidade.insert(Mesh3d(meshes.add(da_forma(
                &tipo,
                Plane3d::default().mesh().size(tamanho, tamanho),
            )))),
            Tipo::Capsula {
                raio, comprimento, ..
            } => entidade.insert(Mesh3d(
                meshes.add(da_forma(&tipo, Capsule3d::new(raio, comprimento))),
            )),
            Tipo::Caixa {
                tamanho: (x, y, z), ..
            } => entidade.insert(Mesh3d(meshes.add(da_forma(&tipo, Cuboid::new(x, y, z))))),
            Tipo::Esfera { raio, .. } => entidade.insert(Mesh3d(
                meshes.add(da_forma(&tipo, Sphere::new(raio).mesh().uv(48, 24))),
            )),
            Tipo::Sol { lux } => entidade.insert((
                DirectionalLight {
                    illuminance: lux,
                    shadow_maps_enabled: sombra.ligada,
                    shadow_depth_bias: DirectionalLight::DEFAULT_SHADOW_DEPTH_BIAS * sombra.vies,
                    shadow_normal_bias: DirectionalLight::DEFAULT_SHADOW_NORMAL_BIAS * sombra.vies,
                    ..default()
                },
                CascadeShadowConfigBuilder {
                    maximum_distance: sombra.distancia,
                    first_cascade_far_bound: (sombra.distancia / 15.0).max(1.0),
                    ..default()
                }
                .build(),
            )),
            Tipo::Camera => entidade.insert(Camera3d::default()),
            // A malha vem de `terreno.rs`, `sprite.rs`, `mapa.rs` e a interface, de `ui.rs`.
            Tipo::Terreno { .. }
            | Tipo::Vegetacao { .. }
            | Tipo::Trecho { .. }
            | Tipo::Sprite { .. }
            | Tipo::MapaDeBlocos { .. }
            | Tipo::Vazio
            | Tipo::Canvas { .. }
            | Tipo::Imagem { .. }
            | Tipo::Texto { .. }
            | Tipo::Botao { .. }
            | Tipo::Barra { .. }
            | Tipo::Marcacao { .. }
            | Tipo::Lista { .. }
            | Tipo::Grupo { .. } => &mut entidade,
            Tipo::LuzPontual { lumens, alcance } => entidade.insert(PointLight {
                intensity: lumens,
                range: alcance,
                shadow_maps_enabled: sombra.ligada,
                shadow_depth_bias: PointLight::DEFAULT_SHADOW_DEPTH_BIAS * sombra.vies,
                shadow_normal_bias: PointLight::DEFAULT_SHADOW_NORMAL_BIAS * sombra.vies,
                ..default()
            }),
            Tipo::Holofote {
                lumens,
                alcance,
                angulo,
            } => entidade.insert(SpotLight {
                intensity: lumens,
                range: alcance,
                outer_angle: angulo.to_radians(),
                inner_angle: angulo.to_radians() * 0.8,
                shadow_maps_enabled: sombra.ligada,
                shadow_depth_bias: SpotLight::DEFAULT_SHADOW_DEPTH_BIAS * sombra.vies,
                shadow_normal_bias: SpotLight::DEFAULT_SHADOW_NORMAL_BIAS * sombra.vies,
                ..default()
            }),
        };
    }
}

/// A malha de uma forma, com tangentes (para o mapa de relevo) e o segundo UV
/// (para a luz pré-calculada).
fn da_forma(tipo: &Tipo, forma: impl Into<Mesh>) -> Mesh {
    let mut malha: Mesh = forma.into();
    crate::luz::com_uv2(&mut malha, tipo);
    if let Err(erro) = malha.generate_tangents() {
        warn!("tangentes: {erro}");
    }
    malha
}

/// O material do Bevy feito dos dados do arquivo.
pub fn material_padrao(
    m: &Material,
    textura: &mut impl FnMut(&str, bool) -> Option<Handle<Image>>,
) -> StandardMaterial {
    let emissiva = Color::srgb_u8(m.cor_emissiva.0, m.cor_emissiva.1, m.cor_emissiva.2);
    let alpha_mode = if m.opacidade < 1.0 {
        AlphaMode::Blend
    } else if m.recorte > 0.0 {
        AlphaMode::Mask(m.recorte)
    } else {
        AlphaMode::Opaque
    };
    let com_metal = textura(&m.textura_de_metal, false);
    let textura_emissiva = textura(&m.textura_emissiva, true);
    StandardMaterial {
        base_color: Color::srgb_u8(m.cor.0, m.cor.1, m.cor.2).with_alpha(m.opacidade),
        base_color_texture: textura(&m.textura, true),
        // Com o mapa, os números multiplicam: 1 deixa o mapa mandar.
        metallic: m.metalico,
        perceptual_roughness: m.rugosidade,
        metallic_roughness_texture: com_metal,
        normal_map_texture: textura(&m.normal, false),
        occlusion_texture: textura(&m.oclusao, false),
        emissive: emissiva.to_linear() * m.brilho,
        emissive_texture: textura_emissiva,
        uv_transform: bevy::math::Affine2::from_scale_angle_translation(
            Vec2::from(m.repeticao),
            0.0,
            Vec2::from(m.deslocamento),
        ),
        alpha_mode,
        unlit: m.sem_luz,
        double_sided: m.dupla_face,
        cull_mode: (!m.dupla_face).then_some(bevy::render::render_resource::Face::Back),
        ..default()
    }
}
