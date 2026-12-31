//! Shaders dos materiais (`.wgsl`): suportam até três funções opcionais:
//! - `fn vertice(e: EntradaVertice, v: Vertice) -> Vertice` (pós-skinning/morph, também no prepass/sombras)
//! - `fn superficie(e: Entrada, s: Superficie) -> Superficie` (pré-iluminação PBR)
//! - `fn apos_iluminacao(e: Entrada, r: Iluminacao) -> Iluminacao` (pós-iluminação PBR, em HDR linear)
//!
//! Além de parâmetros nomeados declarados via `//@param ...` (sem recompilar shader ao
//! alterar valores) e interpolação affine de UV (`@interpolate(linear)`).

use std::{
    collections::{BTreeMap, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

use bevy::{
    asset::uuid::Uuid,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::Shader,
};

pub use super::shader_exemplos::EXEMPLOS;
pub use super::shader_params::{
    DadosDoShader, LayoutDeParametros, ValorDeParametro, parsear_parametros,
};
use crate::{cena::NaCena, fisica::Mundo, jogo::Jogo};

pub type ComShader = ExtendedMaterial<StandardMaterial, DoProjeto>;

/// Shader mínimo usado internamente quando um material sem `.wgsl` ativa `intensidade_affine > 0`.
pub const SHADER_AFFINE_INTERNO: &str = "__chronos_affine__";
const CODIGO_AFFINE_INTERNO: &str =
    "fn superficie(e: Entrada, s: Superficie) -> Superficie {\n    return s;\n}\n";

/// O que o shader do projeto recebe a mais que o `StandardMaterial`.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
#[bind_group_data(Chave)]
pub struct DoProjeto {
    #[uniform(100)]
    pub dados: DadosDoShader,
    #[texture(101)]
    #[sampler(102)]
    pub textura: Option<Handle<Image>>,
    #[texture(103)]
    #[sampler(104)]
    pub textura_aux_1: Option<Handle<Image>>,
    #[texture(105)]
    #[sampler(106)]
    pub textura_aux_2: Option<Handle<Image>>,
    #[texture(107)]
    #[sampler(108)]
    pub textura_aux_3: Option<Handle<Image>>,
    #[texture(109)]
    #[sampler(110)]
    pub textura_aux_4: Option<Handle<Image>>,
    /// Identificador do shader principal (fragment + opcionalmente vertex).
    pub shader: Uuid,
    /// Identificador do vertex shader de prepass/sombras (quando o shader define `fn vertice`).
    pub prepass_shader: Option<Uuid>,
    /// Usa vertex shader customizado (por `fn vertice` ou por interpolação affine).
    pub usa_vertice_custom: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chave {
    pub shader: Uuid,
    pub prepass_shader: Option<Uuid>,
    pub usa_vertice_custom: bool,
}

impl From<&DoProjeto> for Chave {
    fn from(m: &DoProjeto) -> Self {
        Self {
            shader: m.shader,
            prepass_shader: m.prepass_shader,
            usa_vertice_custom: m.usa_vertice_custom,
        }
    }
}

impl MaterialExtension for DoProjeto {
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let prepasso = descriptor.vertex.shader_defs.iter().any(|d| {
            matches!(d, bevy::shader::ShaderDefVal::Bool(nome, true) if nome == "PREPASS_PIPELINE")
        }) || descriptor.fragment.as_ref().is_some_and(|f| {
            f.shader_defs.iter().any(|d| {
                matches!(d, bevy::shader::ShaderDefVal::Bool(nome, true) if nome == "PREPASS_PIPELINE")
            })
        });
        if prepasso {
            if let Some(prepass_id) = key.bind_group_data.prepass_shader {
                descriptor.vertex.shader = Handle::Uuid(prepass_id, default());
            }
        } else {
            if let Some(fragmento) = &mut descriptor.fragment {
                fragmento.shader = Handle::Uuid(key.bind_group_data.shader, default());
            }
            if key.bind_group_data.usa_vertice_custom {
                descriptor.vertex.shader = Handle::Uuid(key.bind_group_data.shader, default());
            }
        }
        Ok(())
    }
}

/// Tipos WGSL públicos da API de shaders de material da Chronos.
const TIPOS_MATERIAL: &str = "struct EntradaVertice {
    posicao_local: vec3<f32>,
    posicao_mundo: vec3<f32>,
    posicao_camera: vec3<f32>,
    posicao_clip: vec4<f32>,
    normal: vec3<f32>,
    tangente: vec4<f32>,
    uv: vec2<f32>,
    uv_b: vec2<f32>,
    cor: vec4<f32>,
    tempo: f32,
    resolucao: vec2<f32>,
    camera: vec3<f32>,
    parametros: vec4<f32>,
    mundo_de_local: mat4x4<f32>,
    clip_de_mundo: mat4x4<f32>,
    camera_de_mundo: mat4x4<f32>,
    vento: vec4<f32>,
}
struct Vertice {
    posicao_mundo: vec3<f32>,
    posicao_clip: vec4<f32>,
    usar_clip: bool,
    normal: vec3<f32>,
    uv: vec2<f32>,
    uv_b: vec2<f32>,
    cor: vec4<f32>,
}
struct Entrada {
    uv: vec2<f32>,
    posicao: vec3<f32>,
    normal: vec3<f32>,
    vista: vec3<f32>,
    tempo: f32,
    parametros: vec4<f32>,
    tela: vec2<f32>,
    resolucao: vec2<f32>,
    camera: vec3<f32>,
    uv_b: vec2<f32>,
    uv_affine: vec2<f32>,
    vento: vec4<f32>,
}
struct Superficie {
    cor: vec4<f32>,
    brilho: vec3<f32>,
    metalico: f32,
    rugosidade: f32,
}
struct Iluminacao {
    cor: vec4<f32>,
    emissao: vec3<f32>,
    cor_base: vec4<f32>,
    metalico: f32,
    rugosidade: f32,
}
";

/// Tipos WGSL públicos da API de shaders de pós-processamento (`fn efeito`).
pub const TIPOS_POS: &str = "struct EntradaPos {
    uv: vec2<f32>,
    pixel: vec2<f32>,
    resolucao: vec2<f32>,
    tempo: f32,
    parametros: vec4<f32>,
    camera: vec3<f32>,
    clip_de_mundo: mat4x4<f32>,
    mundo_de_clip: mat4x4<f32>,
}
";

/// Os nomes que a engine usa em volta do código do projeto.
const RESERVADO: &str = "chronos_";

/// Funções e parâmetros detectados em um shader `.wgsl`.
#[derive(Debug, Clone)]
pub struct AnaliseDoShader {
    pub tem_vertice: bool,
    pub tem_superficie: bool,
    pub tem_apos_iluminacao: bool,
    pub eh_pos_processamento: bool,
    pub eh_2d: bool,
    pub usa_tempo: bool,
    pub usa_vento: bool,
    pub layout: LayoutDeParametros,
}

