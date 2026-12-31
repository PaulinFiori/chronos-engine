//! Partículas aceleradas por GPU (G25): simulação em compute shader e desenho
//! via vertex-pulling a partir de `ShaderBuffer`, com fallback automático e
//! transparente para o simulador CPU quando compute shaders não estiverem
//! disponíveis (WebGL2, servidor dedicado sem GPU ou testes headless).

use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use bevy::{
    asset::{RenderAssetUsages, uuid::Uuid},
    camera::visibility::NoFrustumCulling,
    ecs::system::SystemParam,
    light::NotShadowCaster,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin},
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        render_asset::RenderAssets,
        render_resource::{
            AsBindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
            CachedComputePipelineId, ComputePassDescriptor, ComputePipelineDescriptor,
            DynamicUniformBuffer, PipelineCache, RenderPipelineDescriptor, ShaderStages,
            ShaderType, SpecializedMeshPipelineError, binding_types,
        },
        renderer::{
            RenderAdapter, RenderContext, RenderDevice, RenderGraph, RenderGraphSystems,
            RenderQueue,
        },
        storage::{GpuShaderBuffer, ShaderBuffer},
    },
    shader::{Shader, ShaderRef},
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::{NaCena, VersaoDosMateriais},
    fisica::Mundo,
    jogo::Jogo,
    particulas::{
        FormaDaParticula, FormaDeEmissao, OrientacaoDaParticula, Particulas, PreviaDeParticulas,
        chave_do_nome, modo_de, ponto_macio,
    },
    projeto::Projeto,
    visual::{BloomExplicitoAtivo, Texturas, clima::VentoAtivo},
};

/// Teto de partículas simultâneas por emissor no modo GPU.
pub const MAXIMO_GPU: u32 = 65_536;

const ID_SHADER_COMPUTE_GPU: Uuid = Uuid::from_u128(0xC4_80_25_00_00_00_00_01_u128);
const ID_SHADER_RENDER_GPU: Uuid = Uuid::from_u128(0xC4_80_25_00_00_00_00_02_u128);

/// Onde as partículas de um emissor são simuladas.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModoSimulacaoParticulas {
    /// Simulação padrão na CPU (suporta colisão com `avian3d`, emissão por malha e rastro por partícula).
    #[default]
    Cpu,
    /// Simulação e desenho acelerados em GPU (ideal para dezenas de milhares de partículas;
    /// faz fallback automático para CPU se a GPU/backend não suportar compute shaders).
    Gpu,
}

impl ModoSimulacaoParticulas {
    pub const TODOS: [Self; 2] = [Self::Cpu, Self::Gpu];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Cpu => "CPU (padrão / colisão)",
            Self::Gpu => "GPU (alta densidade)",
        }
    }

    pub fn e_cpu(&self) -> bool {
        *self == Self::Cpu
    }
}

/// Indica se o backend gráfico atual suporta simulação de partículas em GPU (compute + storage buffer).
/// Em servidor dedicado (`--servidor`), testes sem GPU e WebGL2 retorna `false`.
#[derive(Resource, Clone, Default)]
pub struct SuporteParticulasGpu(pub Arc<AtomicBool>);

