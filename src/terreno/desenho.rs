//! Malha e material dos objetos Terreno.

use bevy::{
    asset::{RenderAssetUsages, uuid::Uuid},
    camera::primitives::Aabb,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat},
    shader::{Shader, ShaderRef},
};

use super::{CAMADAS, Relevos};
use crate::{
    cena::{Tipo, VersaoDosMateriais},
    projeto::Projeto,
    visual::Texturas,
};

pub type MaterialDeTerreno = ExtendedMaterial<StandardMaterial, Camadas>;

const SHADER: Uuid = Uuid::from_u128(0x4368_726f_6e6f_7354_6572_7265_6e6f_0001);

#[derive(ShaderType, Debug, Clone, Default)]
pub struct Ajustes {
    /// Cor de cada camada.
    cores: [Vec4; CAMADAS],
    /// Quantas vezes a textura de cada camada se repete no terreno.
    repeticoes: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct Camadas {
    #[uniform(100)]
    ajustes: Ajustes,
    #[texture(101)]
    #[sampler(102)]
    camada_0: Option<Handle<Image>>,
    #[texture(103)]
    camada_1: Option<Handle<Image>>,
    #[texture(104)]
    camada_2: Option<Handle<Image>>,
    #[texture(105)]
    camada_3: Option<Handle<Image>>,
}

impl MaterialExtension for Camadas {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(Handle::Uuid(SHADER, std::marker::PhantomData))
    }
}

const CODIGO: &str = "
import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::pbr_functions::apply_pbr_lighting;
import bevy_pbr::render::pbr_functions::main_pass_post_lighting_processing;
import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::forward_io::FragmentOutput;

struct Ajustes {
    cores: array<vec4<f32>, 4>,
    repeticoes: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> ajustes: Ajustes;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var camada_0: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var amostrador: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var camada_1: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var camada_2: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var camada_3: texture_2d<f32>;

@fragment
fn fragment(vertice: VertexOutput, @builtin(front_facing) frente: bool) -> FragmentOutput {
    var entrada = vertice;
    // A cor do vértice são os pesos das camadas, e não uma cor.
    var pesos = vec4<f32>(1.0, 0.0, 0.0, 0.0);
    @if(VERTEX_COLORS) {
        pesos = vertice.color;
        entrada.color = vec4<f32>(1.0);
    }
    var pbr = pbr_input_from_standard_material(entrada, frente);
    var uv = vec2<f32>(0.0);
    @if(VERTEX_UVS_A) {
        uv = vertice.uv;
    }
    let cor = textureSample(camada_0, amostrador, uv * ajustes.repeticoes.x) * ajustes.cores[0] * pesos.x
        + textureSample(camada_1, amostrador, uv * ajustes.repeticoes.y) * ajustes.cores[1] * pesos.y
        + textureSample(camada_2, amostrador, uv * ajustes.repeticoes.z) * ajustes.cores[2] * pesos.z
        + textureSample(camada_3, amostrador, uv * ajustes.repeticoes.w) * ajustes.cores[3] * pesos.w;
    pbr.material.base_color = vec4<f32>(cor.rgb, 1.0);
    var saida: FragmentOutput;
    saida.color = apply_pbr_lighting(pbr);
    saida.color = main_pass_post_lighting_processing(pbr, saida.color);
    return saida;
}
";

/// O que a malha do objeto reflete: arquivo, versão dele e a dos materiais.
#[derive(Component, PartialEq)]
struct RelevoAplicado(String, u64, u32);

pub struct TerrenoPlugin;

impl Plugin for TerrenoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Relevos>()
            .add_plugins(MaterialPlugin::<MaterialDeTerreno>::default())
            .add_systems(Startup, carregar_shader)
            .add_systems(PreUpdate, (reler, aplicar).chain());
    }
}

fn carregar_shader(shaders: Option<ResMut<Assets<Shader>>>) {
    if let Some(mut shaders) = shaders {
        let shader = Shader::from_wesl(CODIGO, "chronos/terreno.wesl");
        if let Err(erro) = shaders.insert(SHADER, shader) {
            error!("shader do terreno: {erro}");
        }
    }
}

fn reler(versao: Res<VersaoDosMateriais>, relevos: Res<Relevos>, projeto: Res<Projeto>) {
    if versao.is_changed() {
        relevos.reler_mudados(&projeto.raiz);
    }
}

#[allow(clippy::too_many_arguments)]
fn aplicar(
    mut commands: Commands,
    mut objetos: Query<(Entity, &Tipo, Option<&RelevoAplicado>, Option<&mut Mesh3d>)>,
    relevos: Res<Relevos>,
    projeto: Res<Projeto>,
    versao: Res<VersaoDosMateriais>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materiais: ResMut<Assets<MaterialDeTerreno>>,
    mut imagens: ResMut<Assets<Image>>,
    mut texturas: ResMut<Texturas>,
    mut branca: Local<Option<Handle<Image>>>,
) {
    for (entidade, tipo, aplicado, malha) in &mut objetos {
        let Tipo::Terreno { arquivo } = tipo else {
            if aplicado.is_some() {
                commands
                    .entity(entidade)
                    .remove::<(RelevoAplicado, MeshMaterial3d<MaterialDeTerreno>)>();
            }
            continue;
        };
        let Some((relevo, versao_do_relevo)) = relevos.obter(&projeto.raiz, arquivo) else {
            continue;
        };
        let novo = RelevoAplicado(arquivo.clone(), versao_do_relevo, versao.0);
        if aplicado == Some(&novo) {
            continue;
        }
        let branca = branca
            .get_or_insert_with(|| {
                imagens.add(Image::new_fill(
                    Extent3d::default(),
                    TextureDimension::D2,
                    &[255, 255, 255, 255],
                    TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::default(),
                ))
            })
            .clone();
        let mut ajustes = Ajustes::default();
        let mut mapas = [(); CAMADAS].map(|()| Some(branca.clone()));
        for (i, camada) in relevo.camadas.iter().take(CAMADAS).enumerate() {
            let cor = Color::srgb_u8(camada.cor.0, camada.cor.1, camada.cor.2);
            ajustes.cores[i] = cor.to_linear().to_vec4();
            ajustes.repeticoes[i] = relevo.tamanho / camada.metros;
            if let Some(mapa) =
                texturas.carregar(&projeto.raiz, &camada.textura, true, &mut imagens)
            {
                mapas[i] = Some(mapa);
            }
        }
        let [camada_0, camada_1, camada_2, camada_3] = mapas;
        let material = materiais.add(MaterialDeTerreno {
            base: StandardMaterial {
                perceptual_roughness: 0.95,
                ..default()
            },
            extension: Camadas {
                ajustes,
                camada_0,
                camada_1,
                camada_2,
                camada_3,
            },
        });
        let nova = relevo.malha();
        let nova = meshes.add(nova);
        let mut alvo = commands.entity(entidade);
        match malha {
            Some(mut malha) => malha.0 = nova,
            None => {
                alvo.insert(Mesh3d(nova));
            }
        }
        // A caixa de visão é calculada uma vez pelo Bevy: que ele a refaça.
        alvo.remove::<Aabb>();
        alvo.insert((MeshMaterial3d(material), novo));
    }
}