fn contem_tempo(codigo: &str) -> bool {
    for linha in codigo.lines() {
        let limpa = linha.split("//").next().unwrap_or("");
        if limpa.contains(".tempo") {
            return true;
        }
    }
    false
}

fn contem_vento(codigo: &str) -> bool {
    for linha in codigo.lines() {
        let limpa = linha.split("//").next().unwrap_or("");
        if limpa.contains(".vento") {
            return true;
        }
    }
    false
}

fn contem_funcao(codigo: &str, nome: &str) -> bool {
    let alvo = format!("fn {nome}");
    for linha in codigo.lines() {
        let limpa = linha.split("//").next().unwrap_or("");
        if let Some(pos) = limpa.find(&alvo) {
            let depois = limpa[pos + alvo.len()..].chars().next();
            if matches!(depois, Some('(' | ' ' | '\t')) {
                return true;
            }
        }
    }
    false
}

/// Analisa as funções e parâmetros `//@param` declarados num arquivo `.wgsl`.
pub fn analisar(codigo: &str) -> Result<AnaliseDoShader, String> {
    let defs = parsear_parametros(codigo)?;
    let layout = LayoutDeParametros::construir(&defs)?;
    Ok(AnaliseDoShader {
        tem_vertice: contem_funcao(codigo, "vertice"),
        tem_superficie: contem_funcao(codigo, "superficie"),
        tem_apos_iluminacao: contem_funcao(codigo, "apos_iluminacao"),
        eh_pos_processamento: contem_funcao(codigo, "efeito"),
        eh_2d: contem_funcao(codigo, "superficie_2d"),
        usa_tempo: contem_tempo(codigo),
        usa_vento: contem_vento(codigo),
        layout,
    })
}

/// Confere o código sozinho, como WGSL puro (via `naga`), devolvendo a linha exata do arquivo.
/// Aceita tanto shaders de material (`vertice`, `superficie`, `apos_iluminacao`) quanto
/// shaders de pós-processamento (`efeito`).
pub fn conferir(codigo: &str) -> Result<(), String> {
    if codigo.contains(RESERVADO) {
        return Err(format!(
            "nomes que começam com \"{RESERVADO}\" são da engine"
        ));
    }
    let info = analisar(codigo)?;
    if !info.tem_vertice
        && !info.tem_superficie
        && !info.tem_apos_iluminacao
        && !info.eh_pos_processamento
        && !info.eh_2d
    {
        return Err(
            "falta uma função da Chronos: `fn superficie(e: Entrada, s: Superficie) -> Superficie`, \
             `fn vertice(e: EntradaVertice, v: Vertice) -> Vertice`, \
             `fn apos_iluminacao(e: Entrada, r: Iluminacao) -> Iluminacao`, \
             `fn superficie_2d(e: Entrada2d, s: Superficie2d) -> Superficie2d` ou \
             `fn efeito(e: EntradaPos) -> vec4<f32>`"
                .to_string(),
        );
    }
    let (decls_param, carregar_param) = info.layout.gerar_wgsl(false);
    let eh_so_2d = info.eh_2d
        && !info.tem_vertice
        && !info.tem_superficie
        && !info.tem_apos_iluminacao
        && !info.eh_pos_processamento;
    let antes = if eh_so_2d {
        format!(
            "{}\
fn textura_2d(uv: vec2<f32>) -> vec4<f32> {{ return vec4<f32>(uv, 0.0, 1.0); }}\n\
{decls_param}",
            super::luz_2d::TIPOS_2D
        )
    } else if info.eh_pos_processamento
        && !info.tem_vertice
        && !info.tem_superficie
        && !info.tem_apos_iluminacao
    {
        format!(
            "{TIPOS_POS}\
fn cor_da_cena(uv: vec2<f32>) -> vec4<f32> {{ return vec4<f32>(uv, 0.0, 1.0); }}\n\
fn profundidade(uv: vec2<f32>) -> f32 {{ return uv.x; }}\n\
fn normal_da_cena(uv: vec2<f32>) -> vec3<f32> {{ return vec3<f32>(uv, 1.0); }}\n\
{decls_param}"
        )
    } else {
        format!(
            "{TIPOS_MATERIAL}\
fn textura(uv: vec2<f32>) -> vec4<f32> {{ return vec4<f32>(uv, 0.0, 1.0); }}\n\
{decls_param}"
        )
    };

    let mut depois = String::new();
    if eh_so_2d {
        depois.push_str(&format!(
            "\n@fragment\nfn fragment() -> @location(0) vec4<f32> {{\n{carregar_param}\
    let e = Entrada2d(vec2<f32>(), vec2<f32>(), 0.0, 0.0, vec2<f32>(0.015625), vec4<f32>());\n\
    let s = superficie_2d(e, Superficie2d(vec4<f32>(1.0), vec3<f32>(), vec3<f32>(0.0, 0.0, 1.0)));\n\
    return vec4<f32>(s.cor.rgb + s.emissao, s.cor.a);\n}}\n"
        ));
    } else if info.eh_pos_processamento
        && !info.tem_vertice
        && !info.tem_superficie
        && !info.tem_apos_iluminacao
    {
        depois.push_str(&format!(
            "\n@fragment\nfn fragment() -> @location(0) vec4<f32> {{\n{carregar_param}\
    let id = mat4x4<f32>(vec4<f32>(1.0,0.0,0.0,0.0), vec4<f32>(0.0,1.0,0.0,0.0), vec4<f32>(0.0,0.0,1.0,0.0), vec4<f32>(0.0,0.0,0.0,1.0));\n\
    return efeito(EntradaPos(vec2<f32>(), vec2<f32>(), vec2<f32>(1.0), 0.0, vec4<f32>(), vec3<f32>(), id, id));\n}}\n"
        ));
    } else {
        if info.tem_vertice {
            depois.push_str(&format!(
                "\n@vertex\nfn vertex() -> @builtin(position) vec4<f32> {{\n{carregar_param}\
    let id = mat4x4<f32>(vec4<f32>(1.0,0.0,0.0,0.0), vec4<f32>(0.0,1.0,0.0,0.0), vec4<f32>(0.0,0.0,1.0,0.0), vec4<f32>(0.0,0.0,0.0,1.0));\n\
    let ev = EntradaVertice(vec3<f32>(), vec3<f32>(), vec3<f32>(), vec4<f32>(0.0,0.0,0.0,1.0), vec3<f32>(0.0,1.0,0.0), vec4<f32>(1.0,0.0,0.0,1.0), vec2<f32>(), vec2<f32>(), vec4<f32>(1.0), 0.0, vec2<f32>(1.0), vec3<f32>(), vec4<f32>(), id, id, id, vec4<f32>());\n\
    let vv = Vertice(vec3<f32>(), vec4<f32>(0.0,0.0,0.0,1.0), false, vec3<f32>(0.0,1.0,0.0), vec2<f32>(), vec2<f32>(), vec4<f32>(1.0));\n\
    let r = vertice(ev, vv);\n\
    return r.posicao_clip;\n}}\n"
            ));
        }
        let chamada_sup = if info.tem_superficie {
            "    let s = superficie(ent, Superficie(vec4<f32>(1.0), vec3<f32>(), 0.0, 0.5));\n"
        } else {
            "    let s = Superficie(vec4<f32>(1.0), vec3<f32>(), 0.0, 0.5);\n"
        };
        let chamada_pos = if info.tem_apos_iluminacao {
            "    let il = apos_iluminacao(ent, Iluminacao(s.cor, s.brilho, s.cor, s.metalico, s.rugosidade));\n    return il.cor + vec4<f32>(il.emissao, 0.0);\n"
        } else {
            "    return s.cor;\n"
        };
        depois.push_str(&format!(
            "\n@fragment\nfn fragment() -> @location(0) vec4<f32> {{\n{carregar_param}\
    let ent = Entrada(vec2<f32>(), vec3<f32>(), vec3<f32>(0.0,1.0,0.0), vec3<f32>(0.0,0.0,1.0), 0.0, vec4<f32>(), vec2<f32>(), vec2<f32>(1.0), vec3<f32>(), vec2<f32>(), vec2<f32>(), vec4<f32>());\n\
{chamada_sup}{chamada_pos}}}\n"
        ));
    }

    validar_com_naga(&antes, codigo, &depois)
}

