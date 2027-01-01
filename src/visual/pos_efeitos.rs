//! Pós-processamento WGSL personalizado aplicado à câmera no schedule `Core3d`
//! do Bevy 0.20, com lista ordenável de efeitos, três etapas bem definidas
//! (`AntesDoTonemapping`, `DepoisDoTonemapping`, `AntesDaInterface`), acesso a
//! cor, profundidade e normais (quando disponíveis), texturas auxiliares e `@param`.
//!
//! A interface (`bevy_ui`) roda depois de `Core3dSystems::PostProcess` (`ui_pass`),
//! permanecendo nítida e independente do pós-processamento do mundo por padrão.

use std::{
    collections::{BTreeMap, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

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
        render_asset::RenderAssets,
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
        texture::{FallbackImage, GpuImage},
        view::{ExtractedView, ViewTarget},
    },
    shader::Shader,
};
use serde::{Deserialize, Serialize};

use crate::visual::{
    shader::{self, LayoutDeParametros, TIPOS_POS, ValorDeParametro},
    shader_params::MAX_SLOTS_VEC4,
};

/// Em qual ponto do pipeline `Core3d` o efeito de pós-processamento é aplicado.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum EtapaDePos {
    /// Espaço linear HDR, após iluminação e bloom e antes do tonemapping.
    AntesDoTonemapping,
    /// Após o tonemapping e correção de cores (ideal para quantização, dithering, CRT, LUTs).
    #[default]
    DepoisDoTonemapping,
    /// Logo antes da interface (`ui_pass`), após os demais efeitos de tela.
    AntesDaInterface,
}

impl EtapaDePos {
    pub const TODAS: [Self; 3] = [
        Self::AntesDoTonemapping,
        Self::DepoisDoTonemapping,
        Self::AntesDaInterface,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Self::AntesDoTonemapping => "Antes do tonemapping (HDR)",
            Self::DepoisDoTonemapping => "Depois do tonemapping",
            Self::AntesDaInterface => "Antes da interface",
        }
    }
}

/// Um efeito de pós-processamento configurado na câmera (`Visual::efeitos_pos`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct EfeitoDePos {
    /// Arquivo `.wgsl` em `shaders/` com `fn efeito(e: EntradaPos) -> vec4<f32>`.
    pub arquivo: String,
    pub ativo: bool,
    pub etapa: EtapaDePos,
    /// Quatro números simples (`e.parametros`), compatível com materiais.
    #[serde(skip_serializing_if = "sem_parametros")]
    pub parametros: (f32, f32, f32, f32),
    /// Parâmetros nomeados declarados via `//@param` no shader.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub parametros_nomeados: BTreeMap<String, ValorDeParametro>,
}

fn sem_parametros(v: &(f32, f32, f32, f32)) -> bool {
    *v == (0.0, 0.0, 0.0, 0.0)
}

impl Default for EfeitoDePos {
    fn default() -> Self {
        Self {
            arquivo: String::new(),
            ativo: true,
            etapa: EtapaDePos::DepoisDoTonemapping,
            parametros: (0.0, 0.0, 0.0, 0.0),
            parametros_nomeados: BTreeMap::new(),
        }
    }
}

/// Uniform enviado ao shader de pós-processamento (std140).
#[derive(ShaderType, Debug, Clone, Copy)]
pub struct UniformPos {
    pub parametros: Vec4,
    /// `x`: tempo, `y`: largura, `z`: altura, `w`: flags (bit0 = tem depth, bit1 = tem normal).
    pub ambiente: Vec4,
    pub camera: Vec4,
    pub clip_de_mundo: Mat4,
    pub mundo_de_clip: Mat4,
    pub slots: [Vec4; MAX_SLOTS_VEC4],
}

/// Uma entrada pronta (compilada e empacotada) extraída para o `RenderApp`.
#[derive(Clone)]
pub struct EfeitoPronto {
    pub shader: Uuid,
    pub etapa: EtapaDePos,
    pub parametros: Vec4,
    pub slots: [Vec4; MAX_SLOTS_VEC4],
    pub aux: [Option<Handle<Image>>; 4],
    pub usa_profundidade: bool,
    pub usa_normal: bool,
}

