//! Sistema de LOD (Level of Detail), alcance de visibilidade e culling avançado (G17).
//!
//! Integra nativamente `VisibilityRange`, `NoFrustumCulling`, expansão controlada de
//! limites (`Aabb`) e detecção segura de suporte a `OcclusionCulling` na GPU.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use bevy::{
    camera::{
        primitives::Aabb,
        visibility::{NoFrustumCulling, VisibilityRange, VisibilitySystems},
    },
    math::Vec3A,
    prelude::*,
    render::{Render, RenderApp, batching::gpu_preprocessing::GpuPreprocessingSupport},
    world_serialization::WorldAssetRoot,
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::{NaCena, Tipo, carregar_cena_do_modelo},
    visual::Visual,
};

/// Controle de visibilidade por distância da câmera (`VisibilityRange` nativo do Bevy).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigVisibilidade {
    /// Distância mínima em que o objeto passa a ficar visível (metros).
    pub inicio: f32,
    /// Faixa de transição dithered na entrada (metros).
    pub inicio_margem: f32,
    /// Distância máxima em que o objeto fica visível (metros; `0` = infinito).
    pub fim: f32,
    /// Faixa de transição dithered na saída (metros).
    pub fim_margem: f32,
    /// Mede a distância a partir do centro do AABB em vez da origem do objeto.
    pub usar_aabb: bool,
}

impl Default for ConfigVisibilidade {
    fn default() -> Self {
        Self {
            inicio: 0.0,
            inicio_margem: 0.0,
            fim: 100.0,
            fim_margem: 10.0,
            usar_aabb: true,
        }
    }
}

impl ConfigVisibilidade {
    pub fn conferir(&self) -> Result<(), String> {
        let valida = |nome: &str, v: f32, min: f32, max: f32| {
            if v.is_finite() && (min..=max).contains(&v) {
                Ok(())
            } else {
                Err(format!("{nome} precisa ficar entre {min} e {max}"))
            }
        };
        valida("visibilidade.inicio", self.inicio, 0.0, 100_000.0)?;
        valida(
            "visibilidade.inicio_margem",
            self.inicio_margem,
            0.0,
            10_000.0,
        )?;
        valida("visibilidade.fim", self.fim, 0.0, 100_000.0)?;
        valida("visibilidade.fim_margem", self.fim_margem, 0.0, 10_000.0)?;
        if self.fim > 0.0 && self.fim < self.inicio {
            return Err("visibilidade.fim precisa ser maior ou igual a visibilidade.inicio".into());
        }
        Ok(())
    }

    /// Converte para `VisibilityRange` do Bevy aplicando o fator global de LOD (`fator_lod`).
    pub fn para_bevy(&self, fator_lod: f32) -> VisibilityRange {
        let fator = fator_lod.clamp(0.1, 4.0);
        let inicio = (self.inicio * fator).max(0.0);
        let im = (self.inicio_margem * fator).max(0.0);
        let start_margin = if inicio <= 0.0 && im <= 0.0 {
            0.0..0.0
        } else {
            (inicio - im * 0.5).max(0.0)..(inicio + im * 0.5).max(inicio)
        };
        let end_margin = if self.fim <= 0.0 {
            f32::INFINITY..f32::INFINITY
        } else {
            let fim = (self.fim * fator).max(start_margin.end);
            let fm = (self.fim_margem * fator).max(0.0);
            (fim - fm * 0.5).max(start_margin.end)..(fim + fm * 0.5).max(fim)
        };
        VisibilityRange {
            start_margin,
            end_margin,
            use_aabb: self.usar_aabb,
        }
    }
}

/// Um nível individual dentro de um `ConfigLod`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct NivelDeLod {
    /// Distância máxima deste nível (em metros, antes de `qualidade.fator_lod`; `0` = infinito).
    pub distancia_maxima: f32,
    /// Largura da transição dithered na troca para o próximo nível (metros).
    pub margem: f32,
    /// Caminho do modelo `.glb`/`.gltf` deste nível (usado a partir de LOD1).
    /// No LOD0, vazio usa a própria malha/modelo do objeto.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub modelo: String,
    /// Quando verdadeiro, oculta o objeto além da distância anterior (sem renderizar modelo).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ocultar: bool,
}

