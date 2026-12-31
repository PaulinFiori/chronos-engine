//! Sistema de Água 3D realista e estilizada/PSX (G23).
//!
//! Fornece `ConfigAgua` (anexável em `Visual::agua`), malha subdividida com ondas
//! sincronizadas entre vertex shader e CPU, absorção de cor por profundidade e
//! espuma automática nas bordas via `DepthPrepass` (com fallback limpo sem prepass),
//! reflexos PBR do céu/probes e consulta exata `altura_da_agua(x, z)` para Rhai.

use bevy::{
    asset::{RenderAssetUsages, uuid::Uuid},
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::{
        RenderApp,
        render_resource::{
            AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
        },
    },
    shader::Shader,
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::NaCena,
    jogo::Jogo,
    visual::{Visual, clima::VentoAtivo},
};

const ID_SHADER_AGUA: Uuid = Uuid::from_u128(0xC4_80_23_00_00_00_00_01_u128);

/// Estilo visual da superfície de água.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EstiloDeAgua {
    /// Ondas suaves, Fresnel físico, absorção contínua e reflexo PBR completo.
    #[default]
    Realista,
    /// Faixas de cor/espuma estilizadas (toon/cel) com brilho nítido.
    Estilizado,
    /// Estética retrô/PSX com pixelização de UV/ondulação e quantização de cor.
    RetroPsx,
}

impl EstiloDeAgua {
    pub const TODOS: [Self; 3] = [Self::Realista, Self::Estilizado, Self::RetroPsx];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Realista => "Realista (PBR)",
            Self::Estilizado => "Estilizado (Toon)",
            Self::RetroPsx => "Retrô / PSX",
        }
    }

    fn codigo(self) -> f32 {
        match self {
            Self::Realista => 0.0,
            Self::Estilizado => 1.0,
            Self::RetroPsx => 2.0,
        }
    }
}

/// Configuração serializável de uma superfície de água (anexável em `Visual::agua`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigAgua {
    pub ativo: bool,
    /// Largura (X) e comprimento (Z) da superfície em metros.
    pub tamanho: (f32, f32),
    /// Subdivisões por lado da malha (4 a 128; maior = ondas mais suaves).
    pub subdivisoes: u32,
    pub estilo: EstiloDeAgua,
    /// Cor da água rasa (próxima ao fundo/bordas).
    pub cor_rasa: (u8, u8, u8),
    /// Cor da água profunda.
    pub cor_profunda: (u8, u8, u8),
    /// Cor da espuma nas bordas e cristas.
    pub cor_espuma: (u8, u8, u8),
    /// Profundidade (em metros) em que a água transita de rasa para profunda.
    pub profundidade_absorcao: f32,
    /// Opacidade máxima da água profunda (`0.0..=1.0`).
    pub opacidade: f32,
    /// Largura/profundidade (em metros) da espuma automática nas interseções.
    pub espuma_borda: f32,
    /// Amplitude vertical das ondas (em metros).
    pub altura_ondas: f32,
    /// Frequência espacial das ondas.
    pub frequencia_ondas: f32,
    /// Velocidade de propagação das ondas.
    pub velocidade_ondas: f32,
    /// Acopla direção e agitação das ondas ao `VentoAtivo` global (G22).
    pub seguir_vento: bool,
    /// Direção manual `(x, z)` usada quando `seguir_vento == false` ou vento zerado.
    pub direcao_ondas: (f32, f32),
    /// Rugosidade PBR (menor = reflexos mais espelhados).
    pub rugosidade: f32,
    /// Intensidade de reflexo Fresnel/especular (`0.0..=1.0`).
    pub reflexo: f32,
    /// Intensidade da distorção/ondulação visual da superfície (`0.0..=1.0`).
    pub distorcao: f32,
    /// Densidade da grade de pixelização no modo retrô (`0` = automático no RetroPsx).
    pub pixelizacao: f32,
}