/// Componente anexado às câmeras 3D com os efeitos ativos extraídos para o `RenderApp`.
#[derive(Component, Clone, Default, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct PilhaDePos {
    pub efeitos: Vec<EfeitoPronto>,
    pub tempo: f32,
}

impl PilhaDePos {
    pub fn precisa_profundidade(&self) -> bool {
        self.efeitos.iter().any(|e| e.usa_profundidade)
    }

    pub fn precisa_normal(&self) -> bool {
        self.efeitos.iter().any(|e| e.usa_normal)
    }
}

/// Cache de shaders de pós-processamento compilados no mundo principal.
struct CacheItem {
    id: Uuid,
    codigo: String,
    bom: bool,
    usa_profundidade: bool,
    usa_normal: bool,
    layout: LayoutDeParametros,
}

#[derive(Resource, Default)]
pub struct ShadersDePos(HashMap<String, CacheItem>);

pub struct PosCarregado {
    pub id: Uuid,
    pub usa_profundidade: bool,
    pub usa_normal: bool,
    pub layout: LayoutDeParametros,
}

impl ShadersDePos {
    pub fn carregar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        shaders: &mut Assets<Shader>,
    ) -> Option<PosCarregado> {
        if arquivo.is_empty() {
            return None;
        }
        let codigo = match crate::arquivos::ler_texto(&raiz.join(arquivo)) {
            Ok(c) => c,
            Err(erro) => {
                error!("{arquivo}: {erro}");
                return self.0.get(arquivo).filter(|s| s.bom).map(|s| PosCarregado {
                    id: s.id,
                    usa_profundidade: s.usa_profundidade,
                    usa_normal: s.usa_normal,
                    layout: s.layout.clone(),
                });
            }
        };
        if let Some(item) = self.0.get(arquivo)
            && item.codigo == codigo
        {
            return item.bom.then(|| PosCarregado {
                id: item.id,
                usa_profundidade: item.usa_profundidade,
                usa_normal: item.usa_normal,
                layout: item.layout.clone(),
            });
        }
        let mut resumo = DefaultHasher::new();
        ("chronos_pos", raiz, arquivo).hash(&mut resumo);
        let h = resumo.finish();
        let id = Uuid::from_u128(0xC4_80_07_u128 << 64 | u128::from(h));
        let anterior = self
            .0
            .get(arquivo)
            .filter(|s| s.bom)
            .map(|s| (s.usa_profundidade, s.usa_normal, s.layout.clone()));
        match shader::conferir(&codigo).and_then(|()| shader::analisar(&codigo)) {
            Ok(info) if info.eh_pos_processamento => {
                let usa_profundidade = codigo.contains("profundidade(");
                let usa_normal = codigo.contains("normal_da_cena(");
                let modulo = format!("chronos/pos_{h:016x}.wesl");
                let wesl = montar_pos(&codigo, &info.layout);
                if let Err(erro) = shaders.insert(id, Shader::from_wesl(wesl, modulo)) {
                    error!("{arquivo}: {erro}");
                    return None;
                }
                self.0.insert(
                    arquivo.to_string(),
                    CacheItem {
                        id,
                        codigo,
                        bom: true,
                        usa_profundidade,
                        usa_normal,
                        layout: info.layout.clone(),
                    },
                );
                Some(PosCarregado {
                    id,
                    usa_profundidade,
                    usa_normal,
                    layout: info.layout,
                })
            }
            Ok(_) => {
                error!(
                    "{arquivo}: shader de pós-processamento precisa definir `fn efeito(e: EntradaPos) -> vec4<f32>`"
                );
                anterior.map(|(p, n, l)| PosCarregado {
                    id,
                    usa_profundidade: p,
                    usa_normal: n,
                    layout: l,
                })
            }
            Err(erro) => {
                error!("{arquivo}: {erro}");
                let (bom, usa_profundidade, usa_normal, layout) = match anterior {
                    Some((p, n, l)) => (true, p, n, l),
                    None => (false, false, false, LayoutDeParametros::default()),
                };
                self.0.insert(
                    arquivo.to_string(),
                    CacheItem {
                        id,
                        codigo,
                        bom,
                        usa_profundidade,
                        usa_normal,
                        layout: layout.clone(),
                    },
                );
                bom.then_some(PosCarregado {
                    id,
                    usa_profundidade,
                    usa_normal,
                    layout,
                })
            }
        }
    }
}