impl Default for NivelDeLod {
    fn default() -> Self {
        Self {
            distancia_maxima: 30.0,
            margem: 3.0,
            modelo: String::new(),
            ocultar: false,
        }
    }
}

/// Grupo de níveis de detalhe (LOD0, LOD1, LOD2, impostor/oculto) de um objeto 3D.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigLod {
    /// Níveis em ordem crescente de distância:
    /// - índice 0: objeto principal (LOD0)
    /// - índices 1+: modelos simplificados (LOD1, LOD2...) ou nível `ocultar: true`
    pub niveis: Vec<NivelDeLod>,
    /// Usa o centro do AABB em vez da origem do objeto para calcular distância.
    pub usar_aabb: bool,
}

impl Default for ConfigLod {
    fn default() -> Self {
        Self {
            niveis: vec![
                NivelDeLod {
                    distancia_maxima: 25.0,
                    margem: 3.0,
                    modelo: String::new(),
                    ocultar: false,
                },
                NivelDeLod {
                    distancia_maxima: 60.0,
                    margem: 5.0,
                    modelo: String::new(),
                    ocultar: true,
                },
            ],
            usar_aabb: true,
        }
    }
}

impl ConfigLod {
    pub fn conferir(&self) -> Result<(), String> {
        if self.niveis.len() > 8 {
            return Err("lod.niveis aceita no máximo 8 níveis".into());
        }
        let mut anterior = 0.0f32;
        for (i, n) in self.niveis.iter().enumerate() {
            if !n.distancia_maxima.is_finite() || !(0.0..=100_000.0).contains(&n.distancia_maxima) {
                return Err(format!(
                    "lod.niveis[{i}].distancia_maxima precisa ficar entre 0 e 100000"
                ));
            }
            if !n.margem.is_finite() || !(0.0..=10_000.0).contains(&n.margem) {
                return Err(format!(
                    "lod.niveis[{i}].margem precisa ficar entre 0 e 10000"
                ));
            }
            if !n.ocultar && n.distancia_maxima > 0.0 && n.distancia_maxima < anterior {
                return Err(format!(
                    "lod.niveis[{i}].distancia_maxima precisa ser crescente (>= {anterior})"
                ));
            }
            if !n.ocultar && n.distancia_maxima > 0.0 {
                anterior = n.distancia_maxima;
            }
        }
        Ok(())
    }

    /// Calcula o `VisibilityRange` de cada nível visível `(indice_lod, range)`.
    pub fn faixas(&self, fator_lod: f32) -> Vec<(usize, VisibilityRange)> {
        let fator = fator_lod.clamp(0.1, 4.0);
        let mut resultado = Vec::with_capacity(self.niveis.len());
        let mut prev_dist = 0.0f32;
        let mut prev_margem = 0.0f32;
        for (idx, nivel) in self.niveis.iter().enumerate() {
            if nivel.ocultar {
                // Marca o fim definitivo da visibilidade na distância do nível anterior.
                break;
            }
            let start_margin = if idx == 0 {
                0.0..0.0
            } else {
                let d = prev_dist * fator;
                let m = prev_margem * fator * 0.5;
                (d - m).max(0.0)..(d + m).max(d)
            };
            let proximo_oculto = self.niveis.get(idx + 1).is_some_and(|p| p.ocultar);
            let tem_proximo_visivel = self.niveis.get(idx + 1).is_some_and(|p| !p.ocultar);
            let end_margin =
                if nivel.distancia_maxima <= 0.0 && !tem_proximo_visivel && !proximo_oculto {
                    f32::INFINITY..f32::INFINITY
                } else {
                    let d = (nivel.distancia_maxima * fator).max(start_margin.end);
                    let m = nivel.margem * fator * 0.5;
                    (d - m).max(start_margin.end)..(d + m).max(d)
                };
            resultado.push((
                idx,
                VisibilityRange {
                    start_margin,
                    end_margin,
                    use_aabb: self.usar_aabb,
                },
            ));
            prev_dist = nivel.distancia_maxima;
            prev_margem = nivel.margem;
        }
        resultado
    }
}

