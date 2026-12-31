//! Criação de malhas, materiais PBR, shaders, luzes e modelos glTF a partir da cena.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

use bevy::{
    camera::{primitives::Aabb, visibility::NoFrustumCulling},
    gltf::{GltfAssetLabel, GltfLoaderSettings, GltfMaterialName},
    light::{CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver},
    math::Affine3A,
    prelude::*,
    render::render_resource::Face,
    world_serialization::WorldAssetRoot,
};

use super::{Limites, NaCena, Tipo, UsaMaterial, VersaoDosMateriais};
use crate::{
    projeto::{FacesVisiveis, Material, ModoDeTransparencia, Projeto},
    visual::{
        SubstituicaoDeMaterial, Visual,
        shader::{
            ComShader, DadosDoShader, DoProjeto, ParametrosDoArquivo, SHADER_AFFINE_INTERNO,
            Shaders, ValorDeParametro,
        },
        texturas::{Amostragem, ChaveDeAmostragem, Texturas},
    },
};

/// Material original de uma malha filha de um `Modelo` antes da sobrescrita.
#[derive(Component, Clone)]
pub(super) struct MaterialOriginalDoModelo {
    pub handle: Handle<StandardMaterial>,
    pub nome: String,
    pub indice: usize,
}

/// Material do projeto preparado na raiz de um `Modelo` para propagar às malhas filhas.
#[derive(Component, Clone)]
pub(crate) enum MaterialDoModelo {
    Padrao(Handle<StandardMaterial>),
    Shader(Handle<ComShader>),
}

/// Lista `(indice, nome)` dos materiais declarados no JSON de um arquivo `.glb` ou `.gltf`,
/// sem alterar o arquivo original. Usado pelo Inspetor e pela validação.
pub fn listar_materiais_do_glb(caminho: &Path) -> Vec<(usize, String)> {
    let Ok(bytes) = crate::arquivos::ler_bytes(caminho) else {
        return Vec::new();
    };
    let json = if bytes.starts_with(b"glTF") {
        let Some(tam) = bytes.get(12..16).and_then(|b| b.try_into().ok()) else {
            return Vec::new();
        };
        let tam = u32::from_le_bytes(tam) as usize;
        let Some(fatia) = bytes.get(20..20 + tam) else {
            return Vec::new();
        };
        fatia
    } else {
        &bytes
    };
    let Ok(valor) = serde_json::from_slice::<serde_json::Value>(json) else {
        return Vec::new();
    };
    valor["materials"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, m)| {
            let nome = m["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("#{i}"));
            (i, nome)
        })
        .collect()
}