pub(crate) fn validar_com_naga(antes: &str, codigo: &str, depois: &str) -> Result<(), String> {
    let tudo = format!("{antes}{codigo}\n{depois}");
    let offset = antes.lines().count() as u32;
    let total_codigo = codigo.lines().count() as u32;
    let linha_do_projeto = |linha: u32| {
        let linha = linha.saturating_sub(offset);
        (1..=total_codigo).contains(&linha).then_some(linha)
    };
    let falha = |linha: Option<u32>, erro: String| match linha.and_then(linha_do_projeto) {
        Some(n) => format!("linha {n}: {erro}"),
        None => erro,
    };
    let modulo = naga::front::wgsl::parse_str(&tudo).map_err(|e| {
        let linha = e.location(&tudo).map(|l| l.line_number);
        falha(linha, e.message().to_string())
    })?;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&modulo)
    .map_err(|e| {
        let linha = e.location(&tudo).map(|l| l.line_number);
        let mut texto = e.as_inner().to_string();
        let mut causa: Option<&dyn std::error::Error> = std::error::Error::source(e.as_inner());
        while let Some(c) = causa {
            texto = format!("{texto}: {c}");
            causa = c.source();
        }
        falha(linha, texto)
    })?;
    Ok(())
}

/// Bindings comuns de `DoProjeto` (grupo do material, bindings 100..=110).
const BINDINGS_MATERIAL: &str = "struct ChronosDados {
    parametros: vec4<f32>,
    ambiente: vec4<f32>,
    vento: vec4<f32>,
    slots: array<vec4<f32>, 16>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> chronos_dados: ChronosDados;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var chronos_textura: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var chronos_amostrador: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var chronos_tex_aux_1: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var chronos_samp_aux_1: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var chronos_tex_aux_2: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var chronos_samp_aux_2: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var chronos_tex_aux_3: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var chronos_samp_aux_3: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(109) var chronos_tex_aux_4: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(110) var chronos_samp_aux_4: sampler;
";

/// Monta o shader principal (fragment + vertex opcional) no WESL do Bevy 0.20.
fn montar_principal(codigo: &str, info: &AnaliseDoShader, usa_vertice_custom: bool) -> String {
    let (decls_param, carregar_param) = info.layout.gerar_wgsl(true);
    let tempo_expr =
        "select(globals.time, chronos_dados.ambiente.x, chronos_dados.ambiente.x > 0.0)";

    let bloco_vertice = if usa_vertice_custom {
        let chamada_vertice = if info.tem_vertice {
            format!(
                r#"    let chronos_ev = EntradaVertice(
        chronos_v_local.position,
        chronos_out.world_position.xyz,
        (view.view_from_world * chronos_out.world_position).xyz,
        chronos_out.position,
        chronos_out.world_normal,
        chronos_tangente,
        chronos_uv_a,
        chronos_uv_b,
        chronos_cor_v,
        {tempo_expr},
        view.viewport.zw,
        view.world_position.xyz,
        chronos_dados.parametros,
        chronos_wfl,
        view.clip_from_world,
        view.view_from_world,
        chronos_dados.vento,
    );
    let chronos_vr = vertice(chronos_ev, Vertice(
        chronos_out.world_position.xyz,
        chronos_out.position,
        false,
        chronos_out.world_normal,
        chronos_uv_a,
        chronos_uv_b,
        chronos_cor_v,
    ));
    chronos_out.world_position = vec4<f32>(chronos_vr.posicao_mundo, 1.0);
    chronos_out.world_normal = chronos_vr.normal;
    if chronos_vr.usar_clip {{
        chronos_out.position = chronos_vr.posicao_clip;
    }} else {{
        chronos_out.position = position_world_to_clip(chronos_out.world_position.xyz);
    }}
@if(VERTEX_UVS_A) {{
    chronos_out.uv = chronos_vr.uv;
    chronos_out.uv_affine = chronos_vr.uv;
}}
@if(VERTEX_UVS_B) {{
    chronos_out.uv_b = chronos_vr.uv_b;
}}
@if(VERTEX_COLORS) {{
    chronos_out.color = chronos_vr.cor;
}}
"#
            )
        } else {
            r#"@if(VERTEX_UVS_A) {
    chronos_out.uv_affine = chronos_out.uv;
}
"#
            .to_string()
        };

        format!(
            r#"struct ChronosVertexOutput {{
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @if(VERTEX_UVS_A)
    @location(2) uv: vec2<f32>,
    @if(VERTEX_UVS_B)
    @location(3) uv_b: vec2<f32>,
    @if(VERTEX_TANGENTS)
    @location(4) world_tangent: vec4<f32>,
    @if(VERTEX_COLORS)
    @location(5) color: vec4<f32>,
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    @location(6) @interpolate(flat) instance_index: u32,
    @if(VISIBILITY_RANGE_DITHER)
    @location(7) @interpolate(flat) visibility_range_dither: i32,
    @if(VERTEX_UVS_A)
    @location(8) @interpolate(linear) uv_affine: vec2<f32>,
}}