/// Indica se a GPU/backend atual suporta `OcclusionCulling` (`GpuPreprocessingMode::Culling`).
/// Falso em `--servidor`, WebGL2, WebGPU, DX12 e drivers antigos sem suporte.
#[derive(Resource, Clone, Default)]
pub struct SuporteOcclusionCulling {
    suportado: Arc<AtomicBool>,
}

impl SuporteOcclusionCulling {
    pub fn suportado(&self) -> bool {
        self.suportado.load(Ordering::Acquire)
    }
}

/// Entidade filha temporária criada para carregar o modelo de um nível LOD1/LOD2/...
#[derive(Component, Clone, Debug)]
pub struct FilhoDeLod {
    pub nivel: usize,
    pub modelo: String,
}

/// Nível de LOD associado à malha (usado pelo modo diagnóstico `NiveisLod`).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct NivelLodAtivo(pub usize);

/// Expansão de AABB solicitada pelo material (`Material::expansao_culling`).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct ExpansaoMaterial(pub f32);

/// Meia-extensão original do `Aabb` antes da expansão de limites (para restaurar sem acúmulo).
#[derive(Component, Clone, Copy, Debug)]
struct AabbOriginal {
    meia: Vec3A,
    expansao_aplicada: f32,
}

/// Detecta no `RenderApp` se o dispositivo suporta culling na GPU.
fn detectar_suporte_occlusion(
    suporte: Res<SuporteOcclusionCulling>,
    gpu_prep: Option<Res<GpuPreprocessingSupport>>,
    mut feito: Local<bool>,
) {
    if *feito {
        return;
    }
    *feito = true;
    let ok = gpu_prep.is_some_and(|g| g.is_culling_supported());
    suporte.suportado.store(ok, Ordering::Release);
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn sincronizar_lod_e_culling(
    mut commands: Commands,
    cameras: Query<(&Tipo, Option<&Visual>), With<NaCena>>,
    objetos: Query<
        (
            Entity,
            Option<Ref<'static, Visual>>,
            Has<Mesh3d>,
            Has<Visibility>,
            Has<NoFrustumCulling>,
            Option<&VisibilityRange>,
            Option<&NivelLodAtivo>,
        ),
        With<NaCena>,
    >,
    mut sem_visual: RemovedComponents<Visual>,
    novas_malhas: Query<(), (Without<NaCena>, Added<Mesh3d>)>,
    filhos_q: Query<&Children>,
    filhos_lod: Query<&FilhoDeLod>,
    malhas_filhas: Query<
        (
            Has<Mesh3d>,
            Has<NoFrustumCulling>,
            Option<&VisibilityRange>,
            Option<&NivelLodAtivo>,
        ),
        Without<NaCena>,
    >,
    servidor: Option<Res<AssetServer>>,
    mut ultimo_fator: Local<f32>,
    mut fila: Local<Vec<Entity>>,
) {
    let fator_lod = cameras
        .iter()
        .find(|(t, _)| **t == Tipo::Camera)
        .and_then(|(_, v)| v.and_then(|v| v.qualidade.as_ref()))
        .map_or(1.0, |q| q.fator_lod.clamp(0.1, 4.0));
    let fator_mudou = (*ultimo_fator - fator_lod).abs() > 1e-4;
    if fator_mudou {
        *ultimo_fator = fator_lod;
    }
    let chegaram_malhas = !novas_malhas.is_empty();
    let removidos: Vec<Entity> = sem_visual.read().collect();

    for (entidade, visual, tem_malha, tem_comp_vis, tem_no_cull, range_atual, nivel_atual) in
        &objetos
    {
        let vis_mudou =
            removidos.contains(&entidade) || visual.as_ref().is_some_and(|v| v.is_changed());
        let tem_lod = visual.as_ref().is_some_and(|v| v.lod.is_some());
        let tem_vis = visual.as_ref().is_some_and(|v| v.visibilidade.is_some());
        let tem_cull = visual.as_ref().is_some_and(|v| v.ignorar_culling);
        if !vis_mudou
            && !((tem_lod || tem_vis) && fator_mudou)
            && !(chegaram_malhas && (tem_lod || tem_vis || tem_cull))
        {
            continue;
        }

        let ignorar_culling = visual.as_ref().is_some_and(|v| v.ignorar_culling);

        // 1. Determina faixas de LOD / VisibilityRange desejadas.
        let mut range_raiz: Option<VisibilityRange> = None;
        let mut nivel_raiz: Option<NivelLodAtivo> = None;
        let mut modelos_lod: Vec<(usize, String, VisibilityRange)> = Vec::new();

        if let Some(lod) = visual.as_ref().and_then(|v| v.lod.as_ref()) {
            let faixas = lod.faixas(fator_lod);
            for (idx, faixa) in faixas {
                if idx == 0 {
                    range_raiz = Some(faixa);
                    nivel_raiz = Some(NivelLodAtivo(0));
                } else if let Some(n) = lod.niveis.get(idx)
                    && !n.ocultar
                    && !n.modelo.is_empty()
                {
                    modelos_lod.push((idx, n.modelo.clone(), faixa));
                }
            }
        } else if let Some(vis) = visual.as_ref().and_then(|v| v.visibilidade.as_ref()) {
            range_raiz = Some(vis.para_bevy(fator_lod));
            nivel_raiz = Some(NivelLodAtivo(usize::MAX));
        }

        // 2. Aplica na própria entidade se ela possui malha direta.
        if tem_malha {
            aplicar_range_e_culling(
                &mut commands,
                entidade,
                range_raiz.as_ref(),
                nivel_raiz,
                ignorar_culling,
                range_atual,
                nivel_atual,
                tem_no_cull,
            );
        }

        // 3. Reconcilia entidades filhas `FilhoDeLod` para níveis LOD1+.
        let mut existentes_lod: Vec<(Entity, usize, String)> = Vec::new();
        if let Ok(filhos) = filhos_q.get(entidade) {
            for &f in filhos {
                if let Ok(fl) = filhos_lod.get(f) {
                    existentes_lod.push((f, fl.nivel, fl.modelo.clone()));
                }
            }
        }
        // Remove filhos de LOD que não correspondem mais ao configurado.
        for &(ent_f, nivel_f, ref mod_f) in &existentes_lod {
            let mantem = modelos_lod
                .iter()
                .any(|(i, m, _)| *i == nivel_f && m == mod_f);
            if !mantem {
                commands.entity(ent_f).despawn();
            }
        }
        // Cria filhos de LOD ausentes e aplica VisibilityRange nos existentes.
        for (nivel_i, modelo_arq, faixa) in &modelos_lod {
            let existente = existentes_lod
                .iter()
                .find(|(_, n, m)| *n == *nivel_i && m == modelo_arq)
                .map(|(e, ..)| *e);
            if let Some(ent_lod) = existente {
                propagar_em_subarvore(
                    &mut commands,
                    ent_lod,
                    Some(faixa),
                    Some(NivelLodAtivo(*nivel_i)),
                    ignorar_culling,
                    &filhos_q,
                    &filhos_lod,
                    &malhas_filhas,
                    true,
                    &mut fila,
                );
            } else if let Some(srv) = servidor.as_deref() {
                let cena = carregar_cena_do_modelo(srv, modelo_arq);
                if !tem_comp_vis {
                    commands.entity(entidade).insert(Visibility::Inherited);
                }
                commands.entity(entidade).with_children(|p| {
                    p.spawn((
                        FilhoDeLod {
                            nivel: *nivel_i,
                            modelo: modelo_arq.clone(),
                        },
                        WorldAssetRoot(cena),
                        Transform::IDENTITY,
                        Visibility::Inherited,
                    ));
                });
            }
        }

        // 4. Propaga LOD0 / VisibilityRange / NoFrustumCulling às malhas filhas de Modelo 3D
        //    (ignorando subárvores `FilhoDeLod`).
        propagar_em_subarvore(
            &mut commands,
            entidade,
            range_raiz.as_ref(),
            nivel_raiz,
            ignorar_culling,
            &filhos_q,
            &filhos_lod,
            &malhas_filhas,
            false,
            &mut fila,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn aplicar_range_e_culling(
    commands: &mut Commands,
    entidade: Entity,
    range: Option<&VisibilityRange>,
    nivel: Option<NivelLodAtivo>,
    ignorar_culling: bool,
    range_atual: Option<&VisibilityRange>,
    nivel_atual: Option<&NivelLodAtivo>,
    tem_no_cull: bool,
) {
    let mut ent = commands.entity(entidade);
    match range {
        Some(r) if range_atual != Some(r) => {
            ent.insert(r.clone());
        }
        None if range_atual.is_some() => {
            ent.remove::<VisibilityRange>();
        }
        _ => {}
    }
    match nivel {
        Some(n) if nivel_atual != Some(&n) => {
            ent.insert(n);
        }
        None if nivel_atual.is_some() => {
            ent.remove::<NivelLodAtivo>();
        }
        _ => {}
    }
    if ignorar_culling && !tem_no_cull {
        ent.insert(NoFrustumCulling);
    } else if !ignorar_culling && tem_no_cull {
        ent.remove::<NoFrustumCulling>();
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn propagar_em_subarvore(
    commands: &mut Commands,
    raiz: Entity,
    range: Option<&VisibilityRange>,
    nivel: Option<NivelLodAtivo>,
    ignorar_culling: bool,
    filhos_q: &Query<&Children>,
    filhos_lod: &Query<&FilhoDeLod>,
    malhas_filhas: &Query<
        (
            Has<Mesh3d>,
            Has<NoFrustumCulling>,
            Option<&VisibilityRange>,
            Option<&NivelLodAtivo>,
        ),
        Without<NaCena>,
    >,
    dentro_de_lod: bool,
    fila: &mut Vec<Entity>,
) {
    fila.clear();
    fila.push(raiz);
    while let Some(pai) = fila.pop() {
        for &filho in filhos_q.get(pai).into_iter().flatten() {
            if !dentro_de_lod && filhos_lod.contains(filho) {
                continue;
            }
            if let Ok((tem_malha, tem_no_cull, range_atual, nivel_atual)) = malhas_filhas.get(filho)
            {
                if tem_malha {
                    aplicar_range_e_culling(
                        commands,
                        filho,
                        range,
                        nivel,
                        ignorar_culling,
                        range_atual,
                        nivel_atual,
                        tem_no_cull,
                    );
                }
                fila.push(filho);
            }
        }
    }
}

/// Expande `Aabb::half_extents` para malhas deformadas por vertex shader (`Visual::expansao_limites`
/// ou `Material::expansao_culling`), sem desabilitar o frustum culling globalmente.
#[allow(clippy::type_complexity)]
fn aplicar_expansao_aabb(
    mut commands: Commands,
    objetos: Query<(Entity, Option<&Visual>, Option<&ExpansaoMaterial>), With<NaCena>>,
    filhos_q: Query<&Children>,
    mut aabbs: Query<(&mut Aabb, Option<&mut AabbOriginal>)>,
    mut fila: Local<Vec<Entity>>,
) {
    for (entidade, visual, exp_mat) in &objetos {
        let exp_vis = visual.map_or(0.0, |v| v.expansao_limites.max(0.0));
        let exp_m = exp_mat.map_or(0.0, |e| e.0.max(0.0));
        let expansao = exp_vis.max(exp_m);

        // Aplica na própria entidade se tiver Aabb.
        if let Ok((mut aabb, orig)) = aabbs.get_mut(entidade) {
            ajustar_aabb(&mut commands, entidade, &mut aabb, orig, expansao);
        }

        // Propaga para malhas filhas de modelos (se houver expansão ativa ou original salvo).
        let precisa_descer = expansao > 0.0 || visual.is_some() || exp_mat.is_some();
        if !precisa_descer {
            continue;
        }
        fila.clear();
        fila.push(entidade);
        while let Some(pai) = fila.pop() {
            for &filho in filhos_q.get(pai).into_iter().flatten() {
                if let Ok((mut aabb, orig)) = aabbs.get_mut(filho) {
                    if expansao > 0.0 || orig.is_some() {
                        ajustar_aabb(&mut commands, filho, &mut aabb, orig, expansao);
                    }
                }
                if filhos_q.contains(filho) {
                    fila.push(filho);
                }
            }
        }
    }
}

fn ajustar_aabb(
    commands: &mut Commands,
    entidade: Entity,
    aabb: &mut Aabb,
    orig: Option<Mut<AabbOriginal>>,
    expansao: f32,
) {
    match orig {
        Some(mut o) => {
            if (o.expansao_aplicada - expansao).abs() > 1e-4 {
                aabb.half_extents = o.meia + Vec3A::splat(expansao);
                o.expansao_aplicada = expansao;
                if expansao <= 0.0 {
                    commands.entity(entidade).remove::<AabbOriginal>();
                }
            }
        }
        None if expansao > 0.0 => {
            let meia = aabb.half_extents;
            aabb.half_extents = meia + Vec3A::splat(expansao);
            commands.entity(entidade).insert(AabbOriginal {
                meia,
                expansao_aplicada: expansao,
            });
        }
        None => {}
    }
}

pub struct LodPlugin;

impl Plugin for LodPlugin {
    fn build(&self, app: &mut App) {
        let suporte = SuporteOcclusionCulling::default();
        app.insert_resource(suporte.clone())
            .add_systems(Update, sincronizar_lod_e_culling)
            .add_systems(
                PostUpdate,
                aplicar_expansao_aabb
                    .after(VisibilitySystems::CalculateBounds)
                    .before(VisibilitySystems::CheckVisibility),
            );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .insert_resource(suporte)
                .add_systems(Render, detectar_suporte_occlusion);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn visibilidade_valida_e_escala_por_fator_lod() {
        let v = ConfigVisibilidade {
            inicio: 0.0,
            inicio_margem: 0.0,
            fim: 80.0,
            fim_margem: 10.0,
            usar_aabb: true,
        };
        assert!(v.conferir().is_ok());
        let r = v.para_bevy(0.5);
        assert_eq!(r.start_margin, 0.0..0.0);
        assert!((r.end_margin.start - 37.5).abs() < 1e-4);
        assert!((r.end_margin.end - 42.5).abs() < 1e-4);
        assert!(r.use_aabb);

        let invalido = ConfigVisibilidade {
            inicio: 50.0,
            fim: 10.0,
            ..default()
        };
        assert!(invalido.conferir().is_err());
    }

    #[test]
    fn lod_gera_faixas_com_crossfade_e_corte_oculto() {
        let lod = ConfigLod {
            niveis: vec![
                NivelDeLod {
                    distancia_maxima: 20.0,
                    margem: 4.0,
                    modelo: String::new(),
                    ocultar: false,
                },
                NivelDeLod {
                    distancia_maxima: 50.0,
                    margem: 6.0,
                    modelo: "modelos/pedra_lod1.glb".into(),
                    ocultar: false,
                },
                NivelDeLod {
                    distancia_maxima: 0.0,
                    margem: 0.0,
                    modelo: String::new(),
                    ocultar: true,
                },
            ],
            usar_aabb: true,
        };
        assert!(lod.conferir().is_ok());
        let faixas = lod.faixas(1.0);
        assert_eq!(faixas.len(), 2);
        assert_eq!(faixas[0].0, 0);
        assert_eq!(faixas[0].1.start_margin, 0.0..0.0);
        assert!((faixas[0].1.end_margin.start - 18.0).abs() < 1e-4);
        assert!((faixas[0].1.end_margin.end - 22.0).abs() < 1e-4);
        assert_eq!(faixas[1].0, 1);
        assert!((faixas[1].1.start_margin.start - 18.0).abs() < 1e-4);
        assert!((faixas[1].1.start_margin.end - 22.0).abs() < 1e-4);
        assert!((faixas[1].1.end_margin.start - 47.0).abs() < 1e-4);
        assert!((faixas[1].1.end_margin.end - 53.0).abs() < 1e-4);
    }

    #[test]
    fn lod_recusa_distancias_decrescentes() {
        let lod = ConfigLod {
            niveis: vec![
                NivelDeLod {
                    distancia_maxima: 50.0,
                    ..default()
                },
                NivelDeLod {
                    distancia_maxima: 20.0,
                    modelo: "modelos/a.glb".into(),
                    ..default()
                },
            ],
            usar_aabb: true,
        };
        assert!(lod.conferir().is_err());
    }
}
