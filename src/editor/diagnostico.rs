//! Modos opcionais de visualização diagnóstica na vista do editor.
//!
//! Custo zero quando `ModoDiagnosticoVisual::Normal`.
//! Restaura automaticamente os materiais originais ao voltar para `Normal` ou ao iniciar o Play.

use std::collections::HashMap;

use bevy::{
    asset::{RenderAssetUsages, uuid::Uuid},
    camera::{
        primitives::Aabb,
        visibility::{NoFrustumCulling, VisibilityRange},
    },
    core_pipeline::{
        FullscreenShader,
        prepass::{DepthPrepass, NormalPrepass, ViewPrepassTextures},
        schedule::{Core3d, Core3dSystems},
        tonemapping::tonemapping,
    },
    pbr::{Lightmap, wireframe::WireframeConfig},
    prelude::*,
    render::{
        GpuResourceAppExt, Render, RenderApp, RenderStartup, RenderSystems,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_resource::{
            BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
            CachedRenderPipelineId, ColorTargetState, ColorWrites, Extent3d, FilterMode,
            FragmentState, MipmapFilterMode, Operations, PipelineCache, RenderPassColorAttachment,
            RenderPassDescriptor, RenderPipelineDescriptor, Sampler, SamplerBindingType,
            SamplerDescriptor, ShaderStages, ShaderType, SpecializedRenderPipeline,
            SpecializedRenderPipelines, TextureAspect, TextureDescriptor, TextureDimension,
            TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor,
            UniformBuffer,
            binding_types::{sampler, texture_2d, texture_depth_2d, uniform_buffer},
        },
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        texture::FallbackImage,
        view::ViewTarget,
    },
    shader::Shader,
};

use crate::{
    editor::vista::CameraDoEditor,
    jogo::Jogo,
    visual::{lod::NivelLodAtivo, shader::ComShader},
};

const ID_SHADER_DIAG: Uuid = Uuid::from_u128(0xC4_80_09_00_00_00_00_01_u128);

/// Modos de visualização diagnóstica disponíveis no painel Desempenho.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModoDiagnosticoVisual {
    #[default]
    Normal,
    Wireframe,
    WireframeRaioX,
    Normais,
    Profundidade,
    Uv,
    Albedo,
    Rugosidade,
    Metalico,
    Emissao,
    IluminacaoIsolada,
    MapasDeSombra,
    Lightmaps,
    Overdraw,
    Complexidade,
    LimitesAabb,
    NiveisLod,
}

impl ModoDiagnosticoVisual {
    pub const TODOS: [Self; 17] = [
        Self::Normal,
        Self::Wireframe,
        Self::WireframeRaioX,
        Self::Normais,
        Self::Profundidade,
        Self::Uv,
        Self::Albedo,
        Self::Rugosidade,
        Self::Metalico,
        Self::Emissao,
        Self::IluminacaoIsolada,
        Self::MapasDeSombra,
        Self::Lightmaps,
        Self::Overdraw,
        Self::Complexidade,
        Self::LimitesAabb,
        Self::NiveisLod,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Wireframe => "Wireframe",
            Self::WireframeRaioX => "Wireframe (Raio-X)",
            Self::Normais => "Normais (prepass)",
            Self::Profundidade => "Profundidade",
            Self::Uv => "UV (grade)",
            Self::Albedo => "Albedo (sem luz)",
            Self::Rugosidade => "Rugosidade",
            Self::Metalico => "Metálico",
            Self::Emissao => "Emissão",
            Self::IluminacaoIsolada => "Iluminação isolada",
            Self::MapasDeSombra => "Sombras isoladas",
            Self::Lightmaps => "Lightmaps",
            Self::Overdraw => "Overdraw (sobreposição)",
            Self::Complexidade => "Complexidade de material",
            Self::LimitesAabb => "Limites (AABB / Culling)",
            Self::NiveisLod => "Níveis de LOD",
        }
    }

    fn modo_gpu(self) -> u32 {
        match self {
            Self::Normais => 1,
            Self::Profundidade => 2,
            _ => 0,
        }
    }

    fn usa_troca_material(self) -> bool {
        matches!(
            self,
            Self::Uv
                | Self::Albedo
                | Self::Rugosidade
                | Self::Metalico
                | Self::Emissao
                | Self::IluminacaoIsolada
                | Self::MapasDeSombra
                | Self::Lightmaps
                | Self::Overdraw
                | Self::Complexidade
                | Self::NiveisLod
        )
    }
}