impl Default for ConfigAgua {
    fn default() -> Self {
        Self {
            ativo: true,
            tamanho: (20.0, 20.0),
            subdivisoes: 48,
            estilo: EstiloDeAgua::Realista,
            cor_rasa: (46, 176, 186),
            cor_profunda: (12, 48, 88),
            cor_espuma: (235, 246, 255),
            profundidade_absorcao: 3.5,
            opacidade: 0.88,
            espuma_borda: 0.65,
            altura_ondas: 0.16,
            frequencia_ondas: 0.65,
            velocidade_ondas: 1.15,
            seguir_vento: true,
            direcao_ondas: (1.0, 0.35),
            rugosidade: 0.10,
            reflexo: 0.80,
            distorcao: 0.25,
            pixelizacao: 0.0,
        }
    }
}

impl ConfigAgua {
    pub fn conferir(&self) -> Result<(), String> {
        let faixa = |nome: &str, v: f32, min: f32, max: f32| {
            if v.is_finite() && (min..=max).contains(&v) {
                Ok(())
            } else {
                Err(format!("{nome} precisa ficar entre {min} e {max}"))
            }
        };
        faixa("agua.tamanho.0", self.tamanho.0, 0.1, 10_000.0)?;
        faixa("agua.tamanho.1", self.tamanho.1, 0.1, 10_000.0)?;
        if !(4..=128).contains(&self.subdivisoes) {
            return Err("agua.subdivisoes precisa ficar entre 4 e 128".into());
        }
        faixa(
            "agua.profundidade_absorcao",
            self.profundidade_absorcao,
            0.05,
            500.0,
        )?;
        faixa("agua.opacidade", self.opacidade, 0.0, 1.0)?;
        faixa("agua.espuma_borda", self.espuma_borda, 0.0, 20.0)?;
        faixa("agua.altura_ondas", self.altura_ondas, 0.0, 20.0)?;
        faixa("agua.frequencia_ondas", self.frequencia_ondas, 0.01, 20.0)?;
        faixa("agua.velocidade_ondas", self.velocidade_ondas, 0.0, 20.0)?;
        faixa("agua.rugosidade", self.rugosidade, 0.02, 1.0)?;
        faixa("agua.reflexo", self.reflexo, 0.0, 1.0)?;
        faixa("agua.distorcao", self.distorcao, 0.0, 2.0)?;
        faixa("agua.pixelizacao", self.pixelizacao, 0.0, 256.0)?;
        Ok(())
    }

    /// Resolve direção e velocidade efetivas considerando o vento global (G22).
    pub fn direcao_e_velocidade(&self, vento: Option<&VentoAtivo>) -> (Vec2, f32, f32) {
        if self.seguir_vento
            && let Some(v) = vento
            && v.forca_efetiva > 0.05
        {
            let fator = (1.0 + v.forca_efetiva * 0.14).clamp(1.0, 3.0);
            return (
                v.direcao.normalize_or_zero(),
                self.velocidade_ondas * fator,
                self.altura_ondas * (1.0 + v.forca_efetiva * 0.06).clamp(1.0, 2.2),
            );
        }
        let d = Vec2::new(self.direcao_ondas.0, self.direcao_ondas.1);
        let dir = if d.length_squared() > 1e-6 {
            d.normalize()
        } else {
            Vec2::X
        };
        (dir, self.velocidade_ondas, self.altura_ondas)
    }
}

/// Função matemática exata das ondas (idêntica na CPU para `altura_da_agua` e no vertex shader WGSL).
pub fn altura_onda_ponto(
    wx: f32,
    wz: f32,
    dir: Vec2,
    tempo: f32,
    altura: f32,
    freq: f32,
    vel: f32,
) -> f32 {
    if altura <= 1e-5 {
        return 0.0;
    }
    let d1 = dir;
    let d2 = Vec2::new(dir.x * 0.788 - dir.y * 0.616, dir.x * 0.616 + dir.y * 0.788);
    let d3 = Vec2::new(
        dir.x * 0.616 + dir.y * 0.788,
        -dir.x * 0.788 + dir.y * 0.616,
    );
    let p1 = (wx * d1.x + wz * d1.y) * freq + tempo * vel * 1.4;
    let p2 = (wx * d2.x + wz * d2.y) * (freq * 1.55) + tempo * vel * 1.9 + 1.3;
    let p3 = (wx * d3.x + wz * d3.y) * (freq * 2.4) - tempo * vel * 2.3 + 2.7;
    altura * (0.52 * p1.sin() + 0.30 * p2.sin() + 0.18 * p3.sin())
}

