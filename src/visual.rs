//! A aparência da cena: céu, luz ambiente, neblina, pós-processamento e
//! sombras. Fica no campo `visual` da câmera (e das luzes, para a sombra) e
//! vale para a câmera do jogo e a do editor.

pub mod ceu;
pub mod neblina;
pub mod pos_efeitos;
pub mod resolucao;
pub mod shader;
pub mod shader_exemplos;
pub mod shader_params;
pub mod texturas;
pub use neblina::{FormaDoVolumeDeNeblina, NeblinaPorAltura, NeblinaVolumetrica, VolumeDeNeblina};
pub use pos_efeitos::{EfeitoDePos, EtapaDePos, PilhaDePos};
pub use resolucao::{EstadoResolucaoInterna, ModoDeResolucao, ResolucaoInterna};
pub use texturas::{Amostragem, FiltroDeTextura, ModoDeFiltragem, RepeticaoDeTextura, Texturas};

use std::{collections::BTreeMap, time::SystemTime};

use bevy::{
    anti_alias::fxaa::Fxaa,
    camera::{ClearColorConfig, Hdr, ScalingMode},
    core_pipeline::prepass::{DepthPrepass, NormalPrepass},
    light::{
        CascadeShadowConfigBuilder, DirectionalLightShadowMap, FogVolume,
        GeneratedEnvironmentMapLight, PointLightShadowMap, ShadowFilteringMethod, Skybox,
        VolumetricFog, VolumetricLight,
    },
    pbr::{DistanceFog, FogFalloff, ScreenSpaceAmbientOcclusion},
    post_process::{
        bloom::{Bloom, BloomCompositeMode, BloomPrefilter},
        dof::{DepthOfField, DepthOfFieldMode},
        effect_stack::{ChromaticAberration, Vignette},
    },
    prelude::*,
    render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection, Tonemapping},
    shader::Shader,
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::{NaCena, Tipo},
    jogo::Jogo,
    projeto::Projeto,
};

/// Brilho da luz ambiente quando a intensidade é 1.
const AMBIENTE: f32 = 80.0;
/// Com a exposição padrão da câmera, mostra o céu com as cores da imagem.
const CEU: f32 = 1000.0;

/// Substituição individual de um slot de material interno de um modelo `.glb`/`.gltf`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct SubstituicaoDeMaterial {
    /// Material `.ron` do projeto (vazio mantém o material original do GLB).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// Shader `.wgsl` aplicado sobre este slot (sobrescreve o shader do material ou envolve o original).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shader: Option<String>,
    /// Sobrescrita de parâmetros nomeados para este slot.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub parametros: BTreeMap<String, shader_params::ValorDeParametro>,
    /// Sobrescrita de filtragem/amostragem para este slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amostragem: Option<Amostragem>,
}

impl SubstituicaoDeMaterial {
    pub fn vazia(&self) -> bool {
        self.material.is_none()
            && self.shader.is_none()
            && self.parametros.is_empty()
            && self.amostragem.is_none()
    }
}

#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Visual {
    /// Só na câmera: projeção ortográfica e altura visível no mundo (2D).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ortografica: Option<f32>,
    /// Só na câmera. Sem ele, o fundo cinza de sempre.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ceu: Option<Ceu>,
    /// Só na câmera: a luz que chega de todos os lados.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ambiente: Option<Ambiente>,
    /// Só na câmera.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub neblina: Option<Neblina>,
    /// Só na câmera: tratamento da imagem pronta.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pos: Option<Pos>,
    /// Só na câmera: bloom avançado (quando ausente, usa `brilho_ao_redor` do projeto).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bloom: Option<ConfigBloom>,
    /// Só na câmera: lista ordenável de shaders WGSL de pós-processamento.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub efeitos_pos: Vec<EfeitoDePos>,
    /// Só na câmera: resolução interna independente da janela e da interface.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolucao_interna: Option<ResolucaoInterna>,
    /// Só na câmera: a qualidade das sombras da cena.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualidade: Option<Qualidade>,
    /// Só em Sol, Luz pontual e Holofote.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sombra: Option<Sombra>,
    /// Só em Modelo 3D: sobrescreve a filtragem/amostragem das texturas do GLB/GLTF.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amostragem: Option<Amostragem>,
    /// Sobrescritas individuais de parâmetros de shader neste objeto (sem afetar outros objetos).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub parametros_material: BTreeMap<String, shader_params::ValorDeParametro>,
    /// Só em Modelo 3D: substituição individual por nome (ou `#indice`) dos materiais do GLB/GLTF.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub materiais_do_modelo: BTreeMap<String, SubstituicaoDeMaterial>,
    /// Controle por objeto: projetar sombras (`None` segue o material/padrão).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projetar_sombras: Option<bool>,
    /// Controle por objeto: receber sombras (`None` segue o material/padrão).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receber_sombras: Option<bool>,
    /// Controle por objeto: participa do bloom seletivo explícito (`None` segue o material).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bloom_explicito: Option<bool>,
    /// Rastro contínuo (trail) independente para objetos e ossos animados.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rastro: Option<crate::particulas::Rastro>,
    /// Volume local de neblina (caixa ou esfera, usando a posição/rotação/escala do objeto).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume_de_neblina: Option<VolumeDeNeblina>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Ceu {
    pub fundo: Fundo,
    /// 1 mostra as cores como são.
    pub brilho: f32,
    /// Graus em volta do eixo de cima.
    pub giro: f32,
    /// Quanto o céu ilumina e reflete nos objetos (0 desliga).
    pub luz: f32,
}