@if(MORPH_TARGETS)
fn chronos_morph_vertex(vertex_in: UncompressedVertex, instance_index: u32) -> UncompressedVertex {{
    var vertex = vertex_in;
    let first_vertex = mesh[instance_index].first_vertex_index;
    let vertex_index = vertex.index - first_vertex;
    let morph_descriptor_index = mesh[instance_index].morph_descriptor_index;
    let weight_count = bevy_pbr::render::morph::layer_count(morph_descriptor_index);
    for (var i: u32 = 0u; i < weight_count; i++) {{
        let weight = bevy_pbr::render::morph::weight_at(i, morph_descriptor_index);
        if weight == 0.0 {{
            continue;
        }}
        vertex.position += weight * morph_position(vertex_index, i, morph_descriptor_index);
        @if(VERTEX_NORMALS)
        vertex.normal += weight * morph_normal(vertex_index, i, morph_descriptor_index);
        @if(VERTEX_TANGENTS)
        vertex.tangent += vec4(weight * morph_tangent(vertex_index, i, morph_descriptor_index), 0.0);
    }}
    return vertex;
}}

@vertex
fn vertex(chronos_in: Vertex) -> ChronosVertexOutput {{
    chronos_carregar_parametros();
    var chronos_out: ChronosVertexOutput;
    let chronos_uncompressed = decompress_vertex(chronos_in, chronos_in.instance_index);
@if(MORPH_TARGETS)
    var chronos_v_local = chronos_morph_vertex(chronos_uncompressed, chronos_in.instance_index);
@else
    var chronos_v_local = chronos_uncompressed;

    let chronos_mesh_wfl = mesh_functions::get_world_from_local(chronos_in.instance_index);
@if(SKINNED)
    var chronos_wfl = skinning::skin_model(
        chronos_v_local.joint_indices,
        chronos_v_local.joint_weights,
        chronos_in.instance_index
    );
@else
    var chronos_wfl = chronos_mesh_wfl;

@if(VERTEX_NORMALS && SKINNED)
    chronos_out.world_normal = skinning::skin_normals(chronos_wfl, chronos_v_local.normal);
@if(VERTEX_NORMALS && !SKINNED)
    chronos_out.world_normal = mesh_functions::mesh_normal_local_to_world(
        chronos_v_local.normal,
        chronos_in.instance_index
    );
@if(!VERTEX_NORMALS)
    chronos_out.world_normal = vec3<f32>(0.0, 1.0, 0.0);

@if(VERTEX_POSITIONS) {{
    chronos_out.world_position = mesh_functions::mesh_position_local_to_world(chronos_wfl, vec4<f32>(chronos_v_local.position, 1.0));
    chronos_out.position = position_world_to_clip(chronos_out.world_position.xyz);
}}
    var chronos_uv_a = vec2<f32>(0.0);
@if(VERTEX_UVS_A) {{
    chronos_out.uv = chronos_v_local.uv;
    chronos_uv_a = chronos_v_local.uv;
}}
    var chronos_uv_b = vec2<f32>(0.0);
@if(VERTEX_UVS_B) {{
    chronos_out.uv_b = chronos_v_local.uv_b;
    chronos_uv_b = chronos_v_local.uv_b;
}}
    var chronos_tangente = vec4<f32>(1.0, 0.0, 0.0, 1.0);
@if(VERTEX_TANGENTS) {{
    chronos_out.world_tangent = mesh_functions::mesh_tangent_local_to_world(
        chronos_wfl,
        chronos_v_local.tangent,
        chronos_in.instance_index
    );
    chronos_tangente = chronos_out.world_tangent;
}}
    var chronos_cor_v = vec4<f32>(1.0);
@if(VERTEX_COLORS) {{
    chronos_out.color = chronos_v_local.color;
    chronos_cor_v = chronos_v_local.color;
}}
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    chronos_out.instance_index = chronos_in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    chronos_out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        chronos_in.instance_index, chronos_mesh_wfl[3]
    );
{chamada_vertice}
    return chronos_out;
}}
"#
        )
    } else {
        String::new()
    };

    let tipo_entrada_frag = if usa_vertice_custom {
        "ChronosVertexOutput"
    } else {
        "VertexOutput"
    };

    let montar_vertex_output = if usa_vertice_custom {
        r#"    var chronos_v_pbr: VertexOutput;
    chronos_v_pbr.position = chronos_vertice.position;
    chronos_v_pbr.world_position = chronos_vertice.world_position;
    chronos_v_pbr.world_normal = chronos_vertice.world_normal;
    var chronos_uv_aff = vec2<f32>(0.0);
@if(VERTEX_UVS_A) {
    chronos_uv_aff = chronos_vertice.uv_affine;
    let chronos_aff = clamp(chronos_dados.ambiente.y, 0.0, 1.0);
    chronos_v_pbr.uv = mix(chronos_vertice.uv, chronos_vertice.uv_affine, chronos_aff);
}
@if(VERTEX_UVS_B) {
    chronos_v_pbr.uv_b = chronos_vertice.uv_b;
}
@if(VERTEX_TANGENTS) {
    chronos_v_pbr.world_tangent = chronos_vertice.world_tangent;
}
@if(VERTEX_COLORS) {
    chronos_v_pbr.color = chronos_vertice.color;
}
@if(VERTEX_OUTPUT_INSTANCE_INDEX) {
    chronos_v_pbr.instance_index = chronos_vertice.instance_index;
}
@if(VISIBILITY_RANGE_DITHER) {
    chronos_v_pbr.visibility_range_dither = chronos_vertice.visibility_range_dither;
}
"#
    } else {
        r#"    let chronos_v_pbr = chronos_vertice;
    var chronos_uv_aff = vec2<f32>(0.0);
@if(VERTEX_UVS_A) {
    chronos_uv_aff = chronos_vertice.uv;
}
"#
    };

    let bloco_superficie = if info.tem_superficie {
        r#"    let chronos_s = superficie(chronos_entrada, Superficie(
        chronos_pbr.material.base_color,
        vec3<f32>(0.0),
        chronos_pbr.material.metallic,
        chronos_pbr.material.perceptual_roughness,
    ));
    chronos_pbr.material.base_color = alpha_discard(chronos_pbr.material.flags, chronos_pbr.material.alpha_cutoff, chronos_s.cor);
    chronos_pbr.material.metallic = chronos_s.metalico;
    chronos_pbr.material.perceptual_roughness = chronos_s.rugosidade;
    let chronos_emissao_total = chronos_pbr.material.emissive.rgb + chronos_s.brilho;
