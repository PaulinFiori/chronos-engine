//! Neblina avançada: neblina por altura analítica (custo O(1)), volumes locais
//! de neblina (caixa ou esfera, com bordas suaves, ruído 3D e movimento) e
//! integração opcional com iluminação volumétrica nativa do Bevy (`VolumetricFog`,
//! `VolumetricLight` e `FogVolume`), desligada por padrão.

use bevy::{
    asset::uuid::Uuid,
    core_pipeline::{
        FullscreenShader,
        prepass::ViewPrepassTextures,
        schedule::{Core3d, Core3dSystems},
        tonemapping::tonemapping,
    },
    prelude::*,
    render::{
        GpuResourceAppExt, Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_resource::{
            BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
            CachedRenderPipelineId, ColorTargetState, ColorWrites, DynamicUniformBuffer, Extent3d,
            FilterMode, FragmentState, MipmapFilterMode, Operations, PipelineCache,
            RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, Sampler,
            SamplerBindingType, SamplerDescriptor, ShaderStages, ShaderType,
            SpecializedRenderPipeline, SpecializedRenderPipelines, TextureAspect,
            TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType, TextureUsages,
            TextureView, TextureViewDescriptor,
            binding_types::{sampler, texture_2d, texture_depth_2d, uniform_buffer},
        },
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        view::{ExtractedView, ViewTarget},
    },
    shader::Shader,
};
use serde::{Deserialize, Serialize};

pub const MAX_VOLUMES_NEBLINA: usize = 16;
const ID_SHADER_NEBLINA: Uuid = Uuid::from_u128(0xC4_80_08_00_00_00_00_01_u128);

/// Neblina exponencial por altura (névoa próxima ao chão, pântanos, criptas).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct NeblinaPorAltura {
    pub ligada: bool,
    /// Altura mundial (Y em metros) a partir da qual a neblina começa a rarear.
    pub altura_inicial: f32,
    /// Quão rápido a densidade cai acima de `altura_inicial`.
    pub decaimento_vertical: f32,
    /// Densidade base da neblina por altura.
    pub densidade: f32,
    pub cor: (u8, u8, u8),
    /// Quanto a neblina por altura tinge o céu próximo ao horizonte (0.0 a 1.0).
    pub influencia_ceu: f32,
    /// Quanto a luz direcional (Sol) ilumina a neblina (0.0 a 1.0).
    pub influencia_sol: f32,
    pub cor_do_sol: (u8, u8, u8),
}

impl Default for NeblinaPorAltura {
    fn default() -> Self {
        Self {
            ligada: true,
            altura_inicial: 0.0,
            decaimento_vertical: 0.35,
            densidade: 0.04,
            cor: (155, 175, 195),
            influencia_ceu: 0.35,
            influencia_sol: 0.4,
            cor_do_sol: (255, 225, 180),
        }
    }
}

impl NeblinaPorAltura {
    pub fn conferir(&self) -> Result<(), String> {
        let ok = |nome: &str, v: f32, min: f32, max: f32| {
            if v.is_finite() && (min..=max).contains(&v) {
                Ok(())
            } else {
                Err(format!(
                    "neblina.altura.{nome} precisa ficar entre {min} e {max}"
                ))
            }
        };
        ok("altura_inicial", self.altura_inicial, -10_000.0, 10_000.0)?;
        ok("decaimento_vertical", self.decaimento_vertical, 0.001, 50.0)?;
        ok("densidade", self.densidade, 0.0, 10.0)?;
        ok("influencia_ceu", self.influencia_ceu, 0.0, 1.0)?;
        ok("influencia_sol", self.influencia_sol, 0.0, 1.0)?;
        Ok(())
    }
}

/// Forma geométrica de um volume local de neblina.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FormaDoVolumeDeNeblina {
    #[default]
    Caixa,
    Esfera,
}

impl FormaDoVolumeDeNeblina {
    pub const TODAS: [Self; 2] = [Self::Caixa, Self::Esfera];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Caixa => "Caixa",
            Self::Esfera => "Esfera",
        }
    }
}