impl SuporteParticulasGpu {
    pub fn suportado(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Contadores ao vivo de partículas simuladas em GPU (sem readback/stall de GPU).
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct ContagemParticulasGpu {
    pub emissores: usize,
    pub ativas: usize,
}

/// Estado individual de uma partícula no `ShaderBuffer` (64 bytes, alinhado a 16).
#[derive(ShaderType, Clone, Copy, Debug)]
struct ParticulaGpu {
    /// `xyz` = posição (mundo ou local), `w` = idade atual em segundos.
    pos_idade: Vec4,
    /// `xyz` = velocidade, `w` = tempo de vida total (`<= 0` = morta).
    vel_vida: Vec4,
    /// `x` = rotação (rad), `y` = vel_angular (rad/s), `z` = fator_cor (0..1), `w` = quadro_inicial.
    rot_extra: Vec4,
    /// `x` = distância percorrida (`andou`), `yzw` = reservado.
    extra: Vec4,
}

/// Uniform compartilhado entre o compute shader de simulação e o shader de desenho (std140).
#[derive(ShaderType, Clone, Copy, Debug)]
pub struct ConfigEmissorGpu {
    /// `xyz` = posição do emissor no mundo, `w` = dt do quadro.
    pub emissor_pos_dt: Vec4,
    /// Quaternion `(x, y, z, w)` da rotação do emissor no mundo.
    pub emissor_rot: Vec4,
    /// `xyz` = centro local de emissão, `w` = tempo acumulado.
    pub centro_tempo: Vec4,
    /// `xyz` = direção base local normalizada, `w` = abertura em radianos.
    pub direcao_abertura: Vec4,
    /// `x` = gravidade efetiva, `y` = arrasto, `z` = raio, `w` = peso do vento global.
    pub fisica: Vec4,
    /// `xyz` = vetor do vento global `(dx*f, 0, dz*f)`, `w` = turbulência.
    pub vento: Vec4,
    /// `x` = vida_min, `y` = vida_max, `z` = vel_min, `w` = vel_max.
    pub vida_vel: Vec4,
    /// `x` = tam_inicio, `y` = tam_fim, `z` = brilho, `w` = alongamento_velocidade / comprimento traço.
    pub tamanho_brilho: Vec4,
    /// Cor inicial linear RGBA.
    pub cor_inicio: Vec4,
    /// Cor final linear RGBA.
    pub cor_fim: Vec4,
    /// Cor de variação linear RGBA (`w < 0` desativa variação).
    pub cor_variacao: Vec4,
    /// `x` = rot_ini_min, `y` = rot_ini_max, `z` = vel_ang_min, `w` = vel_ang_max (rad).
    pub rotacao: Vec4,
    /// `x` = folha_cols, `y` = folha_lins, `z` = quadros_por_seg, `w` = flags bitmask.
    /// Flags: bit 0 = no_mundo, bit 1 = quadro_inicial_aleatorio, bit 2 = reiniciar,
    /// bit 3 = modo_traco, bits 4..5 = orientacao (0..3), bits 6..7 = forma_emissao (0..3).
    pub folha_flags: Vec4,
    /// `xyz` = meias dimensões / parâmetros da forma de emissão (`Caixa` ou `Cone`/`Circulo`), `w` = borda/superficie (1/0).
    pub forma_params: Vec4,
    /// `x` = capacidade, `y` = spawn_inicio, `z` = spawn_qtd, `w` = semente_quadro.
    pub despacho: UVec4,
}

impl Default for ConfigEmissorGpu {
    fn default() -> Self {
        Self {
            emissor_pos_dt: Vec4::ZERO,
            emissor_rot: Vec4::new(0.0, 0.0, 0.0, 1.0),
            centro_tempo: Vec4::ZERO,
            direcao_abertura: Vec4::new(0.0, 1.0, 0.0, 0.4),
            fisica: Vec4::ZERO,
            vento: Vec4::ZERO,
            vida_vel: Vec4::new(0.5, 1.0, 1.0, 2.0),
            tamanho_brilho: Vec4::new(0.1, 0.02, 1.5, 0.0),
            cor_inicio: Vec4::ONE,
            cor_fim: Vec4::new(1.0, 1.0, 1.0, 0.0),
            cor_variacao: Vec4::new(0.0, 0.0, 0.0, -1.0),
            rotacao: Vec4::ZERO,
            folha_flags: Vec4::new(1.0, 1.0, 0.0, 1.0),
            forma_params: Vec4::ZERO,
            despacho: UVec4::ZERO,
        }
    }
}

/// Material de renderização de partículas em GPU (vertex pulling direto do `ShaderBuffer`).
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct MaterialParticulaGpu {
    #[uniform(0)]
    pub config: ConfigEmissorGpu,
    #[storage(1, read_only)]
    pub particulas: Handle<ShaderBuffer>,
    #[texture(2)]
    #[sampler(3)]
    pub textura: Option<Handle<Image>>,
    pub alpha_mode: AlphaMode,
    pub depth_bias: f32,
}

impl Material for MaterialParticulaGpu {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(Handle::Uuid(ID_SHADER_RENDER_GPU, default()))
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(Handle::Uuid(ID_SHADER_RENDER_GPU, default()))
    }

    fn alpha_mode(&self) -> AlphaMode {
        self.alpha_mode
    }

    fn depth_bias(&self) -> f32 {
        self.depth_bias
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let vertex_layout = layout
            .0
            .get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(0)])?;
        descriptor.vertex.buffers = vec![vertex_layout];
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

const PARTICULAS_COMPUTE_WGSL: &str = r#"
struct ConfigEmissorGpu {
    emissor_pos_dt: vec4<f32>,
    emissor_rot: vec4<f32>,
    centro_tempo: vec4<f32>,
    direcao_abertura: vec4<f32>,
    fisica: vec4<f32>,
    vento: vec4<f32>,
    vida_vel: vec4<f32>,
    tamanho_brilho: vec4<f32>,
    cor_inicio: vec4<f32>,
    cor_fim: vec4<f32>,
    cor_variacao: vec4<f32>,
    rotacao: vec4<f32>,
    folha_flags: vec4<f32>,
    forma_params: vec4<f32>,
    despacho: vec4<u32>,
}

struct ParticulaGpu {
    pos_idade: vec4<f32>,
    vel_vida: vec4<f32>,
    rot_extra: vec4<f32>,
    extra: vec4<f32>,
}

@group(0) @binding(0) var<uniform> cfg: ConfigEmissorGpu;
@group(0) @binding(1) var<storage, read_write> particulas: array<ParticulaGpu>;

fn pcg(v_in: u32) -> u32 {
    let state = v_in * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn rand01(seed: ptr<function, u32>) -> f32 {
    *seed = pcg(*seed);
    return f32(*seed & 0x00FFFFFFu) / 16777216.0;
}

fn qrot(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

fn base_ortonormal(eixo: vec3<f32>) -> mat3x3<f32> {
    let ref_v = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(eixo.y) > 0.9);
    let lado = normalize(cross(ref_v, eixo));
    let outro = cross(eixo, lado);
    return mat3x3<f32>(lado, outro, eixo);
}

fn direcao_cone(eixo: vec3<f32>, abertura: f32, seed: ptr<function, u32>) -> vec3<f32> {
    let b = base_ortonormal(eixo);
    let ang = rand01(seed) * 6.2831853;
    let cos_max = cos(clamp(abertura, 0.0, 3.1415926));
    let cos_t = mix(cos_max, 1.0, rand01(seed));
    let sin_t = sqrt(max(0.0, 1.0 - cos_t * cos_t));
    return normalize(b[0] * (cos(ang) * sin_t) + b[1] * (sin(ang) * sin_t) + b[2] * cos_t);
}

@compute @workgroup_size(64)
fn simular(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    let cap = cfg.despacho.x;
    if idx >= cap {
        return;
    }

    let dt = cfg.emissor_pos_dt.w;
    let flags = u32(cfg.folha_flags.w + 0.5);
    let no_mundo = (flags & 1u) != 0u;
    let quadro_aleatorio = (flags & 2u) != 0u;
    let reiniciar = (flags & 4u) != 0u;
    let forma = (flags >> 6u) & 3u;

    var p = particulas[idx];
    if reiniciar {
        p.vel_vida.w = -1.0;
        particulas[idx] = p;
        return;
    }

    // 1. Atualiza partícula viva
    if p.vel_vida.w > 0.0 {
        let idade = p.pos_idade.w + dt;
        if idade >= p.vel_vida.w {
            p.vel_vida.w = -1.0;
        } else {
            var pos = p.pos_idade.xyz;
            var vel = p.vel_vida.xyz;
            vel.y -= cfg.fisica.x * dt;
            if cfg.fisica.w > 0.0001 {
                let turb = cfg.vento.w * sin(cfg.centro_tempo.w * 2.7 + pos.x * 0.7 + pos.z * 0.9 + f32(idx) * 0.03);
                vel += (cfg.vento.xyz + vec3<f32>(turb, 0.0, -turb * 0.6)) * (cfg.fisica.w * dt);
            }
            if cfg.fisica.y > 0.0 {
                vel *= max(0.0, 1.0 - cfg.fisica.y * dt);
            }
            let passo = vel * dt;
            pos += passo;
            p.pos_idade = vec4<f32>(pos, idade);
            p.vel_vida = vec4<f32>(vel, p.vel_vida.w);
            p.rot_extra.x += p.rot_extra.y * dt;
            p.extra.x += length(passo);
        }
    }

    // 2. Emissão circular sem atômicos
    let spawn_ini = cfg.despacho.y;
    let spawn_qtd = cfg.despacho.z;
    if spawn_qtd > 0u {
        let dist_slot = (idx + cap - (spawn_ini % cap)) % cap;
        if dist_slot < spawn_qtd {
            var seed = pcg(idx ^ (cfg.despacho.w * 1664525u + 1013904223u));
            let eixo = normalize(cfg.direcao_abertura.xyz);
            let b = base_ortonormal(eixo);
            var desvio = vec3<f32>(0.0);
            var dir_local = direcao_cone(eixo, cfg.direcao_abertura.w, &seed);

            if forma == 0u {
                // Esfera
                let r = cfg.fisica.z;
                if r > 0.0 {
                    let u = rand01(&seed) * 6.2831853;
                    let z = rand01(&seed) * 2.0 - 1.0;
                    let s = sqrt(max(0.0, 1.0 - z * z));
                    let d = vec3<f32>(s * cos(u), s * sin(u), z);
                    let mag = r * pow(rand01(&seed), 0.3333333);
                    desvio = d * mag;
                }
            } else if forma == 1u {
                // Caixa
                let h = cfg.forma_params.xyz;
                desvio = vec3<f32>(
                    (rand01(&seed) * 2.0 - 1.0) * h.x,
                    (rand01(&seed) * 2.0 - 1.0) * h.y,
                    (rand01(&seed) * 2.0 - 1.0) * h.z,
                );
            } else if forma == 2u {
                // Círculo
                let ang = rand01(&seed) * 6.2831853;
                let r = cfg.forma_params.x * select(sqrt(rand01(&seed)), 1.0, cfg.forma_params.w > 0.5);
                desvio = b[0] * (cos(ang) * r) + b[1] * (sin(ang) * r);
            } else {
                // Cone
                let ang = rand01(&seed) * 6.2831853;
                let r = cfg.forma_params.x * sqrt(rand01(&seed));
                desvio = b[0] * (cos(ang) * r) + b[1] * (sin(ang) * r);
                dir_local = direcao_cone(eixo, cfg.forma_params.y, &seed);
            }

            let rapidez = mix(cfg.vida_vel.z, cfg.vida_vel.w, rand01(&seed));
            let vida = max(0.01, mix(cfg.vida_vel.x, cfg.vida_vel.y, rand01(&seed)));
            let pos_local = cfg.centro_tempo.xyz + desvio;
            let vel_local = dir_local * rapidez;

            var pos_final = pos_local;
            var vel_final = vel_local;
            if no_mundo {
                pos_final = cfg.emissor_pos_dt.xyz + qrot(cfg.emissor_rot, pos_local);
                vel_final = qrot(cfg.emissor_rot, vel_local);
            }

            let rot_ini = mix(cfg.rotacao.x, cfg.rotacao.y, rand01(&seed));
            let vel_ang = mix(cfg.rotacao.z, cfg.rotacao.w, rand01(&seed));
            let fator_cor = rand01(&seed);
            let total_q = max(1.0, cfg.folha_flags.x * cfg.folha_flags.y);
            let q_ini = select(0.0, floor(rand01(&seed) * total_q), quadro_aleatorio);

            p.pos_idade = vec4<f32>(pos_final, 0.0);
            p.vel_vida = vec4<f32>(vel_final, vida);
            p.rot_extra = vec4<f32>(rot_ini, vel_ang, fator_cor, q_ini);
            p.extra = vec4<f32>(0.0, 0.0, 0.0, 0.0);
        }
    }

    particulas[idx] = p;
}
"#;

const PARTICULAS_RENDER_WESL: &str = r#"
import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::position_world_to_clip;

struct ConfigEmissorGpu {
    emissor_pos_dt: vec4<f32>,
    emissor_rot: vec4<f32>,
    centro_tempo: vec4<f32>,
    direcao_abertura: vec4<f32>,
    fisica: vec4<f32>,
    vento: vec4<f32>,
    vida_vel: vec4<f32>,
    tamanho_brilho: vec4<f32>,
    cor_inicio: vec4<f32>,
    cor_fim: vec4<f32>,
    cor_variacao: vec4<f32>,
    rotacao: vec4<f32>,
    folha_flags: vec4<f32>,
    forma_params: vec4<f32>,
    despacho: vec4<u32>,
}

struct ParticulaGpu {
    pos_idade: vec4<f32>,
    vel_vida: vec4<f32>,
    rot_extra: vec4<f32>,
    extra: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> cfg: ConfigEmissorGpu;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<storage, read> particulas: array<ParticulaGpu>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var tex_particula: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var samp_particula: sampler;

struct EntradaVertice {
    @location(0) canto_id: vec3<f32>,
}

struct SaidaVertice {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) cor: vec4<f32>,
}

fn qrot(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

@vertex
fn vertex(in: EntradaVertice) -> SaidaVertice {
    var out: SaidaVertice;
    let id = u32(in.canto_id.z + 0.5);
    let p = particulas[id];
    let vida = p.vel_vida.w;
    let idade = p.pos_idade.w;
    if vida <= 0.0 || idade >= vida {
        out.clip_pos = vec4<f32>(0.0, 0.0, -2.0, 1.0);
        out.uv = vec2<f32>(0.0);
        out.cor = vec4<f32>(0.0);
        return out;
    }

    let flags = u32(cfg.folha_flags.w + 0.5);
    let no_mundo = (flags & 1u) != 0u;
    let modo_traco = (flags & 8u) != 0u;
    let orient = (flags >> 4u) & 3u;

    var pos = p.pos_idade.xyz;
    var vel = p.vel_vida.xyz;
    if !no_mundo {
        pos = cfg.emissor_pos_dt.xyz + qrot(cfg.emissor_rot, pos);
        vel = qrot(cfg.emissor_rot, vel);
    }

    let t = clamp(idade / vida, 0.0, 1.0);
    let meio = max(0.001, mix(cfg.tamanho_brilho.x, cfg.tamanho_brilho.y, t) * 0.5);

    var cor_ini = cfg.cor_inicio;
    if cfg.cor_variacao.w >= 0.0 {
        cor_ini = mix(cfg.cor_inicio, cfg.cor_variacao, p.rot_extra.z);
    }
    var cor = mix(cor_ini, cfg.cor_fim, t);
    cor = vec4<f32>(cor.rgb * cfg.tamanho_brilho.z, cor.a);

    let olho = view.world_position.xyz;
    let cam_dir = normalize(view.world_from_view[0].xyz);
    let cam_cima = normalize(view.world_from_view[1].xyz);

    var ao_longo = cam_cima;
    var ao_lado = cam_dir;
    var esticar = 0.0;

    if modo_traco {
        let vl = length(vel);
        ao_longo = select(cam_cima, vel / vl, vl > 0.001);
        let para_cam = olho - pos;
        let cr = cross(ao_longo, para_cam);
        ao_lado = select(cam_dir, normalize(cr), length(cr) > 0.001);
        esticar = min(cfg.tamanho_brilho.w, p.extra.x);
    } else {
        if orient == 1u {
            // Cilíndrico em Y
            let flat = vec3<f32>(olho.x - pos.x, 0.0, olho.z - pos.z);
            let p_c = select(vec3<f32>(0.0, 0.0, 1.0), normalize(flat), length(flat) > 0.001);
            ao_longo = vec3<f32>(0.0, 1.0, 0.0);
            ao_lado = normalize(cross(ao_longo, p_c));
        } else if orient == 2u {
            // Pela velocidade
            let vl = length(vel);
            ao_longo = select(cam_cima, vel / vl, vl > 0.001);
            let cr = cross(ao_longo, olho - pos);
            ao_lado = select(cam_dir, normalize(cr), length(cr) > 0.001);
        } else if orient == 3u {
            // Fixo no mundo
            ao_longo = qrot(cfg.emissor_rot, vec3<f32>(0.0, 1.0, 0.0));
            ao_lado = qrot(cfg.emissor_rot, vec3<f32>(1.0, 0.0, 0.0));
        }
        if cfg.tamanho_brilho.w > 0.0 {
            esticar = min(length(vel) * cfg.tamanho_brilho.w, max(p.extra.x, meio * 2.0));
        }
        let ang = p.rot_extra.x;
        if abs(ang) > 0.0001 && orient != 2u {
            let s = sin(ang);
            let c = cos(ang);
            let nl = ao_longo * c + ao_lado * s;
            let nd = ao_lado * c - ao_longo * s;
            ao_longo = nl;
            ao_lado = nd;
        }
    }

    let cx = in.canto_id.x; // -1 ou +1
    let cy = in.canto_id.y; // -1 (atrás) ou +1 (frente)
    let frente = pos + ao_longo * meio;
    let atras = pos - ao_longo * (meio + max(0.0, esticar));
    let centro_eixo = select(atras, frente, cy > 0.0);
    let pos_mundo = centro_eixo + ao_lado * (cx * meio);

    // Quadro da spritesheet
    let cols = max(1.0, cfg.folha_flags.x);
    let lins = max(1.0, cfg.folha_flags.y);
    let total = cols * lins;
    let q_rel = select(floor(t * total), floor(idade * cfg.folha_flags.z), cfg.folha_flags.z > 0.0);
    let q = (q_rel + p.rot_extra.w) % total;
    let col = q % cols;
    let lin = floor(q / cols);
    let u_local = select(0.0, 1.0, cx > 0.0);
    let v_local = select(1.0, 0.0, cy > 0.0);

    out.clip_pos = position_world_to_clip(pos_mundo);
    out.uv = vec2<f32>((col + u_local) / cols, (lin + v_local) / lins);
    out.cor = cor;
    return out;
}

@fragment
fn fragment(in: SaidaVertice) -> @location(0) vec4<f32> {
    let tex = textureSample(tex_particula, samp_particula, in.uv);
    let final_cor = tex * in.cor;
    if final_cor.a <= 0.002 {
        discard;
    }
    return final_cor;
}
"#;

/// Componente no mundo principal extraído para o `RenderApp` para disparar o compute shader.
#[derive(Component, Clone)]
struct DespachoGpuParticulas {
    buffer: Handle<ShaderBuffer>,
    config: ConfigEmissorGpu,
    capacidade: u32,
}

#[derive(Clone)]
struct TrabalhoParticulaGpu {
    buffer_id: AssetId<ShaderBuffer>,
    config: ConfigEmissorGpu,
    capacidade: u32,
}

#[derive(Resource, Default)]
struct TrabalhosParticulasGpu(Vec<TrabalhoParticulaGpu>);

#[derive(Resource)]
struct PipelineComputeParticulas {
    layout: BindGroupLayoutDescriptor,
    pipeline_id: CachedComputePipelineId,
}

#[derive(Resource, Default)]
struct UniformsComputeParticulas(DynamicUniformBuffer<ConfigEmissorGpu>);

fn iniciar_compute_particulas(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    mut suporte_res: Option<ResMut<SuporteGpuRender>>,
    adapter: Res<RenderAdapter>,
    device: Res<RenderDevice>,
) {
    let downlevel = adapter.get_downlevel_capabilities();
    let limits = device.limits();
    let ok = downlevel
        .flags
        .contains(bevy::render::render_resource::DownlevelFlags::COMPUTE_SHADERS)
        && limits.max_storage_buffers_per_shader_stage >= 1
        && limits.max_compute_workgroups_per_dimension >= 1024;
    if let Some(s) = suporte_res.as_deref_mut() {
        s.0.store(ok, Ordering::Relaxed);
    }
    if !ok {
        return;
    }
    let layout = BindGroupLayoutDescriptor::new(
        "chronos_particulas_gpu_compute_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                binding_types::uniform_buffer::<ConfigEmissorGpu>(true),
                binding_types::storage_buffer::<ParticulaGpu>(false),
            ),
        ),
    );
    let pipeline_id = cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some("chronos_particulas_gpu_compute_pipeline".into()),
        layout: vec![layout.clone()],
        shader: Handle::Uuid(ID_SHADER_COMPUTE_GPU, default()),
        entry_point: Some("simular".into()),
        ..default()
    });
    commands.insert_resource(PipelineComputeParticulas {
        layout,
        pipeline_id,
    });
}

