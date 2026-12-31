//! Clima dinâmico, ciclo dia/noite e vento global (G22).
//!
//! Unifica vento global (`VentoGlobal` -> `VentoAtivo` enviado a shaders WGSL,
//! vegetação e partículas) e controle de hora do dia / presets climáticos
//! (`ClimaDinamico`), aplicando mudanças *in-place* sobre luz solar, ambiente,
//! neblina, exposição e precipitação ligada à câmera sem recriar recursos de GPU.

use bevy::{
    light::AmbientLight,
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
    render::view::ColorGrading,
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::{NaCena, Tipo},
    jogo::Jogo,
    particulas::{
        FormaDaParticula, FormaDeEmissao, ModoMisturaParticula, OrientacaoDaParticula, Particulas,
    },
    visual::{AMBIENTE, Visual, VisualNoPlay},
};

/// Configuração de vento global da cena (anexável em `Visual::vento` na câmera).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct VentoGlobal {
    /// Direção horizontal `(x, z)` no mundo (normalizada automaticamente).
    pub direcao: (f32, f32),
    /// Força base em m/s (`0.0` desliga o vento).
    pub forca: f32,
    /// Intensidade das rajadas (`0.0..=1.0`, fração extra sobre `forca`).
    pub rajadas: f32,
    /// Frequência/turbulência da oscilação (`0.0..=10.0`).
    pub turbulencia: f32,
}

impl Default for VentoGlobal {
    fn default() -> Self {
        Self {
            direcao: (1.0, 0.25),
            forca: 2.5,
            rajadas: 0.35,
            turbulencia: 1.5,
        }
    }
}

impl VentoGlobal {
    pub fn conferir(&self) -> Result<(), String> {
        let faixa = |nome: &str, v: f32, min: f32, max: f32| {
            if v.is_finite() && (min..=max).contains(&v) {
                Ok(())
            } else {
                Err(format!("{nome} precisa ficar entre {min} e {max}"))
            }
        };
        faixa("vento.direcao.0", self.direcao.0, -1000.0, 1000.0)?;
        faixa("vento.direcao.1", self.direcao.1, -1000.0, 1000.0)?;
        faixa("vento.forca", self.forca, 0.0, 100.0)?;
        faixa("vento.rajadas", self.rajadas, 0.0, 2.0)?;
        faixa("vento.turbulencia", self.turbulencia, 0.0, 20.0)?;
        Ok(())
    }

    pub fn direcao_normalizada(&self) -> Vec2 {
        let v = Vec2::new(self.direcao.0, self.direcao.1);
        if v.length_squared() > 1e-6 {
            v.normalize()
        } else {
            Vec2::X
        }
    }
}

/// Estado de vento ativo no quadro atual, compartilhado com shaders WGSL, vegetação, água,
/// partículas e scripts Rhai (`jogo.vento`).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct VentoAtivo {
    pub direcao: Vec2,
    pub forca: f32,
    pub rajadas: f32,
    pub turbulencia: f32,
    pub forca_efetiva: f32,
    pub tempo: f32,
}

impl Default for VentoAtivo {
    fn default() -> Self {
        Self {
            direcao: Vec2::X,
            forca: 0.0,
            rajadas: 0.0,
            turbulencia: 0.0,
            forca_efetiva: 0.0,
            tempo: 0.0,
        }
    }
}

impl VentoAtivo {
    /// Uniform `vec4(dx, dz, forca_efetiva, turbulencia)` enviado aos shaders WGSL (`e.vento`).
    pub fn uniform(&self) -> Vec4 {
        Vec4::new(
            self.direcao.x,
            self.direcao.y,
            self.forca_efetiva,
            self.turbulencia,
        )
    }