/// Aplica substituições individuais por slot (`Visual::materiais_do_modelo`), sobrescrita
/// global (`MaterialDoModelo`) ou filtragem (`Visual::amostragem`) nas malhas filhas do glTF,
/// preservando o material original para restauração e sobrevivendo a animações e hot-reload.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn aplicar_material_em_modelos(
    mut commands: Commands,
    modelos: Query<(Entity, &Tipo, Option<&MaterialDoModelo>, Option<&Visual>), With<NaCena>>,
    filhos: Query<&Children>,
    malhas: Query<
        (
            Has<Mesh3d>,
            Option<&GltfMaterialName>,
            Option<&MeshMaterial3d<StandardMaterial>>,
            Option<&MeshMaterial3d<ComShader>>,
            Option<&MaterialOriginalDoModelo>,
        ),
        Without<NaCena>,
    >,
    projeto: Res<Projeto>,
    versao: Res<VersaoDosMateriais>,
    mut materiais: ResMut<Assets<StandardMaterial>>,
    mut com_shader: Option<ResMut<Assets<ComShader>>>,
    mut shaders: Option<ResMut<Shaders>>,
    mut codigos: Option<ResMut<Assets<bevy::shader::Shader>>>,
    mut imagens: Option<ResMut<Assets<Image>>>,
    mut texturas: Option<ResMut<Texturas>>,
    mut variantes: Local<
        HashMap<(AssetId<StandardMaterial>, ChaveDeAmostragem), Handle<StandardMaterial>>,
    >,
    mut cache_slots: Local<
        HashMap<Entity, (u32, SubstituicaoDeMaterial, Option<MaterialDoModelo>)>,
    >,
) {
    let versao_atual = versao.0;
    cache_slots.retain(|e, _| malhas.contains(*e));

    for (entidade, tipo, desejado_global, visual) in &modelos {
        if !matches!(tipo, Tipo::Modelo { .. }) {
            continue;
        }
        let amostragem_global = visual.and_then(|v| v.amostragem.as_ref());
        let mapa_slots = visual.map(|v| &v.materiais_do_modelo);
        let projetar_obj = visual.and_then(|v| v.projetar_sombras);
        let receber_obj = visual.and_then(|v| v.receber_sombras);

        let mut fila = vec![entidade];
        let mut indice_malha = 0usize;
        while let Some(pai) = fila.pop() {
            for &filho in filhos.get(pai).into_iter().flatten() {
                let Ok((tem_malha, gltf_nome, atual_padrao, atual_shader, original)) =
                    malhas.get(filho)
                else {
                    continue;
                };
                if tem_malha || atual_padrao.is_some() || atual_shader.is_some() {
                    let slot_idx = original.map_or(indice_malha, |o| o.indice);
                    let slot_nome = original
                        .map(|o| o.nome.clone())
                        .or_else(|| gltf_nome.map(|n| n.0.clone()))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| format!("#{slot_idx}"));
                    indice_malha += 1;

                    // Salva o material original do GLB na primeira vez que vemos esta malha.
                    let base_original = if let Some(orig) = original {
                        Some(orig.handle.clone())
                    } else if let Some(atual) = atual_padrao {
                        commands.entity(filho).insert(MaterialOriginalDoModelo {
                            handle: atual.0.clone(),
                            nome: slot_nome.clone(),
                            indice: slot_idx,
                        });
                        Some(atual.0.clone())
                    } else {
                        None
                    };

                    // Sombras por objeto propagadas às primitivas do modelo.
                    if let Some(proj) = projetar_obj {
                        if proj {
                            commands.entity(filho).remove::<NotShadowCaster>();
                        } else {
                            commands.entity(filho).insert(NotShadowCaster);
                        }
                    }
                    if let Some(rec) = receber_obj {
                        if rec {
                            commands.entity(filho).remove::<NotShadowReceiver>();
                        } else {
                            commands.entity(filho).insert(NotShadowReceiver);
                        }
                    }

                    // 1. Procura substituição individual por nome estável (ou `#indice`).
                    let sub_slot = mapa_slots.and_then(|m| {
                        m.get(&slot_nome)
                            .or_else(|| m.get(&format!("#{slot_idx}")))
                            .filter(|s| !s.vazia())
                    });

                    if let Some(sub) = sub_slot {
                        let preparado = match cache_slots.get(&filho) {
                            Some((v, s, mat)) if *v == versao_atual && s == sub => mat.clone(),
                            _ => {
                                let novo = montar_substituicao_slot(
                                    sub,
                                    base_original.as_ref(),
                                    &projeto.raiz,
                                    &mut materiais,
                                    com_shader.as_deref_mut(),
                                    shaders.as_deref_mut(),
                                    codigos.as_deref_mut(),
                                    imagens.as_deref_mut(),
                                    texturas.as_deref_mut(),
                                );
                                cache_slots
                                    .insert(filho, (versao_atual, sub.clone(), novo.clone()));
                                novo
                            }
                        };
                        aplicar_material_em_filho(
                            &mut commands,
                            filho,
                            preparado.as_ref(),
                            atual_padrao,
                            atual_shader,
                        );
                        fila.push(filho);
                        continue;
                    }
                    cache_slots.remove(&filho);

                    // 2. Sobrescrita global (`UsaMaterial`).
                    if let Some(global) = desejado_global {
                        aplicar_material_em_filho(
                            &mut commands,
                            filho,
                            Some(global),
                            atual_padrao,
                            atual_shader,
                        );
                        fila.push(filho);
                        continue;
                    }

                    // 3. Filtragem global do modelo (`Visual::amostragem`) sobre o material original.
                    if let Some(amostragem) = amostragem_global
                        && let Some(base_handle) = &base_original
                        && let (Some(imagens), Some(texturas)) =
                            (imagens.as_deref_mut(), texturas.as_deref_mut())
                    {
                        let chave = (base_handle.id(), amostragem.chave());
                        let variante = if let Some(h) = variantes.get(&chave)
                            && materiais.contains(h.id())
                        {
                            Some(h.clone())
                        } else if let Some(mut mat) = materiais.get(base_handle).cloned() {
                            reamostrar_standard_material(&mut mat, amostragem, texturas, imagens);
                            let novo = materiais.add(mat);
                            variantes.insert(chave, novo.clone());
                            Some(novo)
                        } else {
                            None
                        };
                        if let Some(novo) = variante
                            && (atual_padrao.is_none_or(|m| m.0 != novo) || atual_shader.is_some())
                        {
                            commands
                                .entity(filho)
                                .insert(MeshMaterial3d(novo))
                                .remove::<MeshMaterial3d<ComShader>>();
                        }
                        fila.push(filho);
                        continue;
                    }

                    // 4. Sem sobrescrita: restaura o material original do glTF.
                    if let Some(orig) = original {
                        if atual_padrao.is_none_or(|m| m.0 != orig.handle) || atual_shader.is_some()
                        {
                            commands
                                .entity(filho)
                                .insert(MeshMaterial3d(orig.handle.clone()))
                                .remove::<MeshMaterial3d<ComShader>>();
                        }
                    }
                }
                fila.push(filho);
            }
        }
    }
}

