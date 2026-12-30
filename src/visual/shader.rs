//! Shaders dos materiais. O arquivo (`.wgsl`) tem só a função `superficie`; a
//! engine a confere e a encaixa no material PBR do Bevy, com luz, sombra e
//! neblina.

use std::{
    collections::HashMap,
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

use crate::{cena::NaCena, fisica::Mundo, jogo::Jogo};

pub type ComShader = ExtendedMaterial<StandardMaterial, DoProjeto>;

/// O que o shader do projeto recebe a mais que o material comum.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
#[bind_group_data(Chave)]
pub struct DoProjeto {
    #[uniform(100)]
    pub parametros: Vec4,
    #[texture(101)]
    #[sampler(102)]
    pub textura: Option<Handle<Image>>,
    /// Qual shader, para cada arquivo ter o seu pipeline.
    pub shader: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chave(pub Uuid);

impl From<&DoProjeto> for Chave {
    fn from(m: &DoProjeto) -> Self {
        Self(m.shader)
    }
}

impl MaterialExtension for DoProjeto {
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(fragmento) = &mut descriptor.fragment {
            // Profundidade e sombras seguem os do material comum.
            let prepasso = fragmento.shader_defs.iter().any(|d| {
                matches!(d, bevy::shader::ShaderDefVal::Bool(nome, true) if nome == "PREPASS_PIPELINE")
            });
            if !prepasso {
                fragmento.shader = Handle::Uuid(key.bind_group_data.0, default());
            }
        }
        Ok(())
    }
}

/// O que o código do projeto enxerga.
const TIPOS: &str = "struct Entrada {
    uv: vec2<f32>,
    posicao: vec3<f32>,
    normal: vec3<f32>,
    vista: vec3<f32>,
    tempo: f32,
    parametros: vec4<f32>,
}
struct Superficie {
    cor: vec4<f32>,
    brilho: vec3<f32>,
    metalico: f32,
    rugosidade: f32,
}
";

/// Shaders prontos, para usar sem escrever código.
pub const EXEMPLOS: [(&str, &str); 5] = [
    ("Textura simples", crate::projeto::SHADER_NOVO),
    (
        "Água",
        "// Parâmetros: 1 velocidade, 2 tamanho das ondas (0 usa o padrão).
fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let pressa = select(e.parametros.x, 1.0, e.parametros.x == 0.0);
    let escala = select(e.parametros.y, 2.0, e.parametros.y == 0.0);
    let t = e.tempo * pressa;
    let p = e.posicao.xz * escala;
    let onda = sin(p.x + t) * sin(p.y * 1.3 - t * 0.8) * 0.5 + 0.5;
    saida.cor = vec4<f32>(mix(s.cor.rgb * 0.6, s.cor.rgb * 1.6, onda * onda), s.cor.a);
    saida.rugosidade = 0.08;
    return saida;
}
",
    ),
    (
        "Holograma",
        "// A borda brilha e linhas sobem. Parâmetro 1: velocidade.
fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let borda = pow(1.0 - abs(dot(normalize(e.normal), normalize(e.vista))), 2.0);
    let pressa = select(e.parametros.x, 1.0, e.parametros.x == 0.0);
    let linhas = step(0.5, fract(e.posicao.y * 8.0 - e.tempo * pressa * 2.0));
    saida.brilho = s.cor.rgb * (borda * 3.0 + linhas * 0.4);
    saida.cor = vec4<f32>(s.cor.rgb * 0.2, s.cor.a);
    return saida;
}
",
    ),
    (
        "Dissolver",
        "// Parâmetro 1: quanto já sumiu, de 0 a 1.
fn acaso(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let ruido = acaso(floor(e.uv * 40.0));
    if ruido < e.parametros.x {
        discard;
    }
    if e.parametros.x > 0.0 && ruido < e.parametros.x + 0.08 {
        saida.brilho = vec3<f32>(4.0, 1.2, 0.2);
    }
    return saida;
}
",
    ),
    (
        "Pulso",
        "// A luz própria vai e volta. Parâmetro 1: vezes por segundo.
fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let ritmo = select(e.parametros.x, 1.0, e.parametros.x == 0.0);
    let onda = sin(e.tempo * ritmo * 6.2831853) * 0.5 + 0.5;
    saida.brilho = s.cor.rgb * onda * 2.0;
    return saida;
}
",
    ),
];

/// Os nomes que a engine usa em volta do código do projeto.
const RESERVADO: &str = "chronos_";

