//! Light Probes e Reflection Probes (G21).
//!
//! Integra `LightProbe`, `ParallaxCorrection`, `GeneratedEnvironmentMapLight` e
//! `EnvironmentMapLight` do Bevy 0.20, com captura equiretangular `.hdr` da cena
//! no editor (salva em `assets/sondas/`) e congelamento automático após filtragem na GPU.

use std::sync::atomic::Ordering;

use bevy::{
    light::{GeneratedEnvironmentMapLight, LightProbe, ParallaxCorrection},
    mesh::{Indices, VertexAttributeValues},
    prelude::*,
    render::RenderApp,
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::{NaCena, Tipo, VersaoDosMateriais},
    console::Console,
    projeto::Projeto,
    visual::{CEU, FiltroAmbienteGpu, Fundo, Visual, ceu, luz_do_ceu},
};

/// Sonda local de iluminação indireta e reflexos (anexável a `Visual::sonda`).
///
/// O volume de influência corresponde à caixa unitária `[-0.5..0.5]³` escalada pelo
/// `Transform` do objeto (ex.: escala `(10.0, 6.0, 10.0)` cobre uma sala de 10×6×10 m).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct SondaDeLuz {
    pub ativa: bool,
    /// Intensidade da iluminação difusa e dos reflexos gerados pela sonda (`1.0` = padrão).
    pub intensidade: f32,
    /// Suavização nas bordas da caixa de influência (`0.0..=1.0` por eixo X, Y, Z) para mistura entre probes.
    pub suavizacao_borda: (f32, f32, f32),
    /// Correção de paralaxe para interiores (alinha os reflexos aos limites do volume).
    pub correcao_paralaxe: bool,
    /// Se a luz difusa da sonda também incide sobre superfícies que já possuem lightmap estático.
    pub afeta_lightmap: bool,
    /// Panorama equiretangular `.hdr` ou `.png` (capturado ou manual), relativo a `assets/`.
    /// Quando vazio, gera um cubemap hemisférico a partir de `cor_topo`/`cor_horizonte`/`cor_chao`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cubemap: String,
    /// Cor superior do fallback hemisférico (quando `cubemap` está vazio).
    pub cor_topo: (u8, u8, u8),
    /// Cor do horizonte do fallback hemisférico.
    pub cor_horizonte: (u8, u8, u8),
    /// Cor inferior (chão) do fallback hemisférico.
    pub cor_chao: (u8, u8, u8),
    /// Largura da imagem `.hdr` gerada ao capturar a sonda (128, 256 ou 512).
    pub resolucao_captura: u32,
}

impl Default for SondaDeLuz {
    fn default() -> Self {
        Self {
            ativa: true,
            intensidade: 1.0,
            suavizacao_borda: (0.25, 0.25, 0.25),
            correcao_paralaxe: true,
            afeta_lightmap: false,
            cubemap: String::new(),
            cor_topo: (95, 130, 185),
            cor_horizonte: (165, 175, 185),
            cor_chao: (65, 60, 55),
            resolucao_captura: 256,
        }
    }
}

impl SondaDeLuz {
    pub fn conferir(&self) -> Result<(), String> {
        let faixa = |nome: &str, v: f32, min: f32, max: f32| {
            if v.is_finite() && (min..=max).contains(&v) {
                Ok(())
            } else {
                Err(format!("{nome} precisa ficar entre {min} e {max}"))
            }
        };
        faixa("sonda.intensidade", self.intensidade, 0.0, 100.0)?;
        faixa(
            "sonda.suavizacao_borda.0",
            self.suavizacao_borda.0,
            0.0,
            1.0,
        )?;
        faixa(
            "sonda.suavizacao_borda.1",
            self.suavizacao_borda.1,
            0.0,
            1.0,
        )?;
        faixa(
            "sonda.suavizacao_borda.2",
            self.suavizacao_borda.2,
            0.0,
            1.0,
        )?;
        if !matches!(self.resolucao_captura, 64 | 128 | 256 | 512) {
            return Err("sonda.resolucao_captura precisa ser 64, 128, 256 ou 512".into());
        }
        Ok(())
    }