fn aplicar_material_em_filho(
    commands: &mut Commands,
    filho: Entity,
    desejado: Option<&MaterialDoModelo>,
    atual_padrao: Option<&MeshMaterial3d<StandardMaterial>>,
    atual_shader: Option<&MeshMaterial3d<ComShader>>,
) {
    match desejado {
        Some(MaterialDoModelo::Padrao(novo)) => {
            if atual_padrao.is_none_or(|m| m.0 != *novo) || atual_shader.is_some() {
                commands
                    .entity(filho)
                    .insert(MeshMaterial3d(novo.clone()))
                    .remove::<MeshMaterial3d<ComShader>>();
            }
        }
        Some(MaterialDoModelo::Shader(novo)) => {
            if atual_shader.is_none_or(|m| m.0 != *novo) || atual_padrao.is_some() {
                commands
                    .entity(filho)
                    .insert(MeshMaterial3d(novo.clone()))
                    .remove::<MeshMaterial3d<StandardMaterial>>();
            }
        }
        None => {}
    }
}

fn reamostrar_standard_material(
    mat: &mut StandardMaterial,
    amostragem: &Amostragem,
    texturas: &mut Texturas,
    imagens: &mut Assets<Image>,
) {
    let mut trocar = |slot: &mut Option<Handle<Image>>| {
        if let Some(orig) = slot.as_ref()
            && let Some(nova) = texturas.variante_de(orig, amostragem, imagens)
        {
            *slot = Some(nova);
        }
    };
    trocar(&mut mat.base_color_texture);
    trocar(&mut mat.normal_map_texture);
    trocar(&mut mat.metallic_roughness_texture);
    trocar(&mut mat.occlusion_texture);
    trocar(&mut mat.emissive_texture);
}