    /// Vetor 3D de vento no mundo com variação espacial suave (para vegetação e partículas).
    pub fn amostrar(&self, posicao: Vec3) -> Vec3 {
        if self.forca <= 1e-4 {
            return Vec3::ZERO;
        }
        let freq = (self.turbulencia * 0.7 + 0.5).clamp(0.2, 12.0);
        let fase = posicao.x * 0.37 + posicao.z * 0.29 - self.tempo * freq;
        let onda = (fase.sin() * 0.65 + (fase * 2.13 + 1.1).cos() * 0.35) * self.rajadas;
        let mag = (self.forca * (1.0 + onda)).max(0.0);
        Vec3::new(self.direcao.x * mag, 0.0, self.direcao.y * mag)
    }
}

/// Presets de clima editáveis e interpoláveis.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PresetDeClima {
    #[default]
    Limpo,
    Nublado,
    Nebuloso,
    Chuva,
    Tempestade,
    Noite,
}

impl PresetDeClima {
    pub const TODOS: [Self; 6] = [
        Self::Limpo,
        Self::Nublado,
        Self::Nebuloso,
        Self::Chuva,
        Self::Tempestade,
        Self::Noite,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Limpo => "Limpo",
            Self::Nublado => "Nublado",
            Self::Nebuloso => "Nebuloso",
            Self::Chuva => "Chuva",
            Self::Tempestade => "Tempestade",
            Self::Noite => "Noite",
        }
    }

    pub fn chave(self) -> &'static str {
        match self {
            Self::Limpo => "limpo",
            Self::Nublado => "nublado",
            Self::Nebuloso => "nebuloso",
            Self::Chuva => "chuva",
            Self::Tempestade => "tempestade",
            Self::Noite => "noite",
        }
    }

    /// Converte texto vindo de Rhai (`clima("chuva")` / `clima("Tempestade")`).
    pub fn de_nome(texto: &str) -> Option<Self> {
        match texto.trim().to_ascii_lowercase().as_str() {
            "limpo" | "ensolarado" | "sol" => Some(Self::Limpo),
            "nublado" | "nuvens" => Some(Self::Nublado),
            "nebuloso" | "neblina" | "nevoa" | "névoa" => Some(Self::Nebuloso),
            "chuva" | "chuvoso" => Some(Self::Chuva),
            "tempestade" | "tormenta" => Some(Self::Tempestade),
            "noite" | "noturno" => Some(Self::Noite),
            _ => None,
        }
    }
}

/// Ciclo dia/noite e controle de clima da cena (anexável em `Visual::clima` na câmera).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ClimaDinamico {
    pub ativo: bool,
    /// Hora do dia em formato 24 h (`0.0..24.0`, ex.: `6.5` = 06:30, `17.5` = 17:30).
    pub hora: f32,
    /// Velocidade de passagem do tempo em horas de jogo por minuto real (`0.0` = hora fixa).
    pub velocidade_tempo: f32,
    /// Rotaciona automaticamente o objeto `Tipo::Sol` conforme o arco solar da hora.
    pub rotacionar_sol: bool,
    pub preset: PresetDeClima,
    /// Intensidade de mistura do preset sobre o ciclo base (`0.0..=1.0`).
    pub intensidade_clima: f32,
    /// Ativa partículas de chuva ligadas à câmera nos presets `Chuva` e `Tempestade`.
    pub precipitacao: bool,
    /// Iluminância máxima do Sol ao meio-dia (lux).
    pub intensidade_sol_max: f32,
    /// Ajuste de exposição na noite completa (EV).
    pub exposicao_noite: f32,
    /// Densidade base da neblina atmosférica (multiplicada pelo preset).
    pub neblina_base: f32,
}

impl Default for ClimaDinamico {
    fn default() -> Self {
        Self {
            ativo: true,
            hora: 10.5,
            velocidade_tempo: 0.0,
            rotacionar_sol: true,
            preset: PresetDeClima::Limpo,
            intensidade_clima: 1.0,
            precipitacao: true,
            intensidade_sol_max: 12_000.0,
            exposicao_noite: -0.55,
            neblina_base: 0.008,
        }
    }
}

