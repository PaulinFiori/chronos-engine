//! A aparência da cena: céu, luz ambiente, neblina, pós-processamento e
//! sombras. Fica no campo `visual` da câmera (e das luzes, para a sombra) e
//! vale para a câmera do jogo e a do editor.

pub mod ceu;
pub mod shader;
pub mod texturas;
pub use texturas::Texturas;

use std::time::SystemTime;

use bevy::{
    anti_alias::fxaa::Fxaa,
    camera::{ClearColorConfig, ScalingMode},
    core_pipeline::prepass::{DepthPrepass, NormalPrepass},
    light::{
        DirectionalLightShadowMap, GeneratedEnvironmentMapLight, ShadowFilteringMethod, Skybox,
    },
    pbr::{DistanceFog, FogFalloff, ScreenSpaceAmbientOcclusion},
    post_process::{
        dof::{DepthOfField, DepthOfFieldMode},
        effect_stack::{ChromaticAberration, Vignette},
    },
    prelude::*,
    render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection, Tonemapping},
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
    /// Só na câmera: a qualidade das sombras da cena.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualidade: Option<Qualidade>,
    /// Só em Sol, Luz pontual e Holofote.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sombra: Option<Sombra>,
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
}

impl Default for Neblina {
    fn default() -> Self {
        Self {
            cor: (180, 195, 210),
            queda: QuedaDaNeblina::default(),
            cor_do_sol: None,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum QuedaDaNeblina {
    /// Começa em `inicio` e cobre tudo em `fim`, em metros da câmera.
    Linear { inicio: f32, fim: f32 },
    /// Engrossa com a distância.
    Densidade(f32),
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

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Qualidade {
    /// Pontos de cada mapa de sombra do Sol: potência de 2, de 512 a 8192.
    pub resolucao: u32,
    /// Falso deixa a borda da sombra dura.
    pub suave: bool,
}

impl Default for Qualidade {
    fn default() -> Self {
        Self {
            resolucao: 2048,
            suave: true,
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
}

impl Default for Sombra {
    fn default() -> Self {
        Self {
            ligada: true,
            distancia: 150.0,
            vies: 1.0,
        }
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
            || self.qualidade.is_some();
        if da_camera && *tipo != Tipo::Camera {
            return Err(
                "ortografica, ceu, ambiente, neblina, pos e qualidade são da Camera".into(),
            );
        }
        if self.sombra.is_some() && !e_luz(tipo) {
            return Err("sombra é do Sol, da Luz pontual e do Holofote".into());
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
        match self.neblina.as_ref().map(|n| n.queda) {
            Some(QuedaDaNeblina::Linear { inicio, fim }) => {
                dentro("neblina.inicio", inicio, 0.0, 100_000.0)?;
                dentro("neblina.fim", fim, inicio, 100_000.0)?;
            }
            Some(QuedaDaNeblina::Densidade(d)) => dentro("neblina.densidade", d, 0.0, 10.0)?,
            None => {}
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
        if let Some(q) = &self.qualidade
            && !(q.resolucao.is_power_of_two() && (512..=8192).contains(&q.resolucao))
        {
            return Err("qualidade.resolucao precisa ser 512, 1024, 2048, 4096 ou 8192".into());
        }
        if let Some(s) = &self.sombra {
            dentro("sombra.distancia", s.distancia, 1.0, 10_000.0)?;
            dentro("sombra.vies", s.vies, 0.0, 20.0)?;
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
        match *self {
            Self::Neblina(inicio, fim) => {
                let inicio = faixa(inicio, 0.0, 100_000.0);
                v.neblina.get_or_insert_default().queda = QuedaDaNeblina::Linear {
                    inicio,
                    fim: faixa(fim, inicio, 100_000.0),
                };
            }
            Self::Densidade(d) => {
                v.neblina.get_or_insert_default().queda =
                    QuedaDaNeblina::Densidade(faixa(d, 0.0, 10.0));
            }
            Self::CorDaNeblina(r, g, b) => v.neblina.get_or_insert_default().cor = (r, g, b),
            Self::SemNeblina => v.neblina = None,
            Self::Exposicao(e) => v.pos.get_or_insert_default().exposicao = faixa(e, -10.0, 10.0),
            Self::Saturacao(s) => v.pos.get_or_insert_default().saturacao = faixa(s, 0.0, 3.0),
            Self::BrilhoDoCeu(b) => {
                if let Some(c) = &mut v.ceu {
                    c.brilho = faixa(b, 0.0, 100.0);
                }
            }
            Self::GiroDoCeu(g) => {
                if let Some(c) = &mut v.ceu {
                    c.giro = faixa(g, -360.0, 360.0);
                }
            }
            Self::Ortografica(altura) => {
                v.ortografica = Some(faixa(altura, 0.1, 10_000.0));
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
    da_cena: Query<'w, 's, (&'static Tipo, Option<&'static Visual>), With<NaCena>>,
    cameras: Query<'w, 's, (Entity, Has<NaCena>), With<Camera3d>>,
    novas: Query<'w, 's, (), Added<Camera3d>>,
    todas: Query<'w, 's, &'static mut Camera, With<Camera3d>>,
    jogo: Option<Res<'w, Jogo>>,
    no_play: ResMut<'w, VisualNoPlay>,
    projeto: Res<'w, Projeto>,
    imagens: ResMut<'w, Assets<Image>>,
    mapa_de_sombra: ResMut<'w, DirectionalLightShadowMap>,
    arquivos: Res<'w, crate::cena::VersaoDosMateriais>,
}

/// Leva o `visual` da câmera da cena para todas as câmeras 3D.
fn aplicar_nas_cameras(
    mut commands: Commands,
    estado: EstadoCameras,
    mut aplicado: Local<Aplicado>,
) {
    let EstadoCameras {
        da_cena,
        cameras,
        novas,
        mut todas,
        jogo,
        mut no_play,
        projeto,
        mut imagens,
        mut mapa_de_sombra,
        arquivos,
    } = estado;
    if !jogo.is_some_and(|j| j.rodando()) && !no_play.ajustes.is_empty() {
        no_play.ajustes.clear();
    }
    let mut querido = da_cena
        .iter()
        .find(|(tipo, _)| **tipo == Tipo::Camera)
        .and_then(|(_, v)| v.cloned())
        .unwrap_or_default();
    querido.sombra = None;
    for ajuste in &no_play.ajustes {
        ajuste.aplicar(&mut querido);
    }
    // Um arquivo mudado pode ser o do céu; gerar o cubo de novo é caro.
    let reler = arquivos.is_changed()
        && aplicado
            .ceu
            .as_ref()
            .is_some_and(|(f, data, _)| *data != data_do_fundo(f, &projeto));
    let mudou = reler || aplicado.visual.as_ref() != Some(&querido);
    if !mudou && novas.is_empty() {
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

    let pos = querido.pos.clone().unwrap_or_default();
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
                directional_light_exponent: 30.0,
                falloff: match n.queda {
                    QuedaDaNeblina::Linear { inicio, fim } => FogFalloff::Linear {
                        start: inicio,
                        end: fim,
                    },
                    QuedaDaNeblina::Densidade(density) => FogFalloff::Exponential { density },
                },
            }),
            None => alvo.remove::<DistanceFog>(),
        };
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
            if qualidade.suave {
                ShadowFilteringMethod::Gaussian
            } else {
                ShadowFilteringMethod::Hardware2x2
            },
            // O SSAO do Bevy não funciona com MSAA.
            match pos.suavizacao {
                _ if pos.oclusao => Msaa::Off,
                Suavizacao::Msaa4 => Msaa::Sample4,
                Suavizacao::Msaa2 => Msaa::Sample2,
                Suavizacao::Fxaa | Suavizacao::Nenhuma => Msaa::Off,
            },
        ));
        if pos.suavizacao == Suavizacao::Fxaa {
            alvo.insert(Fxaa::default());
        } else {
            alvo.remove::<Fxaa>();
        }
        if pos.oclusao {
            alvo.insert(ScreenSpaceAmbientOcclusion::default());
        } else {
            alvo.remove::<(ScreenSpaceAmbientOcclusion, DepthPrepass, NormalPrepass)>();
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
            .add_plugins(shader::ShaderPlugin)
            .add_systems(Update, aplicar_nas_cameras);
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