#[allow(clippy::too_many_arguments)]
fn montar_substituicao_slot(
    sub: &SubstituicaoDeMaterial,
    original: Option<&Handle<StandardMaterial>>,
    raiz: &Path,
    materiais: &mut Assets<StandardMaterial>,
    com_shader: Option<&mut Assets<ComShader>>,
    shaders: Option<&mut Shaders>,
    codigos: Option<&mut Assets<bevy::shader::Shader>>,
    mut imagens: Option<&mut Assets<Image>>,
    mut texturas: Option<&mut Texturas>,
) -> Option<MaterialDoModelo> {
    let mut dados_mat = sub
        .material
        .as_deref()
        .filter(|s| !s.is_empty())
        .and_then(|arq| Material::ler(&raiz.join(arq)).ok());
    if let (Some(mat), Some(a)) = (dados_mat.as_mut(), &sub.amostragem) {
        mat.amostragem = a.clone();
    }
    let mut base = match &dados_mat {
        Some(dados) => material_padrao_com_ajustes(
            dados,
            raiz,
            texturas.as_deref_mut(),
            imagens.as_deref_mut(),
        ),
        None => {
            let mut m = original
                .and_then(|h| materiais.get(h).cloned())
                .unwrap_or_default();
            if let (Some(a), Some(t), Some(i)) = (
                &sub.amostragem,
                texturas.as_deref_mut(),
                imagens.as_deref_mut(),
            ) {
                reamostrar_standard_material(&mut m, a, t, i);
            }
            m
        }
    };
    let shader_arq = sub.shader.as_deref().filter(|s| !s.is_empty()).or_else(|| {
        dados_mat
            .as_ref()
            .map(|m| m.shader.as_str())
            .filter(|s| !s.is_empty())
    });
    let affine = dados_mat.as_ref().map_or(0.0, |m| m.intensidade_affine);
    let shader_efetivo = shader_arq.or((affine > 0.0).then_some(SHADER_AFFINE_INTERNO));
    if let (Some(arq), Some(shaders), Some(codigos), Some(com_shader)) =
        (shader_efetivo, shaders, codigos, com_shader)
        && let Some(carregado) = shaders.carregar_com_opcoes(raiz, arq, affine > 0.0, codigos)
    {
        let do_mat = dados_mat
            .as_ref()
            .map(|m| m.parametros_nomeados.clone())
            .unwrap_or_default();
        let legados = dados_mat
            .as_ref()
            .map(|m| Vec4::from(<[f32; 4]>::from(m.parametros)))
            .unwrap_or(Vec4::ZERO);
        let (slots, aux_nomes) = carregado
            .layout
            .empacotar(&do_mat, Some(&sub.parametros), None);
        let amostragem = sub
            .amostragem
            .as_ref()
            .or_else(|| dados_mat.as_ref().map(|m| &m.amostragem))
            .cloned()
            .unwrap_or_default();
        let mut carregar_aux = |nome: &Option<String>| {
            let arq = nome.as_deref()?;
            texturas.as_deref_mut()?.carregar_com(
                raiz,
                arq,
                true,
                &amostragem,
                imagens.as_deref_mut()?,
            )
        };
        let tex_principal = base.base_color_texture.clone();
        // Evita dupla multiplicação se o shader ler `textura()` mas mantém `base` intacto.
        let _ = &mut base;
        let novo = com_shader.add(ComShader {
            extension: DoProjeto {
                dados: DadosDoShader {
                    parametros: legados,
                    ambiente: Vec4::new(0.0, affine.clamp(0.0, 1.0), 1280.0, 720.0),
                    slots,
                },
                textura: tex_principal,
                textura_aux_1: carregar_aux(&aux_nomes[0]),
                textura_aux_2: carregar_aux(&aux_nomes[1]),
                textura_aux_3: carregar_aux(&aux_nomes[2]),
                textura_aux_4: carregar_aux(&aux_nomes[3]),
                shader: carregado.id,
                prepass_shader: carregado.prepass_id,
                usa_vertice_custom: carregado.usa_vertice_custom,
            },
            base,
        });
        return Some(MaterialDoModelo::Shader(novo));
    }
    Some(MaterialDoModelo::Padrao(materiais.add(base)))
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

/// Cria ou atualiza malha, material e luz quando o `Tipo`, `UsaMaterial` ou `Visual` mudam.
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
        let visual_mudou =
            sem_visual.contains(&entidade) || visual.as_ref().is_some_and(|v| v.is_changed());
        let sombra = visual
            .as_ref()
            .and_then(|v| v.sombra.clone())
            .unwrap_or_default();
        let mudou = visual_mudou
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
        let overrides_obj: BTreeMap<String, ValorDeParametro> = visual
            .as_ref()
            .map(|v| v.parametros_material.clone())
            .unwrap_or_default();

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
            let base = material_padrao_com_ajustes(
                &dados,
                &projeto.raiz,
                texturas.as_deref_mut(),
                imagens.as_deref_mut(),
            );
            let mut textura = |arquivo: &str, e_cor: bool, amostragem: &Amostragem| {
                texturas.as_mut()?.carregar_com(
                    &projeto.raiz,
                    arquivo,
                    e_cor,
                    amostragem,
                    imagens.as_mut()?,
                )
            };
            let projetar = visual
                .as_ref()
                .and_then(|v| v.projetar_sombras)
                .unwrap_or(dados.projetar_sombras);
            let receber = visual
                .as_ref()
                .and_then(|v| v.receber_sombras)
                .unwrap_or(dados.receber_sombras);

            let shader_arq = if !dados.shader.is_empty() {
                Some(dados.shader.as_str())
            } else if dados.intensidade_affine > 0.0 {
                Some(SHADER_AFFINE_INTERNO)
            } else {
                None
            };
            let carregado = shader_arq.and_then(|arq| {
                shaders.as_mut()?.carregar_com_opcoes(
                    &projeto.raiz,
                    arq,
                    dados.intensidade_affine > 0.0,
                    codigos.as_mut()?,
                )
            });
            let mut alvo = commands.entity(entidade);
            alvo.remove::<MaterialDoModelo>();
            if projetar {
                alvo.remove::<NotShadowCaster>();
            } else {
                alvo.insert(NotShadowCaster);
            }
            if receber {
                alvo.remove::<NotShadowReceiver>();
            } else {
                alvo.insert(NotShadowReceiver);
            }
            if dados.expansao_culling > 0.0 {
                alvo.insert(NoFrustumCulling);
            } else {
                alvo.remove::<NoFrustumCulling>();
            }

            match (carregado, com_shader.as_mut()) {
                (Some(carregado), Some(com_shader)) => {
                    let legados = Vec4::from(<[f32; 4]>::from(dados.parametros));
                    let (slots, aux_nomes) = carregado.layout.empacotar(
                        &dados.parametros_nomeados,
                        Some(&overrides_obj),
                        None,
                    );
                    let tex_principal =
                        textura(&dados.textura, true, dados.amostragem_de("textura"));
                    let mut aux_tex = |nome: &Option<String>| {
                        let arq = nome.as_deref()?;
                        textura(arq, true, &dados.amostragem)
                    };
                    let novo = com_shader.add(ComShader {
                        extension: DoProjeto {
                            dados: DadosDoShader {
                                parametros: legados,
                                ambiente: Vec4::new(
                                    0.0,
                                    dados.intensidade_affine.clamp(0.0, 1.0),
                                    1280.0,
                                    720.0,
                                ),
                                slots,
                            },
                            textura: tex_principal,
                            textura_aux_1: aux_tex(&aux_nomes[0]),
                            textura_aux_2: aux_tex(&aux_nomes[1]),
                            textura_aux_3: aux_tex(&aux_nomes[2]),
                            textura_aux_4: aux_tex(&aux_nomes[3]),
                            shader: carregado.id,
                            prepass_shader: carregado.prepass_id,
                            usa_vertice_custom: carregado.usa_vertice_custom,
                        },
                        base,
                    });
                    alvo.insert((
                        MeshMaterial3d(novo),
                        ParametrosDoArquivo {
                            legados,
                            affine: dados.intensidade_affine,
                            layout: carregado.layout,
                            do_material: dados.parametros_nomeados,
                            do_objeto: overrides_obj,
                        },
                    ));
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
                let base = material_padrao_com_ajustes(
                    &dados,
                    &projeto.raiz,
                    texturas.as_deref_mut(),
                    imagens.as_deref_mut(),
                );
                let mut textura = |arquivo: &str, e_cor: bool, amostragem: &Amostragem| {
                    texturas.as_mut()?.carregar_com(
                        &projeto.raiz,
                        arquivo,
                        e_cor,
                        amostragem,
                        imagens.as_mut()?,
                    )
                };
                let shader_arq = if !dados.shader.is_empty() {
                    Some(dados.shader.as_str())
                } else if dados.intensidade_affine > 0.0 {
                    Some(SHADER_AFFINE_INTERNO)
                } else {
                    None
                };
                let carregado = shader_arq.and_then(|arq| {
                    shaders.as_mut()?.carregar_com_opcoes(
                        &projeto.raiz,
                        arq,
                        dados.intensidade_affine > 0.0,
                        codigos.as_mut()?,
                    )
                });
                match (carregado, com_shader.as_mut()) {
                    (Some(carregado), Some(com_shader)) => {
                        let legados = Vec4::from(<[f32; 4]>::from(dados.parametros));
                        let (slots, aux_nomes) = carregado.layout.empacotar(
                            &dados.parametros_nomeados,
                            Some(&overrides_obj),
                            None,
                        );
                        let tex_principal =
                            textura(&dados.textura, true, dados.amostragem_de("textura"));
                        let mut aux_tex = |nome: &Option<String>| {
                            let arq = nome.as_deref()?;
                            textura(arq, true, &dados.amostragem)
                        };
                        let novo = com_shader.add(ComShader {
                            extension: DoProjeto {
                                dados: DadosDoShader {
                                    parametros: legados,
                                    ambiente: Vec4::new(
                                        0.0,
                                        dados.intensidade_affine.clamp(0.0, 1.0),
                                        1280.0,
                                        720.0,
                                    ),
                                    slots,
                                },
                                textura: tex_principal,
                                textura_aux_1: aux_tex(&aux_nomes[0]),
                                textura_aux_2: aux_tex(&aux_nomes[1]),
                                textura_aux_3: aux_tex(&aux_nomes[2]),
                                textura_aux_4: aux_tex(&aux_nomes[3]),
                                shader: carregado.id,
                                prepass_shader: carregado.prepass_id,
                                usa_vertice_custom: carregado.usa_vertice_custom,
                            },
                            base,
                        });
                        alvo.insert((
                            MaterialDoModelo::Shader(novo),
                            ParametrosDoArquivo {
                                legados,
                                affine: dados.intensidade_affine,
                                layout: carregado.layout,
                                do_material: dados.parametros_nomeados,
                                do_objeto: overrides_obj,
                            },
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
            Tipo::Plano { tamanho, .. } => {
                if tipo.is_changed() {
                    entidade.insert(Mesh3d(meshes.add(da_forma(
                        &tipo,
                        Plane3d::default().mesh().size(tamanho, tamanho),
                    ))))
                } else {
                    &mut entidade
                }
            }
            Tipo::Capsula {
                raio, comprimento, ..
            } => {
                if tipo.is_changed() {
                    entidade.insert(Mesh3d(
                        meshes.add(da_forma(&tipo, Capsule3d::new(raio, comprimento))),
                    ))
                } else {
                    &mut entidade
                }
            }
            Tipo::Caixa {
                tamanho: (x, y, z), ..
            } => {
                if tipo.is_changed() {
                    entidade.insert(Mesh3d(meshes.add(da_forma(&tipo, Cuboid::new(x, y, z)))))
                } else {
                    &mut entidade
                }
            }
            Tipo::Esfera { raio, .. } => {
                if tipo.is_changed() {
                    entidade.insert(Mesh3d(
                        meshes.add(da_forma(&tipo, Sphere::new(raio).mesh().uv(48, 24))),
                    ))
                } else {
                    &mut entidade
                }
            }
            Tipo::Sol { lux, cor, ligada } => entidade.insert((
                DirectionalLight {
                    color: Color::srgb_u8(cor.0, cor.1, cor.2),
                    illuminance: if ligada { lux } else { 0.0 },
                    shadow_maps_enabled: ligada && sombra.ligada,
                    shadow_depth_bias: sombra
                        .depth_bias(DirectionalLight::DEFAULT_SHADOW_DEPTH_BIAS),
                    shadow_normal_bias: sombra
                        .normal_bias(DirectionalLight::DEFAULT_SHADOW_NORMAL_BIAS),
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
            Tipo::LuzPontual {
                lumens,
                alcance,
                cor,
                raio,
                ligada,
            } => entidade.insert(PointLight {
                color: Color::srgb_u8(cor.0, cor.1, cor.2),
                intensity: if ligada { lumens } else { 0.0 },
                range: alcance,
                radius: raio.max(0.0),
                shadow_maps_enabled: ligada && sombra.ligada,
                shadow_depth_bias: sombra.depth_bias(PointLight::DEFAULT_SHADOW_DEPTH_BIAS),
                shadow_normal_bias: sombra.normal_bias(PointLight::DEFAULT_SHADOW_NORMAL_BIAS),
                ..default()
            }),
            Tipo::Holofote {
                lumens,
                alcance,
                angulo,
                angulo_interno,
                cor,
                raio,
                ligada,
            } => {
                let externo = angulo.clamp(1.0, 89.0);
                let interno = angulo_interno.unwrap_or(externo * 0.8).clamp(0.0, externo);
                entidade.insert(SpotLight {
                    color: Color::srgb_u8(cor.0, cor.1, cor.2),
                    intensity: if ligada { lumens } else { 0.0 },
                    range: alcance,
                    radius: raio.max(0.0),
                    outer_angle: externo.to_radians(),
                    inner_angle: interno.to_radians(),
                    shadow_maps_enabled: ligada && sombra.ligada,
                    shadow_depth_bias: sombra.depth_bias(SpotLight::DEFAULT_SHADOW_DEPTH_BIAS),
                    shadow_normal_bias: sombra.normal_bias(SpotLight::DEFAULT_SHADOW_NORMAL_BIAS),
                    ..default()
                })
            }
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

/// O material do Bevy feito dos dados do arquivo (compatível com `vegetacao/desenho.rs`).
pub fn material_padrao(
    m: &Material,
    textura: &mut impl FnMut(&str, bool, &Amostragem) -> Option<Handle<Image>>,
) -> StandardMaterial {
    material_padrao_interno(m, textura, None, None)
}

fn material_padrao_com_ajustes(
    m: &Material,
    raiz: &Path,
    mut texturas: Option<&mut Texturas>,
    mut imagens: Option<&mut Assets<Image>>,
) -> StandardMaterial {
    let mut norm = None;
    let mut ocl = None;
    if let (Some(t), Some(i)) = (texturas.as_deref_mut(), imagens.as_deref_mut()) {
        if !m.normal.is_empty() && (m.intensidade_normal - 1.0).abs() >= 1e-3 {
            norm = t.carregar_normal(
                raiz,
                &m.normal,
                m.amostragem_de("normal"),
                m.intensidade_normal,
                i,
            );
        }
        if !m.oclusao.is_empty() && (m.intensidade_oclusao - 1.0).abs() >= 1e-3 {
            ocl = t.carregar_oclusao(
                raiz,
                &m.oclusao,
                m.amostragem_de("oclusao"),
                m.intensidade_oclusao,
                i,
            );
        }
    }
    let mut textura = |arquivo: &str, e_cor: bool, amostragem: &Amostragem| {
        texturas.as_deref_mut()?.carregar_com(
            raiz,
            arquivo,
            e_cor,
            amostragem,
            imagens.as_deref_mut()?,
        )
    };
    material_padrao_interno(m, &mut textura, norm, ocl)
}

fn material_padrao_interno(
    m: &Material,
    textura: &mut impl FnMut(&str, bool, &Amostragem) -> Option<Handle<Image>>,
    normal_ajustada: Option<Handle<Image>>,
    oclusao_ajustada: Option<Handle<Image>>,
) -> StandardMaterial {
    let emissive = match m.cor_emissiva_hdr {
        Some((r, g, b)) => LinearRgba::rgb(r, g, b),
        None => {
            Color::srgb_u8(m.cor_emissiva.0, m.cor_emissiva.1, m.cor_emissiva.2).to_linear()
                * m.brilho
        }
    };
    let alpha_mode = match m.modo_transparencia {
        ModoDeTransparencia::Automatico => {
            if m.opacidade < 1.0 {
                AlphaMode::Blend
            } else if m.recorte > 0.0 {
                AlphaMode::Mask(m.recorte)
            } else {
                AlphaMode::Opaque
            }
        }
        ModoDeTransparencia::Opaco => AlphaMode::Opaque,
        ModoDeTransparencia::Recorte => {
            AlphaMode::Mask(if m.recorte > 0.0 { m.recorte } else { 0.5 })
        }
        ModoDeTransparencia::Mistura => AlphaMode::Blend,
        ModoDeTransparencia::PreMultiplicado => AlphaMode::Premultiplied,
        ModoDeTransparencia::Aditivo => AlphaMode::Add,
        ModoDeTransparencia::Multiplicativo => AlphaMode::Multiply,
        ModoDeTransparencia::AlphaToCoverage => AlphaMode::AlphaToCoverage,
    };
    let faces = if m.faces != FacesVisiveis::Frente {
        m.faces
    } else if m.dupla_face {
        FacesVisiveis::Ambas
    } else {
        FacesVisiveis::Frente
    };
    let (double_sided, cull_mode) = match faces {
        FacesVisiveis::Frente => (false, Some(Face::Back)),
        FacesVisiveis::Tras => (false, Some(Face::Front)),
        FacesVisiveis::Ambas => (true, None),
    };
    let canal = m.canal_uv.do_bevy();
    let com_metal = textura(
        &m.textura_de_metal,
        false,
        m.amostragem_de("textura_de_metal"),
    );
    let textura_emissiva = textura(
        &m.textura_emissiva,
        true,
        m.amostragem_de("textura_emissiva"),
    );
    let normal_map_texture =
        normal_ajustada.or_else(|| textura(&m.normal, false, m.amostragem_de("normal")));
    let occlusion_texture =
        oclusao_ajustada.or_else(|| textura(&m.oclusao, false, m.amostragem_de("oclusao")));
    StandardMaterial {
        base_color: Color::srgb_u8(m.cor.0, m.cor.1, m.cor.2).with_alpha(m.opacidade),
        base_color_channel: canal.clone(),
        base_color_texture: textura(&m.textura, true, m.amostragem_de("textura")),
        metallic: m.metalico,
        perceptual_roughness: m.rugosidade,
        metallic_roughness_channel: canal.clone(),
        metallic_roughness_texture: com_metal,
        reflectance: m.refletancia.clamp(0.0, 1.0),
        specular_tint: Color::srgb_u8(m.cor_especular.0, m.cor_especular.1, m.cor_especular.2),
        normal_map_channel: canal.clone(),
        normal_map_texture,
        flip_normal_map_y: m.inverter_normal_y,
        occlusion_channel: canal.clone(),
        occlusion_texture,
        emissive,
        emissive_exposure_weight: m.peso_exposicao_emissiva.clamp(0.0, 1.0),
        emissive_channel: canal,
        emissive_texture: textura_emissiva,
        uv_transform: bevy::math::Affine2::from_scale_angle_translation(
            Vec2::from(m.repeticao),
            m.rotacao_uv.to_radians(),
            Vec2::from(m.deslocamento),
        ),
        alpha_mode,
        unlit: m.sem_luz,
        fog_enabled: m.receber_neblina,
        depth_bias: m.vies_profundidade,
        double_sided,
        cull_mode,
        ..default()
    }
}

/// Atualiza `PointLight`, `SpotLight` e `DirectionalLight` *in-place* durante o Play
/// a partir das variáveis do script (`obj.cor_luz`, `obj.intensidade_luz`,
/// `obj.alcance_luz`, `obj.raio_luz`, `obj.angulo_luz`, `obj.angulo_interno_luz`,
/// `obj.sombra_luz`, `obj.luz_ligada`), sem recriar componentes nem recursos de GPU.
#[allow(clippy::type_complexity)]
pub(super) fn atualizar_luzes_no_play(
    jogo: Option<Res<crate::jogo::Jogo>>,
    mundo: Option<Res<crate::fisica::Mundo>>,
    mut luzes: Query<
        (
            Entity,
            &Tipo,
            Option<&Visual>,
            Option<&mut DirectionalLight>,
            Option<&mut PointLight>,
            Option<&mut SpotLight>,
        ),
        With<NaCena>,
    >,
) {
    let (Some(jogo), Some(mundo)) = (jogo, mundo) else {
        return;
    };
    let rodando = jogo.rodando();
    let numero = |vars: &rhai::Map, chave: &str| -> Option<f32> {
        let v = vars.get(chave)?;
        v.as_float()
            .ok()
            .or_else(|| v.as_int().ok().map(|n| n as f64))
            .map(|n| n as f32)
            .filter(|n| n.is_finite())
    };
    let cor_de = |vars: &rhai::Map, chave: &str| -> Option<Color> {
        let lista = vars.get(chave)?.clone().try_cast::<rhai::Array>()?;
        if lista.len() < 3 {
            return None;
        }
        let canal = |i: usize| -> f32 {
            let v = &lista[i];
            v.as_float()
                .ok()
                .or_else(|| v.as_int().ok().map(|n| n as f64))
                .unwrap_or(255.0) as f32
        };
        let (r, g, b) = (canal(0), canal(1), canal(2));
        Some(Color::srgb_u8(
            r.clamp(0.0, 255.0).round() as u8,
            g.clamp(0.0, 255.0).round() as u8,
            b.clamp(0.0, 255.0).round() as u8,
        ))
    };

    for (entidade, tipo, visual, mut sol, mut pontual, mut holofote) in &mut luzes {
        let estado = rodando.then(|| mundo.estados.get(&entidade)).flatten();
        let sombra_padrao = visual
            .and_then(|v| v.sombra.as_ref())
            .map_or(true, |s| s.ligada);
        let cor_script = estado.and_then(|e| cor_de(&e.variaveis, "cor_luz"));
        let intensidade_script = estado.and_then(|e| numero(&e.variaveis, "intensidade_luz"));
        let alcance_script = estado.and_then(|e| numero(&e.variaveis, "alcance_luz"));
        let raio_script = estado.and_then(|e| numero(&e.variaveis, "raio_luz"));
        let angulo_script = estado.and_then(|e| numero(&e.variaveis, "angulo_luz"));
        let interno_script = estado.and_then(|e| numero(&e.variaveis, "angulo_interno_luz"));
        let sombra_script = estado
            .and_then(|e| e.variaveis.get("sombra_luz"))
            .and_then(|v| v.as_bool().ok());
        let ligada_script = estado
            .and_then(|e| e.variaveis.get("luz_ligada"))
            .and_then(|v| v.as_bool().ok());

        match *tipo {
            Tipo::Sol { lux, cor, ligada } => {
                let Some(sol) = sol.as_deref_mut() else {
                    continue;
                };
                let ligada = ligada_script.unwrap_or(ligada);
                let cor = cor_script.unwrap_or_else(|| Color::srgb_u8(cor.0, cor.1, cor.2));
                let intensidade = if ligada {
                    intensidade_script.unwrap_or(lux).max(0.0)
                } else {
                    0.0
                };
                let sombra = ligada && sombra_script.unwrap_or(sombra_padrao);
                if sol.color != cor {
                    sol.color = cor;
                }
                if sol.illuminance != intensidade {
                    sol.illuminance = intensidade;
                }
                if sol.shadow_maps_enabled != sombra {
                    sol.shadow_maps_enabled = sombra;
                }
            }
            Tipo::LuzPontual {
                lumens,
                alcance,
                cor,
                raio,
                ligada,
            } => {
                let Some(p) = pontual.as_deref_mut() else {
                    continue;
                };
                let ligada = ligada_script.unwrap_or(ligada);
                let cor = cor_script.unwrap_or_else(|| Color::srgb_u8(cor.0, cor.1, cor.2));
                let intensidade = if ligada {
                    intensidade_script.unwrap_or(lumens).max(0.0)
                } else {
                    0.0
                };
                let range = alcance_script.unwrap_or(alcance).max(0.01);
                let radius = raio_script.unwrap_or(raio).max(0.0);
                let sombra = ligada && sombra_script.unwrap_or(sombra_padrao);
                if p.color != cor {
                    p.color = cor;
                }
                if p.intensity != intensidade {
                    p.intensity = intensidade;
                }
                if p.range != range {
                    p.range = range;
                }
                if p.radius != radius {
                    p.radius = radius;
                }
                if p.shadow_maps_enabled != sombra {
                    p.shadow_maps_enabled = sombra;
                }
            }
            Tipo::Holofote {
                lumens,
                alcance,
                angulo,
                angulo_interno,
                cor,
                raio,
                ligada,
            } => {
                let Some(h) = holofote.as_deref_mut() else {
                    continue;
                };
                let ligada = ligada_script.unwrap_or(ligada);
                let cor = cor_script.unwrap_or_else(|| Color::srgb_u8(cor.0, cor.1, cor.2));
                let intensidade = if ligada {
                    intensidade_script.unwrap_or(lumens).max(0.0)
                } else {
                    0.0
                };
                let range = alcance_script.unwrap_or(alcance).max(0.01);
                let radius = raio_script.unwrap_or(raio).max(0.0);
                let ext = angulo_script.unwrap_or(angulo).clamp(1.0, 89.0);
                let int = interno_script
                    .or(angulo_interno)
                    .unwrap_or(ext * 0.8)
                    .clamp(0.0, ext);
                let outer = ext.to_radians();
                let inner = int.to_radians();
                let sombra = ligada && sombra_script.unwrap_or(sombra_padrao);
                if h.color != cor {
                    h.color = cor;
                }
                if h.intensity != intensidade {
                    h.intensity = intensidade;
                }
                if h.range != range {
                    h.range = range;
                }
                if h.radius != radius {
                    h.radius = radius;
                }
                if h.outer_angle != outer {
                    h.outer_angle = outer;
                }
                if h.inner_angle != inner {
                    h.inner_angle = inner;
                }
                if h.shadow_maps_enabled != sombra {
                    h.shadow_maps_enabled = sombra;
                }
            }
            _ => {}
        }
    }
}