/// Retrato de uma superfície de água ativa para consultas rápidas em Rhai (`altura_da_agua`).
#[derive(Debug, Clone)]
pub struct SuperficieAguaAtiva {
    pub inv_matriz: Mat4,
    pub meia_x: f32,
    pub meia_z: f32,
    pub y_base: f32,
    pub escala_y: f32,
    pub dir: Vec2,
    pub altura: f32,
    pub freq: f32,
    pub vel: f32,
    pub tempo: f32,
}

impl SuperficieAguaAtiva {
    pub fn altura_em(&self, x: f32, z: f32) -> Option<f32> {
        let local = self
            .inv_matriz
            .transform_point3(Vec3::new(x, self.y_base, z));
        if local.x.abs() > self.meia_x || local.z.abs() > self.meia_z {
            return None;
        }
        let onda = altura_onda_ponto(x, z, self.dir, self.tempo, self.altura, self.freq, self.vel);
        Some(self.y_base + onda * self.escala_y)
    }
}

/// Recurso com todas as superfícies de água ativas no quadro (funciona inclusive em `--servidor`).
#[derive(Resource, Default, Clone)]
pub struct AguasAtivas {
    pub superficies: Vec<SuperficieAguaAtiva>,
}

impl AguasAtivas {
    /// Devolve a maior altura de água encontrada no ponto `(x, z)` do mundo.
    pub fn altura_em(&self, x: f32, z: f32) -> Option<f32> {
        self.superficies
            .iter()
            .filter_map(|s| s.altura_em(x, z))
            .reduce(f32::max)
    }
}

/// Uniform GPU enviado ao shader da água (std140).
#[derive(ShaderType, Debug, Clone, Copy, PartialEq)]
pub struct UniformAgua {
    /// `rgb` = cor rasa linear, `a` = opacidade máxima.
    pub cor_rasa: Vec4,
    /// `rgb` = cor profunda linear, `a` = profundidade de absorção.
    pub cor_profunda: Vec4,
    /// `rgb` = cor espuma linear, `a` = largura da espuma de borda.
    pub cor_espuma: Vec4,
    /// `xy` = direção das ondas, `z` = altura, `w` = frequência.
    pub ondas_a: Vec4,
    /// `x` = velocidade, `y` = tempo sincronizado, `z` = estilo (0/1/2), `w` = pixelização.
    pub ondas_b: Vec4,
    /// `x` = reflexo Fresnel, `y` = distorção, `z` = rugosidade, `w` = reservado.
    pub superficie: Vec4,
}