impl Default for Ceu {
    fn default() -> Self {
        Self {
            fundo: Fundo::default(),
            brilho: 1.0,
            giro: 0.0,
            luz: 0.0,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Fundo {
    Cor((u8, u8, u8)),
    Degrade {
        alto: (u8, u8, u8),
        horizonte: (u8, u8, u8),
        chao: (u8, u8, u8),
    },
    /// Panorama 360° (2 de largura por 1 de altura), `.png` ou `.hdr`.
    Imagem(String),
}

impl Default for Fundo {
    fn default() -> Self {
        Self::Degrade {
            alto: (70, 130, 210),
            horizonte: (190, 215, 240),
            chao: (80, 75, 70),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Ambiente {
    pub cor: (u8, u8, u8),
    /// 1 é o padrão da engine.
    pub intensidade: f32,
}

impl Default for Ambiente {
    fn default() -> Self {
        Self {
            cor: (255, 255, 255),
            intensidade: 1.0,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Neblina {
    pub cor: (u8, u8, u8),
    pub queda: QuedaDaNeblina,
    /// O brilho em volta do sol visto através dela.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cor_do_sol: Option<(u8, u8, u8)>,
    /// Foco do brilho direcional do sol na neblina (padrão 30.0).
    #[serde(skip_serializing_if = "eh_30")]
    pub expoente_do_sol: f32,
    /// Neblina exponencial por altura (névoa próxima ao chão, pântanos, criptas).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub altura: Option<NeblinaPorAltura>,
    /// Iluminação volumétrica nativa do Bevy (desligada por padrão).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volumetrica: Option<NeblinaVolumetrica>,
}

fn eh_30(v: &f32) -> bool {
    (*v - 30.0).abs() < 1e-6
}

impl Default for Neblina {
    fn default() -> Self {
        Self {
            cor: (180, 195, 210),
            queda: QuedaDaNeblina::default(),
            cor_do_sol: None,
            expoente_do_sol: 30.0,
            altura: None,
            volumetrica: None,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum QuedaDaNeblina {
    /// Começa em `inicio` e cobre tudo em `fim`, em metros da câmera.
    Linear { inicio: f32, fim: f32 },
    /// Engrossa exponencialmente com a distância.
    Densidade(f32),
    /// Queda exponencial quadrática (mais suave perto, mais densa longe).
    ExponencialQuadratica(f32),
    /// Queda atmosférica por canal RGB (extinção e dispersão).
    Atmosferica {
        extincao: (f32, f32, f32),
        dispersao: (f32, f32, f32),
    },
}

impl Default for QuedaDaNeblina {
    fn default() -> Self {
        Self::Linear {
            inicio: 10.0,
            fim: 60.0,
        }
    }
}

/// Como as cores claras são trazidas para a tela.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tom {
    #[default]
    Padrao,
    Nenhum,
    Reinhard,
    Aces,
    AgX,
    Filmico,
    Neutro,
}

impl Tom {
    pub const TODOS: [Self; 7] = [
        Self::Padrao,
        Self::Nenhum,
        Self::Reinhard,
        Self::Aces,
        Self::AgX,
        Self::Filmico,
        Self::Neutro,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Padrao => "Padrão (TonyMcMapface)",
            Self::Nenhum => "Nenhum",
            Self::Reinhard => "Reinhard",
            Self::Aces => "ACES",
            Self::AgX => "AgX",
            Self::Filmico => "Fílmico",
            Self::Neutro => "Neutro (Khronos)",
        }
    }

    fn do_bevy(self) -> Tonemapping {
        match self {
            Self::Padrao => Tonemapping::TonyMcMapface,
            Self::Nenhum => Tonemapping::None,
            Self::Reinhard => Tonemapping::Reinhard,
            Self::Aces => Tonemapping::AcesFitted,
            Self::AgX => Tonemapping::AgX,
            Self::Filmico => Tonemapping::BlenderFilmic,
            Self::Neutro => Tonemapping::KhronosPbrNeutral,
        }
    }
}

/// Suavização das bordas serrilhadas.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Suavizacao {
    #[default]
    Msaa4,
    Msaa2,
    Fxaa,
    Nenhuma,
}

impl Suavizacao {
    pub const TODAS: [Self; 4] = [Self::Msaa4, Self::Msaa2, Self::Fxaa, Self::Nenhuma];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Msaa4 => "MSAA 4x",
            Self::Msaa2 => "MSAA 2x",
            Self::Fxaa => "FXAA",
            Self::Nenhuma => "Nenhuma",
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Pos {
    pub tom: Tom,
    /// Em pontos de exposição: +1 dobra a luz.
    pub exposicao: f32,
    /// 1 é o normal; 0 é preto e branco.
    pub saturacao: f32,
    /// 1 é o normal.
    pub contraste: f32,
    /// Positivo esquenta, negativo esfria.
    pub temperatura: f32,
    /// Positivo puxa para o magenta, negativo para o verde.
    pub matiz: f32,
    /// Escurecimento das bordas, de 0 a 1.
    pub vinheta: f32,
    /// Separação de cores nas bordas, de 0 a 0.1.
    pub aberracao: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desfoque: Option<Desfoque>,
    pub suavizacao: Suavizacao,
    /// Sombreia os cantos (SSAO). Desliga o MSAA.
    pub oclusao: bool,
}

impl Default for Pos {
    fn default() -> Self {
        Self {
            tom: Tom::Padrao,
            exposicao: 0.0,
            saturacao: 1.0,
            contraste: 1.0,
            temperatura: 0.0,
            matiz: 0.0,
            vinheta: 0.0,
            aberracao: 0.0,
            desfoque: None,
            suavizacao: Suavizacao::Msaa4,
            oclusao: false,
        }
    }
}

/// Profundidade de campo: nítido a uma distância, borrado longe dela.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Desfoque {
    /// Metros até o que fica nítido.
    pub distancia: f32,
    /// Abertura em f-stops: quanto menor, mais borrado.
    pub abertura: f32,
}

impl Default for Desfoque {
    fn default() -> Self {
        Self {
            distancia: 10.0,
            abertura: 1.4,
        }
    }
}

/// Modo de composição do bloom.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModoComposicaoBloom {
    #[default]
    Conservador,
    Aditivo,
}

impl ModoComposicaoBloom {
    pub const TODOS: [Self; 2] = [Self::Conservador, Self::Aditivo];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Conservador => "Conservador de energia",
            Self::Aditivo => "Aditivo",
        }
    }
}

/// Como o bloom escolhe quais pixels brilham.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelecaoDeBloom {
    /// Qualquer pixel acima do limiar HDR produz bloom.
    #[default]
    Luminosidade,
    /// Apenas materiais, objetos e partículas marcados com `bloom_explicito` ultrapassam o limiar.
    Explicito,
}

impl SelecaoDeBloom {
    pub const TODOS: [Self; 2] = [Self::Luminosidade, Self::Explicito];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Luminosidade => "Por luminosidade (HDR)",
            Self::Explicito => "Explícito (por material/objeto)",
        }
    }
}

/// Estado global que informa a materiais e partículas se o modo de bloom explícito está ligado.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct BloomExplicitoAtivo {
    pub ativo: bool,
    pub limiar_explicito: f32,
}

/// Configurações avançadas de Bloom por câmera.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigBloom {
    pub ligado: bool,
    pub intensidade: f32,
    pub limiar: f32,
    pub suavidade_limiar: f32,
    pub dispersao: f32,
    pub curvatura_dispersao: f32,
    pub frequencia_alta: f32,
    pub qualidade_mip: u32,
    pub escala: (f32, f32),
    pub composicao: ModoComposicaoBloom,
    pub selecao: SelecaoDeBloom,
    pub so_na_camera_do_jogo: bool,
}

impl Default for ConfigBloom {
    fn default() -> Self {
        Self {
            ligado: true,
            intensidade: 0.2,
            limiar: 1.0,
            suavidade_limiar: 0.2,
            dispersao: 0.7,
            curvatura_dispersao: 0.95,
            frequencia_alta: 1.0,
            qualidade_mip: 512,
            escala: (1.0, 1.0),
            composicao: ModoComposicaoBloom::Conservador,
            selecao: SelecaoDeBloom::Luminosidade,
            so_na_camera_do_jogo: false,
        }
    }
}

/// Método de filtragem das bordas das sombras.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FiltroDeSombra {
    Duro,
    #[default]
    Suave,
    Temporal,
}