#[derive(Resource, Clone)]
struct SuporteGpuRender(Arc<AtomicBool>);

fn extrair_trabalhos_gpu(
    mut trabalhos: ResMut<TrabalhosParticulasGpu>,
    despachos: Extract<Query<&DespachoGpuParticulas>>,
) {
    trabalhos.0.clear();
    for d in &despachos {
        if d.capacidade == 0 {
            continue;
        }
        trabalhos.0.push(TrabalhoParticulaGpu {
            buffer_id: d.buffer.id(),
            config: d.config,
            capacidade: d.capacidade,
        });
    }
}

#[derive(Resource, Default)]
struct PreparadosGpuParticulas(Vec<(AssetId<ShaderBuffer>, u32, u32)>);

fn preparar_compute_particulas(
    trabalhos: Res<TrabalhosParticulasGpu>,
    mut uniforms: ResMut<UniformsComputeParticulas>,
    mut preparados: ResMut<PreparadosGpuParticulas>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    uniforms.0.clear();
    preparados.0.clear();
    for t in &trabalhos.0 {
        let offset = uniforms.0.push(&t.config);
        preparados.0.push((t.buffer_id, t.capacidade, offset));
    }
    if !uniforms.0.is_empty() {
        uniforms.0.write_buffer(&device, &queue);
    }
}