/// Volume local de neblina anexável a qualquer objeto (`Visual::volume_de_neblina`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct VolumeDeNeblina {
    pub ativo: bool,
    pub forma: FormaDoVolumeDeNeblina,
    pub cor: (u8, u8, u8),
    pub densidade: f32,
    /// Transição suave das bordas do volume (0.0 a 1.0).
    pub borda_suave: f32,
    /// Escala espacial do ruído 3D (0 = uniforme).
    pub ruido_escala: f32,
    /// Intensidade do ruído 3D (0.0 a 1.0).
    pub ruido_intensidade: f32,
    /// Velocidade de deslocamento da névoa (m/s).
    pub velocidade: (f32, f32, f32),
    /// Parâmetros para quando a iluminação volumétrica nativa do Bevy estiver ativa.
    pub absorcao: f32,
    pub dispersao: f32,
    pub assimetria: f32,
}

impl Default for VolumeDeNeblina {
    fn default() -> Self {
        Self {
            ativo: true,
            forma: FormaDoVolumeDeNeblina::Caixa,
            cor: (165, 180, 195),
            densidade: 0.12,
            borda_suave: 0.35,
            ruido_escala: 0.35,
            ruido_intensidade: 0.4,
            velocidade: (0.15, 0.02, 0.08),
            absorcao: 0.3,
            dispersao: 0.3,
            assimetria: 0.8,
        }
    }
}

impl VolumeDeNeblina {
    pub fn conferir(&self) -> Result<(), String> {
        let ok = |nome: &str, v: f32, min: f32, max: f32| {
            if v.is_finite() && (min..=max).contains(&v) {
                Ok(())
            } else {
                Err(format!(
                    "volume_de_neblina.{nome} precisa ficar entre {min} e {max}"
                ))
            }
        };
        ok("densidade", self.densidade, 0.0, 20.0)?;
        ok("borda_suave", self.borda_suave, 0.0, 1.0)?;
        ok("ruido_escala", self.ruido_escala, 0.0, 50.0)?;
        ok("ruido_intensidade", self.ruido_intensidade, 0.0, 1.0)?;
        ok("absorcao", self.absorcao, 0.0, 5.0)?;
        ok("dispersao", self.dispersao, 0.0, 5.0)?;
        ok("assimetria", self.assimetria, -0.99, 0.99)?;
        Ok(())
    }
}

/// Iluminação volumétrica nativa do Bevy (`VolumetricFog` + `VolumetricLight` + `FogVolume`).
/// Permanece desligada por padrão por ter custo maior em GPU.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct NeblinaVolumetrica {
    pub ligada: bool,
    /// Passos de raymarching (16 = Baixa, 32 = Média, 64 = Alta, 96 = Ultra).
    pub passos: u32,
    pub jitter: f32,
    pub ambiente_cor: (u8, u8, u8),
    pub ambiente_intensidade: f32,
}

impl Default for NeblinaVolumetrica {
    fn default() -> Self {
        Self {
            ligada: false,
            passos: 32,
            jitter: 0.5,
            ambiente_cor: (180, 195, 215),
            ambiente_intensidade: 0.1,
        }
    }
}

impl NeblinaVolumetrica {
    pub fn conferir(&self) -> Result<(), String> {
        if !(8..=128).contains(&self.passos) {
            return Err("neblina.volumetrica.passos precisa ficar entre 8 e 128".into());
        }
        if !self.jitter.is_finite() || !(0.0..=5.0).contains(&self.jitter) {
            return Err("neblina.volumetrica.jitter precisa ficar entre 0 e 5".into());
        }
        if !self.ambiente_intensidade.is_finite()
            || !(0.0..=10.0).contains(&self.ambiente_intensidade)
        {
            return Err(
                "neblina.volumetrica.ambiente_intensidade precisa ficar entre 0 e 10".into(),
            );
        }
        Ok(())
    }
}

/// Dados compactos de um volume local enviados ao shader de neblina avançada.
#[derive(ShaderType, Debug, Clone, Copy, Default)]
pub struct VolumeGpu {
    pub inv_mundo: Mat4,
    /// `xyz`: cor linear, `w`: densidade.
    pub cor_densidade: Vec4,
    /// `x`: forma (0 = caixa, 1 = esfera), `y`: borda_suave, `z`: ruido_escala, `w`: ruido_intensidade.
    pub ajuste: Vec4,
    /// `xyz`: velocidade, `w`: reservado.
    pub velocidade: Vec4,
}