"#
    } else {
        r#"    let chronos_emissao_total = chronos_pbr.material.emissive.rgb;
"#
    };

    let bloco_apos_luz = if info.tem_apos_iluminacao {
        r#"    let chronos_emissive_orig = chronos_pbr.material.emissive;
    chronos_pbr.material.emissive = vec4<f32>(0.0, 0.0, 0.0, chronos_emissive_orig.a);
    var chronos_cor_ilum: vec4<f32>;
    if (chronos_pbr.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        chronos_cor_ilum = apply_pbr_lighting(chronos_pbr);
    } else {
        chronos_cor_ilum = chronos_pbr.material.base_color;
    }
    let chronos_ilum = apos_iluminacao(chronos_entrada, Iluminacao(
        chronos_cor_ilum,
        chronos_emissao_total,
        chronos_pbr.material.base_color,
        chronos_pbr.material.metallic,
        chronos_pbr.material.perceptual_roughness,
    ));
    chronos_saida.color = vec4<f32>(chronos_ilum.cor.rgb + chronos_ilum.emissao, chronos_ilum.cor.a);
"#
    } else {
        r#"    chronos_pbr.material.emissive = vec4<f32>(chronos_emissao_total, chronos_pbr.material.emissive.a);
    if (chronos_pbr.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        chronos_saida.color = apply_pbr_lighting(chronos_pbr);
    } else {
        chronos_saida.color = chronos_pbr.material.base_color + vec4<f32>(chronos_emissao_total, 0.0);
    }
"#
    };

    let imports_vertice = if usa_vertice_custom {
        r#"import bevy_pbr::render::{
    mesh_bindings::mesh,
    mesh_functions,
    skinning,
    morph,
    morph::{morph_position, morph_normal, morph_tangent},
    forward_io::{Vertex, UncompressedVertex, decompress_vertex},
    view_transformations::position_world_to_clip,
};
"#
    } else {
        ""
    };

    format!(
        r#"import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::pbr_functions::alpha_discard;
import bevy_pbr::render::pbr_functions::apply_pbr_lighting;
import bevy_pbr::render::pbr_functions::main_pass_post_lighting_processing;
import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::forward_io::FragmentOutput;
import bevy_pbr::render::pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT;
import bevy_pbr::render::mesh_view_bindings::globals;
import bevy_pbr::render::mesh_view_bindings::view;
{imports_vertice}
{BINDINGS_MATERIAL}
{TIPOS_MATERIAL}
{decls_param}
fn chronos_carregar_parametros() {{
{carregar_param}}}

fn textura(uv: vec2<f32>) -> vec4<f32> {{
    return textureSample(chronos_textura, chronos_amostrador, uv);
}}

{codigo}

{bloco_vertice}

@fragment
fn fragment(
    chronos_vertice: {tipo_entrada_frag},
    @builtin(front_facing) chronos_de_frente: bool,
) -> FragmentOutput {{
    chronos_carregar_parametros();
{montar_vertex_output}
    var chronos_pbr = pbr_input_from_standard_material(chronos_v_pbr, chronos_de_frente);
    var chronos_uv = vec2<f32>(0.0);
@if(VERTEX_UVS_A) {{
    chronos_uv = (chronos_pbr.material.uv_transform * vec3<f32>(chronos_v_pbr.uv, 1.0)).xy;
    chronos_uv_aff = (chronos_pbr.material.uv_transform * vec3<f32>(chronos_uv_aff, 1.0)).xy;
}}
    var chronos_uv_b = vec2<f32>(0.0);
@if(VERTEX_UVS_B) {{
    chronos_uv_b = chronos_v_pbr.uv_b;
}}
    let chronos_entrada = Entrada(
        chronos_uv,
        chronos_v_pbr.world_position.xyz,
        chronos_pbr.N,
        chronos_pbr.V,
        {tempo_expr},
        chronos_dados.parametros,
        chronos_v_pbr.position.xy,
        view.viewport.zw,
        view.world_position.xyz,
        chronos_uv_b,
        chronos_uv_aff,
        chronos_dados.vento,
    );
{bloco_superficie}
    var chronos_saida: FragmentOutput;
{bloco_apos_luz}
    chronos_saida.color = main_pass_post_lighting_processing(chronos_pbr, chronos_saida.color);
    return chronos_saida;
}}
"#
    )
}

