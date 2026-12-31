//! Iluminação 2D, normal maps em sprites, sombras 2D e shaders WGSL 2D (G24).
//!
//! Ativado sob demanda: projetos 2D sem luzes 2D, normal maps ou shaders 2D
//! permanecem no caminho rápido `StandardMaterial { unlit: true }` com custo zero
//! e 100% de retrocompatibilidade (`testes/2d` e `plataforma-2d`).

use std::{
    collections::{BTreeMap, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

use bevy::{
    asset::uuid::Uuid,
    ecs::system::SystemParam,
    mesh::MeshVertexBufferLayoutRef,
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
    cena::{NaCena, Tipo, VersaoDosMateriais},
    fisica::Mundo,
    jogo::Jogo,
    mapa::{FilhoDoMapa, Mapas, MapasNoPlay},
    projeto::Projeto,
    sprite::FilhoDoSprite,
    visual::{
        Amostragem, ModoDeFiltragem, Texturas, Visual,
        clima::VentoAtivo,
        shader::{self, LayoutDeParametros, ValorDeParametro},
        shader_params::MAX_SLOTS_VEC4,
    },
};

pub const MAX_LUZES_2D: usize = 16;
pub const MAX_OCLUSORES_2D: usize = 48;

const ID_SHADER_2D_PADRAO: Uuid = Uuid::from_u128(0xC4_80_24_00_00_00_00_01_u128);

/// Tipos públicos WGSL para shaders 2D (`fn superficie_2d`).
pub const TIPOS_2D: &str = "struct Entrada2d {
    uv: vec2<f32>,
    posicao: vec2<f32>,
    camada: f32,
    tempo: f32,
    tamanho_pixel: vec2<f32>,
    vento: vec4<f32>,
}
struct Superficie2d {
    cor: vec4<f32>,
    emissao: vec3<f32>,
    normal: vec3<f32>,
}
";

/// Tipo de luz 2D (anexável em `Visual::luz_2d`).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TipoLuz2d {
    #[default]
    Pontual,
    Holofote,
    Ambiente,
}

impl TipoLuz2d {
    pub const TODOS: [Self; 3] = [Self::Pontual, Self::Holofote, Self::Ambiente];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Pontual => "Pontual 2D",
            Self::Holofote => "Holofote 2D",
            Self::Ambiente => "Ambiente 2D",
        }
    }
}

/// Luz 2D respeitando camadas/profundidade, normal maps e sombras 2D opcionais (G24).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Luz2d {
    pub ligada: bool,
    pub tipo: TipoLuz2d,
    pub cor: (u8, u8, u8),
    /// Intensidade luminosa (`1.0` = normal).
    pub intensidade: f32,
    /// Alcance em unidades do mundo 2D (ignorado para `Ambiente`).
    pub alcance: f32,
    /// Abertura total do cone em graus (apenas para `Holofote`).
    pub angulo: f32,
    /// Expoente de queda com a distância (`1.0` linear, `2.0` quadrática).
    pub suavidade: f32,
    /// Altura virtual em Z para iluminação sobre normal maps 2D.
    pub altura_z: f32,
    /// Camada mínima afetada por esta luz.
    pub camada_min: i32,
    /// Camada máxima afetada por esta luz.
    pub camada_max: i32,
    /// Projeta sombras 2D a partir de oclusores 2D e blocos sólidos marcados.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub projetar_sombras: bool,
    /// Suavidade da penumbra da sombra 2D (`0.0..=1.0`).
    pub suavidade_sombra: f32,
}

impl Default for Luz2d {
    fn default() -> Self {
        Self {
            ligada: true,
            tipo: TipoLuz2d::Pontual,
            cor: (255, 224, 175),
            intensidade: 1.6,
            alcance: 7.0,
            angulo: 55.0,
            suavidade: 1.5,
            altura_z: 1.2,
            camada_min: -100,
            camada_max: 100,
            projetar_sombras: false,
            suavidade_sombra: 0.15,
        }
    }
}

impl Luz2d {
    pub fn conferir(&self) -> Result<(), String> {
        let faixa = |nome: &str, v: f32, min: f32, max: f32| {
            if v.is_finite() && (min..=max).contains(&v) {
                Ok(())
            } else {
                Err(format!("{nome} precisa ficar entre {min} e {max}"))
            }
        };
        faixa("luz_2d.intensidade", self.intensidade, 0.0, 50.0)?;
        faixa("luz_2d.alcance", self.alcance, 0.05, 1000.0)?;
        faixa("luz_2d.angulo", self.angulo, 1.0, 180.0)?;
        faixa("luz_2d.suavidade", self.suavidade, 0.05, 8.0)?;
        faixa("luz_2d.altura_z", self.altura_z, 0.05, 100.0)?;
        faixa("luz_2d.suavidade_sombra", self.suavidade_sombra, 0.0, 1.0)?;
        if self.camada_max < self.camada_min {
            return Err("luz_2d.camada_max precisa ser >= luz_2d.camada_min".into());
        }
        Ok(())
    }
}