fn montar_pos(codigo: &str, layout: &LayoutDeParametros) -> String {
    let (decls_param, carregar_param) = layout.gerar_wgsl(true);
    format!(
        r#"import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct ChronosPosDados {{
    parametros: vec4<f32>,
    ambiente: vec4<f32>,
    camera: vec4<f32>,
    clip_de_mundo: mat4x4<f32>,
    mundo_de_clip: mat4x4<f32>,
    slots: array<vec4<f32>, 16>,
}}

@group(0) @binding(0) var chronos_cena: texture_2d<f32>;
@group(0) @binding(1) var chronos_amostrador: sampler;
@group(0) @binding(2) var<uniform> chronos_dados: ChronosPosDados;
@group(0) @binding(3) var chronos_tex_aux_1: texture_2d<f32>;
@group(0) @binding(4) var chronos_tex_aux_2: texture_2d<f32>;
@group(0) @binding(5) var chronos_tex_aux_3: texture_2d<f32>;
@group(0) @binding(6) var chronos_tex_aux_4: texture_2d<f32>;
@group(0) @binding(7) var chronos_normal_tex: texture_2d<f32>;
@group(0) @binding(8) var chronos_depth_tex: texture_depth_2d;

{TIPOS_POS}
{decls_param}
fn chronos_carregar_parametros() {{
{carregar_param}}}

fn chronos_samp_aux_1_stub() {{}}
fn cor_da_cena(uv: vec2<f32>) -> vec4<f32> {{
    return textureSample(chronos_cena, chronos_amostrador, uv);
}}
fn profundidade(uv: vec2<f32>) -> f32 {{
    let dim = vec2<f32>(textureDimensions(chronos_depth_tex));
    let px = vec2<i32>(clamp(uv * dim, vec2<f32>(0.0), max(dim - vec2<f32>(1.0), vec2<f32>(0.0))));
    return textureLoad(chronos_depth_tex, px, 0);
}}
fn normal_da_cena(uv: vec2<f32>) -> vec3<f32> {{
    let n = textureSample(chronos_normal_tex, chronos_amostrador, uv).xyz;
    return normalize(n * 2.0 - vec3<f32>(1.0) + vec3<f32>(0.0, 0.0, 0.0001));
}}

{codigo}

@fragment
fn fragment(chronos_in: FullscreenVertexOutput) -> @location(0) vec4<f32> {{
    chronos_carregar_parametros();
    let res = max(chronos_dados.ambiente.yz, vec2<f32>(1.0));
    let ent = EntradaPos(
        chronos_in.uv,
        chronos_in.uv * res,
        res,
        chronos_dados.ambiente.x,
        chronos_dados.parametros,
        chronos_dados.camera.xyz,
        chronos_dados.clip_de_mundo,
        chronos_dados.mundo_de_clip,
    );
    return efeito(ent);
}}
"#
    )
    .replace("chronos_samp_aux_1", "chronos_amostrador")
    .replace("chronos_samp_aux_2", "chronos_amostrador")
    .replace("chronos_samp_aux_3", "chronos_amostrador")
    .replace("chronos_samp_aux_4", "chronos_amostrador")
}

// ============================================================================
// RenderApp (GPU) — só registrado quando RenderApp existe (ignorado no servidor dedicado).
// ============================================================================