impl Default for UniformAgua {
    fn default() -> Self {
        Self {
            cor_rasa: Vec4::new(0.05, 0.45, 0.50, 0.88),
            cor_profunda: Vec4::new(0.01, 0.04, 0.12, 3.5),
            cor_espuma: Vec4::new(0.9, 0.96, 1.0, 0.65),
            ondas_a: Vec4::new(1.0, 0.0, 0.16, 0.65),
            ondas_b: Vec4::new(1.15, 0.0, 0.0, 0.0),
            superficie: Vec4::new(0.8, 0.25, 0.1, 0.0),
        }
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct ExtensaoAgua {
    #[uniform(100)]
    pub dados: UniformAgua,
}

pub type MaterialDeAgua = ExtendedMaterial<StandardMaterial, ExtensaoAgua>;

impl MaterialExtension for ExtensaoAgua {
    fn enable_shadows() -> bool {
        false
    }

    fn enable_prepass() -> bool {
        false
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let shader = Handle::Uuid(ID_SHADER_AGUA, default());
        descriptor.vertex.shader = shader.clone();
        if let Some(frag) = &mut descriptor.fragment {
            frag.shader = shader;
        }
        Ok(())
    }
}

const SHADER_AGUA_WESL: &str = r#"
import bevy_pbr::render::{
    mesh_functions,
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_view_bindings::view,
    view_transformations::{position_world_to_clip, depth_ndc_to_view_z},
};
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

struct UniformAgua {
    cor_rasa: vec4<f32>,
    cor_profunda: vec4<f32>,
    cor_espuma: vec4<f32>,
    ondas_a: vec4<f32>,
    ondas_b: vec4<f32>,
    superficie: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> agua: UniformAgua;

fn onda_agua(wx: f32, wz: f32) -> vec3<f32> {
    let dir = agua.ondas_a.xy;
    let altura = agua.ondas_a.z;
    let freq = agua.ondas_a.w;
    let vel = agua.ondas_b.x;
    let tempo = agua.ondas_b.y;
    if altura <= 0.00001 {
        return vec3<f32>(0.0, 0.0, 0.0);
    }
    let d1 = dir;
    let d2 = vec2<f32>(dir.x * 0.788 - dir.y * 0.616, dir.x * 0.616 + dir.y * 0.788);
    let d3 = vec2<f32>(dir.x * 0.616 + dir.y * 0.788, -dir.x * 0.788 + dir.y * 0.616);

    let f1 = freq;
    let f2 = freq * 1.55;
    let f3 = freq * 2.4;

    let p1 = (wx * d1.x + wz * d1.y) * f1 + tempo * vel * 1.4;
    let p2 = (wx * d2.x + wz * d2.y) * f2 + tempo * vel * 1.9 + 1.3;
    let p3 = (wx * d3.x + wz * d3.y) * f3 - tempo * vel * 2.3 + 2.7;

    let h = altura * (0.52 * sin(p1) + 0.30 * sin(p2) + 0.18 * sin(p3));
    let dh1 = altura * 0.52 * f1 * cos(p1);
    let dh2 = altura * 0.30 * f2 * cos(p2);
    let dh3 = altura * 0.18 * f3 * cos(p3);
    let dh_dx = dh1 * d1.x + dh2 * d2.x + dh3 * d3.x;
    let dh_dz = dh1 * d1.y + dh2 * d2.y + dh3 * d3.y;
    return vec3<f32>(h, dh_dx, dh_dz);
}

@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(vertex_in, vertex_in.instance_index);
    let wfl = mesh_functions::get_world_from_local(vertex_in.instance_index);
    var wp = mesh_functions::mesh_position_local_to_world(wfl, vec4<f32>(v.position, 1.0));
    let res = onda_agua(wp.x, wp.z);
    wp.y += res.x;
    out.world_position = wp;
    out.position = position_world_to_clip(wp.xyz);
    out.world_normal = normalize(vec3<f32>(-res.y, 1.0, -res.z));
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
    return out;
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let estilo = agua.ondas_b.z;
    let tempo = agua.ondas_b.y;
    let vel = agua.ondas_b.x;
    let distorcao = agua.superficie.y;
    let reflexo = agua.superficie.x;

    // Coordenadas de ondulação (com pixelização opcional no modo Retrô/PSX).
    var p_mundo = in.world_position.xz;
    let px_grade = select(agua.ondas_b.w, 6.0, estilo > 1.5 && agua.ondas_b.w <= 0.1);
    if px_grade > 0.1 {
        p_mundo = floor(p_mundo * px_grade) / px_grade;
    }

    // Ondulações capilares de alta frequência nas normais.
    let dir = agua.ondas_a.xy;
    let r1 = sin(dot(p_mundo, dir * 3.7 + vec2<f32>(1.2, -0.9)) + tempo * vel * 2.6);
    let r2 = cos(dot(p_mundo, vec2<f32>(-dir.y, dir.x) * 4.9) - tempo * vel * 2.1);
    let pert = vec3<f32>(r1, 0.0, r2) * (0.12 * distorcao);
    pbr.N = normalize(pbr.N + pert);

    // Profundidade real da água via DepthPrepass (ou estimativa suave de borda como fallback).
    var espessura = agua.cor_profunda.w * 0.65;
@if(DEPTH_PREPASS) {
    let fundo_ndc = prepass_depth(in.position, 0u);
    let z_fundo = -depth_ndc_to_view_z(fundo_ndc);
    let z_agua = -depth_ndc_to_view_z(in.position.z);
    espessura = max(z_fundo - z_agua, 0.0);
}
@if(!DEPTH_PREPASS) {
@if(VERTEX_UVS_A) {
    let borda_uv = min(min(in.uv.x, 1.0 - in.uv.x), min(in.uv.y, 1.0 - in.uv.y));
    espessura = clamp(borda_uv * 12.0, 0.0, agua.cor_profunda.w * 1.5);
}
}

    let absorcao = 1.0 - exp(-espessura / max(agua.cor_profunda.w, 0.05));
    var t_prof = clamp(absorcao, 0.0, 1.0);
    if estilo > 0.5 && estilo < 1.5 {
        // Estilizado: bandas suaves de profundidade.
        t_prof = floor(t_prof * 4.0 + 0.5) / 4.0;
    } else if estilo > 1.5 {
        // Retrô / PSX: quantização em 3 faixas.
        t_prof = floor(t_prof * 3.0) / 3.0;
    }

    let cor_agua = mix(agua.cor_rasa.rgb, agua.cor_profunda.rgb, t_prof);
    let ndotv = clamp(dot(pbr.N, pbr.V), 0.0, 1.0);
    let fresnel = pow(1.0 - ndotv, 4.0) * reflexo;

    // Espuma automática na borda (interseção com terreno/objetos) + cristas das ondas.
    let largura_espuma = max(agua.cor_espuma.w, 0.001);
    let ruido_esp = 0.5 + 0.5 * sin(p_mundo.x * 5.3 + tempo * 2.4) * cos(p_mundo.y * 4.7 - tempo * 1.9);
    var espuma_borda = 1.0 - smoothstep(0.0, largura_espuma, espessura + ruido_esp * 0.14);
    let crista = smoothstep(0.55, 0.95, (r1 * 0.5 + 0.5) * (1.0 - pbr.N.y) * 14.0);
    var espuma = clamp(espuma_borda + crista * 0.35, 0.0, 1.0);
    if estilo > 0.5 {
        espuma = step(0.42, espuma);
    }

    let cor_final = mix(cor_agua, agua.cor_espuma.rgb, espuma * 0.92);
    let alfa_base = mix(agua.cor_rasa.w * 0.55, agua.cor_rasa.w, clamp(t_prof + fresnel * 0.5, 0.0, 1.0));
    let alfa = clamp(max(alfa_base, espuma * 0.95), 0.05, 1.0);

    pbr.material.base_color = vec4<f32>(cor_final, alfa);
    pbr.material.perceptual_roughness = mix(agua.superficie.z, 0.78, espuma);
    pbr.material.metallic = mix(reflexo * 0.35, 0.0, espuma);
    pbr.material.reflectance = vec3<f32>(mix(0.6 + reflexo * 0.35, 0.2, espuma));

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    // Realce de borda Fresnel sutil sobre a água.
    out.color = vec4<f32>(
        out.color.rgb + agua.cor_espuma.rgb * (fresnel * 0.14 * (1.0 - espuma)),
        alfa,
    );
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    if estilo > 1.5 {
        // Quantização de cor PSX (5 bits por canal).
        out.color = vec4<f32>(floor(out.color.rgb * 31.0 + 0.5) / 31.0, out.color.a);
    }
    return out;
}
"#;

/// Gera uma malha plana subdividida no plano XZ centrada na origem.
pub fn malha_agua(largura: f32, comprimento: f32, subdivisoes: u32) -> Mesh {
    let n = subdivisoes.clamp(4, 128);
    let cols = n + 1;
    let total_v = (cols * cols) as usize;
    let mut posicoes = Vec::with_capacity(total_v);
    let mut normais = Vec::with_capacity(total_v);
    let mut uvs = Vec::with_capacity(total_v);
    let meia_x = largura * 0.5;
    let meia_z = comprimento * 0.5;
    for iz in 0..=n {
        let vz = iz as f32 / n as f32;
        let z = -meia_z + vz * comprimento;
        for ix in 0..=n {
            let ux = ix as f32 / n as f32;
            let x = -meia_x + ux * largura;
            posicoes.push([x, 0.0, z]);
            normais.push([0.0, 1.0, 0.0]);
            uvs.push([ux, vz]);
        }
    }
    let mut indices = Vec::with_capacity((n * n * 6) as usize);
    for iz in 0..n {
        for ix in 0..n {
            let a = iz * cols + ix;
            let b = a + 1;
            let c = a + cols;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    let mut malha = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    malha.insert_attribute(Mesh::ATTRIBUTE_POSITION, posicoes);
    malha.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normais);
    malha.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    malha.insert_indices(Indices::U32(indices));
    malha
}

#[derive(Component)]
struct DesenhoDeAgua {
    material: Handle<MaterialDeAgua>,
    tamanho: (f32, f32),
    subdivisoes: u32,
}

fn srgb_linear_vec3((r, g, b): (u8, u8, u8)) -> Vec3 {
    let c = Color::srgb_u8(r, g, b).to_linear();
    Vec3::new(c.red, c.green, c.blue)
}

fn montar_uniform_agua(
    cfg: &ConfigAgua,
    dir: Vec2,
    vel: f32,
    altura: f32,
    tempo: f32,
) -> UniformAgua {
    let rasa = srgb_linear_vec3(cfg.cor_rasa);
    let prof = srgb_linear_vec3(cfg.cor_profunda);
    let esp = srgb_linear_vec3(cfg.cor_espuma);
    UniformAgua {
        cor_rasa: Vec4::new(rasa.x, rasa.y, rasa.z, cfg.opacidade.clamp(0.0, 1.0)),
        cor_profunda: Vec4::new(prof.x, prof.y, prof.z, cfg.profundidade_absorcao.max(0.05)),
        cor_espuma: Vec4::new(esp.x, esp.y, esp.z, cfg.espuma_borda.max(0.0)),
        ondas_a: Vec4::new(
            dir.x,
            dir.y,
            altura.max(0.0),
            cfg.frequencia_ondas.max(0.01),
        ),
        ondas_b: Vec4::new(
            vel.max(0.0),
            tempo,
            cfg.estilo.codigo(),
            cfg.pixelizacao.max(0.0),
        ),
        superficie: Vec4::new(
            cfg.reflexo.clamp(0.0, 1.0),
            cfg.distorcao.clamp(0.0, 2.0),
            cfg.rugosidade.clamp(0.02, 1.0),
            0.0,
        ),
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sincronizar_agua(
    mut commands: Commands,
    tempo: Option<Res<Time>>,
    jogo: Option<Res<Jogo>>,
    vento: Option<Res<VentoAtivo>>,
    mut ativas: ResMut<AguasAtivas>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut materiais: Option<ResMut<Assets<MaterialDeAgua>>>,
    objetos: Query<
        (
            Entity,
            &Transform,
            Option<&GlobalTransform>,
            Option<&Visual>,
            Option<&Children>,
            Has<Visibility>,
        ),
        With<NaCena>,
    >,
    mut desenhos: Query<(Entity, &mut Mesh3d, &mut DesenhoDeAgua)>,
    mut relogio: Local<f32>,
) {
    if let Some(t) = tempo.as_deref() {
        let rodando = jogo.as_deref().is_some_and(Jogo::rodando);
        let pausado = jogo.as_deref().is_some_and(|j| j.pausa_do_jogo);
        let escala = jogo.as_deref().map_or(1.0, |j| j.escala_do_tempo);
        if !rodando {
            *relogio += t.delta_secs();
        } else if !pausado {
            *relogio += t.delta_secs() * escala;
        }
    }

    ativas.superficies.clear();
    let tempo_atual = *relogio;

    for (entidade, tr, gt, visual, filhos, tem_vis) in &objetos {
        let cfg_ativa = visual.and_then(|v| v.agua.as_ref()).filter(|a| a.ativo);
        let filho_existente = filhos
            .into_iter()
            .flatten()
            .find_map(|&f| desenhos.contains(f).then_some(f));

        let Some(cfg) = cfg_ativa else {
            if let Some(filho) = filho_existente {
                commands.entity(filho).despawn();
            }
            continue;
        };

        let (dir, vel, altura) = cfg.direcao_e_velocidade(vento.as_deref());
        let mat_mundo = gt.map_or_else(|| tr.to_matrix(), GlobalTransform::to_matrix);
        let (esc, _, pos) = gt.map_or((tr.scale, tr.rotation, tr.translation), |g| {
            g.to_scale_rotation_translation()
        });
        ativas.superficies.push(SuperficieAguaAtiva {
            inv_matriz: mat_mundo.inverse(),
            meia_x: cfg.tamanho.0 * 0.5,
            meia_z: cfg.tamanho.1 * 0.5,
            y_base: pos.y,
            escala_y: esc.y.abs().max(0.01),
            dir,
            altura,
            freq: cfg.frequencia_ondas,
            vel,
            tempo: tempo_atual,
        });

        let (Some(meshes), Some(materiais)) = (meshes.as_deref_mut(), materiais.as_deref_mut())
        else {
            continue;
        };

        let uniform = montar_uniform_agua(cfg, dir, vel, altura, tempo_atual);

        match filho_existente {
            None => {
                let mesh_h = meshes.add(malha_agua(cfg.tamanho.0, cfg.tamanho.1, cfg.subdivisoes));
                let mat_h = materiais.add(MaterialDeAgua {
                    base: StandardMaterial {
                        alpha_mode: AlphaMode::Blend,
                        double_sided: true,
                        cull_mode: None,
                        perceptual_roughness: cfg.rugosidade.clamp(0.02, 1.0),
                        ..default()
                    },
                    extension: ExtensaoAgua { dados: uniform },
                });
                if !tem_vis {
                    commands.entity(entidade).insert(Visibility::Inherited);
                }
                commands.entity(entidade).with_children(|p| {
                    p.spawn((
                        Mesh3d(mesh_h),
                        MeshMaterial3d(mat_h.clone()),
                        Transform::IDENTITY,
                        Visibility::Inherited,
                        DesenhoDeAgua {
                            material: mat_h,
                            tamanho: cfg.tamanho,
                            subdivisoes: cfg.subdivisoes,
                        },
                    ));
                });
            }
            Some(filho) => {
                if let Ok((_, mut mesh3d, mut des)) = desenhos.get_mut(filho) {
                    if des.tamanho != cfg.tamanho || des.subdivisoes != cfg.subdivisoes {
                        mesh3d.0 =
                            meshes.add(malha_agua(cfg.tamanho.0, cfg.tamanho.1, cfg.subdivisoes));
                        des.tamanho = cfg.tamanho;
                        des.subdivisoes = cfg.subdivisoes;
                    }
                    if let Some(mut mat) = materiais.get_mut(&des.material)
                        && mat.extension.dados != uniform
                    {
                        mat.extension.dados = uniform;
                    }
                }
            }
        }
    }
}

pub struct AguaPlugin;

impl Plugin for AguaPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AguasAtivas>()
            .add_systems(Update, sincronizar_agua);
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(
                ID_SHADER_AGUA,
                Shader::from_wesl(SHADER_AGUA_WESL, "chronos/agua.wesl"),
            );
        }
        if app.get_sub_app(RenderApp).is_some() {
            app.add_plugins(MaterialPlugin::<MaterialDeAgua>::default());
        } else {
            app.init_asset::<MaterialDeAgua>();
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn agua_valida_e_consulta_altura_sincronizada() {
        let cfg = ConfigAgua::default();
        assert!(cfg.conferir().is_ok());
        let sup = SuperficieAguaAtiva {
            inv_matriz: Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0)).inverse(),
            meia_x: 10.0,
            meia_z: 10.0,
            y_base: 2.0,
            escala_y: 1.0,
            dir: Vec2::X,
            altura: 0.5,
            freq: 1.0,
            vel: 1.0,
            tempo: 0.0,
        };
        let h_centro = sup.altura_em(0.0, 0.0).unwrap();
        assert!((h_centro - 2.0).abs() <= 0.55);
        assert!(sup.altura_em(25.0, 0.0).is_none());
    }

    #[test]
    fn agua_serializa_ron_e_gera_malha_valida() {
        let cfg = ConfigAgua {
            estilo: EstiloDeAgua::RetroPsx,
            subdivisoes: 16,
            ..default()
        };
        let texto = ron::to_string(&cfg).unwrap();
        let lido: ConfigAgua = ron::from_str(&texto).unwrap();
        assert_eq!(lido, cfg);
        let malha = malha_agua(10.0, 10.0, 8);
        assert_eq!(malha.count_vertices(), 81);
    }
}