fn executar_compute_particulas(
    preparados: Res<PreparadosGpuParticulas>,
    pipeline_res: Option<Res<PipelineComputeParticulas>>,
    uniforms: Res<UniformsComputeParticulas>,
    buffers_gpu: Res<RenderAssets<GpuShaderBuffer>>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    if preparados.0.is_empty() {
        return;
    }
    let Some(pipe_res) = pipeline_res else {
        return;
    };
    let Some(pipeline) = cache.get_compute_pipeline(pipe_res.pipeline_id) else {
        return;
    };
    let Some(uniform_binding) = uniforms.0.binding() else {
        return;
    };

    let mut bind_groups = Vec::with_capacity(preparados.0.len());
    for &(buf_id, cap, offset) in &preparados.0 {
        let Some(gpu_buf) = buffers_gpu.get(buf_id) else {
            continue;
        };
        let bg = ctx.render_device().create_bind_group(
            Some("chronos_particulas_gpu_bg"),
            &cache.get_bind_group_layout(&pipe_res.layout),
            &BindGroupEntries::sequential((
                uniform_binding.clone(),
                gpu_buf.buffer.as_entire_binding(),
            )),
        );
        bind_groups.push((bg, cap.div_ceil(64), offset));
    }
    if bind_groups.is_empty() {
        return;
    }

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let encoder = ctx.command_encoder();
    let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
        label: Some("chronos_particulas_gpu"),
        timestamp_writes: None,
    });
    pass.set_pipeline(pipeline);
    let span = diagnostics.time_span(&mut pass, "chronos_particulas_gpu");
    for (bg, grupos, offset) in &bind_groups {
        pass.set_bind_group(0, bg, &[*offset]);
        pass.dispatch_workgroups(*grupos, 1, 1);
    }
    span.end(&mut pass);
}