/// Confere o código sozinho, como WGSL puro, com o número da linha certo.
pub fn conferir(codigo: &str) -> Result<(), String> {
    if codigo.contains(RESERVADO) {
        return Err(format!(
            "nomes que começam com \"{RESERVADO}\" são da engine"
        ));
    }
    let antes = format!(
        "{TIPOS}fn textura(uv: vec2<f32>) -> vec4<f32> {{ return vec4<f32>(uv, 0.0, 1.0); }}\n"
    );
    let depois = "
@fragment
fn fragment() -> @location(0) vec4<f32> {
    let s = superficie(
        Entrada(vec2<f32>(), vec3<f32>(), vec3<f32>(), vec3<f32>(), 0.0, vec4<f32>()),
        Superficie(vec4<f32>(), vec3<f32>(), 0.0, 0.5),
    );
    return s.cor;
}
";
    let tudo = format!("{antes}{codigo}\n{depois}");
    let linha_do_projeto = |linha: u32| {
        let linha = linha.saturating_sub(antes.lines().count() as u32);
        (1..=codigo.lines().count() as u32)
            .contains(&linha)
            .then_some(linha)
    };
    let falha = |linha: Option<u32>, erro: String| {
        if !codigo.contains("fn superficie") {
            return "falta a função `fn superficie(e: Entrada, s: Superficie) -> Superficie`"
                .to_string();
        }
        match linha.and_then(linha_do_projeto) {
            Some(n) => format!("linha {n}: {erro}"),
            None => erro,
        }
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

/// O shader completo, no WESL do Bevy.
fn montar(codigo: &str) -> String {
    format!(
        "import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::pbr_functions::alpha_discard;
import bevy_pbr::render::pbr_functions::apply_pbr_lighting;
import bevy_pbr::render::pbr_functions::main_pass_post_lighting_processing;
import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::forward_io::FragmentOutput;
import bevy_pbr::render::pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT;
import bevy_pbr::render::mesh_view_bindings::globals;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> chronos_parametros: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var chronos_textura: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var chronos_amostrador: sampler;

{TIPOS}
fn textura(uv: vec2<f32>) -> vec4<f32> {{
    return textureSample(chronos_textura, chronos_amostrador, uv);
}}

{codigo}

@fragment
fn fragment(
    chronos_vertice: VertexOutput,
    @builtin(front_facing) chronos_de_frente: bool,
) -> FragmentOutput {{
    var chronos_pbr = pbr_input_from_standard_material(chronos_vertice, chronos_de_frente);
    var chronos_uv = vec2<f32>(0.0);
    @if(VERTEX_UVS_A) {{
        chronos_uv = (chronos_pbr.material.uv_transform * vec3<f32>(chronos_vertice.uv, 1.0)).xy;
    }}
    let chronos_entrada = Entrada(
        chronos_uv,
        chronos_vertice.world_position.xyz,
        chronos_pbr.N,
        chronos_pbr.V,
        globals.time,
        chronos_parametros,
    );
    let chronos_s = superficie(chronos_entrada, Superficie(
        chronos_pbr.material.base_color,
        vec3<f32>(0.0),
        chronos_pbr.material.metallic,
        chronos_pbr.material.perceptual_roughness,
    ));
    chronos_pbr.material.base_color = alpha_discard(chronos_pbr.material.flags, chronos_pbr.material.alpha_cutoff, chronos_s.cor);
    chronos_pbr.material.metallic = chronos_s.metalico;
    chronos_pbr.material.perceptual_roughness = chronos_s.rugosidade;
    chronos_pbr.material.emissive = vec4<f32>(
        chronos_pbr.material.emissive.rgb + chronos_s.brilho,
        chronos_pbr.material.emissive.a,
    );
    var chronos_saida: FragmentOutput;
    if (chronos_pbr.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {{
        chronos_saida.color = apply_pbr_lighting(chronos_pbr);
    }} else {{
        chronos_saida.color = chronos_pbr.material.base_color + vec4<f32>(chronos_s.brilho, 0.0);
    }}
    chronos_saida.color = main_pass_post_lighting_processing(chronos_pbr, chronos_saida.color);
    return chronos_saida;
}}
"
    )
}

/// Os shaders carregados: o texto da última versão boa de cada arquivo.
#[derive(Resource, Default)]
pub struct Shaders(HashMap<String, (Uuid, String, bool)>);

impl Shaders {
    /// O identificador do shader do arquivo, se há uma versão que compila.
    /// Com erro, avisa uma vez e vale a anterior.
    pub fn carregar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        shaders: &mut Assets<Shader>,
    ) -> Option<Uuid> {
        let codigo = match crate::arquivos::ler_texto(&raiz.join(arquivo)) {
            Ok(codigo) => codigo,
            Err(erro) => {
                error!("{arquivo}: {erro}");
                return self.0.get(arquivo).filter(|s| s.2).map(|s| s.0);
            }
        };
        if let Some((id, lido, bom)) = self.0.get(arquivo)
            && *lido == codigo
        {
            return bom.then_some(*id);
        }
        let mut resumo = DefaultHasher::new();
        (raiz, arquivo).hash(&mut resumo);
        let id = Uuid::from_u128(0xC4_80_05_u128 << 64 | u128::from(resumo.finish()));
        let tinha = self.0.get(arquivo).is_some_and(|s| s.2);
        match conferir(&codigo) {
            Ok(()) => {
                // O caminho dá nome ao módulo: só letras, números e `_`.
                let modulo = format!("chronos/shader_{:016x}.wesl", resumo.finish());
                let shader = Shader::from_wesl(montar(&codigo), modulo);
                if let Err(erro) = shaders.insert(id, shader) {
                    error!("{arquivo}: {erro}");
                    return None;
                }
                self.0.insert(arquivo.to_string(), (id, codigo, true));
                Some(id)
            }
            Err(erro) => {
                error!("{arquivo}: {erro}");
                self.0.insert(arquivo.to_string(), (id, codigo, tinha));
                tinha.then_some(id)
            }
        }
    }
}

/// Os parâmetros do material, para voltar quando o script parar de mandar.
#[derive(Component)]
pub struct ParametrosDoArquivo(pub Vec4);

/// `obj.parametro_1` a `obj.parametro_4` e `obj.cor`, nos objetos e modelos com shader.
#[allow(clippy::type_complexity)]
fn aplicar_do_play(
    jogo: Option<Res<Jogo>>,
    mundo: Option<Res<Mundo>>,
    materiais: Option<ResMut<Assets<ComShader>>>,
    objetos: Query<
        (
            Entity,
            Option<&MeshMaterial3d<ComShader>>,
            Option<&crate::cena::MaterialDoModelo>,
            &ParametrosDoArquivo,
        ),
        With<NaCena>,
    >,
    mut pintados: Local<HashMap<Entity, (AssetId<ComShader>, Color)>>,
) {
    let (Some(jogo), Some(mundo), Some(mut materiais)) = (jogo, mundo, materiais) else {
        return;
    };
    pintados.retain(|e, _| objetos.contains(*e));
    for (entidade, material, do_modelo, do_arquivo) in &objetos {
        let Some(id_material) = material.map(|m| m.id()).or_else(|| match do_modelo {
            Some(crate::cena::MaterialDoModelo::Shader(h)) => Some(h.id()),
            _ => None,
        }) else {
            continue;
        };
        let estado = mundo.estados.get(&entidade).filter(|_| jogo.rodando());
        let numero = |n: usize, padrao: f32| {
            estado
                .and_then(|e| e.variaveis.get(format!("parametro_{n}").as_str()))
                .and_then(|v| {
                    v.as_float()
                        .ok()
                        .or_else(|| v.as_int().ok().map(|n| n as f64))
                })
                .map_or(padrao, |v| v as f32)
        };
        let p = do_arquivo.0;
        let querido = Vec4::new(
            numero(1, p.x),
            numero(2, p.y),
            numero(3, p.z),
            numero(4, p.w),
        );
        let cor = estado
            .and_then(|e| e.variaveis.get("cor"))
            .and_then(|v| v.clone().try_cast::<rhai::Array>())
            .filter(|c| c.len() == 3)
            .map(|c| {
                let [r, g, b] = [0, 1, 2].map(|i| c[i].as_int().unwrap_or(0).clamp(0, 255) as u8);
                Color::srgb_u8(r, g, b)
            });
        let Some(atual) = materiais.get(id_material) else {
            continue;
        };
        let antes = pintados
            .get(&entidade)
            .filter(|(id, _)| *id == id_material)
            .map(|(_, c)| *c);
        let cor_querida = cor.or(antes).unwrap_or(atual.base.base_color);
        if atual.extension.parametros == querido && atual.base.base_color == cor_querida {
            if cor.is_none() {
                pintados.remove(&entidade);
            }
            continue;
        }
        let original = atual.base.base_color;
        if let Some(mut dele) = materiais.get_mut(id_material) {
            dele.extension.parametros = querido;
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
        app.add_plugins(MaterialPlugin::<ComShader>::default())
            .init_resource::<Shaders>()
            .init_resource::<super::texturas::Texturas>()
            .add_systems(Update, aplicar_do_play);
    }
}