impl FiltroDeSombra {
    pub const TODOS: [Self; 3] = [Self::Duro, Self::Suave, Self::Temporal];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Duro => "Duro (Hardware 2x2)",
            Self::Suave => "Suave (Gaussiano)",
            Self::Temporal => "Temporal",
        }
    }

    pub fn do_bevy(self) -> ShadowFilteringMethod {
        match self {
            Self::Duro => ShadowFilteringMethod::Hardware2x2,
            Self::Suave => ShadowFilteringMethod::Gaussian,
            Self::Temporal => ShadowFilteringMethod::Temporal,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Qualidade {
    /// Pontos de cada mapa de sombra do Sol: potência de 2, de 512 a 8192.
    pub resolucao: u32,
    /// Falso deixa a borda da sombra dura (retrocompatível; usado se `filtro` for `None`).
    pub suave: bool,
    /// Método de filtragem explícito (`None` usa `suave`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filtro: Option<FiltroDeSombra>,
    /// Resolução dos mapas de sombra de luzes pontuais e holofotes (256..=4096).
    #[serde(skip_serializing_if = "eh_1024")]
    pub resolucao_pontual: u32,
    /// Quantidade de cascatas do Sol (1 a 4).
    #[serde(skip_serializing_if = "eh_4_u32")]
    pub cascatas: u32,
    /// Distância máxima da primeira cascata do Sol (metros).
    #[serde(skip_serializing_if = "eh_10")]
    pub primeira_cascata: f32,
    /// Sobreposição entre cascatas (0.0 a 0.9).
    #[serde(skip_serializing_if = "eh_02")]
    pub sobreposicao_cascatas: f32,
}

fn eh_1024(v: &u32) -> bool {
    *v == 1024
}

fn eh_4_u32(v: &u32) -> bool {
    *v == 4
}

fn eh_10(v: &f32) -> bool {
    (*v - 10.0).abs() < 1e-6
}

fn eh_02(v: &f32) -> bool {
    (*v - 0.2).abs() < 1e-6
}

impl Default for Qualidade {
    fn default() -> Self {
        Self {
            resolucao: 2048,
            suave: true,
            filtro: None,
            resolucao_pontual: 1024,
            cascatas: 4,
            primeira_cascata: 10.0,
            sobreposicao_cascatas: 0.2,
        }
    }
}

impl Qualidade {
    pub fn filtro_efetivo(&self) -> FiltroDeSombra {
        self.filtro.unwrap_or(if self.suave {
            FiltroDeSombra::Suave
        } else {
            FiltroDeSombra::Duro
        })
    }

    pub fn retro() -> Self {
        Self {
            resolucao: 512,
            suave: false,
            filtro: Some(FiltroDeSombra::Duro),
            resolucao_pontual: 256,
            cascatas: 2,
            primeira_cascata: 12.0,
            sobreposicao_cascatas: 0.1,
        }
    }

    pub fn alto() -> Self {
        Self {
            resolucao: 4096,
            suave: true,
            filtro: Some(FiltroDeSombra::Suave),
            resolucao_pontual: 2048,
            cascatas: 4,
            primeira_cascata: 12.0,
            sobreposicao_cascatas: 0.25,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Sombra {
    pub ligada: bool,
    /// Só no Sol: até que distância da câmera há sombra, em metros.
    pub distancia: f32,
    /// Multiplica o afastamento que evita manchas na superfície (1 é o padrão).
    pub vies: f32,
    /// Ajuste direto de depth bias; `None` usa `padrão * vies`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vies_profundidade: Option<f32>,
    /// Ajuste direto de normal bias; `None` usa `padrão * vies`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vies_normal: Option<f32>,
}

impl Default for Sombra {
    fn default() -> Self {
        Self {
            ligada: true,
            distancia: 150.0,
            vies: 1.0,
            vies_profundidade: None,
            vies_normal: None,
        }
    }
}

impl Sombra {
    pub fn depth_bias(&self, padrao: f32) -> f32 {
        self.vies_profundidade.unwrap_or(padrao * self.vies)
    }

    pub fn normal_bias(&self, padrao: f32) -> f32 {
        self.vies_normal.unwrap_or(padrao * self.vies)
    }
}

fn e_luz(tipo: &Tipo) -> bool {
    matches!(
        tipo,
        Tipo::Sol { .. } | Tipo::LuzPontual { .. } | Tipo::Holofote { .. }
    )
}

impl Visual {
    pub fn vazio(&self) -> bool {
        *self == Self::default()
    }

    /// Recusa valores fora da faixa e campos que o objeto não usa.
    pub fn conferir(&self, tipo: &Tipo) -> Result<(), String> {
        let da_camera = self.ortografica.is_some()
            || self.ceu.is_some()
            || self.ambiente.is_some()
            || self.neblina.is_some()
            || self.pos.is_some()
            || self.bloom.is_some()
            || !self.efeitos_pos.is_empty()
            || self.resolucao_interna.is_some()
            || self.qualidade.is_some();
        if da_camera && *tipo != Tipo::Camera {
            return Err(
                "ortografica, ceu, ambiente, neblina, pos, bloom, efeitos_pos, resolucao_interna e qualidade são da Camera".into(),
            );
        }
        if self.sombra.is_some() && !e_luz(tipo) {
            return Err("sombra é do Sol, da Luz pontual e do Holofote".into());
        }
        if self.amostragem.is_some() && !matches!(tipo, Tipo::Modelo { .. }) {
            return Err("amostragem no objeto é só para Modelo 3D".into());
        }
        if !self.materiais_do_modelo.is_empty() && !matches!(tipo, Tipo::Modelo { .. }) {
            return Err("materiais_do_modelo é só para Modelo 3D".into());
        }
        let dentro = |nome: &str, v: f32, minimo: f32, maximo: f32| {
            if v.is_finite() && (minimo..=maximo).contains(&v) {
                Ok(())
            } else {
                Err(format!("{nome} precisa ficar entre {minimo} e {maximo}"))
            }
        };
        if let Some(altura) = self.ortografica {
            dentro("ortografica", altura, 0.1, 10_000.0)?;
        }
        if let Some(c) = &self.ceu {
            dentro("ceu.brilho", c.brilho, 0.0, 100.0)?;
            dentro("ceu.giro", c.giro, -360.0, 360.0)?;
            dentro("ceu.luz", c.luz, 0.0, 100.0)?;
        }
        if let Some(a) = &self.ambiente {
            dentro("ambiente.intensidade", a.intensidade, 0.0, 100.0)?;
        }
        if let Some(n) = &self.neblina {
            match n.queda {
                QuedaDaNeblina::Linear { inicio, fim } => {
                    dentro("neblina.inicio", inicio, 0.0, 100_000.0)?;
                    dentro("neblina.fim", fim, inicio, 100_000.0)?;
                }
                QuedaDaNeblina::Densidade(d) => dentro("neblina.densidade", d, 0.0, 10.0)?,
                QuedaDaNeblina::ExponencialQuadratica(d) => {
                    dentro("neblina.densidade", d, 0.0, 10.0)?;
                }
                QuedaDaNeblina::Atmosferica {
                    extincao,
                    dispersao,
                } => {
                    for v in [
                        extincao.0,
                        extincao.1,
                        extincao.2,
                        dispersao.0,
                        dispersao.1,
                        dispersao.2,
                    ] {
                        dentro("neblina.atmosferica", v, 0.0, 10.0)?;
                    }
                }
            }
            dentro("neblina.expoente_do_sol", n.expoente_do_sol, 0.1, 256.0)?;
            if let Some(alt) = &n.altura {
                alt.conferir()?;
            }
            if let Some(vol) = &n.volumetrica {
                vol.conferir()?;
            }
        }
        if let Some(vol) = &self.volume_de_neblina {
            vol.conferir()?;
        }
        if let Some(p) = &self.pos {
            dentro("pos.exposicao", p.exposicao, -10.0, 10.0)?;
            dentro("pos.saturacao", p.saturacao, 0.0, 3.0)?;
            dentro("pos.contraste", p.contraste, 0.0, 3.0)?;
            dentro("pos.temperatura", p.temperatura, -1.0, 1.0)?;
            dentro("pos.matiz", p.matiz, -1.0, 1.0)?;
            dentro("pos.vinheta", p.vinheta, 0.0, 1.0)?;
            dentro("pos.aberracao", p.aberracao, 0.0, 0.1)?;
            if let Some(d) = p.desfoque {
                dentro("pos.desfoque.distancia", d.distancia, 0.1, 10_000.0)?;
                dentro("pos.desfoque.abertura", d.abertura, 0.05, 64.0)?;
            }
        }
        if let Some(b) = &self.bloom {
            dentro("bloom.intensidade", b.intensidade, 0.0, 2.0)?;
            dentro("bloom.limiar", b.limiar, 0.0, 100.0)?;
            dentro("bloom.suavidade_limiar", b.suavidade_limiar, 0.0, 1.0)?;
            dentro("bloom.dispersao", b.dispersao, 0.0, 1.0)?;
            dentro("bloom.curvatura_dispersao", b.curvatura_dispersao, 0.0, 1.0)?;
            dentro("bloom.frequencia_alta", b.frequencia_alta, 0.0, 1.0)?;
            dentro("bloom.escala.0", b.escala.0, 0.1, 4.0)?;
            dentro("bloom.escala.1", b.escala.1, 0.1, 4.0)?;
            if !(b.qualidade_mip.is_power_of_two() && (64..=2048).contains(&b.qualidade_mip)) {
                return Err("bloom.qualidade_mip precisa ser potência de 2 entre 64 e 2048".into());
            }
        }
        if let Some(r) = &self.resolucao_interna {
            r.conferir()?;
        }
        if let Some(q) = &self.qualidade {
            if !(q.resolucao.is_power_of_two() && (512..=8192).contains(&q.resolucao)) {
                return Err("qualidade.resolucao precisa ser 512, 1024, 2048, 4096 ou 8192".into());
            }
            if !(q.resolucao_pontual.is_power_of_two()
                && (256..=4096).contains(&q.resolucao_pontual))
            {
                return Err(
                    "qualidade.resolucao_pontual precisa ser potência de 2 entre 256 e 4096".into(),
                );
            }
            if !(1..=4).contains(&q.cascatas) {
                return Err("qualidade.cascatas precisa ficar entre 1 e 4".into());
            }
            dentro("qualidade.primeira_cascata", q.primeira_cascata, 1.0, 500.0)?;
            dentro(
                "qualidade.sobreposicao_cascatas",
                q.sobreposicao_cascatas,
                0.0,
                0.9,
            )?;
        }
        if let Some(s) = &self.sombra {
            dentro("sombra.distancia", s.distancia, 1.0, 10_000.0)?;
            dentro("sombra.vies", s.vies, 0.0, 20.0)?;
            if let Some(v) = s.vies_profundidade {
                dentro("sombra.vies_profundidade", v, 0.0, 10.0)?;
            }
            if let Some(v) = s.vies_normal {
                dentro("sombra.vies_normal", v, 0.0, 10.0)?;
            }
        }
        if let Some(a) = &self.amostragem {
            a.conferir()?;
        }
        if let Some(r) = &self.rastro {
            r.conferir()?;
        }
        for (slot, sub) in &self.materiais_do_modelo {
            if let Some(a) = &sub.amostragem {
                a.conferir().map_err(|e| format!("slot {slot}: {e}"))?;
            }
        }
        Ok(())
    }
}

/// O que os scripts mudaram por cima da cena durante o Play.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct VisualNoPlay {
    pub ajustes: Vec<Ajuste>,
}

/// Uma mudança pedida por script.
#[derive(Debug, Clone, PartialEq)]
pub enum Ajuste {
    Neblina(f32, f32),
    Densidade(f32),
    CorDaNeblina(u8, u8, u8),
    SemNeblina,
    Exposicao(f32),
    Saturacao(f32),
    BrilhoDoCeu(f32),
    GiroDoCeu(f32),
    Ortografica(f32),
    Bloom(f32, f32),
    AtivarEfeitoPos(String, bool),
    ParametroPos(String, String, shader_params::ValorDeParametro),
    ResolucaoEscala(f32),
    ResolucaoFixa(u32, u32),
}

impl Ajuste {
    fn aplicar(&self, v: &mut Visual) {
        // Fora da faixa é cortado, para um script não estragar a tela.
        let faixa = |v: f32, minimo: f32, maximo: f32| {
            if v.is_finite() {
                v.clamp(minimo, maximo)
            } else {
                minimo.max(0.0)
            }
        };
        match self {
            Self::Neblina(inicio, fim) => {
                let inicio = faixa(*inicio, 0.0, 100_000.0);
                v.neblina.get_or_insert_default().queda = QuedaDaNeblina::Linear {
                    inicio,
                    fim: faixa(*fim, inicio, 100_000.0),
                };
            }
            Self::Densidade(d) => {
                v.neblina.get_or_insert_default().queda =
                    QuedaDaNeblina::Densidade(faixa(*d, 0.0, 10.0));
            }
            Self::CorDaNeblina(r, g, b) => {
                v.neblina.get_or_insert_default().cor = (*r, *g, *b);
            }
            Self::SemNeblina => v.neblina = None,
            Self::Exposicao(e) => v.pos.get_or_insert_default().exposicao = faixa(*e, -10.0, 10.0),
            Self::Saturacao(s) => v.pos.get_or_insert_default().saturacao = faixa(*s, 0.0, 3.0),
            Self::BrilhoDoCeu(b) => {
                if let Some(c) = &mut v.ceu {
                    c.brilho = faixa(*b, 0.0, 100.0);
                }
            }
            Self::GiroDoCeu(g) => {
                if let Some(c) = &mut v.ceu {
                    c.giro = faixa(*g, -360.0, 360.0);
                }
            }
            Self::Ortografica(altura) => {
                v.ortografica = Some(faixa(*altura, 0.1, 10_000.0));
            }
            Self::Bloom(intensidade, limiar) => {
                let b = v.bloom.get_or_insert_default();
                b.intensidade = faixa(*intensidade, 0.0, 2.0);
                b.limiar = faixa(*limiar, 0.0, 100.0);
                b.ligado = b.intensidade > 0.0;
            }
            Self::AtivarEfeitoPos(alvo, ativo) => {
                for (idx, ef) in v.efeitos_pos.iter_mut().enumerate() {
                    if ef.arquivo == *alvo || ef.arquivo.ends_with(alvo) || idx.to_string() == *alvo
                    {
                        ef.ativo = *ativo;
                    }
                }
            }
            Self::ParametroPos(alvo, nome, valor) => {
                for (idx, ef) in v.efeitos_pos.iter_mut().enumerate() {
                    if ef.arquivo == *alvo || ef.arquivo.ends_with(alvo) || idx.to_string() == *alvo
                    {
                        ef.parametros_nomeados.insert(nome.clone(), valor.clone());
                    }
                }
            }
            Self::ResolucaoEscala(f) => {
                let r = v.resolucao_interna.get_or_insert_default();
                let f = faixa(*f, 0.0, 2.0);
                if f <= 0.0 || (f - 1.0).abs() < 1e-4 {
                    r.modo = ModoDeResolucao::Nativa;
                } else {
                    r.modo = ModoDeResolucao::Escala(f.clamp(0.1, 2.0));
                }
            }
            Self::ResolucaoFixa(l, a) => {
                let r = v.resolucao_interna.get_or_insert_default();
                if *l == 0 || *a == 0 {
                    r.modo = ModoDeResolucao::Nativa;
                } else {
                    r.modo = ModoDeResolucao::Fixa {
                        largura: (*l).clamp(64, 4096),
                        altura: (*a).clamp(64, 4096),
                    };
                }
            }
        }
    }
}

fn cor((r, g, b): (u8, u8, u8)) -> Color {
    Color::srgb_u8(r, g, b)
}

/// O que está aplicado nas câmeras.
#[derive(Default)]
struct Aplicado {
    visual: Option<Visual>,
    /// O fundo, a data do arquivo dele e o cubo pronto.
    ceu: Option<(Fundo, Option<SystemTime>, Handle<Image>)>,
}

fn data_do_fundo(fundo: &Fundo, projeto: &Projeto) -> Option<SystemTime> {
    let Fundo::Imagem(arquivo) = fundo else {
        return None;
    };
    std::fs::metadata(projeto.raiz.join(arquivo))
        .and_then(|m| m.modified())
        .ok()
}

/// Projeção ortográfica usada em câmeras 2D (altura visível constante, sem distorcer).
pub fn projecao_ortografica(altura: f32) -> Projection {
    Projection::Orthographic(OrthographicProjection {
        near: -1000.0,
        far: 1000.0,
        scaling_mode: ScalingMode::FixedVertical {
            viewport_height: altura.max(0.1),
        },
        ..OrthographicProjection::default_3d()
    })
}

#[derive(bevy::ecs::system::SystemParam)]
struct EstadoCameras<'w, 's> {
    da_cena: Query<
        'w,
        's,
        (
            Entity,
            &'static Tipo,
            &'static Transform,
            Option<&'static GlobalTransform>,
            Option<&'static Visual>,
        ),
        With<NaCena>,
    >,
    cameras: Query<'w, 's, (Entity, Has<NaCena>), With<Camera3d>>,
    novas: Query<'w, 's, (), Added<Camera3d>>,
    todas: Query<'w, 's, &'static mut Camera, With<Camera3d>>,
    jogo: Option<Res<'w, Jogo>>,
    no_play: ResMut<'w, VisualNoPlay>,
    projeto: Res<'w, Projeto>,
    config: Option<Res<'w, crate::config::ConfigDoProjeto>>,
    imagens: ResMut<'w, Assets<Image>>,
    texturas: Option<ResMut<'w, Texturas>>,
    shaders: Option<ResMut<'w, Assets<Shader>>>,
    shaders_pos: Option<ResMut<'w, pos_efeitos::ShadersDePos>>,
    tempo: Option<Res<'w, Time>>,
    mapa_de_sombra: ResMut<'w, DirectionalLightShadowMap>,
    mapa_pontual: Option<ResMut<'w, PointLightShadowMap>>,
    bloom_explicito: Option<ResMut<'w, BloomExplicitoAtivo>>,
    arquivos: Res<'w, crate::cena::VersaoDosMateriais>,
}

/// Leva o `visual` da câmera da cena para todas as câmeras 3D.
fn aplicar_nas_cameras(
    mut commands: Commands,
    estado: EstadoCameras,
    mut aplicado: Local<Aplicado>,
    mut ultimo_brilho_proj: Local<Option<f32>>,
) {
    let EstadoCameras {
        da_cena,
        cameras,
        novas,
        mut todas,
        jogo,
        mut no_play,
        projeto,
        config,
        mut imagens,
        mut texturas,
        mut shaders,
        mut shaders_pos,
        tempo,
        mut mapa_de_sombra,
        mut mapa_pontual,
        mut bloom_explicito,
        arquivos,
    } = estado;
    if !jogo.is_some_and(|j| j.rodando()) && !no_play.ajustes.is_empty() {
        no_play.ajustes.clear();
    }
    let mut querido = da_cena
        .iter()
        .find(|(_, tipo, ..)| **tipo == Tipo::Camera)
        .and_then(|(_, _, _, _, v)| v.cloned())
        .unwrap_or_default();
    querido.sombra = None;
    querido.amostragem = None;
    querido.rastro = None;
    querido.volume_de_neblina = None;
    for ajuste in &no_play.ajustes {
        ajuste.aplicar(&mut querido);
    }
    let brilho_proj = config
        .as_deref()
        .map_or(0.0, |c| c.brilho_ao_redor.clamp(0.0, 1.0));
    let mudou_brilho_proj = *ultimo_brilho_proj != Some(brilho_proj);
    let tem_efeitos_pos = querido
        .efeitos_pos
        .iter()
        .any(|e| e.ativo && !e.arquivo.is_empty());
    let tem_neblina_altura = querido
        .neblina
        .as_ref()
        .and_then(|n| n.altura.as_ref())
        .is_some_and(|a| a.ligada && a.densidade > 0.0);
    let volumetrica_cfg = querido
        .neblina
        .as_ref()
        .and_then(|n| n.volumetrica.as_ref())
        .filter(|v| v.ligada)
        .cloned();
    // Coleta volumes locais de neblina e direção do Sol.
    let mut sol_dir = Vec3::new(0.4, 0.8, 0.4).normalize();
    let mut volumes_gpu = Vec::new();
    for (ent_obj, tipo_obj, tr_obj, gt_obj, vis_obj) in &da_cena {
        if matches!(tipo_obj, Tipo::Sol { .. }) {
            let rot = gt_obj.map_or(tr_obj.rotation, |g| g.to_scale_rotation_translation().1);
            // A luz direcional aponta para -Z local; direção PARA o Sol é +Z.
            sol_dir = (rot * Vec3::Z).normalize_or_zero();
        }
        if let Some(vol) = vis_obj.and_then(|v| v.volume_de_neblina.as_ref()) {
            if vol.ativo && volumes_gpu.len() < neblina::MAX_VOLUMES_NEBLINA {
                let mat = gt_obj.map_or_else(|| tr_obj.to_matrix(), |g| g.to_matrix());
                let c = cor(vol.cor).to_linear();
                volumes_gpu.push(neblina::VolumeGpu {
                    inv_mundo: mat.inverse(),
                    cor_densidade: Vec4::new(c.red, c.green, c.blue, vol.densidade),
                    ajuste: Vec4::new(
                        if vol.forma == FormaDoVolumeDeNeblina::Esfera {
                            1.0
                        } else {
                            0.0
                        },
                        vol.borda_suave,
                        vol.ruido_escala,
                        vol.ruido_intensidade,
                    ),
                    velocidade: Vec4::new(
                        vol.velocidade.0,
                        vol.velocidade.1,
                        vol.velocidade.2,
                        0.0,
                    ),
                });
            }
            if volumetrica_cfg.is_some() && vol.ativo {
                commands.entity(ent_obj).insert(FogVolume {
                    fog_color: cor(vol.cor),
                    density_factor: vol.densidade,
                    absorption: vol.absorcao,
                    scattering: vol.dispersao,
                    scattering_asymmetry: vol.assimetria,
                    ..default()
                });
            } else {
                commands.entity(ent_obj).remove::<FogVolume>();
            }
        }
    }
    let tem_neblina_avancada = tem_neblina_altura || !volumes_gpu.is_empty();
    // Um arquivo mudado pode ser o do céu ou de um shader de pós-processamento.
    let reler = arquivos.is_changed()
        && aplicado
            .ceu
            .as_ref()
            .is_some_and(|(f, data, _)| *data != data_do_fundo(f, &projeto));
    let mudou = reler
        || arquivos.is_changed()
        || mudou_brilho_proj
        || aplicado.visual.as_ref() != Some(&querido);
    // Se há efeitos de pós-processamento ou neblina avançada ativos, atualiza o tempo/volumes todo quadro.
    if !mudou && novas.is_empty() && !tem_efeitos_pos && !tem_neblina_avancada {
        return;
    }
    *ultimo_brilho_proj = Some(brilho_proj);
    let tempo_atual = tempo.as_deref().map_or(0.0, Time::elapsed_secs);

    // Monta a pilha de pós-processamento WGSL.
    let mut pilha_pos = PilhaDePos {
        efeitos: Vec::new(),
        tempo: tempo_atual,
    };
    if tem_efeitos_pos
        && let (Some(sp), Some(shs)) = (shaders_pos.as_deref_mut(), shaders.as_deref_mut())
    {
        for ef in &querido.efeitos_pos {
            if !ef.ativo || ef.arquivo.is_empty() {
                continue;
            }
            if let Some(carregado) = sp.carregar(&projeto.raiz, &ef.arquivo, shs) {
                let (slots, texs_nomes) =
                    carregado
                        .layout
                        .empacotar(&ef.parametros_nomeados, None, None);
                let mut aux: [Option<Handle<Image>>; 4] = Default::default();
                if let Some(tx) = texturas.as_deref_mut() {
                    for (i, nome_tex) in texs_nomes.iter().enumerate() {
                        if let Some(arq) = nome_tex {
                            aux[i] = tx.carregar(&projeto.raiz, arq, true, &mut imagens);
                        }
                    }
                }
                pilha_pos.efeitos.push(pos_efeitos::EfeitoPronto {
                    shader: carregado.id,
                    etapa: ef.etapa,
                    parametros: Vec4::new(
                        ef.parametros.0,
                        ef.parametros.1,
                        ef.parametros.2,
                        ef.parametros.3,
                    ),
                    slots,
                    aux,
                    usa_profundidade: carregado.usa_profundidade,
                    usa_normal: carregado.usa_normal,
                });
            }
        }
    }

    let neb_avancada_comp = tem_neblina_avancada.then(|| neblina::NeblinaAvancadaAtiva {
        altura: querido.neblina.as_ref().and_then(|n| n.altura.clone()),
        sol_dir,
        tempo: tempo_atual,
        volumes: volumes_gpu,
    });

    if !mudou && novas.is_empty() {
        // Apenas atualiza componentes com tempo/volumes dinâmicos quando nada mais mudou.
        for (entidade, _) in &cameras {
            let mut alvo = commands.entity(entidade);
            if !pilha_pos.efeitos.is_empty() {
                alvo.insert(pilha_pos.clone());
            }
            if let Some(na) = &neb_avancada_comp {
                alvo.insert(na.clone());
            }
        }
        return;
    }
    aplicado.visual = Some(querido.clone());

    let fundo = querido.ceu.as_ref().map(|c| &c.fundo);
    match fundo {
        None => aplicado.ceu = None,
        Some(fundo) if reler || aplicado.ceu.as_ref().is_none_or(|(f, ..)| f != fundo) => {
            aplicado.ceu = match ceu::cubo(fundo, &projeto) {
                Ok(imagem) => Some((
                    fundo.clone(),
                    data_do_fundo(fundo, &projeto),
                    imagens.add(imagem),
                )),
                Err(erro) => {
                    error!("céu: {erro}");
                    None
                }
            };
        }
        Some(_) => {}
    }

    let qualidade = querido.qualidade.clone().unwrap_or_default();
    let resolucao = qualidade.resolucao.clamp(512, 8192) as usize;
    if mapa_de_sombra.size != resolucao {
        mapa_de_sombra.size = resolucao;
    }
    let res_pontual = qualidade.resolucao_pontual.clamp(256, 4096) as usize;
    if let Some(mp) = mapa_pontual.as_deref_mut()
        && mp.size != res_pontual
    {
        mp.size = res_pontual;
    }
    // Atualiza cascatas de sombra e luz volumétrica no Sol da cena.
    for (ent_sol, tipo_sol, _, _, vis_sol) in &da_cena {
        if matches!(tipo_sol, Tipo::Sol { .. }) {
            let distancia = vis_sol
                .and_then(|v| v.sombra.as_ref())
                .map_or(Sombra::default().distancia, |s| s.distancia);
            let cascatas = qualidade.cascatas.clamp(1, 4) as usize;
            let primeira = qualidade.primeira_cascata.clamp(1.0, distancia.max(2.0));
            let cascata_cfg = CascadeShadowConfigBuilder {
                num_cascades: cascatas,
                first_cascade_far_bound: primeira,
                maximum_distance: distancia.max(primeira + 1.0),
                overlap_proportion: qualidade.sobreposicao_cascatas.clamp(0.0, 0.9),
                ..default()
            }
            .build();
            let mut ent = commands.entity(ent_sol);
            ent.insert(cascata_cfg);
            if volumetrica_cfg.is_some() {
                ent.insert(VolumetricLight);
            } else {
                ent.remove::<VolumetricLight>();
            }
        }
    }

    // Resolve configuração efetiva de Bloom (Visual::bloom ou fallback ConfigDoProjeto::brilho_ao_redor).
    let bloom_cfg: Option<ConfigBloom> = match &querido.bloom {
        Some(b) => Some(b.clone()),
        None if brilho_proj > 0.0 => Some(ConfigBloom {
            ligado: true,
            intensidade: brilho_proj,
            limiar: 0.0,
            suavidade_limiar: 0.0,
            ..ConfigBloom::default()
        }),
        None => None,
    };
    let modo_explicito = bloom_cfg
        .as_ref()
        .is_some_and(|b| b.ligado && b.intensidade > 0.0 && b.selecao == SelecaoDeBloom::Explicito);
    if let Some(be) = bloom_explicito.as_deref_mut() {
        let limiar_exp = bloom_cfg
            .as_ref()
            .map_or(10.0, |b| 10.0 + b.limiar.max(0.0));
        if be.ativo != modo_explicito || (be.limiar_explicito - limiar_exp).abs() > 1e-4 {
            be.ativo = modo_explicito;
            be.limiar_explicito = limiar_exp;
        }
    }

    let pos = querido.pos.clone().unwrap_or_default();
    let precisa_prepass = pos.oclusao
        || tem_neblina_avancada
        || pilha_pos.precisa_profundidade()
        || pilha_pos.precisa_normal();
    let cor_solida_orto = querido.ortografica.is_some() && matches!(fundo, Some(Fundo::Cor(_)));
    for (entidade, e_da_cena) in &cameras {
        if let Ok(mut camera) = todas.get_mut(entidade) {
            camera.clear_color = match fundo {
                Some(Fundo::Cor(c)) => ClearColorConfig::Custom(cor(*c)),
                _ => ClearColorConfig::Default,
            };
        }
        let mut alvo = commands.entity(entidade);
        if e_da_cena {
            match querido.ortografica {
                Some(altura) => alvo.insert(projecao_ortografica(altura)),
                None => alvo.insert(Projection::Perspective(PerspectiveProjection::default())),
            };
        }
        match (&querido.ceu, &aplicado.ceu) {
            (Some(c), Some((.., imagem))) if !cor_solida_orto => {
                let rotacao = Quat::from_rotation_y(c.giro.to_radians());
                alvo.insert(Skybox {
                    image: Some(imagem.clone()),
                    brightness: CEU * c.brilho,
                    rotation: rotacao,
                });
                if c.luz > 0.0 {
                    alvo.insert(GeneratedEnvironmentMapLight {
                        environment_map: imagem.clone(),
                        intensity: CEU * c.luz,
                        rotation: rotacao,
                        affects_lightmapped_mesh_diffuse: false,
                    });
                } else {
                    alvo.remove::<(GeneratedEnvironmentMapLight, EnvironmentMapLight)>();
                }
            }
            _ => {
                alvo.remove::<(Skybox, GeneratedEnvironmentMapLight, EnvironmentMapLight)>();
            }
        }
        match &querido.ambiente {
            Some(a) => alvo.insert(AmbientLight {
                color: cor(a.cor),
                brightness: AMBIENTE * a.intensidade,
                // Onde há lightmap, o ambiente já está nele.
                affects_lightmapped_meshes: false,
            }),
            None => alvo.remove::<AmbientLight>(),
        };
        match &querido.neblina {
            Some(n) => alvo.insert(DistanceFog {
                color: cor(n.cor),
                directional_light_color: n.cor_do_sol.map_or(Color::NONE, cor),
                directional_light_exponent: n.expoente_do_sol.clamp(0.1, 256.0),
                falloff: match n.queda {
                    QuedaDaNeblina::Linear { inicio, fim } => FogFalloff::Linear {
                        start: inicio,
                        end: fim,
                    },
                    QuedaDaNeblina::Densidade(density) => FogFalloff::Exponential { density },
                    QuedaDaNeblina::ExponencialQuadratica(density) => {
                        FogFalloff::ExponentialSquared { density }
                    }
                    QuedaDaNeblina::Atmosferica {
                        extincao,
                        dispersao,
                    } => FogFalloff::Atmospheric {
                        extinction: Vec3::from(extincao),
                        inscattering: Vec3::from(dispersao),
                    },
                },
            }),
            None => alvo.remove::<DistanceFog>(),
        };
        if let Some(na) = &neb_avancada_comp {
            alvo.insert(na.clone());
        } else {
            alvo.remove::<neblina::NeblinaAvancadaAtiva>();
        }
        if let Some(vf) = &volumetrica_cfg {
            alvo.insert(VolumetricFog {
                ambient_color: cor(vf.ambiente_cor),
                ambient_intensity: vf.ambiente_intensidade,
                jitter: vf.jitter,
                step_count: vf.passos.clamp(8, 128),
            });
        } else {
            alvo.remove::<VolumetricFog>();
        }
        let secao = ColorGradingSection {
            contrast: pos.contraste,
            ..default()
        };
        alvo.insert((
            pos.tom.do_bevy(),
            ColorGrading {
                global: ColorGradingGlobal {
                    exposure: pos.exposicao,
                    temperature: pos.temperatura,
                    tint: pos.matiz,
                    post_saturation: pos.saturacao,
                    ..default()
                },
                shadows: secao,
                midtones: secao,
                highlights: secao,
            },
            qualidade.filtro_efetivo().do_bevy(),
            // SSAO e prepass de pós-processamento exigem MSAA desligado para amostragem direta.
            match pos.suavizacao {
                _ if precisa_prepass => Msaa::Off,
                Suavizacao::Msaa4 => Msaa::Sample4,
                Suavizacao::Msaa2 => Msaa::Sample2,
                Suavizacao::Fxaa | Suavizacao::Nenhuma => Msaa::Off,
            },
        ));
        // Bloom avançado ou fallback de `brilho_ao_redor`.
        let aplicar_bloom = bloom_cfg
            .as_ref()
            .filter(|b| b.ligado && b.intensidade > 0.0 && (!b.so_na_camera_do_jogo || e_da_cena));
        if let Some(b) = aplicar_bloom {
            let limiar_real = match b.selecao {
                SelecaoDeBloom::Luminosidade => b.limiar,
                SelecaoDeBloom::Explicito => 10.0 + b.limiar.max(0.0),
            };
            alvo.insert(Bloom {
                intensity: b.intensidade.clamp(0.0, 2.0),
                low_frequency_boost: b.dispersao.clamp(0.0, 1.0),
                low_frequency_boost_curvature: b.curvatura_dispersao.clamp(0.0, 1.0),
                high_pass_frequency: b.frequencia_alta.clamp(0.0, 1.0),
                prefilter: BloomPrefilter {
                    threshold: limiar_real,
                    threshold_softness: b.suavidade_limiar.clamp(0.0, 1.0),
                },
                composite_mode: match b.composicao {
                    ModoComposicaoBloom::Conservador => BloomCompositeMode::EnergyConserving,
                    ModoComposicaoBloom::Aditivo => BloomCompositeMode::Additive,
                },
                max_mip_dimension: b.qualidade_mip.clamp(64, 2048),
                scale: Vec2::new(b.escala.0.clamp(0.1, 4.0), b.escala.1.clamp(0.1, 4.0)),
            });
        } else {
            alvo.remove::<(Bloom, Hdr)>();
        }
        // Pilha de pós-processamento WGSL.
        if !pilha_pos.efeitos.is_empty() {
            alvo.insert(pilha_pos.clone());
        } else {
            alvo.remove::<PilhaDePos>();
        }
        if pos.suavizacao == Suavizacao::Fxaa {
            alvo.insert(Fxaa::default());
        } else {
            alvo.remove::<Fxaa>();
        }
        if pos.oclusao {
            alvo.insert(ScreenSpaceAmbientOcclusion::default());
        } else {
            alvo.remove::<ScreenSpaceAmbientOcclusion>();
        }
        if pos.oclusao || tem_neblina_avancada || pilha_pos.precisa_profundidade() {
            alvo.insert(DepthPrepass);
        } else {
            alvo.remove::<DepthPrepass>();
        }
        if pos.oclusao || pilha_pos.precisa_normal() {
            alvo.insert(NormalPrepass);
        } else {
            alvo.remove::<NormalPrepass>();
        }
        if pos.vinheta > 0.0 {
            alvo.insert(Vignette {
                intensity: pos.vinheta,
                ..default()
            });
        } else {
            alvo.remove::<Vignette>();
        }
        if pos.aberracao > 0.0 {
            alvo.insert(ChromaticAberration {
                intensity: pos.aberracao,
                ..default()
            });
        } else {
            alvo.remove::<ChromaticAberration>();
        }
        match pos.desfoque {
            Some(d) => alvo.insert(DepthOfField {
                mode: DepthOfFieldMode::Gaussian,
                focal_distance: d.distancia,
                aperture_f_stops: d.abertura,
                ..default()
            }),
            None => alvo.remove::<DepthOfField>(),
        };
    }
}

pub struct VisualPlugin;

impl Plugin for VisualPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VisualNoPlay>()
            .init_resource::<EstadoResolucaoInterna>()
            .init_resource::<BloomExplicitoAtivo>()
            .add_plugins((
                shader::ShaderPlugin,
                pos_efeitos::PosEfeitosPlugin,
                neblina::NeblinaAvancadaPlugin,
            ))
            .add_systems(Update, aplicar_nas_cameras)
            .add_systems(
                PostUpdate,
                resolucao::atualizar_resolucao_interna.before(TransformSystems::Propagate),
            );
    }
}

/// A luz que vem de fora numa direção, para o cálculo da luz indireta: o céu
/// que ilumina e a luz ambiente, como a câmera os aplica.
pub fn luz_do_ceu(
    visual: Option<&Visual>,
    projeto: &Projeto,
) -> Result<Box<dyn Fn(Vec3) -> Vec3 + Send + Sync>, String> {
    let ambiente = visual.and_then(|v| v.ambiente.as_ref());
    let ambiente = match ambiente {
        Some(a) => {
            let c = cor(a.cor).to_linear();
            Vec3::new(c.red, c.green, c.blue) * AMBIENTE * a.intensidade
        }
        None => Vec3::splat(AMBIENTE),
    };
    let Some(c) = visual.and_then(|v| v.ceu.as_ref()).filter(|c| c.luz > 0.0) else {
        return Ok(Box::new(move |_| ambiente));
    };
    let ceu = ceu::radiancia(&c.fundo, projeto)?;
    let giro = Quat::from_rotation_y(c.giro.to_radians()).inverse();
    let forca = CEU * c.luz;
    Ok(Box::new(move |d| ambiente + ceu(giro * d) * forca))
}

#[cfg(test)]
mod testes;