/// Estado por emissor GPU no mundo principal (ZERO loop por partícula na CPU!).
#[derive(Component)]
struct EmissorGpuEntidade {
    dono: Entity,
    indice: usize,
    capacidade: u32,
    material: Handle<MaterialParticulaGpu>,
    cursor: u32,
    resto: f32,
    tempo: f32,
    quadro: u32,
    iniciado: bool,
    chave_textura: (
        Option<String>,
        Option<String>,
        crate::visual::Amostragem,
        u32,
    ),
    textura_cache: Handle<Image>,
    /// Lotes `(quantidade, expira_em)` para contar partículas vivas com precisão sem GPU readback.
    lotes_vivos: VecDeque<(u32, f32)>,
}

/// Malhas de template compartilhadas por capacidade (`N` quads de 4 vértices).
#[derive(Resource, Default)]
struct MalhasTemplateGpu(HashMap<u32, Handle<Mesh>>);

fn malha_template(capacidade: u32) -> Mesh {
    let n = capacidade as usize;
    let mut pos = Vec::with_capacity(n * 4);
    let mut idx = Vec::with_capacity(n * 6);
    for i in 0..n {
        let base = (i * 4) as u32;
        let fid = i as f32;
        pos.push([-1.0, -1.0, fid]);
        pos.push([1.0, -1.0, fid]);
        pos.push([1.0, 1.0, fid]);
        pos.push([-1.0, 1.0, fid]);
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let mut malha = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    malha.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    malha.insert_indices(Indices::U32(idx));
    malha
}

fn cor_lin(c: (u8, u8, u8, u8)) -> Vec4 {
    let l = Color::srgba_u8(c.0, c.1, c.2, c.3).to_linear();
    Vec4::new(l.red, l.green, l.blue, l.alpha)
}

#[allow(clippy::too_many_arguments)]
fn montar_config_gpu(
    p: &Particulas,
    tr: &Transform,
    dt: f32,
    tempo: f32,
    gravidade_mundo: f32,
    vento: Vec4,
    brilho: f32,
    capacidade: u32,
    spawn_ini: u32,
    spawn_qtd: u32,
    quadro: u32,
    reiniciar: bool,
) -> ConfigEmissorGpu {
    let dir = Vec3::from(p.direcao).try_normalize().unwrap_or(Vec3::Y);
    let (forma_id, forma_params) = match p.emissao {
        FormaDeEmissao::Esfera | FormaDeEmissao::Malha => (0u32, Vec4::ZERO),
        FormaDeEmissao::Caixa { tamanho } => (
            1u32,
            Vec4::new(tamanho.0 * 0.5, tamanho.1 * 0.5, tamanho.2 * 0.5, 0.0),
        ),
        FormaDeEmissao::Anel => (2u32, Vec4::new(p.raio.max(0.0), 0.0, 0.0, 1.0)),
        FormaDeEmissao::Cone => (
            3u32,
            Vec4::new(
                p.raio.max(0.0),
                p.abertura.clamp(0.0, 89.0).to_radians(),
                0.0,
                0.0,
            ),
        ),
    };
    let orient_id = match p.orientacao {
        OrientacaoDaParticula::BillboardEsferico => 0u32,
        OrientacaoDaParticula::BillboardCilindrico => 1u32,
        OrientacaoDaParticula::PelaVelocidade => 2u32,
        OrientacaoDaParticula::FixoNoMundo => 3u32,
    };
    let (modo_traco, along) = match p.forma {
        FormaDaParticula::Traco { comprimento } => (true, comprimento.max(0.0)),
        FormaDaParticula::Ponto => (false, p.alongamento_velocidade.max(0.0)),
    };
    let mut flags = 0u32;
    if p.no_mundo {
        flags |= 1;
    }
    if p.quadro_inicial_aleatorio {
        flags |= 2;
    }
    if reiniciar {
        flags |= 4;
    }
    if modo_traco {
        flags |= 8;
    }
    flags |= (orient_id & 3) << 4;
    flags |= (forma_id & 3) << 6;

    let (v_min, v_max) = (
        p.vida.0.min(p.vida.1).max(0.01),
        p.vida.0.max(p.vida.1).max(0.01),
    );
    let (s_min, s_max) = (
        p.velocidade.0.min(p.velocidade.1).max(0.0),
        p.velocidade.0.max(p.velocidade.1).max(0.0),
    );
    let vento_dir = Vec3::new(vento.x * vento.z, 0.0, vento.y * vento.z);

    ConfigEmissorGpu {
        emissor_pos_dt: Vec4::new(tr.translation.x, tr.translation.y, tr.translation.z, dt),
        emissor_rot: Vec4::new(tr.rotation.x, tr.rotation.y, tr.rotation.z, tr.rotation.w),
        centro_tempo: Vec4::new(p.centro.0, p.centro.1, p.centro.2, tempo),
        direcao_abertura: Vec4::new(
            dir.x,
            dir.y,
            dir.z,
            p.abertura.clamp(0.0, 180.0).to_radians(),
        ),
        fisica: Vec4::new(
            p.gravidade * gravidade_mundo,
            p.arrasto.max(0.0),
            p.raio.max(0.0),
            p.vento.clamp(0.0, 5.0),
        ),
        vento: Vec4::new(vento_dir.x, vento_dir.y, vento_dir.z, vento.w),
        vida_vel: Vec4::new(v_min, v_max, s_min, s_max),
        tamanho_brilho: Vec4::new(
            p.tamanho.0.max(0.001),
            p.tamanho.1.max(0.001),
            brilho,
            along,
        ),
        cor_inicio: cor_lin(p.cor),
        cor_fim: cor_lin(p.cor_final),
        cor_variacao: p
            .cor_variacao
            .map_or(Vec4::new(0.0, 0.0, 0.0, -1.0), cor_lin),
        rotacao: Vec4::new(
            p.rotacao_inicial.0.to_radians(),
            p.rotacao_inicial.1.to_radians(),
            p.velocidade_angular.0.to_radians(),
            p.velocidade_angular.1.to_radians(),
        ),
        folha_flags: Vec4::new(
            p.folha.0.clamp(1, 64) as f32,
            p.folha.1.clamp(1, 64) as f32,
            p.quadros_por_segundo.max(0.0),
            flags as f32,
        ),
        forma_params,
        despacho: UVec4::new(capacidade, spawn_ini, spawn_qtd, quadro),
    }
}

/// Rajadas pendentes destinadas a emissores GPU (preenchido por `Emissores::pedir` / scripts).
#[derive(Resource, Default)]
pub struct RajadasGpuPendentes(pub HashMap<Entity, Vec<(Option<u32>, Option<u64>)>>);

#[derive(SystemParam)]
struct RecursosParticulasGpu<'w> {
    suporte: Res<'w, SuporteParticulasGpu>,
    contagem: ResMut<'w, ContagemParticulasGpu>,
    templates: ResMut<'w, MalhasTemplateGpu>,
    rajadas_pendentes: ResMut<'w, RajadasGpuPendentes>,
    tempo: Res<'w, Time>,
    jogo: Option<Res<'w, Jogo>>,
    mundo: Option<Res<'w, Mundo>>,
    previa: Option<Res<'w, PreviaDeParticulas>>,
    vento: Option<Res<'w, VentoAtivo>>,
    config_proj: Option<Res<'w, crate::config::ConfigDoProjeto>>,
    malhas: Option<ResMut<'w, Assets<Mesh>>>,
    buffers: Option<ResMut<'w, Assets<ShaderBuffer>>>,
    materiais: Option<ResMut<'w, Assets<MaterialParticulaGpu>>>,
    imagens: Option<ResMut<'w, Assets<Image>>>,
    texturas: Option<ResMut<'w, Texturas>>,
    projeto: Option<Res<'w, Projeto>>,
    versao: Option<Res<'w, VersaoDosMateriais>>,
    bloom_exp: Option<Res<'w, BloomExplicitoAtivo>>,
}