/// Recurso que guarda o modo atual e os materiais originais para restauração sem perdas.
#[derive(Resource, Default, Clone, ExtractResource)]
#[extract_app(RenderApp)]
pub struct DiagnosticoVisual {
    pub modo: ModoDiagnosticoVisual,
}

#[derive(Resource, Default)]
struct EstadoTrocaDiagnostico {
    aplicado: ModoDiagnosticoVisual,
    originais: HashMap<Entity, Handle<StandardMaterial>>,
    tex_uv: Option<Handle<Image>>,
    /// Restaura o estado de prepass/MSAA da câmera do editor ao sair de Normais/Profundidade.
    prepass_anterior: HashMap<Entity, (bool, bool, Option<Msaa>)>,
}

fn gerar_textura_uv() -> Image {
    const LADO: usize = 64;
    let mut dados = Vec::with_capacity(LADO * LADO * 4);
    for y in 0..LADO {
        for x in 0..LADO {
            let u = x as f32 / (LADO - 1) as f32;
            let v = y as f32 / (LADO - 1) as f32;
            let quad = ((x / 8) + (y / 8)) % 2 == 0;
            let f = if quad { 1.0 } else { 0.45 };
            dados.extend_from_slice(&[
                (u * 255.0 * f) as u8,
                (v * 255.0 * f) as u8,
                if quad { 40 } else { 15 },
                255,
            ]);
        }
    }
    Image::new(
        Extent3d {
            width: LADO as u32,
            height: LADO as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        dados,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn atualizar_diagnostico(
    mut commands: Commands,
    mut diag: ResMut<DiagnosticoVisual>,
    mut estado: ResMut<EstadoTrocaDiagnostico>,
    jogo: Res<Jogo>,
    mut wireframe: Option<ResMut<WireframeConfig>>,
    materiais: Option<ResMut<Assets<StandardMaterial>>>,
    imagens: Option<ResMut<Assets<Image>>>,
    cameras: Query<
        (Entity, Has<DepthPrepass>, Has<NormalPrepass>, Option<&Msaa>),
        With<CameraDoEditor>,
    >,
    mut objetos: Query<(
        Entity,
        &mut MeshMaterial3d<StandardMaterial>,
        Option<&Lightmap>,
        Has<MeshMaterial3d<ComShader>>,
        Option<&NivelLodAtivo>,
        Option<&VisibilityRange>,
    )>,
) {
    // No Play, volta sempre para Normal para não atrapalhar o teste do jogo.
    if jogo.rodando() && diag.modo != ModoDiagnosticoVisual::Normal {
        diag.modo = ModoDiagnosticoVisual::Normal;
    }

    if let Some(wf) = wireframe.as_deref_mut() {
        let quer_wf = matches!(
            diag.modo,
            ModoDiagnosticoVisual::Wireframe | ModoDiagnosticoVisual::WireframeRaioX
        );
        let quer_xray = diag.modo == ModoDiagnosticoVisual::WireframeRaioX;
        if wf.global != quer_wf || wf.xray_mode != quer_xray {
            wf.global = quer_wf;
            wf.xray_mode = quer_xray;
            wf.default_color = Color::srgb(0.2, 0.95, 0.6);
        }
    }

    if estado.aplicado == diag.modo {
        return;
    }

    // Ativa ou restaura prepass/MSAA na câmera do editor para Normais / Profundidade.
    let precisa_prepass = matches!(
        diag.modo,
        ModoDiagnosticoVisual::Normais | ModoDiagnosticoVisual::Profundidade
    );
    if precisa_prepass {
        for (cam, tem_depth, tem_norm, msaa) in &cameras {
            estado
                .prepass_anterior
                .entry(cam)
                .or_insert((tem_depth, tem_norm, msaa.copied()));
            let mut ent = commands.entity(cam);
            match diag.modo {
                ModoDiagnosticoVisual::Normais => {
                    ent.insert((DepthPrepass, NormalPrepass, Msaa::Off));
                }
                ModoDiagnosticoVisual::Profundidade => {
                    ent.insert((DepthPrepass, Msaa::Off));
                }
                _ => {}
            }
        }
    } else if !estado.prepass_anterior.is_empty() {
        for (cam, (tinha_depth, tinha_norm, msaa_antes)) in estado.prepass_anterior.drain() {
            if cameras.contains(cam) {
                let mut ent = commands.entity(cam);
                if !tinha_depth {
                    ent.remove::<DepthPrepass>();
                }
                if !tinha_norm {
                    ent.remove::<NormalPrepass>();
                }
                if let Some(m) = msaa_antes {
                    ent.insert(m);
                }
            }
        }
    }

    // Primeiro restaura todos os materiais originais salvos.
    if !estado.originais.is_empty() {
        for (ent, orig) in estado.originais.drain() {
            if let Ok((_, mut mat, ..)) = objetos.get_mut(ent) {
                mat.0 = orig;
            }
        }
    }

    estado.aplicado = diag.modo;
    if !diag.modo.usa_troca_material() {
        return;
    }
    let (Some(mut materiais), Some(mut imagens)) = (materiais, imagens) else {
        return;
    };

    let tex_uv = if diag.modo == ModoDiagnosticoVisual::Uv {
        Some(
            estado
                .tex_uv
                .get_or_insert_with(|| imagens.add(gerar_textura_uv()))
                .clone(),
        )
    } else {
        None
    };

    for (ent, mut mat_comp, lightmap, tem_shader, nivel_lod, vis_range) in &mut objetos {
        let orig_handle = mat_comp.0.clone();
        let orig = materiais.get(&orig_handle).cloned().unwrap_or_default();
        let diag_mat = match diag.modo {
            ModoDiagnosticoVisual::Uv => StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: tex_uv.clone(),
                unlit: true,
                ..default()
            },
            ModoDiagnosticoVisual::Albedo => StandardMaterial {
                base_color: orig.base_color,
                base_color_texture: orig.base_color_texture.clone(),
                uv_transform: orig.uv_transform,
                unlit: true,
                ..default()
            },
            ModoDiagnosticoVisual::Rugosidade => {
                let r = orig.perceptual_roughness.clamp(0.0, 1.0);
                StandardMaterial {
                    base_color: Color::srgb(r, r, r),
                    unlit: true,
                    ..default()
                }
            }
            ModoDiagnosticoVisual::Metalico => {
                let m = orig.metallic.clamp(0.0, 1.0);
                StandardMaterial {
                    base_color: Color::srgb(m, m * 0.85, 0.25 + m * 0.75),
                    unlit: true,
                    ..default()
                }
            }
            ModoDiagnosticoVisual::Emissao => {
                let e = orig.emissive;
                StandardMaterial {
                    base_color: Color::linear_rgb(
                        e.red.clamp(0.0, 1.0),
                        e.green.clamp(0.0, 1.0),
                        e.blue.clamp(0.0, 1.0),
                    ),
                    unlit: true,
                    ..default()
                }
            }
            ModoDiagnosticoVisual::IluminacaoIsolada | ModoDiagnosticoVisual::MapasDeSombra => {
                StandardMaterial {
                    base_color: Color::srgb(0.85, 0.85, 0.85),
                    perceptual_roughness: 0.95,
                    metallic: 0.0,
                    ..default()
                }
            }
            ModoDiagnosticoVisual::Lightmaps => StandardMaterial {
                base_color: if lightmap.is_some() {
                    Color::srgb(0.25, 0.9, 0.4)
                } else {
                    Color::srgb(0.55, 0.2, 0.65)
                },
                unlit: true,
                ..default()
            },
            ModoDiagnosticoVisual::Overdraw => StandardMaterial {
                base_color: Color::linear_rgba(0.18, 0.05, 0.02, 1.0),
                unlit: true,
                alpha_mode: AlphaMode::Add,
                cull_mode: None,
                ..default()
            },
            ModoDiagnosticoVisual::Complexidade => {
                let nivel = if tem_shader || !matches!(orig.alpha_mode, AlphaMode::Opaque) {
                    Color::srgb(0.95, 0.25, 0.2)
                } else if orig.normal_map_texture.is_some()
                    || orig.metallic_roughness_texture.is_some()
                {
                    Color::srgb(0.95, 0.78, 0.2)
                } else {
                    Color::srgb(0.25, 0.82, 0.4)
                };
                StandardMaterial {
                    base_color: nivel,
                    unlit: true,
                    ..default()
                }
            }
            ModoDiagnosticoVisual::NiveisLod => {
                let cor = match nivel_lod.map(|n| n.0) {
                    Some(0) => Color::srgb(0.2, 0.85, 0.35),
                    Some(1) => Color::srgb(0.95, 0.82, 0.2),
                    Some(2) => Color::srgb(0.95, 0.45, 0.15),
                    Some(n) if n < usize::MAX => Color::srgb(0.9, 0.2, 0.2),
                    Some(_) => Color::srgb(0.2, 0.78, 0.92),
                    None if vis_range.is_some() => Color::srgb(0.2, 0.78, 0.92),
                    None => Color::srgb(0.45, 0.45, 0.5),
                };
                StandardMaterial {
                    base_color: cor,
                    unlit: true,
                    ..default()
                }
            }
            _ => continue,
        };
        estado.originais.insert(ent, orig_handle);
        mat_comp.0 = materiais.add(diag_mat);
    }
}

// ============================================================================
// Passe GPU Core3d para Normais e Profundidade (somente quando ativo).
// ============================================================================

const SHADER_DIAG_WGSL: &str = r#"
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct UniformDiag {
    modo: u32,
    _p1: u32,
    _p2: u32,
    _p3: u32,
}

@group(0) @binding(0) var normal_tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var depth_tex: texture_depth_2d;
@group(0) @binding(3) var<uniform> u: UniformDiag;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    if u.modo == 1u {
        let n = textureSample(normal_tex, samp, in.uv).rgb;
        return vec4<f32>(n, 1.0);
    }
    let dim = vec2<f32>(textureDimensions(depth_tex));
    let px = vec2<i32>(clamp(in.uv * dim, vec2<f32>(0.0), max(dim - vec2<f32>(1.0), vec2<f32>(0.0))));
    let d = textureLoad(depth_tex, px, 0);
    // Reverse-Z do Bevy: 1.0 perto, 0.0 longe -> curva logarítmica legível.
    let v = pow(clamp(d, 0.0, 1.0), 0.35);
    return vec4<f32>(v, v, v, 1.0);
}
"#;

#[derive(ShaderType, Default, Clone, Copy)]
struct UniformDiag {
    modo: u32,
    _p1: u32,
    _p2: u32,
    _p3: u32,
}

#[derive(Resource)]
struct PipelineDiag {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    fullscreen: FullscreenShader,
    depth_fallback: TextureView,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ChaveDiag {
    formato: TextureFormat,
}

impl SpecializedRenderPipeline for PipelineDiag {
    type Key = ChaveDiag;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("chronos_diagnostico_visual".into()),
            layout: vec![self.layout.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: Handle::Uuid(ID_SHADER_DIAG, default()),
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
struct BufferDiag(UniformBuffer<UniformDiag>);

#[derive(Component)]
struct PreparadoDiag(CachedRenderPipelineId);

fn iniciar_pipeline_diag(
    mut commands: Commands,
    device: Res<RenderDevice>,
    fullscreen: Res<FullscreenShader>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "chronos_diag_bg_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                texture_depth_2d(),
                uniform_buffer::<UniformDiag>(false),
            ),
        ),
    );
    let sampler = device.create_sampler(&SamplerDescriptor {
        min_filter: FilterMode::Nearest,
        mag_filter: FilterMode::Nearest,
        mipmap_filter: MipmapFilterMode::Nearest,
        ..default()
    });
    let depth_tex = device.create_texture(&TextureDescriptor {
        label: Some("chronos_diag_depth_fallback"),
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
    commands.insert_resource(PipelineDiag {
        layout,
        sampler,
        fullscreen: fullscreen.clone(),
        depth_fallback,
    });
}

fn preparar_diag(
    mut commands: Commands,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    cache: Res<PipelineCache>,
    mut pipelines: ResMut<SpecializedRenderPipelines<PipelineDiag>>,
    base: Res<PipelineDiag>,
    mut buffer: ResMut<BufferDiag>,
    diag: Option<Res<DiagnosticoVisual>>,
    views: Query<(Entity, &ViewTarget)>,
    preparadas: Query<Entity, With<PreparadoDiag>>,
) {
    let modo = diag.as_deref().map_or(0, |d| d.modo.modo_gpu());
    if modo == 0 {
        for e in &preparadas {
            commands.entity(e).remove::<PreparadoDiag>();
        }
        return;
    }
    buffer.0.set(UniformDiag { modo, ..default() });
    buffer.0.write_buffer(&device, &queue);
    for (e, target) in &views {
        let pid = pipelines.specialize(
            &cache,
            &base,
            ChaveDiag {
                formato: target.main_texture_format(),
            },
        );
        commands.entity(e).insert(PreparadoDiag(pid));
    }
}

fn executar_diag(
    view: ViewQuery<(
        &ViewTarget,
        Option<&PreparadoDiag>,
        Option<&ViewPrepassTextures>,
    )>,
    cache: Res<PipelineCache>,
    base: Res<PipelineDiag>,
    buffer: Res<BufferDiag>,
    fallback: Res<FallbackImage>,
    mut ctx: RenderContext,
) {
    let (target, prep, prepass) = view.into_inner();
    let Some(prep) = prep else {
        return;
    };
    let Some(pipeline) = cache.get_render_pipeline(prep.0) else {
        return;
    };
    let Some(ub) = buffer.0.binding() else {
        return;
    };
    let normal_view = prepass
        .and_then(|p| p.normal_view())
        .unwrap_or(&fallback.d2.texture_view);
    let depth_view = prepass
        .and_then(|p| p.depth_only_view())
        .unwrap_or(&base.depth_fallback);
    let post = target.post_process_write();
    let bg = ctx.render_device().create_bind_group(
        Some("chronos_diag_bg"),
        &cache.get_bind_group_layout(&base.layout),
        &BindGroupEntries::sequential((normal_view, &base.sampler, depth_view, ub)),
    );
    let desc = RenderPassDescriptor {
        label: Some("chronos_diagnostico_visual"),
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
    let mut pass = ctx.begin_tracked_render_pass(desc);
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, &bg, &[]);
    pass.draw(0..3, 0..1);
}

/// Desenha as caixas delimitadoras (AABB) das malhas visíveis quando o modo `LimitesAabb` está ativo.
#[allow(clippy::type_complexity)]
fn desenhar_limites_aabb(
    diag: Res<DiagnosticoVisual>,
    mut gizmos: Gizmos,
    malhas: Query<
        (
            &GlobalTransform,
            &Aabb,
            &ViewVisibility,
            Has<NoFrustumCulling>,
            Option<&VisibilityRange>,
        ),
        With<Mesh3d>,
    >,
) {
    if diag.modo != ModoDiagnosticoVisual::LimitesAabb {
        return;
    }
    for (gt, aabb, vis, sem_culling, range) in &malhas {
        if !vis.get() {
            continue;
        }
        let cor = if sem_culling {
            Color::srgb(0.95, 0.25, 0.25)
        } else if range.is_some() {
            Color::srgb(0.2, 0.82, 0.95)
        } else {
            Color::srgb(0.3, 0.95, 0.45)
        };
        let local = Transform {
            translation: Vec3::from(aabb.center),
            scale: Vec3::from(aabb.half_extents) * 2.0,
            ..default()
        };
        let mat = gt.to_matrix() * local.to_matrix();
        gizmos.cube(mat, cor);
    }
}

pub struct DiagnosticoVisualPlugin;

impl Plugin for DiagnosticoVisualPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DiagnosticoVisual>()
            .init_resource::<EstadoTrocaDiagnostico>()
            .add_systems(Update, (atualizar_diagnostico, desenhar_limites_aabb));

        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(
                ID_SHADER_DIAG,
                Shader::from_wesl(SHADER_DIAG_WGSL, "chronos/diagnostico_visual.wesl"),
            );
        }
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        app.add_plugins(ExtractResourcePlugin::<DiagnosticoVisual>::default());
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_gpu_resource::<SpecializedRenderPipelines<PipelineDiag>>()
            .init_gpu_resource::<BufferDiag>()
            .add_systems(RenderStartup, iniciar_pipeline_diag)
            .add_systems(Render, preparar_diag.in_set(RenderSystems::Prepare))
            .add_systems(
                Core3d,
                executar_diag
                    .after(tonemapping)
                    .in_set(Core3dSystems::PostProcess),
            );
    }
}