    fn fundo_efetivo(&self) -> Fundo {
        if !self.cubemap.is_empty() {
            Fundo::Imagem(self.cubemap.clone())
        } else {
            Fundo::Degrade {
                alto: self.cor_topo,
                horizonte: self.cor_horizonte,
                chao: self.cor_chao,
            }
        }
    }
}

/// Recurso para solicitar captura/atualização de cubemap de uma sonda a partir do Inspetor ou MCP.
#[derive(Resource, Default)]
pub struct PedidoDeCapturaSonda {
    pub entidade: Option<Entity>,
}

/// Marca se o processo possui `RenderApp` (falso no `--servidor`).
#[derive(Resource, Clone, Copy, Default)]
struct TemRenderSondas(bool);

/// Entidade filha gerenciada que hospeda `LightProbe` + `EnvironmentMapLight`.
#[derive(Component)]
struct SondaGerenciada {
    fundo_aplicado: Fundo,
    versao_aplicada: u32,
    intensidade_aplicada: f32,
    borda_aplicada: (f32, f32, f32),
    paralaxe_aplicada: bool,
    afeta_lightmap_aplicado: bool,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sincronizar_sondas(
    mut commands: Commands,
    tem_render: Res<TemRenderSondas>,
    projeto: Res<Projeto>,
    versao: Res<VersaoDosMateriais>,
    filtro: Option<Res<FiltroAmbienteGpu>>,
    imagens: Option<ResMut<Assets<Image>>>,
    objetos: Query<(Entity, Option<&Visual>, Option<&Children>, Has<Visibility>), With<NaCena>>,
    mut gerenciadas: Query<(
        Entity,
        &mut SondaGerenciada,
        &mut LightProbe,
        &mut ParallaxCorrection,
        Option<&mut EnvironmentMapLight>,
    )>,
) {
    if !tem_render.0 {
        return;
    }
    let Some(mut imagens) = imagens else {
        return;
    };
    let mut reiniciou_ibl = false;

    for (entidade, visual, filhos, tem_vis) in &objetos {
        let cfg_ativa = visual
            .and_then(|v| v.sonda.as_ref())
            .filter(|s| s.ativa && s.intensidade > 0.0);
        let filho_existente = filhos
            .into_iter()
            .flatten()
            .find(|&&f| gerenciadas.contains(f))
            .copied();

        match (cfg_ativa, filho_existente) {
            (Some(cfg), None) => {
                let fundo = cfg.fundo_efetivo();
                let imagem = match ceu::cubo(&fundo, &projeto) {
                    Ok(img) => imagens.add(img),
                    Err(erro) => {
                        error!("sonda de luz: {erro}");
                        // Fallback seguro para o degradê hemisférico se o arquivo faltar.
                        match ceu::cubo(
                            &Fundo::Degrade {
                                alto: cfg.cor_topo,
                                horizonte: cfg.cor_horizonte,
                                chao: cfg.cor_chao,
                            },
                            &projeto,
                        ) {
                            Ok(img) => imagens.add(img),
                            Err(_) => continue,
                        }
                    }
                };
                let paralaxe = if cfg.correcao_paralaxe {
                    ParallaxCorrection::Auto
                } else {
                    ParallaxCorrection::None
                };
                if !tem_vis {
                    commands.entity(entidade).insert(Visibility::Inherited);
                }
                commands.entity(entidade).with_children(|p| {
                    p.spawn((
                        LightProbe {
                            falloff: Vec3::new(
                                cfg.suavizacao_borda.0.clamp(0.0, 1.0),
                                cfg.suavizacao_borda.1.clamp(0.0, 1.0),
                                cfg.suavizacao_borda.2.clamp(0.0, 1.0),
                            ),
                        },
                        paralaxe,
                        GeneratedEnvironmentMapLight {
                            environment_map: imagem,
                            intensity: CEU * cfg.intensidade,
                            rotation: Quat::IDENTITY,
                            affects_lightmapped_mesh_diffuse: cfg.afeta_lightmap,
                        },
                        Transform::IDENTITY,
                        Visibility::Inherited,
                        SondaGerenciada {
                            fundo_aplicado: fundo,
                            versao_aplicada: versao.0,
                            intensidade_aplicada: cfg.intensidade,
                            borda_aplicada: cfg.suavizacao_borda,
                            paralaxe_aplicada: cfg.correcao_paralaxe,
                            afeta_lightmap_aplicado: cfg.afeta_lightmap,
                        },
                    ));
                });
                reiniciou_ibl = true;
            }
            (Some(cfg), Some(filho)) => {
                let Ok((_, mut estado, mut probe, mut paralaxe, env_opt)) =
                    gerenciadas.get_mut(filho)
                else {
                    continue;
                };
                let fundo = cfg.fundo_efetivo();
                let trocou_mapa = estado.fundo_aplicado != fundo
                    || (!cfg.cubemap.is_empty() && estado.versao_aplicada != versao.0);

                if estado.borda_aplicada != cfg.suavizacao_borda {
                    probe.falloff = Vec3::new(
                        cfg.suavizacao_borda.0.clamp(0.0, 1.0),
                        cfg.suavizacao_borda.1.clamp(0.0, 1.0),
                        cfg.suavizacao_borda.2.clamp(0.0, 1.0),
                    );
                    estado.borda_aplicada = cfg.suavizacao_borda;
                }
                if estado.paralaxe_aplicada != cfg.correcao_paralaxe {
                    *paralaxe = if cfg.correcao_paralaxe {
                        ParallaxCorrection::Auto
                    } else {
                        ParallaxCorrection::None
                    };
                    estado.paralaxe_aplicada = cfg.correcao_paralaxe;
                }

                if trocou_mapa {
                    if let Ok(img) = ceu::cubo(&fundo, &projeto) {
                        let handle = imagens.add(img);
                        commands
                            .entity(filho)
                            .remove::<EnvironmentMapLight>()
                            .insert(GeneratedEnvironmentMapLight {
                                environment_map: handle,
                                intensity: CEU * cfg.intensidade,
                                rotation: Quat::IDENTITY,
                                affects_lightmapped_mesh_diffuse: cfg.afeta_lightmap,
                            });
                        reiniciou_ibl = true;
                    }
                    estado.fundo_aplicado = fundo;
                    estado.versao_aplicada = versao.0;
                    estado.intensidade_aplicada = cfg.intensidade;
                    estado.afeta_lightmap_aplicado = cfg.afeta_lightmap;
                } else if (estado.intensidade_aplicada - cfg.intensidade).abs() > 1e-4
                    || estado.afeta_lightmap_aplicado != cfg.afeta_lightmap
                {
                    if let Some(mut env) = env_opt {
                        env.intensity = CEU * cfg.intensidade;
                        env.affects_lightmapped_mesh_diffuse = cfg.afeta_lightmap;
                    }
                    estado.intensidade_aplicada = cfg.intensidade;
                    estado.afeta_lightmap_aplicado = cfg.afeta_lightmap;
                }
            }
            (None, Some(filho)) => {
                commands.entity(filho).despawn();
            }
            (None, None) => {}
        }
    }

    if reiniciou_ibl && let Some(filtro) = filtro {
        filtro.quadros_prontos.store(0, Ordering::Release);
    }
}

// ============================================================================
// Captura (baking) de panorama equiretangular `.hdr` da cena na posição da sonda
// ============================================================================

struct TrianguloCena {
    a: Vec3,
    e1: Vec3,
    e2: Vec3,
    normal: Vec3,
    albedo: Vec3,
    emissao: Vec3,
}

struct ObjetoCena {
    min: Vec3,
    max: Vec3,
    tris: Vec<TrianguloCena>,
}

enum LuzCena {
    Sol {
        dir_para_sol: Vec3,
        cor_lux: Vec3,
    },
    Pontual {
        pos: Vec3,
        cor_lumens: Vec3,
        alcance: f32,
    },
    Holofote {
        pos: Vec3,
        dir_luz: Vec3,
        cor_lumens: Vec3,
        alcance: f32,
        cos_ext: f32,
        cos_int: f32,
    },
}

fn intersecao_aabb(origem: Vec3, inv_dir: Vec3, min: Vec3, max: Vec3, t_max: f32) -> bool {
    let t1 = (min - origem) * inv_dir;
    let t2 = (max - origem) * inv_dir;
    let tmin = t1.min(t2).max_element().max(0.001);
    let tmax = t1.max(t2).min_element().min(t_max);
    tmax >= tmin
}

/// Interseção raio-triângulo (Möller–Trumbore).
fn intersecao_tri(origem: Vec3, dir: Vec3, tri: &TrianguloCena, t_max: f32) -> Option<f32> {
    let p = dir.cross(tri.e2);
    let det = tri.e1.dot(p);
    if det.abs() < 1e-7 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tv = origem - tri.a;
    let u = tv.dot(p) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = tv.cross(tri.e1);
    let v = dir.dot(q) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = tri.e2.dot(q) * inv_det;
    (t > 0.002 && t < t_max).then_some(t)
}

fn lancar_raio<'a>(
    origem: Vec3,
    dir: Vec3,
    t_max: f32,
    objetos: &'a [ObjetoCena],
) -> Option<(f32, &'a TrianguloCena)> {
    let inv_dir = Vec3::new(
        if dir.x.abs() > 1e-8 { 1.0 / dir.x } else { 1e8 },
        if dir.y.abs() > 1e-8 { 1.0 / dir.y } else { 1e8 },
        if dir.z.abs() > 1e-8 { 1.0 / dir.z } else { 1e8 },
    );
    let mut melhor_t = t_max;
    let mut melhor_tri = None;
    for obj in objetos {
        if !intersecao_aabb(origem, inv_dir, obj.min, obj.max, melhor_t) {
            continue;
        }
        for tri in &obj.tris {
            if let Some(t) = intersecao_tri(origem, dir, tri, melhor_t) {
                melhor_t = t;
                melhor_tri = Some(tri);
            }
        }
    }
    melhor_tri.map(|tri| (melhor_t, tri))
}