#[derive(ShaderType, Debug, Clone, Copy)]
pub struct UniformNeblinaAvancada {
    pub mundo_de_clip: Mat4,
    /// `xyz`: posição da câmera, `w`: tempo.
    pub camera_tempo: Vec4,
    /// `x`: altura_ligada (0/1), `y`: altura_inicial, `z`: decaimento_vertical, `w`: densidade.
    pub altura_cfg: Vec4,
    /// `xyz`: cor linear da neblina por altura, `w`: influencia_ceu.
    pub altura_cor: Vec4,
    /// `xyz`: direção para o Sol (unitária), `w`: influencia_sol.
    pub sol_dir: Vec4,
    /// `xyz`: cor linear do brilho solar, `w`: quantidade de volumes ativos (f32).
    pub sol_cor_contagem: Vec4,
    pub volumes: [VolumeGpu; MAX_VOLUMES_NEBLINA],
}

/// Componente extraído para o `RenderApp` nas câmeras que usam neblina por altura ou volumes.
#[derive(Component, Clone, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct NeblinaAvancadaAtiva {
    pub altura: Option<NeblinaPorAltura>,
    pub sol_dir: Vec3,
    pub tempo: f32,
    pub volumes: Vec<VolumeGpu>,
}

const SHADER_NEBLINA_WGSL: &str = r#"
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct VolumeGpu {
    inv_mundo: mat4x4<f32>,
    cor_densidade: vec4<f32>,
    ajuste: vec4<f32>,
    velocidade: vec4<f32>,
}

struct UniformNeblina {
    mundo_de_clip: mat4x4<f32>,
    camera_tempo: vec4<f32>,
    altura_cfg: vec4<f32>,
    altura_cor: vec4<f32>,
    sol_dir: vec4<f32>,
    sol_cor_contagem: vec4<f32>,
    volumes: array<VolumeGpu, 16>,
}

@group(0) @binding(0) var cena_tex: texture_2d<f32>;
@group(0) @binding(1) var cena_samp: sampler;
@group(0) @binding(2) var depth_tex: texture_depth_2d;
@group(0) @binding(3) var<uniform> u: UniformNeblina;

fn hash3(p: vec3<f32>) -> f32 {
    let h = dot(p, vec3<f32>(127.1, 311.7, 74.7));
    return fract(sin(h) * 43758.5453123);
}