impl ClimaDinamico {
    pub fn conferir(&self) -> Result<(), String> {
        let faixa = |nome: &str, v: f32, min: f32, max: f32| {
            if v.is_finite() && (min..=max).contains(&v) {
                Ok(())
            } else {
                Err(format!("{nome} precisa ficar entre {min} e {max}"))
            }
        };
        faixa("clima.hora", self.hora, 0.0, 24.0)?;
        faixa("clima.velocidade_tempo", self.velocidade_tempo, 0.0, 1440.0)?;
        faixa("clima.intensidade_clima", self.intensidade_clima, 0.0, 1.0)?;
        faixa(
            "clima.intensidade_sol_max",
            self.intensidade_sol_max,
            0.0,
            200_000.0,
        )?;
        faixa("clima.exposicao_noite", self.exposicao_noite, -6.0, 4.0)?;
        faixa("clima.neblina_base", self.neblina_base, 0.0, 1.0)?;
        Ok(())
    }
}

/// Estado ao vivo do ciclo dia/noite (exposto a `jogo.hora` e `jogo.clima` em Rhai).
#[derive(Resource, Debug, Clone)]
pub struct EstadoClima {
    pub ativo: bool,
    pub hora: f32,
    pub preset: PresetDeClima,
    pub intensidade: f32,
    pub velocidade_tempo: f32,
    estava_ativo: bool,
    hora_base_cena: Option<f32>,
}

impl Default for EstadoClima {
    fn default() -> Self {
        Self {
            ativo: false,
            hora: 12.0,
            preset: PresetDeClima::Limpo,
            intensidade: 1.0,
            velocidade_tempo: 0.0,
            estava_ativo: false,
            hora_base_cena: None,
        }
    }
}

/// Parâmetros atmosféricos resolvidos para um instante de hora + clima.
#[derive(Debug, Clone, Copy)]
pub struct AtmosferaClima {
    pub rotacao_sol: Quat,
    pub cor_sol: Vec3,
    pub lux_sol: f32,
    pub cor_ambiente: Vec3,
    pub intensidade_ambiente: f32,
    pub cor_neblina: Vec3,
    pub densidade_neblina: f32,
    pub ajuste_exposicao: f32,
    pub fator_vento_extra: f32,
    pub taxa_chuva: f32,
}