/// Monta o vertex shader do prepass/sombras/motion-vectors quando o shader define `fn vertice`.
/// Baseado fielmente em `bevy_pbr::prepass::prepass.wesl` do Bevy 0.20.
fn montar_prepass(codigo: &str, info: &AnaliseDoShader) -> String {
    let (decls_param, carregar_param) = info.layout.gerar_wgsl(true);
    // O prepass/shadow pass do Bevy não expõe `mesh_view_bindings::globals` (@group(0) @binding(11));
    // usamos `chronos_dados.ambiente.x` (tempo atualizado em @group(3) @binding(100)).
    let tempo_expr = "chronos_dados.ambiente.x";
    format!(
        r#"import bevy_pbr::prepass::io::{{Vertex, UncompressedVertex, VertexOutput, decompress_vertex}};
import bevy_pbr::render::{{
    mesh_bindings::mesh,
    mesh_functions,
    skinning,
    morph,
    morph::{{morph_position, morph_normal, morph_tangent}},
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
}};

{BINDINGS_MATERIAL}
{TIPOS_MATERIAL}
{decls_param}
fn chronos_carregar_parametros() {{
{carregar_param}}}

fn textura(uv: vec2<f32>) -> vec4<f32> {{
    return textureSampleLevel(chronos_textura, chronos_amostrador, uv, 0.0);
}}

{codigo}

@if(MORPH_TARGETS)
fn chronos_morph_vertex(vertex_in: UncompressedVertex, instance_index: u32) -> UncompressedVertex {{
    var vertex = vertex_in;
    let first_vertex = mesh[instance_index].first_vertex_index;
    let vertex_index = vertex.index - first_vertex;
    let morph_descriptor_index = mesh[instance_index].morph_descriptor_index;
    let weight_count = morph::layer_count(morph_descriptor_index);
    for (var i: u32 = 0u; i < weight_count; i++) {{
        let weight = morph::weight_at(i, morph_descriptor_index);
        if weight == 0.0 {{ continue; }}
        vertex.position += weight * morph_position(vertex_index, i, morph_descriptor_index);
        @if(VERTEX_NORMALS)
        vertex.normal += weight * morph_normal(vertex_index, i, morph_descriptor_index);
        @if(VERTEX_TANGENTS)
        vertex.tangent += vec4(weight * morph_tangent(vertex_index, i, morph_descriptor_index), 0.0);
    }}
    return vertex;
}}

@if(MORPH_TARGETS)
fn chronos_morph_prev_vertex(vertex_in: UncompressedVertex, instance_index: u32) -> UncompressedVertex {{
    var vertex = vertex_in;
    let first_vertex = mesh[instance_index].first_vertex_index;
    let vertex_index = vertex.index - first_vertex;
    let morph_descriptor_index = mesh[instance_index].morph_descriptor_index;
    let weight_count = morph::layer_count(morph_descriptor_index);
    for (var i: u32 = 0u; i < weight_count; i++) {{
        let weight = morph::prev_weight_at(i, morph_descriptor_index);
        if weight == 0.0 {{ continue; }}
        vertex.position += weight * morph_position(vertex_index, i, morph_descriptor_index);
    }}
    return vertex;
}}

@vertex
fn vertex(chronos_in: Vertex) -> VertexOutput {{
    chronos_carregar_parametros();
    var chronos_out: VertexOutput;
    let chronos_uncompressed = decompress_vertex(chronos_in, chronos_in.instance_index);
@if(MORPH_TARGETS)
    var chronos_v = chronos_morph_vertex(chronos_uncompressed, chronos_in.instance_index);
@else
    var chronos_v = chronos_uncompressed;

    let chronos_mesh_wfl = mesh_functions::get_world_from_local(chronos_in.instance_index);
@if(SKINNED)
    var chronos_wfl = skinning::skin_model(chronos_v.joint_indices, chronos_v.joint_weights, chronos_in.instance_index);
@else
    var chronos_wfl = chronos_mesh_wfl;

    chronos_out.world_position = mesh_functions::mesh_position_local_to_world(chronos_wfl, vec4<f32>(chronos_v.position, 1.0));
    chronos_out.position = position_world_to_clip(chronos_out.world_position.xyz);

    var chronos_norm = vec3<f32>(0.0, 1.0, 0.0);
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS) {{
@if(VERTEX_NORMALS && SKINNED)
    chronos_norm = skinning::skin_normals(chronos_wfl, chronos_v.normal);
@elif(VERTEX_NORMALS)
    chronos_norm = mesh_functions::mesh_normal_local_to_world(chronos_v.normal, chronos_in.instance_index);
    chronos_out.world_normal = chronos_norm;
@if(VERTEX_TANGENTS)
    chronos_out.world_tangent = mesh_functions::mesh_tangent_local_to_world(chronos_wfl, chronos_v.tangent, chronos_in.instance_index);
}}
    var chronos_uv_a = vec2<f32>(0.0);
@if(VERTEX_UVS_A) {{
    chronos_out.uv = chronos_v.uv;
    chronos_uv_a = chronos_v.uv;
}}
    var chronos_uv_b = vec2<f32>(0.0);
@if(VERTEX_UVS_B) {{
    chronos_out.uv_b = chronos_v.uv_b;
    chronos_uv_b = chronos_v.uv_b;
}}
    var chronos_cor_v = vec4<f32>(1.0);
@if(VERTEX_COLORS) {{
    chronos_out.color = chronos_v.color;
    chronos_cor_v = chronos_v.color;
}}

    let chronos_ev = EntradaVertice(
        chronos_v.position,
        chronos_out.world_position.xyz,
        (view.view_from_world * chronos_out.world_position).xyz,
        chronos_out.position,
        chronos_norm,
        vec4<f32>(1.0, 0.0, 0.0, 1.0),
        chronos_uv_a,
        chronos_uv_b,
        chronos_cor_v,
        {tempo_expr},
        view.viewport.zw,
        view.world_position.xyz,
        chronos_dados.parametros,
        chronos_wfl,
        view.clip_from_world,
        view.view_from_world,
        chronos_dados.vento,
    );
    let chronos_vr = vertice(chronos_ev, Vertice(
        chronos_out.world_position.xyz,
        chronos_out.position,
        false,
        chronos_norm,
        chronos_uv_a,
        chronos_uv_b,
        chronos_cor_v,
    ));
    chronos_out.world_position = vec4<f32>(chronos_vr.posicao_mundo, 1.0);
    if chronos_vr.usar_clip {{
        chronos_out.position = chronos_vr.posicao_clip;
    }} else {{
        chronos_out.position = position_world_to_clip(chronos_out.world_position.xyz);
    }}
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS) {{
    chronos_out.world_normal = chronos_vr.normal;
}}
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {{
    chronos_out.unclipped_depth = chronos_out.position.z;
    chronos_out.position.z = min(chronos_out.position.z, 1.0);
}}
@if(MOTION_VECTOR_PREPASS) {{
@if(MORPH_TARGETS && HAS_PREVIOUS_MORPH)
    let chronos_prev_v = chronos_morph_prev_vertex(chronos_uncompressed, chronos_in.instance_index);
@else
    let chronos_prev_v = chronos_uncompressed;
@if(SKINNED && HAS_PREVIOUS_SKIN)
    let chronos_prev_m = skinning::skin_prev_model(chronos_prev_v.joint_indices, chronos_prev_v.joint_weights, chronos_in.instance_index);
@else
    let chronos_prev_m = mesh_functions::get_previous_world_from_local(chronos_in.instance_index);
    chronos_out.previous_world_position = mesh_functions::mesh_position_local_to_world(chronos_prev_m, vec4<f32>(chronos_prev_v.position, 1.0));
}}
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    chronos_out.instance_index = chronos_in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    chronos_out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(chronos_in.instance_index, chronos_mesh_wfl[3]);
    return chronos_out;
}}
"#
    )
}

/// Resultado de `Shaders::carregar_detalhes`: UUIDs, layout de parâmetros e flags.
#[derive(Debug, Clone)]
pub struct ShaderCarregado {
    pub id: Uuid,
    pub prepass_id: Option<Uuid>,
    pub usa_vertice_custom: bool,
    pub usa_tempo: bool,
    pub usa_vento: bool,
    pub layout: LayoutDeParametros,
}

struct EntradaCache {
    id: Uuid,
    prepass_id: Option<Uuid>,
    codigo: String,
    bom: bool,
    usa_vertice_custom: bool,
    usa_tempo: bool,
    usa_vento: bool,
    layout: LayoutDeParametros,
}

/// Os shaders carregados: o texto e o layout da última versão boa de cada arquivo.
#[derive(Resource, Default)]
pub struct Shaders(HashMap<(String, bool /* affine */), EntradaCache>);