#[derive(Resource)]
struct PipelinePosChronos {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    fullscreen: FullscreenShader,
    depth_fallback: TextureView,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ChavePipelinePos {
    shader: Uuid,
    formato: TextureFormat,
}

impl SpecializedRenderPipeline for PipelinePosChronos {
    type Key = ChavePipelinePos;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("chronos_pos_efeito".into()),
            layout: vec![self.layout.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: Handle::Uuid(key.shader, default()),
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
struct BuffersPos(DynamicUniformBuffer<UniformPos>);

#[derive(Component, Default)]
struct PreparadosPos {
    itens: Vec<(
        EtapaDePos,
        CachedRenderPipelineId,
        u32,
        [Option<Handle<Image>>; 4],
    )>,
}

fn iniciar_pipeline_pos(
    mut commands: Commands,
    device: Res<RenderDevice>,
    fullscreen: Res<FullscreenShader>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "chronos_pos_bind_group_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<UniformPos>(true),
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_depth_2d(),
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
        label: Some("chronos_pos_depth_fallback"),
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
    commands.insert_resource(PipelinePosChronos {
        layout,
        sampler,
        fullscreen: fullscreen.clone(),
        depth_fallback,
    });
}

fn preparar_pos(
    mut commands: Commands,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    cache: Res<PipelineCache>,
    mut pipelines: ResMut<SpecializedRenderPipelines<PipelinePosChronos>>,
    pipeline_base: Res<PipelinePosChronos>,
    mut buffers: ResMut<BuffersPos>,
    views: Query<(
        Entity,
        &ExtractedView,
        &ViewTarget,
        &PilhaDePos,
        Has<PreparadosPos>,
    )>,
    sem_efeitos: Query<Entity, (With<PreparadosPos>, Without<PilhaDePos>)>,
) {
    // O que foi preparado não sai sozinho com a pilha: o pipeline ficaria com o
    // formato antigo (HDR) e a GPU recusaria o passe.
    for entidade in &sem_efeitos {
        commands.entity(entidade).remove::<PreparadosPos>();
    }
    buffers.0.clear();
    for (entidade, view, target, pilha, tem_prep) in &views {
        if pilha.efeitos.is_empty() {
            if tem_prep {
                commands.entity(entidade).remove::<PreparadosPos>();
            }
            continue;
        }
        let formato = target.main_texture_format();
        let res = view.viewport.zw().as_vec2();
        let cam_pos = view.world_from_view.translation();
        let view_from_world = view.world_from_view.affine().inverse();
        let clip_de_mundo = view.clip_from_view * Mat4::from(view_from_world);
        let mundo_de_clip = clip_de_mundo.inverse();

        let mut itens = Vec::with_capacity(pilha.efeitos.len());
        for ef in &pilha.efeitos {
            let pid = pipelines.specialize(
                &cache,
                &pipeline_base,
                ChavePipelinePos {
                    shader: ef.shader,
                    formato,
                },
            );
            let offset = buffers.0.push(&UniformPos {
                parametros: ef.parametros,
                ambiente: Vec4::new(pilha.tempo, res.x, res.y, 0.0),
                camera: Vec4::new(cam_pos.x, cam_pos.y, cam_pos.z, 1.0),
                clip_de_mundo,
                mundo_de_clip,
                slots: ef.slots,
            });
            itens.push((ef.etapa, pid, offset, ef.aux.clone()));
        }
        commands.entity(entidade).insert(PreparadosPos { itens });
    }
    if !buffers.0.is_empty() {
        buffers.0.write_buffer(&device, &queue);
    }
}

fn rodar_etapa(
    etapa: EtapaDePos,
    rotulo: &'static str,
    view: ViewQuery<(
        &ViewTarget,
        Option<&PreparadosPos>,
        Option<&ViewPrepassTextures>,
    )>,
    cache: Res<PipelineCache>,
    pipeline_base: Res<PipelinePosChronos>,
    buffers: Res<BuffersPos>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    fallback: Res<FallbackImage>,
    mut ctx: RenderContext,
) {
    let (view_target, preparados, prepass) = view.into_inner();
    let Some(preparados) = preparados else {
        return;
    };
    let Some(uniform_binding) = buffers.0.binding() else {
        return;
    };
    let normal_view = prepass
        .and_then(|p| p.normal_view())
        .unwrap_or(&fallback.d2.texture_view);
    let depth_view = prepass
        .and_then(|p| p.depth_only_view())
        .unwrap_or(&pipeline_base.depth_fallback);

    for (ef_etapa, pid, offset, aux) in &preparados.itens {
        if *ef_etapa != etapa {
            continue;
        }
        let Some(pipeline) = cache.get_render_pipeline(*pid) else {
            continue;
        };
        let tex = |i: usize| {
            aux[i]
                .as_ref()
                .and_then(|h| gpu_images.get(h))
                .map_or(&fallback.d2.texture_view, |g| &g.texture_view)
        };
        let post_process = view_target.post_process_write();
        let bind_group = ctx.render_device().create_bind_group(
            Some("chronos_pos_bg"),
            &cache.get_bind_group_layout(&pipeline_base.layout),
            &BindGroupEntries::sequential((
                post_process.source,
                &pipeline_base.sampler,
                uniform_binding.clone(),
                tex(0),
                tex(1),
                tex(2),
                tex(3),
                normal_view,
                depth_view,
            )),
        );
        let pass_desc = RenderPassDescriptor {
            label: Some(rotulo),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: post_process.destination,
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
        let mut pass = ctx.begin_tracked_render_pass(pass_desc);
        let span = diagnostics.pass_span(&mut pass, rotulo);
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, &bind_group, &[*offset]);
        pass.draw(0..3, 0..1);
        span.end(&mut pass);
    }
}

fn executar_antes_tonemapping(
    view: ViewQuery<(
        &ViewTarget,
        Option<&PreparadosPos>,
        Option<&ViewPrepassTextures>,
    )>,
    cache: Res<PipelineCache>,
    pipeline_base: Res<PipelinePosChronos>,
    buffers: Res<BuffersPos>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    fallback: Res<FallbackImage>,
    ctx: RenderContext,
) {
    rodar_etapa(
        EtapaDePos::AntesDoTonemapping,
        "chronos_pos_hdr",
        view,
        cache,
        pipeline_base,
        buffers,
        gpu_images,
        fallback,
        ctx,
    );
}

fn executar_depois_tonemapping(
    view: ViewQuery<(
        &ViewTarget,
        Option<&PreparadosPos>,
        Option<&ViewPrepassTextures>,
    )>,
    cache: Res<PipelineCache>,
    pipeline_base: Res<PipelinePosChronos>,
    buffers: Res<BuffersPos>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    fallback: Res<FallbackImage>,
    ctx: RenderContext,
) {
    rodar_etapa(
        EtapaDePos::DepoisDoTonemapping,
        "chronos_pos_ldr",
        view,
        cache,
        pipeline_base,
        buffers,
        gpu_images,
        fallback,
        ctx,
    );
}

fn executar_antes_interface(
    view: ViewQuery<(
        &ViewTarget,
        Option<&PreparadosPos>,
        Option<&ViewPrepassTextures>,
    )>,
    cache: Res<PipelineCache>,
    pipeline_base: Res<PipelinePosChronos>,
    buffers: Res<BuffersPos>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    fallback: Res<FallbackImage>,
    ctx: RenderContext,
) {
    rodar_etapa(
        EtapaDePos::AntesDaInterface,
        "chronos_pos_pre_ui",
        view,
        cache,
        pipeline_base,
        buffers,
        gpu_images,
        fallback,
        ctx,
    );
}

pub struct PosEfeitosPlugin;

impl Plugin for PosEfeitosPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShadersDePos>();
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        app.add_plugins(ExtractComponentPlugin::<PilhaDePos>::default());

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_gpu_resource::<SpecializedRenderPipelines<PipelinePosChronos>>()
            .init_gpu_resource::<BuffersPos>()
            .add_systems(RenderStartup, iniciar_pipeline_pos)
            .add_systems(Render, preparar_pos.in_set(RenderSystems::Prepare))
            .add_systems(
                Core3d,
                (
                    executar_antes_tonemapping
                        .before(tonemapping)
                        .in_set(Core3dSystems::PostProcess),
                    executar_depois_tonemapping
                        .after(tonemapping)
                        .in_set(Core3dSystems::PostProcess),
                    executar_antes_interface
                        .after(executar_depois_tonemapping)
                        .in_set(Core3dSystems::PostProcess),
                ),
            );
    }
}