/// Avalia curvas suaves de ciclo dia/noite e interpola o preset climático escolhido.
pub fn avaliar_clima(
    hora: f32,
    preset: PresetDeClima,
    intensidade: f32,
    sol_max: f32,
    exposicao_noite: f32,
    neblina_base: f32,
) -> AtmosferaClima {
    let h = hora.rem_euclid(24.0);
    let peso_preset = intensidade.clamp(0.0, 1.0);
    // Se o preset for `Noite`, puxa a hora efetiva suavemente para meia-noite.
    let h_efetiva = if preset == PresetDeClima::Noite {
        let alvo = if h > 12.0 { 24.0 } else { 0.0 };
        (h + (alvo - h) * peso_preset).rem_euclid(24.0)
    } else {
        h
    };

    // Elevação solar: nasce às 6h (0°), zênite às 12h (90°), põe-se às 18h (180°).
    let ang_dia = ((h_efetiva - 6.0) / 12.0) * std::f32::consts::PI;
    let elevacao = ang_dia.sin(); // -1 meia-noite, 0 amanhecer/pôr do sol, +1 meio-dia
    let fator_dia = ((elevacao + 0.12) / 0.35).clamp(0.0, 1.0);
    let fator_dia = fator_dia * fator_dia * (3.0 - 2.0 * fator_dia);
    let crepusculo = (1.0 - (elevacao.abs() / 0.28).clamp(0.0, 1.0)).powf(1.6);

    // Arco solar no mundo: sol viaja de +X (leste) para -X (oeste), inclinado levemente para sul.
    let dir_para_sol = Vec3::new(ang_dia.cos() * 0.92, elevacao.max(0.06), 0.35).normalize();
    let rotacao_sol = Transform::IDENTITY
        .looking_to(-dir_para_sol, Vec3::Y)
        .rotation;

    // Cores base do ciclo solar (sRGB 0..1).
    let cor_sol_meio_dia = Vec3::new(1.0, 0.97, 0.92);
    let cor_sol_crep = Vec3::new(1.0, 0.56, 0.28);
    let cor_lua = Vec3::new(0.45, 0.60, 0.92);
    let mut cor_sol = cor_lua
        .lerp(cor_sol_meio_dia, fator_dia)
        .lerp(cor_sol_crep, crepusculo * 0.78);
    let mut lux_sol =
        (sol_max * elevacao.max(0.0).powf(0.65)).max(sol_max * 0.04 * (1.0 - fator_dia));

    let amb_dia = Vec3::new(0.84, 0.90, 1.0);
    let amb_crep = Vec3::new(0.96, 0.62, 0.44);
    let amb_noite = Vec3::new(0.24, 0.34, 0.62);
    let mut cor_ambiente = amb_noite
        .lerp(amb_dia, fator_dia)
        .lerp(amb_crep, crepusculo * 0.55);
    let mut intensidade_ambiente = 0.28 + 0.65 * fator_dia;

    let neb_dia = Vec3::new(0.72, 0.80, 0.90);
    let neb_crep = Vec3::new(0.82, 0.54, 0.42);
    let neb_noite = Vec3::new(0.10, 0.14, 0.26);
    let mut cor_neblina = neb_noite
        .lerp(neb_dia, fator_dia)
        .lerp(neb_crep, crepusculo * 0.65);
    let mut densidade_neblina = neblina_base * (1.0 + 0.45 * (1.0 - fator_dia));
    let mut ajuste_exposicao = exposicao_noite * (1.0 - fator_dia);
    let mut fator_vento_extra = 0.0;
    let mut taxa_chuva = 0.0;

    // Aplica modificadores do preset climático com mistura controlada por `peso_preset`.
    match preset {
        PresetDeClima::Limpo | PresetDeClima::Noite => {}
        PresetDeClima::Nublado => {
            lux_sol *= 1.0 - 0.58 * peso_preset;
            cor_sol = cor_sol.lerp(Vec3::new(0.82, 0.86, 0.92), 0.5 * peso_preset);
            cor_ambiente = cor_ambiente.lerp(Vec3::new(0.65, 0.70, 0.78), 0.65 * peso_preset);
            cor_neblina = cor_neblina.lerp(Vec3::new(0.62, 0.66, 0.72), 0.7 * peso_preset);
            densidade_neblina += 0.008 * peso_preset;
            ajuste_exposicao -= 0.15 * peso_preset;
            fator_vento_extra = 1.5 * peso_preset;
        }
        PresetDeClima::Nebuloso => {
            lux_sol *= 1.0 - 0.65 * peso_preset;
            cor_ambiente = cor_ambiente.lerp(Vec3::new(0.70, 0.74, 0.80), 0.7 * peso_preset);
            cor_neblina = cor_neblina.lerp(Vec3::new(0.72, 0.76, 0.82), 0.85 * peso_preset);
            densidade_neblina += 0.042 * peso_preset;
            ajuste_exposicao -= 0.1 * peso_preset;
        }
        PresetDeClima::Chuva => {
            lux_sol *= 1.0 - 0.74 * peso_preset;
            cor_sol = cor_sol.lerp(Vec3::new(0.68, 0.76, 0.88), 0.6 * peso_preset);
            cor_ambiente = cor_ambiente.lerp(Vec3::new(0.42, 0.50, 0.64), 0.75 * peso_preset);
            cor_neblina = cor_neblina.lerp(Vec3::new(0.36, 0.43, 0.54), 0.82 * peso_preset);
            densidade_neblina += 0.024 * peso_preset;
            ajuste_exposicao -= 0.35 * peso_preset;
            fator_vento_extra = 4.0 * peso_preset;
            taxa_chuva = 1100.0 * peso_preset;
        }
        PresetDeClima::Tempestade => {
            lux_sol *= 1.0 - 0.86 * peso_preset;
            cor_sol = cor_sol.lerp(Vec3::new(0.55, 0.65, 0.85), 0.7 * peso_preset);
            cor_ambiente = cor_ambiente.lerp(Vec3::new(0.24, 0.30, 0.44), 0.85 * peso_preset);
            intensidade_ambiente *= 1.0 - 0.35 * peso_preset;
            cor_neblina = cor_neblina.lerp(Vec3::new(0.18, 0.23, 0.34), 0.9 * peso_preset);
            densidade_neblina += 0.038 * peso_preset;
            ajuste_exposicao -= 0.65 * peso_preset;
            fator_vento_extra = 9.5 * peso_preset;
            taxa_chuva = 2200.0 * peso_preset;
        }
    }

    AtmosferaClima {
        rotacao_sol,
        cor_sol,
        lux_sol,
        cor_ambiente,
        intensidade_ambiente,
        cor_neblina,
        densidade_neblina,
        ajuste_exposicao,
        fator_vento_extra,
        taxa_chuva,
    }
}