impl Shaders {
    /// Carrega um shader do projeto (ou `SHADER_AFFINE_INTERNO` quando `arquivo == ""` e `affine`).
    /// Com erro, avisa uma vez e mantém a última versão válida.
    pub fn carregar_com_opcoes(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        affine: bool,
        shaders: &mut Assets<Shader>,
    ) -> Option<ShaderCarregado> {
        let codigo = if arquivo == SHADER_AFFINE_INTERNO {
            CODIGO_AFFINE_INTERNO.to_string()
        } else {
            match crate::arquivos::ler_texto(&raiz.join(arquivo)) {
                Ok(codigo) => codigo,
                Err(erro) => {
                    error!("{arquivo}: {erro}");
                    return self
                        .0
                        .get(&(arquivo.to_string(), affine))
                        .filter(|s| s.bom)
                        .map(|s| ShaderCarregado {
                            id: s.id,
                            prepass_id: s.prepass_id,
                            usa_vertice_custom: s.usa_vertice_custom,
                            usa_tempo: s.usa_tempo,
                            usa_vento: s.usa_vento,
                            layout: s.layout.clone(),
                        });
                }
            }
        };
        let chave = (arquivo.to_string(), affine);
        if let Some(s) = self.0.get(&chave)
            && s.codigo == codigo
        {
            return s.bom.then(|| ShaderCarregado {
                id: s.id,
                prepass_id: s.prepass_id,
                usa_vertice_custom: s.usa_vertice_custom,
                usa_tempo: s.usa_tempo,
                usa_vento: s.usa_vento,
                layout: s.layout.clone(),
            });
        }
        let mut resumo = DefaultHasher::new();
        (raiz, arquivo, affine).hash(&mut resumo);
        let h = resumo.finish();
        let id = Uuid::from_u128(0xC4_80_05_u128 << 64 | u128::from(h));
        let prepass_uuid = Uuid::from_u128(0xC4_80_06_u128 << 64 | u128::from(h));
        let anterior_bom = self.0.get(&chave).filter(|s| s.bom).map(|s| {
            (
                s.prepass_id,
                s.usa_vertice_custom,
                s.usa_tempo,
                s.usa_vento,
                s.layout.clone(),
            )
        });
        match conferir(&codigo).and_then(|()| analisar(&codigo)) {
            Ok(info) => {
                if info.eh_pos_processamento
                    && !info.tem_vertice
                    && !info.tem_superficie
                    && !info.tem_apos_iluminacao
                {
                    error!(
                        "{arquivo}: este shader é de pós-processamento (`fn efeito`), não de material"
                    );
                    return anterior_bom.map(
                        |(prepass_id, usa_vertice_custom, usa_tempo, usa_vento, layout)| {
                            ShaderCarregado {
                                id,
                                prepass_id,
                                usa_vertice_custom,
                                usa_tempo,
                                usa_vento,
                                layout,
                            }
                        },
                    );
                }
                let usa_vertice_custom = info.tem_vertice || affine;
                let usa_tempo = info.usa_tempo;
                let usa_vento = info.usa_vento;
                let modulo = format!("chronos/shader_{h:016x}.wesl");
                let principal =
                    Shader::from_wesl(montar_principal(&codigo, &info, usa_vertice_custom), modulo);
                if let Err(erro) = shaders.insert(id, principal) {
                    error!("{arquivo}: {erro}");
                    return None;
                }
                let prepass_id = if info.tem_vertice {
                    let mod_pre = format!("chronos/prepass_{h:016x}.wesl");
                    let pre = Shader::from_wesl(montar_prepass(&codigo, &info), mod_pre);
                    match shaders.insert(prepass_uuid, pre) {
                        Ok(()) => Some(prepass_uuid),
                        Err(erro) => {
                            error!("{arquivo} (prepass): {erro}");
                            None
                        }
                    }
                } else {
                    None
                };
                self.0.insert(
                    chave,
                    EntradaCache {
                        id,
                        prepass_id,
                        codigo,
                        bom: true,
                        usa_vertice_custom,
                        usa_tempo,
                        usa_vento,
                        layout: info.layout.clone(),
                    },
                );
                Some(ShaderCarregado {
                    id,
                    prepass_id,
                    usa_vertice_custom,
                    usa_tempo,
                    usa_vento,
                    layout: info.layout,
                })
            }
            Err(erro) => {
                error!("{arquivo}: {erro}");
                let (bom, prepass_id, usa_vertice_custom, usa_tempo, usa_vento, layout) =
                    match anterior_bom {
                        Some((p, u, t, v, l)) => (true, p, u, t, v, l),
                        None => (
                            false,
                            None,
                            false,
                            false,
                            false,
                            LayoutDeParametros::default(),
                        ),
                    };
                self.0.insert(
                    chave,
                    EntradaCache {
                        id,
                        prepass_id,
                        codigo,
                        bom,
                        usa_vertice_custom,
                        usa_tempo,
                        usa_vento,
                        layout: layout.clone(),
                    },
                );
                bom.then_some(ShaderCarregado {
                    id,
                    prepass_id,
                    usa_vertice_custom,
                    usa_tempo,
                    usa_vento,
                    layout,
                })
            }
        }
    }

    /// Compatibilidade com chamadas antigas.
    #[allow(dead_code)]
    pub fn carregar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        shaders: &mut Assets<Shader>,
    ) -> Option<Uuid> {
        self.carregar_com_opcoes(raiz, arquivo, false, shaders)
            .map(|c| c.id)
    }
}

/// Estado base de parâmetros do material no objeto (para restaurar no Parar e
/// calcular overrides do Play sem recompilar o shader).
#[derive(Component, Clone)]
pub struct ParametrosDoArquivo {
    pub legados: Vec4,
    pub affine: f32,
    pub usa_tempo: bool,
    pub usa_vento: bool,
    pub tem_prepass_vertice: bool,
    pub slots_base: [Vec4; super::shader_params::MAX_SLOTS_VEC4],
    pub layout: LayoutDeParametros,
    pub do_material: BTreeMap<String, ValorDeParametro>,
    pub do_objeto: BTreeMap<String, ValorDeParametro>,
}

const CHAVES_PARAMETRO_LEGADO: [&str; 4] =
    ["parametro_1", "parametro_2", "parametro_3", "parametro_4"];

/// Cópia privada de `ComShader` durante o Play quando um objeto altera parâmetros/cor por script,
/// mantendo o handle compartilhado intacto para GPU instancing nos demais objetos.
#[derive(Component)]
struct ShaderDoPlay {
    original: Handle<ComShader>,
}