fn direcao_equiretangular(u: f32, v: f32) -> Vec3 {
    // Inverso exato de `ceu::do_panorama`: u=0.5 aponta para -Z, v=0 para +Y.
    let phi = (u - 0.5) * std::f32::consts::TAU;
    let theta = v.clamp(0.0, 1.0) * std::f32::consts::PI;
    let sin_t = theta.sin();
    Vec3::new(sin_t * phi.sin(), theta.cos(), -sin_t * phi.cos()).normalize()
}

fn nome_arquivo_sonda(nome: &str) -> String {
    let limpo: String = nome
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let limpo = limpo.trim_matches('_');
    if limpo.is_empty() {
        "sonda".into()
    } else {
        limpo.into()
    }
}

fn extrair_triangulos(
    malha: &Mesh,
    matriz: Mat4,
    albedo: Vec3,
    emissao: Vec3,
) -> Option<ObjetoCena> {
    let Some(VertexAttributeValues::Float32x3(posicoes)) =
        malha.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return None;
    };
    let indices: Vec<usize> = match malha.indices() {
        Some(Indices::U16(v)) => v.iter().map(|&i| i as usize).collect(),
        Some(Indices::U32(v)) => v.iter().map(|&i| i as usize).collect(),
        None => (0..posicoes.len()).collect(),
    };
    let mut tris = Vec::with_capacity(indices.len() / 3);
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for tri in indices.chunks_exact(3) {
        let (Some(&pa), Some(&pb), Some(&pc)) = (
            posicoes.get(tri[0]),
            posicoes.get(tri[1]),
            posicoes.get(tri[2]),
        ) else {
            continue;
        };
        let a = matriz.transform_point3(Vec3::from(pa));
        let b = matriz.transform_point3(Vec3::from(pb));
        let c = matriz.transform_point3(Vec3::from(pc));
        let e1 = b - a;
        let e2 = c - a;
        let normal = e1.cross(e2).normalize_or_zero();
        if normal.length_squared() < 1e-6 {
            continue;
        }
        min = min.min(a).min(b).min(c);
        max = max.max(a).max(b).max(c);
        tris.push(TrianguloCena {
            a,
            e1,
            e2,
            normal,
            albedo,
            emissao,
        });
    }
    if tris.is_empty() {
        None
    } else {
        Some(ObjetoCena { min, max, tris })
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn processar_captura_sonda(
    mut pedido: ResMut<PedidoDeCapturaSonda>,
    projeto: Res<Projeto>,
    mut versao: ResMut<VersaoDosMateriais>,
    mut console: Option<ResMut<Console>>,
    malhas: Option<Res<Assets<Mesh>>>,
    materiais: Option<Res<Assets<StandardMaterial>>>,
    mut objetos_vis: Query<
        (Entity, &Name, &Tipo, &GlobalTransform, Option<&mut Visual>),
        With<NaCena>,
    >,
    luzes_q: Query<
        (
            &GlobalTransform,
            Option<&DirectionalLight>,
            Option<&PointLight>,
            Option<&SpotLight>,
        ),
        With<NaCena>,
    >,
    geometria_q: Query<
        (
            &GlobalTransform,
            &Mesh3d,
            Option<&MeshMaterial3d<StandardMaterial>>,
        ),
        Without<bevy::mesh::skinning::SkinnedMesh>,
    >,
) {
    let Some(ent_alvo) = pedido.entidade.take() else {
        return;
    };
    let (Some(malhas), Some(materiais)) = (malhas, materiais) else {
        return;
    };
    // 1. Coleta o céu/ambiente da câmera principal antes de pegar `&mut Visual` da sonda.
    let vis_cam = objetos_vis
        .iter()
        .find(|(_, _, t, ..)| **t == Tipo::Camera)
        .and_then(|(_, _, _, _, v)| v.cloned());
    let Ok((_, nome, _, gt_sonda, Some(mut visual_sonda))) = objetos_vis.get_mut(ent_alvo) else {
        return;
    };
    let Some(sonda) = visual_sonda.sonda.as_mut() else {
        return;
    };

    let origem = gt_sonda.translation();
    let largura = sonda.resolucao_captura.clamp(64, 512) as usize;
    let altura = (largura / 2).max(32);

    let ceu_fn = luz_do_ceu(vis_cam.as_ref(), &projeto)
        .unwrap_or_else(|_| Box::new(|_| Vec3::splat(CEU * 0.15)));

    // 2. Coleta luzes da cena.
    let mut luzes = Vec::new();
    for (gt, sol, pontual, holofote) in &luzes_q {
        let (_, rot, pos) = gt.to_scale_rotation_translation();
        if let Some(s) = sol
            && s.illuminance > 0.0
        {
            let c = s.color.to_linear();
            luzes.push(LuzCena::Sol {
                dir_para_sol: (rot * Vec3::Z).normalize_or_zero(),
                cor_lux: Vec3::new(c.red, c.green, c.blue) * s.illuminance,
            });
        }
        if let Some(p) = pontual
            && p.intensity > 0.0
        {
            let c = p.color.to_linear();
            luzes.push(LuzCena::Pontual {
                pos,
                cor_lumens: Vec3::new(c.red, c.green, c.blue) * p.intensity,
                alcance: p.range.max(0.1),
            });
        }
        if let Some(h) = holofote
            && h.intensity > 0.0
        {
            let c = h.color.to_linear();
            luzes.push(LuzCena::Holofote {
                pos,
                dir_luz: (rot * -Vec3::Z).normalize_or_zero(),
                cor_lumens: Vec3::new(c.red, c.green, c.blue) * h.intensity,
                alcance: h.range.max(0.1),
                cos_ext: h.outer_angle.cos(),
                cos_int: h.inner_angle.cos(),
            });
        }
    }

    // 3. Coleta malhas estáticas da cena (exclui personagens com skinning).
    let mut objetos = Vec::new();
    for (gt, mesh3d, mat_opt) in &geometria_q {
        let Some(malha) = malhas.get(&mesh3d.0) else {
            continue;
        };
        let (albedo, emissao) = mat_opt
            .and_then(|m| materiais.get(&m.0))
            .map(|m| {
                let c = m.base_color.to_linear();
                let e = m.emissive;
                (
                    Vec3::new(c.red, c.green, c.blue),
                    Vec3::new(e.red, e.green, e.blue),
                )
            })
            .unwrap_or((Vec3::splat(0.5), Vec3::ZERO));
        if let Some(obj) = extrair_triangulos(malha, gt.to_matrix(), albedo, emissao) {
            objetos.push(obj);
        }
    }

    // 4. Traça raios equiretangulares e gera o `.hdr` linear.
    let mut pixels = Vec::with_capacity(largura * altura);
    let escala_radiancia = 1.0 / CEU;
    for py in 0..altura {
        let v = (py as f32 + 0.5) / altura as f32;
        for px in 0..largura {
            let u = (px as f32 + 0.5) / largura as f32;
            let dir = direcao_equiretangular(u, v);
            let cor_lin = if let Some((t, tri)) = lancar_raio(origem, dir, 500.0, &objetos) {
                let ponto = origem + dir * t;
                let mut n = tri.normal;
                if n.dot(-dir) < 0.0 {
                    n = -n;
                }
                // Iluminação indireta aproximada pelo céu na direção da normal.
                let mut rad = tri.emissao + tri.albedo * ceu_fn(n) * (escala_radiancia * 0.45);
                for luz in &luzes {
                    match *luz {
                        LuzCena::Sol {
                            dir_para_sol,
                            cor_lux,
                        } => {
                            let ndl = n.dot(dir_para_sol).max(0.0);
                            if ndl > 0.0
                                && lancar_raio(ponto + n * 0.01, dir_para_sol, 200.0, &objetos)
                                    .is_none()
                            {
                                rad += tri.albedo
                                    * cor_lux
                                    * (ndl / std::f32::consts::PI * escala_radiancia);
                            }
                        }
                        LuzCena::Pontual {
                            pos,
                            cor_lumens,
                            alcance,
                        } => {
                            let delta = pos - ponto;
                            let dist2 = delta.length_squared();
                            let dist = dist2.sqrt();
                            if dist < alcance && dist > 1e-4 {
                                let ldir = delta / dist;
                                let ndl = n.dot(ldir).max(0.0);
                                if ndl > 0.0
                                    && lancar_raio(ponto + n * 0.01, ldir, dist - 0.02, &objetos)
                                        .is_none()
                                {
                                    let q = (dist / alcance).powi(4);
                                    let janela = (1.0 - q).max(0.0).powi(2);
                                    let aten =
                                        janela / (4.0 * std::f32::consts::PI * dist2.max(0.05));
                                    rad +=
                                        tri.albedo * cor_lumens * (ndl * aten * escala_radiancia);
                                }
                            }
                        }
                        LuzCena::Holofote {
                            pos,
                            dir_luz,
                            cor_lumens,
                            alcance,
                            cos_ext,
                            cos_int,
                        } => {
                            let delta = pos - ponto;
                            let dist2 = delta.length_squared();
                            let dist = dist2.sqrt();
                            if dist < alcance && dist > 1e-4 {
                                let ldir = delta / dist;
                                let ndl = n.dot(ldir).max(0.0);
                                let cos_ang = (-ldir).dot(dir_luz);
                                if ndl > 0.0 && cos_ang > cos_ext {
                                    let cone = ((cos_ang - cos_ext)
                                        / (cos_int - cos_ext).max(1e-4))
                                    .clamp(0.0, 1.0);
                                    if lancar_raio(ponto + n * 0.01, ldir, dist - 0.02, &objetos)
                                        .is_none()
                                    {
                                        let q = (dist / alcance).powi(4);
                                        let janela = (1.0 - q).max(0.0).powi(2);
                                        let aten =
                                            janela / (4.0 * std::f32::consts::PI * dist2.max(0.05));
                                        rad += tri.albedo
                                            * cor_lumens
                                            * (ndl * aten * cone * cone * escala_radiancia);
                                    }
                                }
                            }
                        }
                    }
                }
                rad
            } else {
                ceu_fn(dir) * escala_radiancia
            };
            pixels.push(image::Rgb([
                cor_lin.x.clamp(0.0, 1000.0),
                cor_lin.y.clamp(0.0, 1000.0),
                cor_lin.z.clamp(0.0, 1000.0),
            ]));
        }
    }

    let mut bytes = Vec::new();
    if let Err(e) = image::codecs::hdr::HdrEncoder::new(&mut bytes).encode(&pixels, largura, altura)
    {
        if let Some(c) = console.as_deref_mut() {
            c.escrever(format!("Erro ao codificar sonda: {e}"));
        }
        return;
    }
    let arquivo_rel = format!("sondas/{}.hdr", nome_arquivo_sonda(nome.as_str()));
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let gravado = {
        let destino = projeto.raiz.join(&arquivo_rel);
        let res = destino
            .parent()
            .map(std::fs::create_dir_all)
            .transpose()
            .and_then(|_| std::fs::write(&destino, &bytes))
            .map_err(|e| e.to_string());
        if res.is_ok() {
            crate::vigia::anotar(&destino);
        }
        res
    };
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    let gravado: Result<(), String> =
        Err("captura de sonda disponível apenas no editor desktop".into());

    match gravado {
        Ok(()) => {
            sonda.cubemap = arquivo_rel.clone();
            versao.0 += 1;
            if let Some(c) = console.as_deref_mut() {
                c.escrever(format!(
                    "Sonda '{}' capturada em {arquivo_rel} ({largura}×{altura})",
                    nome.as_str()
                ));
            }
        }
        Err(erro) => {
            if let Some(c) = console.as_deref_mut() {
                c.escrever(format!("Erro ao gravar sonda: {erro}"));
            }
        }
    }
}

pub struct SondasPlugin;

impl Plugin for SondasPlugin {
    fn build(&self, app: &mut App) {
        let tem_render = app.get_sub_app(RenderApp).is_some();
        app.insert_resource(TemRenderSondas(tem_render))
            .init_resource::<PedidoDeCapturaSonda>()
            .add_systems(
                Update,
                (processar_captura_sonda, sincronizar_sondas).chain(),
            );
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sonda_valida_faixas_e_serializa_ron() {
        let s = SondaDeLuz::default();
        assert!(s.conferir().is_ok());
        let texto = ron::to_string(&s).unwrap();
        let lida: SondaDeLuz = ron::from_str(&texto).unwrap();
        assert_eq!(lida, s);

        let invalida = SondaDeLuz {
            resolucao_captura: 100,
            ..default()
        };
        assert!(invalida.conferir().is_err());
    }

    #[test]
    fn direcao_equiretangular_alinha_com_convencao_do_ceu() {
        // Centro (0.5, 0.5) -> -Z
        let frente = direcao_equiretangular(0.5, 0.5);
        assert!((frente - Vec3::NEG_Z).length() < 1e-4);
        // Topo (0.5, 0.0) -> +Y
        let topo = direcao_equiretangular(0.5, 0.0);
        assert!((topo - Vec3::Y).length() < 1e-4);
    }

    #[test]
    fn raio_atinge_triangulo_frontal() {
        let tri = TrianguloCena {
            a: Vec3::new(-1.0, -1.0, -5.0),
            e1: Vec3::new(2.0, 0.0, 0.0),
            e2: Vec3::new(0.0, 2.0, 0.0),
            normal: Vec3::Z,
            albedo: Vec3::ONE,
            emissao: Vec3::ZERO,
        };
        let t = intersecao_tri(Vec3::ZERO, Vec3::NEG_Z, &tri, 100.0);
        assert!((t.unwrap() - 5.0).abs() < 1e-4);
        assert!(intersecao_tri(Vec3::ZERO, Vec3::Z, &tri, 100.0).is_none());
    }
}