/// Emissor interno de precipitação (chuva) ligado à câmera quando o clima pede.
#[derive(Component)]
pub(crate) struct PrecipitacaoDoClima;

fn particulas_de_chuva(taxa: f32) -> Particulas {
    Particulas {
        emitindo: taxa > 1.0,
        por_segundo: taxa.clamp(0.0, 2400.0),
        maximo: 2400,
        vida: (0.55, 0.95),
        velocidade: (13.0, 18.0),
        direcao: (0.0, -1.0, 0.0),
        abertura: 4.0,
        raio: 0.0,
        centro: (0.0, 9.0, 0.0),
        gravidade: 0.35,
        arrasto: 0.0,
        forma: FormaDaParticula::Traco { comprimento: 0.38 },
        tamanho: (0.05, 0.035),
        cor: (195, 218, 245, 185),
        cor_final: (165, 195, 230, 0),
        brilho: 0.15,
        aditivo: false,
        mistura: Some(ModoMisturaParticula::Alfa),
        orientacao: OrientacaoDaParticula::PelaVelocidade,
        no_mundo: true,
        emissao: FormaDeEmissao::Caixa {
            tamanho: (22.0, 1.0, 22.0),
        },
        vento: 0.45,
        ..default()
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn atualizar_clima_e_vento(
    mut commands: Commands,
    tempo: Option<Res<Time>>,
    jogo: Option<Res<Jogo>>,
    no_play: Res<VisualNoPlay>,
    mut vento_ativo: ResMut<VentoAtivo>,
    mut estado_clima: ResMut<EstadoClima>,
    cameras_cena: Query<(&Tipo, Option<&Visual>), With<NaCena>>,
    mut sol_q: Query<
        (&Tipo, &mut Transform, &mut DirectionalLight),
        (
            With<NaCena>,
            Without<Camera3d>,
            Without<PrecipitacaoDoClima>,
        ),
    >,
    mut cameras_render: Query<
        (
            Entity,
            &Transform,
            Option<&GlobalTransform>,
            Option<&mut AmbientLight>,
            Option<&mut DistanceFog>,
            Option<&mut ColorGrading>,
            Has<NaCena>,
        ),
        (
            With<Camera3d>,
            Without<DirectionalLight>,
            Without<PrecipitacaoDoClima>,
        ),
    >,
    mut chuvas: Query<
        (Entity, &mut Transform, &mut Particulas),
        (
            With<PrecipitacaoDoClima>,
            Without<NaCena>,
            Without<Camera3d>,
        ),
    >,
) {
    let rodando = jogo.as_deref().is_some_and(Jogo::rodando);
    let pausado = jogo.as_deref().is_some_and(|j| j.pausa_do_jogo);
    let escala = jogo.as_deref().map_or(1.0, |j| j.escala_do_tempo);
    let dt = tempo.as_deref().map_or(0.0, |t| {
        if rodando && pausado {
            0.0
        } else if rodando {
            t.delta_secs() * escala
        } else {
            t.delta_secs()
        }
    });

    // 1. Lê configuração base da câmera da cena + overrides de `VisualNoPlay`.
    let vis_cam = cameras_cena
        .iter()
        .find(|(t, _)| **t == Tipo::Camera)
        .and_then(|(_, v)| v);
    let mut cfg_vento = vis_cam.and_then(|v| v.vento.clone());
    let mut cfg_clima = vis_cam.and_then(|v| v.clima.clone());
    let mut hora_forcada = None;
    let mut vel_forcada = None;
    let mut clima_forcado: Option<(PresetDeClima, Option<f32>)> = None;

    if rodando {
        for ajuste in &no_play.ajustes {
            match ajuste {
                crate::visual::Ajuste::Vento {
                    dx,
                    dz,
                    forca,
                    rajadas,
                    turbulencia,
                } => {
                    let v = cfg_vento.get_or_insert_default();
                    v.direcao = (*dx, *dz);
                    v.forca = forca.clamp(0.0, 100.0);
                    if let Some(r) = rajadas {
                        v.rajadas = r.clamp(0.0, 2.0);
                    }
                    if let Some(tb) = turbulencia {
                        v.turbulencia = tb.clamp(0.0, 20.0);
                    }
                }
                crate::visual::Ajuste::HoraDoDia(h) => hora_forcada = Some(h.rem_euclid(24.0)),
                crate::visual::Ajuste::VelocidadeDoDia(v) => {
                    vel_forcada = Some(v.clamp(0.0, 1440.0))
                }
                crate::visual::Ajuste::Clima(p, i) => clima_forcado = Some((*p, *i)),
                _ => {}
            }
        }
    }

    // 2. Atualiza clima dinâmico (se ativo na cena ou solicitado via Rhai).
    let clima_efetivo = match (&mut cfg_clima, hora_forcada, clima_forcado) {
        (Some(c), ..) if c.ativo => {
            if let Some(v) = vel_forcada {
                c.velocidade_tempo = v;
            }
            if let Some((p, i)) = clima_forcado {
                c.preset = p;
                if let Some(i) = i {
                    c.intensidade_clima = i.clamp(0.0, 1.0);
                }
            }
            Some(c.clone())
        }
        (_, Some(_), _) | (_, _, Some(_)) => {
            let mut c = cfg_clima.unwrap_or_default();
            c.ativo = true;
            if let Some(v) = vel_forcada {
                c.velocidade_tempo = v;
            }
            if let Some((p, i)) = clima_forcado {
                c.preset = p;
                if let Some(i) = i {
                    c.intensidade_clima = i.clamp(0.0, 1.0);
                }
            }
            Some(c)
        }
        _ => None,
    };

    let mut vento_extra_clima = 0.0f32;
    let mut taxa_chuva = 0.0f32;

    if let Some(clima) = clima_efetivo {
        // Sincroniza hora ao editar no Inspetor ou ao forçar por script; avança quando `velocidade_tempo > 0`.
        if let Some(hf) = hora_forcada {
            estado_clima.hora = hf;
        } else if !rodando
            || estado_clima.hora_base_cena != Some(clima.hora)
            || !estado_clima.estava_ativo
        {
            estado_clima.hora = clima.hora.rem_euclid(24.0);
            estado_clima.hora_base_cena = Some(clima.hora);
        } else if clima.velocidade_tempo > 0.0 {
            estado_clima.hora =
                (estado_clima.hora + dt * (clima.velocidade_tempo / 60.0)).rem_euclid(24.0);
        }
        estado_clima.ativo = true;
        estado_clima.estava_ativo = true;
        estado_clima.preset = clima.preset;
        estado_clima.intensidade = clima.intensidade_clima;
        estado_clima.velocidade_tempo = clima.velocidade_tempo;

        let atm = avaliar_clima(
            estado_clima.hora,
            clima.preset,
            clima.intensidade_clima,
            clima.intensidade_sol_max,
            clima.exposicao_noite,
            clima.neblina_base,
        );
        vento_extra_clima = atm.fator_vento_extra;
        if clima.precipitacao {
            taxa_chuva = atm.taxa_chuva;
        }

        // Atualiza Sol *in-place*.
        for (tipo, mut tr_sol, mut sol) in &mut sol_q {
            if matches!(tipo, Tipo::Sol { .. }) {
                if clima.rotacionar_sol {
                    tr_sol.rotation = atm.rotacao_sol;
                }
                sol.color = Color::srgb(atm.cor_sol.x, atm.cor_sol.y, atm.cor_sol.z);
                sol.illuminance = atm.lux_sol;
            }
        }

        // Atualiza ambiente, neblina e exposição nas câmeras *in-place*.
        let exp_base = vis_cam
            .and_then(|v| v.pos.as_ref())
            .map_or(0.0, |p| p.exposicao);
        for (ent_cam, _, _, amb_opt, fog_opt, cg_opt, _) in &mut cameras_render {
            let cor_amb = Color::srgb(atm.cor_ambiente.x, atm.cor_ambiente.y, atm.cor_ambiente.z);
            let brilho_amb = AMBIENTE * atm.intensidade_ambiente;
            if let Some(mut amb) = amb_opt {
                amb.color = cor_amb;
                amb.brightness = brilho_amb;
            } else {
                commands.entity(ent_cam).insert(AmbientLight {
                    color: cor_amb,
                    brightness: brilho_amb,
                    affects_lightmapped_meshes: false,
                });
            }
            let cor_neb = Color::srgb(atm.cor_neblina.x, atm.cor_neblina.y, atm.cor_neblina.z);
            if atm.densidade_neblina > 1e-5 {
                if let Some(mut fog) = fog_opt {
                    fog.color = cor_neb;
                    fog.falloff = FogFalloff::Exponential {
                        density: atm.densidade_neblina,
                    };
                } else {
                    commands.entity(ent_cam).insert(DistanceFog {
                        color: cor_neb,
                        falloff: FogFalloff::Exponential {
                            density: atm.densidade_neblina,
                        },
                        ..default()
                    });
                }
            }
            if let Some(mut cg) = cg_opt {
                let alvo_exp = (exp_base + atm.ajuste_exposicao).clamp(-10.0, 10.0);
                if (cg.global.exposure - alvo_exp).abs() > 1e-4 {
                    cg.global.exposure = alvo_exp;
                }
            }
        }
    } else {
        estado_clima.ativo = false;
        estado_clima.estava_ativo = false;
        estado_clima.hora_base_cena = None;
    }

    // 3. Atualiza `VentoAtivo` (combinando `Visual::vento`, Rhai e rajadas do clima).
    vento_ativo.tempo += dt;
    if let Some(v) = cfg_vento {
        let dir = v.direcao_normalizada();
        let forca = (v.forca + vento_extra_clima).max(0.0);
        let rajadas = v.rajadas.clamp(0.0, 2.0);
        let turb = v.turbulencia.clamp(0.0, 20.0);
        let onda = (vento_ativo.tempo * (turb * 0.8 + 0.4)).sin() * 0.65
            + (vento_ativo.tempo * (turb * 1.9 + 0.9)).cos() * 0.35;
        vento_ativo.direcao = dir;
        vento_ativo.forca = forca;
        vento_ativo.rajadas = rajadas;
        vento_ativo.turbulencia = turb;
        vento_ativo.forca_efetiva = (forca * (1.0 + onda * rajadas)).max(0.0);
    } else if vento_extra_clima > 0.0 {
        let onda = (vento_ativo.tempo * 1.4).sin() * 0.5;
        vento_ativo.direcao = Vec2::new(0.92, 0.38).normalize();
        vento_ativo.forca = vento_extra_clima;
        vento_ativo.rajadas = 0.4;
        vento_ativo.turbulencia = 2.0;
        vento_ativo.forca_efetiva = (vento_extra_clima * (1.0 + onda * 0.4)).max(0.0);
    } else if vento_ativo.forca != 0.0 || vento_ativo.forca_efetiva != 0.0 {
        vento_ativo.forca = 0.0;
        vento_ativo.forca_efetiva = 0.0;
        vento_ativo.rajadas = 0.0;
        vento_ativo.turbulencia = 0.0;
    }

    // 4. Gerencia partículas de chuva acopladas à câmera ativa.
    if taxa_chuva > 1.0 {
        let pos_cam = cameras_render
            .iter()
            .find(|(_, _, _, _, _, _, da_cena)| *da_cena == rodando)
            .or_else(|| cameras_render.iter().next())
            .map(|(_, tr, gt, ..)| gt.map_or(tr.translation, GlobalTransform::translation))
            .unwrap_or(Vec3::ZERO);
        if let Some((_, mut tr_ch, mut p_ch)) = chuvas.iter_mut().next() {
            tr_ch.translation = pos_cam;
            if (p_ch.por_segundo - taxa_chuva).abs() > 5.0 {
                p_ch.por_segundo = taxa_chuva;
            }
            p_ch.emitindo = true;
        } else {
            commands.spawn((
                PrecipitacaoDoClima,
                Transform::from_translation(pos_cam),
                Visibility::Inherited,
                particulas_de_chuva(taxa_chuva),
            ));
        }
    } else {
        for (ent, ..) in &chuvas {
            commands.entity(ent).despawn();
        }
    }
}

pub struct ClimaPlugin;

impl Plugin for ClimaPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VentoAtivo>()
            .init_resource::<EstadoClima>()
            .add_systems(Update, atualizar_clima_e_vento);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn vento_valida_e_amostra_rajadas() {
        let v = VentoGlobal::default();
        assert!(v.conferir().is_ok());
        let ativo = VentoAtivo {
            direcao: Vec2::X,
            forca: 5.0,
            rajadas: 0.3,
            turbulencia: 2.0,
            forca_efetiva: 5.0,
            tempo: 1.0,
        };
        let amostra = ativo.amostrar(Vec3::new(3.0, 0.0, 2.0));
        assert!(amostra.x > 0.0);
        assert_eq!(amostra.y, 0.0);
        assert_eq!(ativo.uniform().z, 5.0);
    }

    #[test]
    fn ciclo_dia_noite_e_presets_variam_sol_e_chuva() {
        let meio_dia = avaliar_clima(12.0, PresetDeClima::Limpo, 1.0, 12_000.0, -0.6, 0.008);
        let meia_noite = avaliar_clima(0.0, PresetDeClima::Limpo, 1.0, 12_000.0, -0.6, 0.008);
        let tempestade = avaliar_clima(12.0, PresetDeClima::Tempestade, 1.0, 12_000.0, -0.6, 0.008);
        assert!(meio_dia.lux_sol > meia_noite.lux_sol * 5.0);
        assert!(meio_dia.lux_sol > tempestade.lux_sol * 3.0);
        assert!(tempestade.taxa_chuva > 100.0);
        assert!(tempestade.fator_vento_extra > 5.0);
        assert_eq!(
            PresetDeClima::de_nome("Tempestade"),
            Some(PresetDeClima::Tempestade)
        );
        assert_eq!(
            PresetDeClima::de_nome("névoa"),
            Some(PresetDeClima::Nebuloso)
        );
    }

    #[test]
    fn clima_e_vento_serializam_ron() {
        let c = ClimaDinamico {
            hora: 17.5,
            preset: PresetDeClima::Chuva,
            ..default()
        };
        assert!(c.conferir().is_ok());
        let ron = ron::to_string(&c).unwrap();
        let lido: ClimaDinamico = ron::from_str(&ron).unwrap();
        assert_eq!(lido, c);
    }
}