/// `obj.parametro_1`..`4`, `obj.definir_parametro(nome, valor)`, `obj.cor` e relógio do mundo.
#[allow(clippy::type_complexity)]
fn aplicar_do_play(
    mut commands: Commands,
    jogo: Option<Res<Jogo>>,
    mundo: Option<Res<Mundo>>,
    tempo: Option<Res<Time>>,
    vento: Option<Res<super::clima::VentoAtivo>>,
    materiais: Option<ResMut<Assets<ComShader>>>,
    mut objetos: Query<
        (
            Entity,
            Option<&mut MeshMaterial3d<ComShader>>,
            Option<&mut crate::cena::MaterialDoModelo>,
            &ParametrosDoArquivo,
            Option<&ShaderDoPlay>,
        ),
        With<NaCena>,
    >,
    mut pintados: Local<HashMap<Entity, (AssetId<ComShader>, Color)>>,
    mut relogio_mundo: Local<f32>,
) {
    let (Some(jogo), Some(mundo), Some(mut materiais)) = (jogo, mundo, materiais) else {
        return;
    };
    let rodando = jogo.rodando();
    if let Some(t) = tempo.as_deref() {
        if rodando && !jogo.pausa_do_jogo {
            *relogio_mundo += t.delta_secs() * jogo.escala_do_tempo;
        } else if !rodando {
            *relogio_mundo = t.elapsed_secs();
        }
    }
    if !pintados.is_empty() {
        pintados.retain(|e, _| objetos.contains(*e));
    }
    for (entidade, mut material, mut do_modelo, do_arquivo, proprio) in &mut objetos {
        let Some(handle_atual) =
            material
                .as_deref()
                .map(|m| m.0.clone())
                .or_else(|| match do_modelo.as_deref() {
                    Some(crate::cena::MaterialDoModelo::Shader(h)) => Some(h.clone()),
                    _ => None,
                })
        else {
            continue;
        };
        let estado = rodando.then(|| mundo.estados.get(&entidade)).flatten();
        let numero = |idx: usize, padrao: f32| {
            estado
                .and_then(|e| e.variaveis.get(CHAVES_PARAMETRO_LEGADO[idx]))
                .and_then(|v| {
                    v.as_float()
                        .ok()
                        .or_else(|| v.as_int().ok().map(|n| n as f64))
                })
                .map_or(padrao, |v| v as f32)
        };
        let p = do_arquivo.legados;
        let querido = if estado.is_some() {
            Vec4::new(
                numero(0, p.x),
                numero(1, p.y),
                numero(2, p.z),
                numero(3, p.w),
            )
        } else {
            p
        };
        let mapa_rhai = estado
            .and_then(|e| e.variaveis.get("__parametros__"))
            .and_then(|v| v.clone().try_cast::<rhai::Map>());
        let slots = if let Some(ref mapa) = mapa_rhai {
            do_arquivo
                .layout
                .empacotar(
                    &do_arquivo.do_material,
                    Some(&do_arquivo.do_objeto),
                    Some(mapa),
                )
                .0
        } else {
            do_arquivo.slots_base
        };
        let affine = mapa_rhai
            .as_ref()
            .and_then(|m| m.get("intensidade_affine"))
            .and_then(|v| {
                v.as_float()
                    .ok()
                    .or_else(|| v.as_int().ok().map(|n| n as f64))
            })
            .map_or(do_arquivo.affine, |v| (v as f32).clamp(0.0, 1.0));
        let cor = estado
            .and_then(|e| e.variaveis.get("cor"))
            .and_then(|v| v.clone().try_cast::<rhai::Array>())
            .filter(|c| c.len() == 3)
            .map(|c| {
                let [r, g, b] = [0, 1, 2].map(|i| c[i].as_int().unwrap_or(0).clamp(0, 255) as u8);
                Color::srgb_u8(r, g, b)
            });

        let tem_override_individual = querido != p
            || slots != do_arquivo.slots_base
            || (affine - do_arquivo.affine).abs() > 1e-5
            || cor.is_some();

        // Se o objeto tinha cópia privada de Play mas não tem mais overrides, restaura o handle compartilhado.
        if !tem_override_individual && let Some(privado) = proprio {
            let orig = privado.original.clone();
            if let Some(m) = material.as_deref_mut() {
                m.0 = orig;
            } else if let Some(crate::cena::MaterialDoModelo::Shader(h)) = do_modelo.as_deref_mut()
            {
                *h = orig;
            }
            commands.entity(entidade).remove::<ShaderDoPlay>();
            pintados.remove(&entidade);
            continue;
        }

        // Copy-on-write: clona o handle compartilhado somente quando há override individual no Play.
        let id_material = if tem_override_individual && proprio.is_none() {
            let Some(clonado) = materiais.get(&handle_atual).cloned() else {
                continue;
            };
            let novo = materiais.add(clonado);
            let novo_id = novo.id();
            if let Some(m) = material.as_deref_mut() {
                m.0 = novo;
            } else if let Some(crate::cena::MaterialDoModelo::Shader(h)) = do_modelo.as_deref_mut()
            {
                *h = novo;
            }
            commands.entity(entidade).insert(ShaderDoPlay {
                original: handle_atual,
            });
            novo_id
        } else {
            handle_atual.id()
        };

        let Some(atual) = materiais.get(id_material) else {
            continue;
        };
        let antes = pintados
            .get(&entidade)
            .filter(|(id, _)| *id == id_material)
            .map(|(_, c)| *c);
        let cor_querida = cor.or(antes).unwrap_or(atual.base.base_color);
        // Só envia o relógio por uniform quando o shader efetivamente lê `.tempo` e precisa
        // seguir pausa/escala do Play (ou o prepass de vértice, que não vê `globals.time`).
        // Caso contrário `0.0` usa `globals.time` nativo da GPU sem mutar `Assets<ComShader>`.
        let tempo_uniform = if do_arquivo.usa_tempo && (rodando || do_arquivo.tem_prepass_vertice) {
            *relogio_mundo
        } else {
            0.0
        };
        let ambiente_querido = Vec4::new(
            tempo_uniform,
            affine,
            atual.extension.dados.ambiente.z,
            atual.extension.dados.ambiente.w,
        );
        let vento_uniform = if do_arquivo.usa_vento {
            vento.as_deref().map_or(Vec4::ZERO, |v| v.uniform())
        } else {
            Vec4::ZERO
        };
        let dados_queridos = DadosDoShader {
            parametros: querido,
            ambiente: ambiente_querido,
            vento: vento_uniform,
            slots,
        };
        if atual.extension.dados == dados_queridos && atual.base.base_color == cor_querida {
            if cor.is_none() {
                pintados.remove(&entidade);
            }
            continue;
        }
        let original = atual.base.base_color;
        if let Some(mut dele) = materiais.get_mut(id_material) {
            dele.extension.dados = dados_queridos;
            dele.base.base_color = cor_querida;
        }
        match cor {
            Some(_) => {
                pintados.entry(entidade).or_insert((id_material, original));
            }
            None => {
                pintados.remove(&entidade);
            }
        }
    }
}

pub struct ShaderPlugin;

impl Plugin for ShaderPlugin {
    fn build(&self, app: &mut App) {
        if app.get_sub_app(bevy::render::RenderApp).is_some() {
            app.add_plugins(MaterialPlugin::<ComShader>::default());
        } else {
            app.init_asset::<ComShader>();
        }
        app.init_resource::<Shaders>()
            .init_resource::<super::texturas::Texturas>()
            .add_systems(Update, aplicar_do_play);
    }
}