/// Configurações avançadas de renderização 2D para `Tipo::Sprite` e `Tipo::MapaDeBlocos` (G24).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Efeito2d {
    /// Shader WGSL 2D (`fn superficie_2d`) relativo a `assets/`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub shader: String,
    /// Parâmetros nomeados `//@param` do shader 2D.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub parametros_nomeados: BTreeMap<String, ValorDeParametro>,
    /// Normal map opcional (tangent-space) para reagir às luzes 2D.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub normal_map: String,
    /// Intensidade do relevo do normal map (`1.0` = padrão).
    pub intensidade_normal: f32,
    /// Se este sprite/tilemap recebe iluminação de `Luz2d` quando presentes na cena.
    pub receber_luz_2d: bool,
    /// Marca este objeto (ex.: Sprite ou Vazio) como oclusor retangular de sombras 2D.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub oclusor_2d: bool,
    /// Em `Tipo::MapaDeBlocos`: gera oclusores de sombra 2D a partir dos blocos sólidos.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sombras_dos_blocos: bool,
}

impl Default for Efeito2d {
    fn default() -> Self {
        Self {
            shader: String::new(),
            parametros_nomeados: BTreeMap::new(),
            normal_map: String::new(),
            intensidade_normal: 1.0,
            receber_luz_2d: true,
            oclusor_2d: false,
            sombras_dos_blocos: false,
        }
    }
}

impl Efeito2d {
    pub fn conferir(&self) -> Result<(), String> {
        if !self.intensidade_normal.is_finite() || !(0.0..=5.0).contains(&self.intensidade_normal) {
            return Err("efeito_2d.intensidade_normal precisa ficar entre 0 e 5".into());
        }
        Ok(())
    }

    pub fn precisa_pipeline_2d(&self, tem_luzes_na_cena: bool) -> bool {
        !self.shader.is_empty()
            || !self.normal_map.is_empty()
            || (tem_luzes_na_cena && self.receber_luz_2d)
    }
}

/// Uniform GPU enviado a cada `Material2dChronos` (std140).
#[derive(ShaderType, Debug, Clone, Copy, PartialEq)]
pub struct Dados2d {
    /// `rgb` = tint sRGB->linear, `a` = opacidade.
    pub cor: Vec4,
    /// `x` = tempo, `y` = camada, `z` = intensidade_normal, `w` = flags (bits 0..3).
    pub info: Vec4,
    /// `rgb` = luz ambiente 2D (linear), `w` = número de luzes pontuais/holofotes ativas.
    pub ambiente: Vec4,
    /// `x` = número de oclusores 2D, `y` = pixelado (1/0), `zw` = tamanho_pixel (1/w, 1/h).
    pub extra: Vec4,
    /// Vento global (`dx, dz, forca, turbulencia`).
    pub vento: Vec4,
    pub luzes_pos: [Vec4; MAX_LUZES_2D],
    pub luzes_cor: [Vec4; MAX_LUZES_2D],
    pub luzes_dir: [Vec4; MAX_LUZES_2D],
    pub luzes_camadas: [Vec4; MAX_LUZES_2D],
    pub oclusores: [Vec4; MAX_OCLUSORES_2D],
    pub slots: [Vec4; MAX_SLOTS_VEC4],
}