type ObjetosComParticulasGpu<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static Particulas, &'static Transform),
    Or<(
        With<NaCena>,
        With<crate::visual::clima::PrecipitacaoDoClima>,
    )>,
>;

#[allow(clippy::too_many_arguments)]
fn sincronizar_particulas_gpu(
    mut commands: Commands,
    mut rec: RecursosParticulasGpu,
    objetos: ObjetosComParticulasGpu,
    mut desenhos: Query<(
        Entity,
        &mut EmissorGpuEntidade,
        &mut DespachoGpuParticulas,
        &mut Visibility,
    )>,
    mut ponto: Local<Option<Handle<Image>>>,
    mut antes_rodando: Local<bool>,
) {
    rec.contagem.emissores = 0;
    rec.contagem.ativas = 0;

    if !rec.suporte.suportado() {
        for (ent, _, _, _) in &desenhos {
            commands.entity(ent).despawn();
        }
        return;
    }

    let (Some(malhas), Some(buffers), Some(materiais), Some(mut imagens)) = (
        rec.malhas.as_deref_mut(),
        rec.buffers.as_deref_mut(),
        rec.materiais.as_deref_mut(),
        rec.imagens.as_deref_mut(),
    ) else {
        return;
    };

    let rodando = rec.jogo.as_deref().is_some_and(Jogo::rodando);
    let pausado = rec.jogo.as_deref().is_some_and(|j| j.pausa_do_jogo);
    let escala_tempo = rec.jogo.as_deref().map_or(1.0, |j| j.escala_do_tempo);
    let trocou_play = *antes_rodando != rodando;
    *antes_rodando = rodando;

    let dt_base = rec.tempo.delta_secs().min(0.1);
    let gravidade = rec.config_proj.as_deref().map_or(9.81, |c| c.gravidade);
    let vento = rec.vento.as_deref().map_or(Vec4::ZERO, VentoAtivo::uniform);
    let versao_mat = rec.versao.as_deref().map_or(0, |v| v.0);
    let objeto_previa = rec
        .previa
        .as_deref()
        .and_then(|pr| pr.objeto)
        .filter(|_| !rodando);

    let ponto = ponto
        .get_or_insert_with(|| imagens.add(ponto_macio()))
        .clone();

    let brilho_efetivo = |p: &Particulas| -> f32 {
        let base = p.brilho.max(0.0);
        if let Some(be) = rec.bloom_exp.as_deref()
            && be.ativo
        {
            if p.bloom_explicito {
                base.max(be.limiar_explicito + 1.0)
            } else {
                base.min((be.limiar_explicito - 1.0).max(0.5))
            }
        } else {
            base
        }
    };

    let mut carregar_tex = |p: &Particulas| -> Handle<Image> {
        if let Some(arquivo) = &p.textura
            && let (Some(texs), Some(proj)) = (rec.texturas.as_deref_mut(), rec.projeto.as_deref())
            && let Some(h) =
                texs.carregar_particula(&proj.raiz, arquivo, &p.amostragem, &mut imagens)
        {
            return h;
        }
        ponto.clone()
    };

    // Coleta os emissores GPU esperados neste quadro.
    let mut desejados: HashMap<(Entity, usize), (&Particulas, &Transform)> = HashMap::new();
    for (ent, p, tr) in &objetos {
        for (idx, def) in p.emissores().enumerate() {
            if def.modo == ModoSimulacaoParticulas::Gpu {
                desejados.insert((ent, idx), (def, tr));
            }
        }
    }

    let mut existentes: HashMap<(Entity, usize), Entity> = HashMap::new();
    for (ent_des, mut em, mut desp, mut vis) in &mut desenhos {
        let chave = (em.dono, em.indice);
        let Some(&(def, tr)) = desejados.get(&chave) else {
            commands.entity(ent_des).despawn();
            continue;
        };
        let cap_desejada = def.maximo.clamp(1, MAXIMO_GPU);
        if em.capacidade != cap_desejada {
            commands.entity(ent_des).despawn();
            continue;
        }
        existentes.insert(chave, ent_des);

        let ativo_neste_modo = rodando || objeto_previa == Some(em.dono);
        if !ativo_neste_modo {
            vis.set_if_neq(Visibility::Hidden);
            em.lotes_vivos.clear();
            em.iniciado = false;
            desp.capacidade = 0;
            continue;
        }
        vis.set_if_neq(Visibility::Inherited);

        let reiniciar = trocou_play;
        if reiniciar {
            em.lotes_vivos.clear();
            em.resto = 0.0;
            em.iniciado = false;
        }

        let dt = if rodando && pausado {
            0.0
        } else if !rodando || def.tempo_real {
            dt_base
        } else {
            dt_base * escala_tempo
        };
        em.tempo += dt;
        em.quadro = em.quadro.wrapping_add(1);

        let emitindo_script = rodando
            .then(|| {
                rec.mundo
                    .as_deref()?
                    .estados
                    .get(&em.dono)?
                    .variaveis
                    .get("emitindo")?
                    .as_bool()
                    .ok()
            })
            .flatten();
        let emitindo = if !rodando {
            true
        } else {
            emitindo_script.unwrap_or(def.emitindo)
        };

        let mut spawn_qtd = 0u32;
        if !em.iniciado {
            em.iniciado = true;
            if def.ao_iniciar || !rodando {
                spawn_qtd = spawn_qtd.saturating_add(def.rajada);
            }
        }
        if let Some(lista) = rec.rajadas_pendentes.0.get_mut(&em.dono) {
            let meu_nome = chave_do_nome(&def.nome);
            lista.retain(|(qtd, alvo)| {
                let bate = alvo.is_none_or(|n| n == meu_nome);
                if bate {
                    spawn_qtd = spawn_qtd.saturating_add(qtd.unwrap_or(def.rajada));
                }
                !bate
            });
        }
        if emitindo && def.por_segundo > 0.0 && dt > 0.0 {
            em.resto += def.por_segundo * dt;
            let inteiro = em.resto.floor();
            em.resto -= inteiro;
            spawn_qtd = spawn_qtd.saturating_add(inteiro as u32);
        } else if !emitindo {
            em.resto = 0.0;
        }
        spawn_qtd = spawn_qtd.min(em.capacidade);

        let spawn_ini = em.cursor;
        em.cursor = (em.cursor + spawn_qtd) % em.capacidade;

        if spawn_qtd > 0 {
            let vida_media = ((def.vida.0 + def.vida.1) * 0.5).max(0.05);
            let expira_em = em.tempo + vida_media;
            em.lotes_vivos.push_back((spawn_qtd, expira_em));
        }
        while em
            .lotes_vivos
            .front()
            .is_some_and(|(_, exp)| *exp <= em.tempo)
        {
            em.lotes_vivos.pop_front();
        }
        let vivas: usize = em
            .lotes_vivos
            .iter()
            .map(|(q, _)| *q as usize)
            .sum::<usize>()
            .min(em.capacidade as usize);

        rec.contagem.emissores += 1;
        rec.contagem.ativas += vivas;

        let chave_tex = (
            def.textura.clone(),
            def.material.clone(),
            def.amostragem.clone(),
            versao_mat,
        );
        if em.chave_textura != chave_tex {
            em.chave_textura = chave_tex;
            em.textura_cache = carregar_tex(def);
        }

        let cfg = montar_config_gpu(
            def,
            tr,
            dt,
            em.tempo,
            gravidade,
            vento,
            brilho_efetivo(def),
            em.capacidade,
            spawn_ini,
            spawn_qtd,
            em.quadro,
            reiniciar,
        );
        desp.config = cfg;
        desp.capacidade = em.capacidade;

        if let Some(mut mat) = materiais.get_mut(&em.material) {
            mat.config = cfg;
            mat.alpha_mode = modo_de(def);
            mat.depth_bias = def.suavizar_intersecao.clamp(0.0, 10.0);
            mat.textura = Some(em.textura_cache.clone());
        }
    }

    // Cria novos emissores GPU que ainda não existem.
    for ((dono, indice), (def, tr)) in desejados {
        if existentes.contains_key(&(dono, indice)) {
            continue;
        }
        let cap = def.maximo.clamp(1, MAXIMO_GPU);
        let malha_h = rec
            .templates
            .0
            .entry(cap)
            .or_insert_with(|| malhas.add(malha_template(cap)))
            .clone();
        let mut dados_iniciais = Vec::with_capacity((cap as usize) * 4);
        for _ in 0..cap {
            dados_iniciais.push(Vec4::ZERO);
            dados_iniciais.push(Vec4::new(0.0, 0.0, 0.0, -1.0));
            dados_iniciais.push(Vec4::ZERO);
            dados_iniciais.push(Vec4::ZERO);
        }
        let buffer_h = buffers.add(ShaderBuffer::new(
            dados_iniciais,
            RenderAssetUsages::default(),
        ));
        let tex_h = carregar_tex(def);
        let cfg = montar_config_gpu(
            def,
            tr,
            0.0,
            0.0,
            gravidade,
            vento,
            brilho_efetivo(def),
            cap,
            0,
            0,
            1,
            false,
        );
        let mat_h = materiais.add(MaterialParticulaGpu {
            config: cfg,
            particulas: buffer_h.clone(),
            textura: Some(tex_h.clone()),
            alpha_mode: modo_de(def),
            depth_bias: def.suavizar_intersecao.clamp(0.0, 10.0),
        });
        let chave_tex = (
            def.textura.clone(),
            def.material.clone(),
            def.amostragem.clone(),
            versao_mat,
        );
        commands.spawn((
            EmissorGpuEntidade {
                dono,
                indice,
                capacidade: cap,
                material: mat_h.clone(),
                cursor: 0,
                resto: 0.0,
                tempo: 0.0,
                quadro: 1,
                iniciado: false,
                chave_textura: chave_tex,
                textura_cache: tex_h,
                lotes_vivos: VecDeque::new(),
            },
            DespachoGpuParticulas {
                buffer: buffer_h,
                config: cfg,
                capacidade: cap,
            },
            Mesh3d(malha_h),
            MeshMaterial3d(mat_h),
            Transform::default(),
            Visibility::Hidden,
            NoFrustumCulling,
            NotShadowCaster,
        ));
    }
    rec.rajadas_pendentes.0.clear();
}