fn ruido3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let n000 = hash3(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = hash3(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash3(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash3(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash3(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash3(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash3(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash3(i + vec3<f32>(1.0, 1.0, 1.0));
    let nx00 = mix(n000, n100, s.x);
    let nx10 = mix(n010, n110, s.x);
    let nx01 = mix(n001, n101, s.x);
    let nx11 = mix(n011, n111, s.x);
    return mix(mix(nx00, nx10, s.y), mix(nx01, nx11, s.y), s.z);
}

fn intersecao_caixa(ro: vec3<f32>, rd: vec3<f32>) -> vec2<f32> {
    let inv = vec3<f32>(1.0) / select(rd, vec3<f32>(1e-6), abs(rd) < vec3<f32>(1e-6));
    let t0 = (vec3<f32>(-0.5) - ro) * inv;
    let t1 = (vec3<f32>(0.5) - ro) * inv;
    let tmin = min(t0, t1);
    let tmax = max(t0, t1);
    return vec2<f32>(max(max(tmin.x, tmin.y), tmin.z), min(min(tmax.x, tmax.y), tmax.z));
}

fn intersecao_esfera(ro: vec3<f32>, rd: vec3<f32>) -> vec2<f32> {
    let a = dot(rd, rd);
    let b = dot(ro, rd);
    let c = dot(ro, ro) - 0.25;
    let disc = b * b - a * c;
    if disc <= 0.0 {
        return vec2<f32>(1.0, -1.0);
    }
    let s = sqrt(disc);
    return vec2<f32>((-b - s) / max(a, 1e-6), (-b + s) / max(a, 1e-6));
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let base = textureSample(cena_tex, cena_samp, in.uv);
    let dim = vec2<f32>(textureDimensions(depth_tex));
    let px = vec2<i32>(clamp(in.uv * dim, vec2<f32>(0.0), max(dim - vec2<f32>(1.0), vec2<f32>(0.0))));
    let depth = textureLoad(depth_tex, px, 0);

    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let eh_ceu = depth <= 1e-6;
    let z_clip = select(depth, 0.001, eh_ceu);
    let p_h = u.mundo_de_clip * vec4<f32>(ndc, z_clip, 1.0);
    let inv_w = select(1.0 / p_h.w, 1.0, abs(p_h.w) < 1e-5);
    let world_pos = p_h.xyz * inv_w;

    let cam = u.camera_tempo.xyz;
    let tempo = u.camera_tempo.w;
    let delta = world_pos - cam;
    let dist_raw = length(delta);
    let dist = clamp(select(dist_raw, 200.0, eh_ceu), 0.0, 500.0);
    let dir = select(delta / max(dist_raw, 1e-5), vec3<f32>(0.0, 0.0, -1.0), dist_raw < 1e-5);

    var cor = base.rgb;

    // 1. Neblina por altura analítica (Inigo Quilez), protegida contra 0/0 e overflow de exp().
    if u.altura_cfg.x > 0.5 && u.altura_cfg.w > 0.0 {
        let h0 = u.altura_cfg.y;
        let k = clamp(u.altura_cfg.z, 0.001, 20.0);
        let dens = clamp(u.altura_cfg.w, 0.0, 5.0);
        let y_cam = clamp(cam.y - h0, -30.0, 30.0);
        let dy = dir.y;
        var fator: f32 = 0.0;
        if eh_ceu {
            let horizonte = pow(clamp(1.0 - max(dy, 0.0), 1e-4, 1.0), 2.5);
            fator = clamp(horizonte * u.altura_cor.w * (1.0 - exp(-dens * 40.0)), 0.0, 1.0);
        } else {
            let termo_y = clamp(k * dist * dy, -20.0, 20.0);
            var integral: f32 = 1.0;
            if abs(termo_y) > 1e-3 {
                integral = (1.0 - exp(-termo_y)) / termo_y;
            }
            let quantidade = clamp(dens * dist * exp(-k * y_cam) * integral, 0.0, 50.0);
            fator = clamp(1.0 - exp(-quantidade), 0.0, 1.0);
        }
        let s_len = length(u.sol_dir.xyz);
        let s_dir = select(u.sol_dir.xyz / max(s_len, 1e-5), vec3<f32>(0.0, 1.0, 0.0), s_len < 1e-5);
        let sol_cos = clamp(dot(dir, s_dir), 1e-4, 1.0);
        let brilho_sol = pow(sol_cos, 12.0) * u.sol_dir.w;
        let cor_neb = mix(u.altura_cor.rgb, u.sol_cor_contagem.rgb, clamp(brilho_sol, 0.0, 1.0));
        cor = mix(cor, cor_neb, fator);
    }

    // 2. Volumes locais de neblina (caixa ou esfera, com bordas suaves e ruído animado).
    let n_vols = min(i32(u.sol_cor_contagem.w + 0.5), 16);
    for (var i = 0; i < n_vols; i = i + 1) {
        let vol = u.volumes[i];
        let ro_l = (vol.inv_mundo * vec4<f32>(cam, 1.0)).xyz;
        let rd_l = (vol.inv_mundo * vec4<f32>(dir, 0.0)).xyz;
        let hit = select(intersecao_caixa(ro_l, rd_l), intersecao_esfera(ro_l, rd_l), vol.ajuste.x > 0.5);
        let t_ini = max(hit.x, 0.0);
        let t_fim = min(hit.y, dist);
        if t_fim > t_ini {
            let trecho = t_fim - t_ini;
            let t_mid = 0.5 * (t_ini + t_fim);
            let p_mid_l = ro_l + rd_l * t_mid;
            let borda = max(vol.ajuste.y, 0.01);
            var dist_centro: f32 = 0.0;
            if vol.ajuste.x > 0.5 {
                dist_centro = length(p_mid_l) * 2.0;
            } else {
                dist_centro = max(max(abs(p_mid_l.x), abs(p_mid_l.y)), abs(p_mid_l.z)) * 2.0;
            }
            let mask_borda = clamp((1.0 - dist_centro) / borda, 0.0, 1.0);
            var mod_ruido = 1.0;
            if vol.ajuste.z > 0.001 && vol.ajuste.w > 0.001 {
                let p_w = cam + dir * t_mid - vol.velocidade.xyz * tempo;
                let r = ruido3(p_w * vol.ajuste.z);
                mod_ruido = mix(1.0, 0.35 + 1.3 * r, vol.ajuste.w);
            }
            let dens_local = vol.cor_densidade.w * mask_borda * mod_ruido;
            let f_vol = clamp(1.0 - exp(-trecho * max(dens_local, 0.0)), 0.0, 1.0);
            cor = mix(cor, vol.cor_densidade.rgb, f_vol);
        }
    }

    return vec4<f32>(cor, base.a);
}
"#;

#[derive(Resource)]
struct PipelineNeblina {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    fullscreen: FullscreenShader,
    depth_fallback: TextureView,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ChaveNeblina {
    formato: TextureFormat,
}

impl SpecializedRenderPipeline for PipelineNeblina {
    type Key = ChaveNeblina;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("chronos_neblina_avancada".into()),
            layout: vec![self.layout.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: Handle::Uuid(ID_SHADER_NEBLINA, default()),
                targets: vec![Some(ColorTargetState {
                    format: key.formato,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        }
    }
}

#[derive(Resource, Default)]
struct BuffersNeblina(DynamicUniformBuffer<UniformNeblinaAvancada>);

#[derive(Component)]
struct PreparadaNeblina {
    pipeline: CachedRenderPipelineId,
    offset: u32,
}

fn iniciar_pipeline_neblina(
    mut commands: Commands,
    device: Res<RenderDevice>,
    fullscreen: Res<FullscreenShader>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "chronos_neblina_bg_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                texture_depth_2d(),
                uniform_buffer::<UniformNeblinaAvancada>(true),
            ),
        ),
    );
    let sampler = device.create_sampler(&SamplerDescriptor {
        min_filter: FilterMode::Linear,
        mag_filter: FilterMode::Linear,
        mipmap_filter: MipmapFilterMode::Linear,
        ..default()
    });
    let depth_tex = device.create_texture(&TextureDescriptor {
        label: Some("chronos_neblina_depth_fallback"),
        size: Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Depth32Float,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_fallback = depth_tex.create_view(&TextureViewDescriptor {
        aspect: TextureAspect::DepthOnly,
        ..default()
    });
    commands.insert_resource(PipelineNeblina {
        layout,
        sampler,
        fullscreen: fullscreen.clone(),
        depth_fallback,
    });
}

fn cor_lin((r, g, b): (u8, u8, u8)) -> Vec3 {
    let c = Color::srgb_u8(r, g, b).to_linear();
    Vec3::new(c.red, c.green, c.blue)
}

fn preparar_neblina(
    mut commands: Commands,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    cache: Res<PipelineCache>,
    mut pipelines: ResMut<SpecializedRenderPipelines<PipelineNeblina>>,
    base: Res<PipelineNeblina>,
    mut buffers: ResMut<BuffersNeblina>,
    views: Query<(
        Entity,
        &ExtractedView,
        &ViewTarget,
        &NeblinaAvancadaAtiva,
        Has<PreparadaNeblina>,
    )>,
    sem_neblina: Query<Entity, (With<PreparadaNeblina>, Without<NeblinaAvancadaAtiva>)>,
) {
    // Como no pós-processamento: sem a neblina, o preparado guardaria o formato
    // antigo da câmera.
    for ent in &sem_neblina {
        commands.entity(ent).remove::<PreparadaNeblina>();
    }
    buffers.0.clear();
    for (ent, view, target, neb, tem_prep) in &views {
        let ativa_alt = neb
            .altura
            .as_ref()
            .is_some_and(|a| a.ligada && a.densidade > 0.0);
        if !ativa_alt && neb.volumes.is_empty() {
            if tem_prep {
                commands.entity(ent).remove::<PreparadaNeblina>();
            }
            continue;
        }
        let pid = pipelines.specialize(
            &cache,
            &base,
            ChaveNeblina {
                formato: target.main_texture_format(),
            },
        );
        let cam_pos = view.world_from_view.translation();
        let view_from_world = view.world_from_view.affine().inverse();
        let clip_de_mundo = view.clip_from_view * Mat4::from(view_from_world);
        let mundo_de_clip = clip_de_mundo.inverse();

        let (altura_cfg, altura_cor, sol_dir, sol_cor) = match &neb.altura {
            Some(a) if a.ligada => {
                let c = cor_lin(a.cor);
                let cs = cor_lin(a.cor_do_sol);
                (
                    Vec4::new(1.0, a.altura_inicial, a.decaimento_vertical, a.densidade),
                    Vec4::new(c.x, c.y, c.z, a.influencia_ceu),
                    Vec4::new(
                        neb.sol_dir.x,
                        neb.sol_dir.y,
                        neb.sol_dir.z,
                        a.influencia_sol,
                    ),
                    cs,
                )
            }
            _ => (
                Vec4::ZERO,
                Vec4::ZERO,
                Vec4::new(0.0, 1.0, 0.0, 0.0),
                Vec3::ZERO,
            ),
        };
        let mut vols = [VolumeGpu::default(); MAX_VOLUMES_NEBLINA];
        let count = neb.volumes.len().min(MAX_VOLUMES_NEBLINA);
        for (i, v) in neb.volumes.iter().take(count).enumerate() {
            vols[i] = *v;
        }
        let offset = buffers.0.push(&UniformNeblinaAvancada {
            mundo_de_clip,
            camera_tempo: Vec4::new(cam_pos.x, cam_pos.y, cam_pos.z, neb.tempo),
            altura_cfg,
            altura_cor,
            sol_dir,
            sol_cor_contagem: Vec4::new(sol_cor.x, sol_cor.y, sol_cor.z, count as f32),
            volumes: vols,
        });
        commands.entity(ent).insert(PreparadaNeblina {
            pipeline: pid,
            offset,
        });
    }
    if !buffers.0.is_empty() {
        buffers.0.write_buffer(&device, &queue);
    }
}

fn executar_neblina_avancada(
    view: ViewQuery<(
        &ViewTarget,
        Option<&PreparadaNeblina>,
        Option<&ViewPrepassTextures>,
    )>,
    cache: Res<PipelineCache>,
    base: Res<PipelineNeblina>,
    buffers: Res<BuffersNeblina>,
    mut ctx: RenderContext,
) {
    let (target, prep, prepass) = view.into_inner();
    let Some(prep) = prep else {
        return;
    };
    let Some(pipeline) = cache.get_render_pipeline(prep.pipeline) else {
        return;
    };
    let Some(uniform_binding) = buffers.0.binding() else {
        return;
    };
    let depth_view = prepass
        .and_then(|p| p.depth_only_view())
        .unwrap_or(&base.depth_fallback);
    let post = target.post_process_write();
    let bg = ctx.render_device().create_bind_group(
        Some("chronos_neblina_bg"),
        &cache.get_bind_group_layout(&base.layout),
        &BindGroupEntries::sequential((post.source, &base.sampler, depth_view, uniform_binding)),
    );
    let desc = RenderPassDescriptor {
        label: Some("chronos_neblina_avancada"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: post.destination,
            depth_slice: None,
            resolve_target: None,
            ops: Operations::default(),
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.begin_tracked_render_pass(desc);
    let span = diagnostics.pass_span(&mut pass, "chronos_neblina_avancada");
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, &bg, &[prep.offset]);
    pass.draw(0..3, 0..1);
    span.end(&mut pass);
}

pub struct NeblinaAvancadaPlugin;

impl Plugin for NeblinaAvancadaPlugin {
    fn build(&self, app: &mut App) {
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(
                ID_SHADER_NEBLINA,
                Shader::from_wesl(SHADER_NEBLINA_WGSL, "chronos/neblina_avancada.wesl"),
            );
        }
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        app.add_plugins(ExtractComponentPlugin::<NeblinaAvancadaAtiva>::default());
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_gpu_resource::<SpecializedRenderPipelines<PipelineNeblina>>()
            .init_gpu_resource::<BuffersNeblina>()
            .add_systems(RenderStartup, iniciar_pipeline_neblina)
            .add_systems(Render, preparar_neblina.in_set(RenderSystems::Prepare))
            .add_systems(
                Core3d,
                executar_neblina_avancada
                    .before(tonemapping)
                    .in_set(Core3dSystems::PostProcess),
            );
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn valida_neblina_altura_volume_e_volumetrica() {
        assert!(NeblinaPorAltura::default().conferir().is_ok());
        assert!(VolumeDeNeblina::default().conferir().is_ok());
        let vol = NeblinaVolumetrica::default();
        assert!(!vol.ligada, "volumétrica deve ficar desligada por padrão");
        assert!(vol.conferir().is_ok());

        let invalida = NeblinaPorAltura {
            densidade: -1.0,
            ..default()
        };
        assert!(invalida.conferir().is_err());
    }
}