impl Default for Dados2d {
    fn default() -> Self {
        Self {
            cor: Vec4::ONE,
            info: Vec4::new(0.0, 0.0, 1.0, 0.0),
            ambiente: Vec4::new(1.0, 1.0, 1.0, 0.0),
            extra: Vec4::new(0.0, 1.0, 1.0 / 64.0, 1.0 / 64.0),
            vento: Vec4::ZERO,
            luzes_pos: [Vec4::ZERO; MAX_LUZES_2D],
            luzes_cor: [Vec4::ZERO; MAX_LUZES_2D],
            luzes_dir: [Vec4::ZERO; MAX_LUZES_2D],
            luzes_camadas: [Vec4::ZERO; MAX_LUZES_2D],
            oclusores: [Vec4::ZERO; MAX_OCLUSORES_2D],
            slots: [Vec4::ZERO; MAX_SLOTS_VEC4],
        }
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
#[bind_group_data(Chave2d)]
pub struct Extensao2d {
    #[uniform(100)]
    pub dados: Dados2d,
    #[texture(101)]
    #[sampler(102)]
    pub textura: Option<Handle<Image>>,
    #[texture(103)]
    #[sampler(104)]
    pub normal: Option<Handle<Image>>,
    #[texture(105)]
    #[sampler(106)]
    pub aux_1: Option<Handle<Image>>,
    #[texture(107)]
    #[sampler(108)]
    pub aux_2: Option<Handle<Image>>,
    pub shader: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chave2d {
    pub shader: Uuid,
}

impl From<&Extensao2d> for Chave2d {
    fn from(m: &Extensao2d) -> Self {
        Self { shader: m.shader }
    }
}

pub type Material2dChronos = ExtendedMaterial<StandardMaterial, Extensao2d>;

impl MaterialExtension for Extensao2d {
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
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(frag) = &mut descriptor.fragment {
            frag.shader = Handle::Uuid(key.bind_group_data.shader, default());
        }
        Ok(())
    }
}

/// Monta o fragment shader WESL 2D envolvendo o código opcional do usuário (`fn superficie_2d`).
fn montar_shader_2d(codigo_usuario: Option<(&str, &LayoutDeParametros)>) -> String {
    let (decls_param, carregar_param, codigo, bloco_usuario) = match codigo_usuario {
        Some((cod, layout)) => {
            let (d, c) = layout.gerar_wgsl(true);
            (
                d,
                c,
                cod,
                r#"    let chronos_e2d = Entrada2d(
        uv,
        in.world_position.xy,
        chronos_dados.info.y,
        chronos_dados.info.x,
        chronos_dados.extra.zw,
        chronos_dados.vento,
    );
    let chronos_s2d = superficie_2d(chronos_e2d, Superficie2d(cor_base, emissao, normal_2d));
    cor_base = chronos_s2d.cor;
    emissao = chronos_s2d.emissao;
    normal_2d = normalize(chronos_s2d.normal);
"#,
            )
        }
        None => (String::new(), String::new(), "", ""),
    };

    format!(
        r#"import bevy_pbr::render::forward_io::{{VertexOutput, FragmentOutput}};

struct Dados2d {{
    cor: vec4<f32>,
    info: vec4<f32>,
    ambiente: vec4<f32>,
    extra: vec4<f32>,
    vento: vec4<f32>,
    luzes_pos: array<vec4<f32>, 16>,
    luzes_cor: array<vec4<f32>, 16>,
    luzes_dir: array<vec4<f32>, 16>,
    luzes_camadas: array<vec4<f32>, 16>,
    oclusores: array<vec4<f32>, 48>,
    slots: array<vec4<f32>, 16>,
}}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> chronos_dados: Dados2d;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var chronos_tex_2d: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var chronos_samp_2d: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var chronos_norm_2d: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var chronos_samp_norm_2d: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var chronos_tex_aux_1: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var chronos_samp_aux_1: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var chronos_tex_aux_2: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var chronos_samp_aux_2: sampler;

{TIPOS_2D}
{decls_param}
fn chronos_carregar_parametros() {{
{carregar_param}}}

fn textura_2d(uv: vec2<f32>) -> vec4<f32> {{
    return textureSample(chronos_tex_2d, chronos_samp_2d, uv);
}}

{codigo}

fn chronos_sombra_segmento(p: vec2<f32>, l: vec2<f32>, caixa: vec4<f32>) -> bool {{
    let d = l - p;
    var tmin = 0.015;
    var tmax = 0.985;
    if abs(d.x) < 0.00001 {{
        if p.x < caixa.x || p.x > caixa.z {{ return false; }}
    }} else {{
        let inv = 1.0 / d.x;
        let t1 = (caixa.x - p.x) * inv;
        let t2 = (caixa.z - p.x) * inv;
        tmin = max(tmin, min(t1, t2));
        tmax = min(tmax, max(t1, t2));
    }}
    if abs(d.y) < 0.00001 {{
        if p.y < caixa.y || p.y > caixa.w {{ return false; }}
    }} else {{
        let inv = 1.0 / d.y;
        let t1 = (caixa.y - p.y) * inv;
        let t2 = (caixa.w - p.y) * inv;
        tmin = max(tmin, min(t1, t2));
        tmax = min(tmax, max(t1, t2));
    }}
    return tmax >= tmin;
}}

@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {{
    chronos_carregar_parametros();
    var uv = vec2<f32>(0.0);
@if(VERTEX_UVS_A) {{
    uv = in.uv;
}}
    let flags = u32(chronos_dados.info.w + 0.5);
    let tem_normal = (flags & 1u) != 0u;
    let receber_luz = (flags & 2u) != 0u;
    let tem_luzes = (flags & 4u) != 0u;
    let tem_tex = (flags & 8u) != 0u;

    var cor_tex = vec4<f32>(1.0);
    if tem_tex {{
        cor_tex = textureSample(chronos_tex_2d, chronos_samp_2d, uv);
    }}
    var cor_v = vec4<f32>(1.0);
@if(VERTEX_COLORS) {{
    cor_v = in.color;
}}
    var cor_base = cor_tex * chronos_dados.cor * cor_v;
    var emissao = vec3<f32>(0.0);
    var normal_2d = vec3<f32>(0.0, 0.0, 1.0);
    if tem_normal {{
        let n_amostra = textureSample(chronos_norm_2d, chronos_samp_norm_2d, uv).xyz * 2.0 - 1.0;
        let f_n = chronos_dados.info.z;
        normal_2d = normalize(vec3<f32>(n_amostra.x * f_n, n_amostra.y * f_n, max(n_amostra.z, 0.05)));
    }}

{bloco_usuario}

    if cor_base.a <= 0.004 {{
        discard;
    }}

    var rgb = cor_base.rgb;
    if receber_luz && tem_luzes {{
        var luz_total = chronos_dados.ambiente.rgb;
        let n_luzes = min(u32(chronos_dados.ambiente.w + 0.5), 16u);
        let n_ocl = min(u32(chronos_dados.extra.x + 0.5), 48u);
        let camada = chronos_dados.info.y;
        let pos_p = in.world_position.xy;

        for (var i = 0u; i < n_luzes; i = i + 1u) {{
            let cam_cfg = chronos_dados.luzes_camadas[i];
            if camada < cam_cfg.x || camada > cam_cfg.y {{
                continue;
            }}
            let lp = chronos_dados.luzes_pos[i];
            let lc = chronos_dados.luzes_cor[i];
            let ld = chronos_dados.luzes_dir[i];
            let delta = lp.xy - pos_p;
            let dist = length(delta);
            if dist >= lp.z {{
                continue;
            }}
            let razao = clamp(1.0 - dist / max(lp.z, 0.001), 0.0, 1.0);
            var aten = pow(razao, max(lc.w, 0.05));
            // Holofote 2D quando cos_ang > -1.5.
            if ld.z > -1.5 && dist > 0.001 {{
                let dir_de_luz = -delta / dist;
                let cos_a = dot(dir_de_luz, ld.xy);
                let borda = clamp((cos_a - ld.z) / max(1.0 - ld.z, 0.05), 0.0, 1.0);
                aten *= borda * borda;
            }}
            if aten <= 0.0001 {{
                continue;
            }}
            // Sombras 2D opcionais (bit 0 de ld.w).
            if ld.w > 0.5 && n_ocl > 0u {{
                var bloqueado = false;
                for (var o = 0u; o < n_ocl; o = o + 1u) {{
                    if chronos_sombra_segmento(pos_p, lp.xy, chronos_dados.oclusores[o]) {{
                        bloqueado = true;
                        break;
                    }}
                }}
                if bloqueado {{
                    aten *= clamp(cam_cfg.z * 0.25, 0.0, 0.25);
                }}
            }}
            let dir_3d = normalize(vec3<f32>(delta.x, delta.y, max(lp.w, 0.05)));
            let ndl = max(dot(normal_2d, dir_3d), 0.0);
            luz_total += lc.rgb * (aten * mix(1.0, ndl, select(0.25, 1.0, tem_normal)));
        }}
        rgb = cor_base.rgb * luz_total;
    }}

    var out: FragmentOutput;
    out.color = vec4<f32>(rgb + emissao, cor_base.a);
    return out;
}}
"#
    )
}

/// Retrato do quadro com todas as luzes 2D e oclusores 2D ativos.
#[derive(Resource, Clone)]
pub struct Cena2dAtiva {
    pub tem_luzes: bool,
    pub ambiente: Vec3,
    pub num_luzes: usize,
    pub luzes_pos: [Vec4; MAX_LUZES_2D],
    pub luzes_cor: [Vec4; MAX_LUZES_2D],
    pub luzes_dir: [Vec4; MAX_LUZES_2D],
    pub luzes_camadas: [Vec4; MAX_LUZES_2D],
    pub num_oclusores: usize,
    pub oclusores: [Vec4; MAX_OCLUSORES_2D],
    pub tempo: f32,
    pub vento: Vec4,
}

impl Default for Cena2dAtiva {
    fn default() -> Self {
        Self {
            tem_luzes: false,
            ambiente: Vec3::ZERO,
            num_luzes: 0,
            luzes_pos: [Vec4::ZERO; MAX_LUZES_2D],
            luzes_cor: [Vec4::ZERO; MAX_LUZES_2D],
            luzes_dir: [Vec4::ZERO; MAX_LUZES_2D],
            luzes_camadas: [Vec4::ZERO; MAX_LUZES_2D],
            num_oclusores: 0,
            oclusores: [Vec4::ZERO; MAX_OCLUSORES_2D],
            tempo: 0.0,
            vento: Vec4::ZERO,
        }
    }
}

impl Cena2dAtiva {
    pub fn preencher_dados(
        &self,
        cor: Vec4,
        camada: i32,
        intensidade_normal: f32,
        tem_normal: bool,
        receber_luz: bool,
        tem_tex: bool,
        pixelado: bool,
        tamanho_pixel: Vec2,
        slots: [Vec4; MAX_SLOTS_VEC4],
    ) -> Dados2d {
        let mut flags = 0u32;
        if tem_normal {
            flags |= 1;
        }
        if receber_luz {
            flags |= 2;
        }
        if self.tem_luzes {
            flags |= 4;
        }
        if tem_tex {
            flags |= 8;
        }
        Dados2d {
            cor,
            info: Vec4::new(self.tempo, camada as f32, intensidade_normal, flags as f32),
            ambiente: Vec4::new(
                self.ambiente.x,
                self.ambiente.y,
                self.ambiente.z,
                self.num_luzes as f32,
            ),
            extra: Vec4::new(
                self.num_oclusores as f32,
                if pixelado { 1.0 } else { 0.0 },
                tamanho_pixel.x,
                tamanho_pixel.y,
            ),
            vento: self.vento,
            luzes_pos: self.luzes_pos,
            luzes_cor: self.luzes_cor,
            luzes_dir: self.luzes_dir,
            luzes_camadas: self.luzes_camadas,
            oclusores: self.oclusores,
            slots,
        }
    }
}

struct EntradaCache2d {
    id: Uuid,
    codigo: String,
    bom: bool,
    layout: LayoutDeParametros,
}

pub struct Shader2dCarregado {
    pub id: Uuid,
    pub layout: LayoutDeParametros,
}

/// Cache de shaders WGSL 2D (`fn superficie_2d`) compilados no mundo principal.
#[derive(Resource, Default)]
pub struct Shaders2d(HashMap<String, EntradaCache2d>);

impl Shaders2d {
    pub fn carregar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        shaders: &mut Assets<Shader>,
    ) -> Option<Shader2dCarregado> {
        if arquivo.is_empty() {
            return Some(Shader2dCarregado {
                id: ID_SHADER_2D_PADRAO,
                layout: LayoutDeParametros::default(),
            });
        }
        let codigo = match crate::arquivos::ler_texto(&raiz.join(arquivo)) {
            Ok(c) => c,
            Err(erro) => {
                error!("{arquivo}: {erro}");
                return self
                    .0
                    .get(arquivo)
                    .filter(|e| e.bom)
                    .map(|e| Shader2dCarregado {
                        id: e.id,
                        layout: e.layout.clone(),
                    });
            }
        };
        if let Some(e) = self.0.get(arquivo)
            && e.codigo == codigo
        {
            return e.bom.then(|| Shader2dCarregado {
                id: e.id,
                layout: e.layout.clone(),
            });
        }
        let mut h = DefaultHasher::new();
        (raiz, arquivo).hash(&mut h);
        let hash = h.finish();
        let id = Uuid::from_u128(0xC4_80_24_u128 << 64 | u128::from(hash));
        let anterior = self
            .0
            .get(arquivo)
            .filter(|e| e.bom)
            .map(|e| e.layout.clone());
        match shader::conferir(&codigo).and_then(|()| shader::analisar(&codigo)) {
            Ok(info) if info.eh_2d => {
                let wesl = montar_shader_2d(Some((&codigo, &info.layout)));
                let modulo = format!("chronos/shader2d_{hash:016x}.wesl");
                if let Err(erro) = shaders.insert(id, Shader::from_wesl(wesl, modulo)) {
                    error!("{arquivo}: {erro}");
                    return anterior.map(|layout| Shader2dCarregado { id, layout });
                }
                self.0.insert(
                    arquivo.to_string(),
                    EntradaCache2d {
                        id,
                        codigo,
                        bom: true,
                        layout: info.layout.clone(),
                    },
                );
                Some(Shader2dCarregado {
                    id,
                    layout: info.layout,
                })
            }
            Ok(_) => {
                error!(
                    "{arquivo}: shader 2D precisa definir `fn superficie_2d(e: Entrada2d, s: Superficie2d) -> Superficie2d`"
                );
                anterior.map(|layout| Shader2dCarregado { id, layout })
            }
            Err(erro) => {
                error!("{arquivo}: {erro}");
                let (bom, layout) = match anterior {
                    Some(l) => (true, l),
                    None => (false, LayoutDeParametros::default()),
                };
                self.0.insert(
                    arquivo.to_string(),
                    EntradaCache2d {
                        id,
                        codigo,
                        bom,
                        layout: layout.clone(),
                    },
                );
                bom.then_some(Shader2dCarregado { id, layout })
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn coletar_cena_2d(
    mut cena_2d: ResMut<Cena2dAtiva>,
    tempo: Option<Res<Time>>,
    jogo: Option<Res<Jogo>>,
    vento: Option<Res<VentoAtivo>>,
    projeto: Res<Projeto>,
    mapas: Option<Res<Mapas>>,
    mapas_play: Option<Res<MapasNoPlay>>,
    objetos: Query<
        (
            Entity,
            &Tipo,
            &Transform,
            Option<&GlobalTransform>,
            Option<&Visual>,
        ),
        With<NaCena>,
    >,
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
    cena_2d.tempo = *relogio;
    cena_2d.vento = vento.as_deref().map_or(Vec4::ZERO, VentoAtivo::uniform);
    cena_2d.tem_luzes = false;
    cena_2d.ambiente = Vec3::ZERO;
    cena_2d.num_luzes = 0;
    cena_2d.num_oclusores = 0;

    let mut tem_ambiente_explicito = false;
    let mut alguma_sombra = false;

    for (_, _, tr, gt, vis) in &objetos {
        let Some(luz) = vis
            .and_then(|v| v.luz_2d.as_ref())
            .filter(|l| l.ligada && l.intensidade > 0.0)
        else {
            continue;
        };
        cena_2d.tem_luzes = true;
        let c = Color::srgb_u8(luz.cor.0, luz.cor.1, luz.cor.2).to_linear();
        let cor_lin = Vec3::new(c.red, c.green, c.blue) * luz.intensidade;
        if luz.tipo == TipoLuz2d::Ambiente {
            cena_2d.ambiente += cor_lin;
            tem_ambiente_explicito = true;
            continue;
        }
        if cena_2d.num_luzes >= MAX_LUZES_2D {
            continue;
        }
        let (_, rot, pos) = gt.map_or((tr.scale, tr.rotation, tr.translation), |g| {
            g.to_scale_rotation_translation()
        });
        let idx = cena_2d.num_luzes;
        cena_2d.num_luzes += 1;
        cena_2d.luzes_pos[idx] =
            Vec4::new(pos.x, pos.y, luz.alcance.max(0.05), luz.altura_z.max(0.05));
        cena_2d.luzes_cor[idx] =
            Vec4::new(cor_lin.x, cor_lin.y, cor_lin.z, luz.suavidade.max(0.05));
        let (dir_2d, cos_ang) = if luz.tipo == TipoLuz2d::Holofote {
            let d = (rot * Vec3::X).truncate().normalize_or_zero();
            let d = if d.length_squared() < 1e-4 {
                Vec2::X
            } else {
                d
            };
            (d, (luz.angulo.clamp(1.0, 180.0) * 0.5).to_radians().cos())
        } else {
            (Vec2::X, -2.0)
        };
        let sombra_flag = if luz.projetar_sombras {
            alguma_sombra = true;
            1.0
        } else {
            0.0
        };
        cena_2d.luzes_dir[idx] = Vec4::new(dir_2d.x, dir_2d.y, cos_ang, sombra_flag);
        cena_2d.luzes_camadas[idx] = Vec4::new(
            luz.camada_min as f32,
            luz.camada_max as f32,
            luz.suavidade_sombra.clamp(0.0, 1.0),
            0.0,
        );
    }

    if cena_2d.tem_luzes && !tem_ambiente_explicito {
        // Ambiente mínimo suave quando há luzes 2D sem Luz2d::Ambiente explícita.
        cena_2d.ambiente = Vec3::splat(0.14);
    }

    if !alguma_sombra {
        return;
    }

    // Coleta oclusores 2D apenas quando pelo menos uma luz 2D projeta sombras.
    let rodando = jogo.as_deref().is_some_and(Jogo::rodando);
    for (ent, tipo, tr, gt, vis) in &objetos {
        if cena_2d.num_oclusores >= MAX_OCLUSORES_2D {
            break;
        }
        let Some(ef) = vis.and_then(|v| v.efeito_2d.as_ref()) else {
            continue;
        };
        let (esc, _, pos) = gt.map_or((tr.scale, tr.rotation, tr.translation), |g| {
            g.to_scale_rotation_translation()
        });
        if ef.oclusor_2d {
            let (l, a) = match *tipo {
                Tipo::Sprite { tamanho, .. } => (tamanho.0 * esc.x.abs(), tamanho.1 * esc.y.abs()),
                Tipo::Caixa { tamanho, .. } => (tamanho.0 * esc.x.abs(), tamanho.1 * esc.y.abs()),
                _ => (esc.x.abs(), esc.y.abs()),
            };
            let idx = cena_2d.num_oclusores;
            cena_2d.num_oclusores += 1;
            cena_2d.oclusores[idx] = Vec4::new(
                pos.x - l * 0.5,
                pos.y - a * 0.5,
                pos.x + l * 0.5,
                pos.y + a * 0.5,
            );
        }
        if ef.sombras_dos_blocos
            && let Tipo::MapaDeBlocos { arquivo, .. } = tipo
        {
            let do_play = rodando
                .then(|| mapas_play.as_deref()?.alterados.get(&ent).map(|(m, _)| m))
                .flatten();
            let do_disco = mapas
                .as_deref()
                .and_then(|ms| ms.obter(&projeto.raiz, arquivo));
            let mapa_ref = do_play.or_else(|| do_disco.as_ref().map(|(m, _)| m.as_ref()));
            if let Some(mapa) = mapa_ref {
                for (centro, tam) in mapa.retangulos_solidos() {
                    if cena_2d.num_oclusores >= MAX_OCLUSORES_2D {
                        break;
                    }
                    let cx = pos.x + centro.x * esc.x;
                    let cy = pos.y + centro.y * esc.y;
                    let mx = tam.x * esc.x.abs() * 0.5;
                    let my = tam.y * esc.y.abs() * 0.5;
                    let idx = cena_2d.num_oclusores;
                    cena_2d.num_oclusores += 1;
                    cena_2d.oclusores[idx] = Vec4::new(cx - mx, cy - my, cx + mx, cy + my);
                }
            }
        }
    }
}

#[derive(Component)]
struct EstadoMat2d {
    handle: Handle<Material2dChronos>,
    chave_shader: String,
    chave_normal: String,
    chave_aux: [Option<String>; 2],
    versao_mat: u32,
    shader_id: Uuid,
    layout: LayoutDeParametros,
}

#[derive(SystemParam)]
struct Recursos2d<'w> {
    cena_2d: Res<'w, Cena2dAtiva>,
    projeto: Res<'w, Projeto>,
    jogo: Option<Res<'w, Jogo>>,
    mundo: Option<Res<'w, Mundo>>,
    versao: Option<Res<'w, VersaoDosMateriais>>,
    shaders_2d: ResMut<'w, Shaders2d>,
    shaders: Option<ResMut<'w, Assets<Shader>>>,
    materiais_std: Option<Res<'w, Assets<StandardMaterial>>>,
    materiais_2d: Option<ResMut<'w, Assets<Material2dChronos>>>,
    imagens: Option<ResMut<'w, Assets<Image>>>,
    texturas: Option<ResMut<'w, Texturas>>,
}

fn sincronizar_materiais_2d(
    mut commands: Commands,
    mut rec: Recursos2d,
    objetos: Query<
        (
            Entity,
            Option<&FilhoDoSprite>,
            Option<&FilhoDoMapa>,
            Option<&Visual>,
        ),
        With<NaCena>,
    >,
    mut estados: Query<&mut EstadoMat2d>,
) {
    let (Some(materiais_std), Some(materiais_2d)) = (
        rec.materiais_std.as_deref(),
        rec.materiais_2d.as_deref_mut(),
    ) else {
        return;
    };
    let versao_mat = rec.versao.as_deref().map_or(0, |v| v.0);
    let rodando = rec.jogo.as_deref().is_some_and(Jogo::rodando);
    let padrao_ef = Efeito2d::default();

    for (ent, filho_sp, filho_mp, vis) in &objetos {
        let (filho_ent, mat_base, camada, pixelado) = if let Some(f) = filho_sp {
            (f.entity, &f.material_base, f.camada, f.pixelado)
        } else if let Some(f) = filho_mp {
            (f.entity, &f.material_base, f.camada, f.pixelado)
        } else {
            continue;
        };

        let ef = vis.and_then(|v| v.efeito_2d.as_ref()).unwrap_or(&padrao_ef);
        let precisa = ef.precisa_pipeline_2d(rec.cena_2d.tem_luzes);

        if !precisa {
            if estados.get(filho_ent).is_ok() {
                commands
                    .entity(filho_ent)
                    .remove::<(MeshMaterial3d<Material2dChronos>, EstadoMat2d)>()
                    .insert(MeshMaterial3d(mat_base.clone()));
            }
            continue;
        }

        let Some(std_mat) = materiais_std.get(mat_base) else {
            continue;
        };
        let cor_lin = std_mat.base_color.to_linear();
        let cor_vec = Vec4::new(cor_lin.red, cor_lin.green, cor_lin.blue, cor_lin.alpha);
        let tex_base = std_mat.base_color_texture.clone();
        let tem_tex = tex_base.is_some();
        let tamanho_pixel = tex_base
            .as_ref()
            .and_then(|h| rec.imagens.as_deref()?.get(h))
            .map(|img| {
                let s = img.size();
                Vec2::new(1.0 / s.x.max(1) as f32, 1.0 / s.y.max(1) as f32)
            })
            .unwrap_or(Vec2::splat(1.0 / 64.0));

        let amostragem = Amostragem {
            modo: if pixelado {
                ModoDeFiltragem::Pixelado
            } else {
                ModoDeFiltragem::Padrao
            },
            ..default()
        };

        let mapa_rhai = rodando
            .then(|| rec.mundo.as_deref()?.estados.get(&ent))
            .flatten()
            .and_then(|e| e.variaveis.get("__parametros__"))
            .and_then(|v| v.clone().try_cast::<rhai::Map>());

        if let Ok(mut st) = estados.get_mut(filho_ent) {
            let recarregar_shader = st.chave_shader != ef.shader || st.versao_mat != versao_mat;
            if recarregar_shader {
                if let Some(shaders) = rec.shaders.as_deref_mut()
                    && let Some(carregado) =
                        rec.shaders_2d
                            .carregar(&rec.projeto.raiz, &ef.shader, shaders)
                {
                    st.shader_id = carregado.id;
                    st.layout = carregado.layout;
                } else if ef.shader.is_empty() {
                    st.shader_id = ID_SHADER_2D_PADRAO;
                    st.layout = LayoutDeParametros::default();
                }
                st.chave_shader = ef.shader.clone();
            }

            let (slots, tex_aux) = st.layout.empacotar(
                &ef.parametros_nomeados,
                vis.map(|v| &v.parametros_material),
                mapa_rhai.as_ref(),
            );
            let recarregar_normal = st.chave_normal != ef.normal_map || st.versao_mat != versao_mat;
            let recarregar_aux = st.chave_aux[0] != tex_aux[0]
                || st.chave_aux[1] != tex_aux[1]
                || st.versao_mat != versao_mat;
            st.versao_mat = versao_mat;

            if let Some(mut mat) = materiais_2d.get_mut(&st.handle) {
                mat.base.alpha_mode = std_mat.alpha_mode;
                mat.extension.shader = st.shader_id;
                mat.extension.textura = tex_base;
                if recarregar_normal {
                    mat.extension.normal = (!ef.normal_map.is_empty())
                        .then(|| {
                            let (Some(texs), Some(imgs)) =
                                (rec.texturas.as_deref_mut(), rec.imagens.as_deref_mut())
                            else {
                                return None;
                            };
                            texs.carregar_com(
                                &rec.projeto.raiz,
                                &ef.normal_map,
                                false,
                                &amostragem,
                                imgs,
                            )
                        })
                        .flatten();
                    st.chave_normal = ef.normal_map.clone();
                }
                if recarregar_aux {
                    let carregar_aux =
                        |arq: &Option<String>,
                         texs: &mut Option<ResMut<Texturas>>,
                         imgs: &mut Option<ResMut<Assets<Image>>>| {
                            let nome = arq.as_deref()?;
                            let (Some(t), Some(i)) = (texs.as_deref_mut(), imgs.as_deref_mut())
                            else {
                                return None;
                            };
                            t.carregar_com(&rec.projeto.raiz, nome, true, &amostragem, i)
                        };
                    mat.extension.aux_1 =
                        carregar_aux(&tex_aux[0], &mut rec.texturas, &mut rec.imagens);
                    mat.extension.aux_2 =
                        carregar_aux(&tex_aux[1], &mut rec.texturas, &mut rec.imagens);
                    st.chave_aux = [tex_aux[0].clone(), tex_aux[1].clone()];
                }
                let tem_normal = mat.extension.normal.is_some();
                mat.extension.dados = rec.cena_2d.preencher_dados(
                    cor_vec,
                    camada,
                    ef.intensidade_normal,
                    tem_normal,
                    ef.receber_luz_2d,
                    tem_tex,
                    pixelado,
                    tamanho_pixel,
                    slots,
                );
            }
        } else {
            let (shader_id, layout) = if let Some(shaders) = rec.shaders.as_deref_mut()
                && let Some(carregado) =
                    rec.shaders_2d
                        .carregar(&rec.projeto.raiz, &ef.shader, shaders)
            {
                (carregado.id, carregado.layout)
            } else {
                (ID_SHADER_2D_PADRAO, LayoutDeParametros::default())
            };
            let (slots, tex_aux) = layout.empacotar(
                &ef.parametros_nomeados,
                vis.map(|v| &v.parametros_material),
                mapa_rhai.as_ref(),
            );
            let normal = (!ef.normal_map.is_empty())
                .then(|| {
                    let (Some(texs), Some(imgs)) =
                        (rec.texturas.as_deref_mut(), rec.imagens.as_deref_mut())
                    else {
                        return None;
                    };
                    texs.carregar_com(&rec.projeto.raiz, &ef.normal_map, false, &amostragem, imgs)
                })
                .flatten();
            let carregar_aux =
                |arq: &Option<String>,
                 texs: &mut Option<ResMut<Texturas>>,
                 imgs: &mut Option<ResMut<Assets<Image>>>| {
                    let nome = arq.as_deref()?;
                    let (Some(t), Some(i)) = (texs.as_deref_mut(), imgs.as_deref_mut()) else {
                        return None;
                    };
                    t.carregar_com(&rec.projeto.raiz, nome, true, &amostragem, i)
                };
            let aux_1 = carregar_aux(&tex_aux[0], &mut rec.texturas, &mut rec.imagens);
            let aux_2 = carregar_aux(&tex_aux[1], &mut rec.texturas, &mut rec.imagens);
            let dados = rec.cena_2d.preencher_dados(
                cor_vec,
                camada,
                ef.intensidade_normal,
                normal.is_some(),
                ef.receber_luz_2d,
                tem_tex,
                pixelado,
                tamanho_pixel,
                slots,
            );
            let handle = materiais_2d.add(ExtendedMaterial {
                base: StandardMaterial {
                    unlit: true,
                    base_color: Color::WHITE,
                    alpha_mode: std_mat.alpha_mode,
                    cull_mode: None,
                    ..default()
                },
                extension: Extensao2d {
                    dados,
                    textura: tex_base,
                    normal,
                    aux_1,
                    aux_2,
                    shader: shader_id,
                },
            });
            commands
                .entity(filho_ent)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert((
                    MeshMaterial3d(handle.clone()),
                    EstadoMat2d {
                        handle,
                        chave_shader: ef.shader.clone(),
                        chave_normal: ef.normal_map.clone(),
                        chave_aux: [tex_aux[0].clone(), tex_aux[1].clone()],
                        versao_mat,
                        shader_id,
                        layout,
                    },
                ));
        }
    }
}

pub struct Luz2dPlugin;

impl Plugin for Luz2dPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Cena2dAtiva>()
            .init_resource::<Shaders2d>()
            .add_systems(Update, (coletar_cena_2d, sincronizar_materiais_2d).chain());
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(
                ID_SHADER_2D_PADRAO,
                Shader::from_wesl(montar_shader_2d(None), "chronos/shader2d_padrao.wesl"),
            );
        }
        if app.get_sub_app(RenderApp).is_some() {
            app.add_plugins(MaterialPlugin::<Material2dChronos>::default());
        } else {
            app.init_asset::<Material2dChronos>();
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn luz_2d_e_efeito_2d_validam_e_serializam_ron() {
        let l = Luz2d::default();
        assert!(l.conferir().is_ok());
        let ron = ron::to_string(&l).unwrap();
        let lida: Luz2d = ron::from_str(&ron).unwrap();
        assert_eq!(lida, l);

        let inv = Luz2d {
            camada_min: 5,
            camada_max: 2,
            ..default()
        };
        assert!(inv.conferir().is_err());

        let ef = Efeito2d::default();
        assert!(ef.conferir().is_ok());
        assert!(!ef.precisa_pipeline_2d(false));
        assert!(ef.precisa_pipeline_2d(true));
    }
}