pub struct ParticulasGpuPlugin;

impl Plugin for ParticulasGpuPlugin {
    fn build(&self, app: &mut App) {
        let suporte = Arc::new(AtomicBool::new(false));
        app.insert_resource(SuporteParticulasGpu(suporte.clone()))
            .init_resource::<ContagemParticulasGpu>()
            .init_resource::<MalhasTemplateGpu>()
            .init_resource::<RajadasGpuPendentes>()
            .add_systems(
                PostUpdate,
                sincronizar_particulas_gpu.after(TransformSystems::Propagate),
            );

        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(
                ID_SHADER_COMPUTE_GPU,
                Shader::from_wgsl(
                    PARTICULAS_COMPUTE_WGSL,
                    "chronos/particulas_gpu_compute.wgsl",
                ),
            );
            let _ = shaders.insert(
                ID_SHADER_RENDER_GPU,
                Shader::from_wesl(PARTICULAS_RENDER_WESL, "chronos/particulas_gpu_render.wesl"),
            );
        }

        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .insert_resource(SuporteGpuRender(suporte))
                .init_resource::<TrabalhosParticulasGpu>()
                .init_resource::<PreparadosGpuParticulas>()
                .init_resource::<UniformsComputeParticulas>()
                .add_systems(RenderStartup, iniciar_compute_particulas)
                .add_systems(ExtractSchedule, extrair_trabalhos_gpu)
                .add_systems(
                    Render,
                    preparar_compute_particulas.in_set(RenderSystems::Prepare),
                )
                .add_systems(
                    RenderGraph,
                    executar_compute_particulas.in_set(RenderGraphSystems::Begin),
                );
            app.add_plugins(MaterialPlugin::<MaterialParticulaGpu>::default());
        } else {
            app.init_asset::<MaterialParticulaGpu>();
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn modo_simulacao_particulas_padrao_cpu_e_ron_retrocompativel() {
        assert_eq!(
            ModoSimulacaoParticulas::default(),
            ModoSimulacaoParticulas::Cpu
        );
        let p: Particulas = ron::from_str("(emitindo: true, maximo: 100)").unwrap();
        assert_eq!(p.modo, ModoSimulacaoParticulas::Cpu);
        assert_eq!(p.vento, 0.0);

        let gpu = Particulas {
            modo: ModoSimulacaoParticulas::Gpu,
            maximo: 20_000,
            vento: 1.5,
            ..default()
        };
        let ron = ron::to_string(&gpu).unwrap();
        let lido: Particulas = ron::from_str(&ron).unwrap();
        assert_eq!(lido.modo, ModoSimulacaoParticulas::Gpu);
        assert_eq!(lido.maximo, 20_000);
        assert!((lido.vento - 1.5).abs() < 1e-6);
    }

    #[test]
    fn suporte_headless_desligado_por_padrao_e_malha_template_valida() {
        let s = SuporteParticulasGpu::default();
        assert!(!s.suportado());
        let m = malha_template(10);
        assert_eq!(m.count_vertices(), 40);
    }
}
