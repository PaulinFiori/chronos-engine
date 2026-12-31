//! Volumes de pós-processamento e atmosfera por área (G20).
//!
//! Permite transições suaves de luz ambiente, neblina, pós-processamento, bloom e
//! parâmetros numéricos de shaders WGSL (`Visual::efeitos_pos`) conforme a câmera
//! entra em regiões diferentes da cena — tudo interpolado *in-place* sem recriar
//! pipelines ou texturas na GPU.

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// Forma geométrica (ou escopo global) de um `VolumeVisual`.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModoVolumeVisual {
    #[default]
    Caixa,
    Esfera,
    Global,
}

impl ModoVolumeVisual {
    pub const TODOS: [Self; 3] = [Self::Caixa, Self::Esfera, Self::Global];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Caixa => "Caixa",
            Self::Esfera => "Esfera",
            Self::Global => "Global (cena toda)",
        }
    }
}

/// Sobrescritas opcionais de pós-processamento aplicadas por um `VolumeVisual`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct AjustePosVolume {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposicao: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saturacao: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contraste: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperatura: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matiz: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vinheta: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aberracao: Option<f32>,
}

impl AjustePosVolume {
    pub fn vazio(&self) -> bool {
        *self == Self::default()
    }

    pub fn conferir(&self) -> Result<(), String> {
        let faixa = |nome: &str, v: Option<f32>, min: f32, max: f32| {
            if let Some(v) = v
                && (!v.is_finite() || !(min..=max).contains(&v))
            {
                return Err(format!("{nome} precisa ficar entre {min} e {max}"));
            }
            Ok(())
        };
        faixa("volume_visual.pos.exposicao", self.exposicao, -10.0, 10.0)?;
        faixa("volume_visual.pos.saturacao", self.saturacao, 0.0, 3.0)?;
        faixa("volume_visual.pos.contraste", self.contraste, 0.0, 3.0)?;
        faixa("volume_visual.pos.temperatura", self.temperatura, -1.0, 1.0)?;
        faixa("volume_visual.pos.matiz", self.matiz, -1.0, 1.0)?;
        faixa("volume_visual.pos.vinheta", self.vinheta, 0.0, 1.0)?;
        faixa("volume_visual.pos.aberracao", self.aberracao, 0.0, 0.1)?;
        Ok(())
    }
}

/// Volume espacial de atmosfera e pós-processamento (anexável a `Visual::volume_visual`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct VolumeVisual {
    pub ativo: bool,
    pub modo: ModoVolumeVisual,
    /// Volumes com prioridade maior prevalecem quando se sobrepõem.
    pub prioridade: i32,
    /// Peso máximo da mistura deste volume (`0.0..=1.0`).
    pub peso: f32,
    /// Distância externa (em metros) em que ocorre a transição suave até a borda.
    pub distancia_transicao: f32,
    /// Cor da luz ambiente dentro do volume.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ambiente_cor: Option<(u8, u8, u8)>,
    /// Intensidade da luz ambiente dentro do volume.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ambiente_intensidade: Option<f32>,
    /// Cor da neblina à distância dentro do volume.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub neblina_cor: Option<(u8, u8, u8)>,
    /// Início da neblina linear (metros).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub neblina_inicio: Option<f32>,
    /// Fim da neblina linear (metros).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub neblina_fim: Option<f32>,
    /// Densidade da neblina exponencial / exponencial quadrática.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub neblina_densidade: Option<f32>,
    /// Cor da neblina por altura.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub neblina_altura_cor: Option<(u8, u8, u8)>,
    /// Densidade da neblina por altura.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub neblina_altura_densidade: Option<f32>,
    /// Ajustes de cor/exposição/vinheta/aberração.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pos: Option<AjustePosVolume>,
    /// Intensidade do bloom dentro do volume.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bloom_intensidade: Option<f32>,
    /// Limiar HDR do bloom dentro do volume.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bloom_limiar: Option<f32>,
    /// Parâmetros numéricos interpolados nos shaders WGSL de `Visual::efeitos_pos`.
    /// A chave pode ser `"nome_param"` (aplica em todos os efeitos que tiverem o parâmetro)
    /// ou `"arquivo.wgsl:nome_param"`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub parametros_pos: BTreeMap<String, f32>,
}

impl Default for VolumeVisual {
    fn default() -> Self {
        Self {
            ativo: true,
            modo: ModoVolumeVisual::Caixa,
            prioridade: 0,
            peso: 1.0,
            distancia_transicao: 2.0,
            ambiente_cor: None,
            ambiente_intensidade: None,
            neblina_cor: None,
            neblina_inicio: None,
            neblina_fim: None,
            neblina_densidade: None,
            neblina_altura_cor: None,
            neblina_altura_densidade: None,
            pos: None,
            bloom_intensidade: None,
            bloom_limiar: None,
            parametros_pos: BTreeMap::new(),
        }
    }
}

impl VolumeVisual {
    pub fn conferir(&self) -> Result<(), String> {
        let faixa = |nome: &str, v: f32, min: f32, max: f32| {
            if v.is_finite() && (min..=max).contains(&v) {
                Ok(())
            } else {
                Err(format!("{nome} precisa ficar entre {min} e {max}"))
            }
        };
        faixa("volume_visual.peso", self.peso, 0.0, 1.0)?;
        faixa(
            "volume_visual.distancia_transicao",
            self.distancia_transicao,
            0.0,
            10_000.0,
        )?;
        if !(-10_000..=10_000).contains(&self.prioridade) {
            return Err("volume_visual.prioridade precisa ficar entre -10000 e 10000".into());
        }
        if let Some(v) = self.ambiente_intensidade {
            faixa("volume_visual.ambiente_intensidade", v, 0.0, 100.0)?;
        }
        if let Some(v) = self.neblina_inicio {
            faixa("volume_visual.neblina_inicio", v, 0.0, 100_000.0)?;
        }
        if let Some(v) = self.neblina_fim {
            faixa("volume_visual.neblina_fim", v, 0.0, 100_000.0)?;
        }
        if let Some(v) = self.neblina_densidade {
            faixa("volume_visual.neblina_densidade", v, 0.0, 10.0)?;
        }
        if let Some(v) = self.neblina_altura_densidade {
            faixa("volume_visual.neblina_altura_densidade", v, 0.0, 5.0)?;
        }
        if let Some(v) = self.bloom_intensidade {
            faixa("volume_visual.bloom_intensidade", v, 0.0, 2.0)?;
        }
        if let Some(v) = self.bloom_limiar {
            faixa("volume_visual.bloom_limiar", v, 0.0, 100.0)?;
        }
        if let Some(p) = &self.pos {
            p.conferir()?;
        }
        for (k, &v) in &self.parametros_pos {
            if !v.is_finite() {
                return Err(format!(
                    "volume_visual.parametros_pos[{k}] precisa ser finito"
                ));
            }
        }
        Ok(())
    }

    /// Calcula o fator de influência `[0.0..=1.0]` deste volume sobre um ponto no mundo.
    pub fn influencia(&self, ponto: Vec3, escala: Vec3, rotacao: Quat, centro: Vec3) -> f32 {
        if !self.ativo || self.peso <= 0.0 {
            return 0.0;
        }
        let peso = self.peso.clamp(0.0, 1.0);
        if self.modo == ModoVolumeVisual::Global {
            return peso;
        }
        let dist = match self.modo {
            ModoVolumeVisual::Caixa => {
                let local = rotacao.inverse() * (ponto - centro);
                let meia = escala.abs() * 0.5;
                (local.abs() - meia).max(Vec3::ZERO).length()
            }
            ModoVolumeVisual::Esfera => {
                let raio = escala.abs().max_element() * 0.5;
                ((ponto - centro).length() - raio).max(0.0)
            }
            ModoVolumeVisual::Global => 0.0,
        };
        if dist <= 0.0 {
            return peso;
        }
        if self.distancia_transicao <= 1e-4 || dist >= self.distancia_transicao {
            return 0.0;
        }
        let u = (1.0 - dist / self.distancia_transicao).clamp(0.0, 1.0);
        // Smoothstep cúbico para entrada/saída sem degraus perceptíveis.
        let suave = u * u * (3.0 - 2.0 * u);
        suave * peso
    }
}

/// Resultado interpolado de todos os volumes ativos num ponto (ex.: posição da câmera).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResultadoVolumeVisual {
    pub tem_influencia: bool,
    pub ambiente_cor: Option<Vec3>,
    pub ambiente_intensidade: Option<f32>,
    pub neblina_cor: Option<Vec3>,
    pub neblina_inicio: Option<f32>,
    pub neblina_fim: Option<f32>,
    pub neblina_densidade: Option<f32>,
    pub neblina_altura_cor: Option<Vec3>,
    pub neblina_altura_densidade: Option<f32>,
    pub exposicao: Option<f32>,
    pub saturacao: Option<f32>,
    pub contraste: Option<f32>,
    pub temperatura: Option<f32>,
    pub matiz: Option<f32>,
    pub vinheta: Option<f32>,
    pub aberracao: Option<f32>,
    pub bloom_intensidade: Option<f32>,
    pub bloom_limiar: Option<f32>,
    /// `(valor_alvo, peso_acumulado)` por chave de parâmetro WGSL de pós-processamento.
    pub parametros_pos: BTreeMap<String, (f32, f32)>,
}

fn srgb_vec3((r, g, b): (u8, u8, u8)) -> Vec3 {
    Vec3::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

pub fn vec3_srgb(v: Vec3) -> (u8, u8, u8) {
    (
        (v.x.clamp(0.0, 1.0) * 255.0).round() as u8,
        (v.y.clamp(0.0, 1.0) * 255.0).round() as u8,
        (v.z.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn misturar_f32(slot: &mut Option<f32>, base: f32, alvo: Option<f32>, t: f32) {
    if let Some(a) = alvo {
        let atual = slot.unwrap_or(base);
        *slot = Some(atual + (a - atual) * t);
    }
}

fn misturar_cor(slot: &mut Option<Vec3>, base: (u8, u8, u8), alvo: Option<(u8, u8, u8)>, t: f32) {
    if let Some(a) = alvo {
        let atual = slot.unwrap_or_else(|| srgb_vec3(base));
        *slot = Some(atual.lerp(srgb_vec3(a), t));
    }
}

/// Valores-base da cena usados como ponto de partida da interpolação.
#[derive(Debug, Clone, Copy)]
pub struct BaseVolumeVisual {
    pub ambiente_cor: (u8, u8, u8),
    pub ambiente_intensidade: f32,
    pub neblina_cor: (u8, u8, u8),
    pub neblina_inicio: f32,
    pub neblina_fim: f32,
    pub neblina_densidade: f32,
    pub neblina_altura_cor: (u8, u8, u8),
    pub neblina_altura_densidade: f32,
    pub exposicao: f32,
    pub saturacao: f32,
    pub contraste: f32,
    pub temperatura: f32,
    pub matiz: f32,
    pub vinheta: f32,
    pub aberracao: f32,
    pub bloom_intensidade: f32,
    pub bloom_limiar: f32,
}

impl Default for BaseVolumeVisual {
    fn default() -> Self {
        Self {
            ambiente_cor: (255, 255, 255),
            ambiente_intensidade: 1.0,
            neblina_cor: (180, 195, 210),
            neblina_inicio: 10.0,
            neblina_fim: 60.0,
            neblina_densidade: 0.02,
            neblina_altura_cor: (180, 195, 210),
            neblina_altura_densidade: 0.0,
            exposicao: 0.0,
            saturacao: 1.0,
            contraste: 1.0,
            temperatura: 0.0,
            matiz: 0.0,
            vinheta: 0.0,
            aberracao: 0.0,
            bloom_intensidade: 0.0,
            bloom_limiar: 1.0,
        }
    }
}

/// Avalia todos os `VolumeVisual` em `ponto` (em ordem crescente de prioridade) sobre `base`.
pub fn avaliar_volumes(
    ponto: Vec3,
    base: &BaseVolumeVisual,
    volumes: &[(Vec3, Quat, Vec3, &VolumeVisual)],
) -> ResultadoVolumeVisual {
    let mut ativos: Vec<(i32, f32, &VolumeVisual)> = volumes
        .iter()
        .filter_map(|&(escala, rot, pos, vol)| {
            let t = vol.influencia(ponto, escala, rot, pos);
            (t > 1e-4).then_some((vol.prioridade, t, vol))
        })
        .collect();
    if ativos.is_empty() {
        return ResultadoVolumeVisual::default();
    }
    ativos.sort_by_key(|(prio, _, _)| *prio);

    let mut res = ResultadoVolumeVisual {
        tem_influencia: true,
        ..default()
    };
    for (_, t, vol) in ativos {
        misturar_cor(
            &mut res.ambiente_cor,
            base.ambiente_cor,
            vol.ambiente_cor,
            t,
        );
        misturar_f32(
            &mut res.ambiente_intensidade,
            base.ambiente_intensidade,
            vol.ambiente_intensidade,
            t,
        );
        misturar_cor(&mut res.neblina_cor, base.neblina_cor, vol.neblina_cor, t);
        misturar_f32(
            &mut res.neblina_inicio,
            base.neblina_inicio,
            vol.neblina_inicio,
            t,
        );
        misturar_f32(&mut res.neblina_fim, base.neblina_fim, vol.neblina_fim, t);
        misturar_f32(
            &mut res.neblina_densidade,
            base.neblina_densidade,
            vol.neblina_densidade,
            t,
        );
        misturar_cor(
            &mut res.neblina_altura_cor,
            base.neblina_altura_cor,
            vol.neblina_altura_cor,
            t,
        );
        misturar_f32(
            &mut res.neblina_altura_densidade,
            base.neblina_altura_densidade,
            vol.neblina_altura_densidade,
            t,
        );
        if let Some(p) = &vol.pos {
            misturar_f32(&mut res.exposicao, base.exposicao, p.exposicao, t);
            misturar_f32(&mut res.saturacao, base.saturacao, p.saturacao, t);
            misturar_f32(&mut res.contraste, base.contraste, p.contraste, t);
            misturar_f32(&mut res.temperatura, base.temperatura, p.temperatura, t);
            misturar_f32(&mut res.matiz, base.matiz, p.matiz, t);
            misturar_f32(&mut res.vinheta, base.vinheta, p.vinheta, t);
            misturar_f32(&mut res.aberracao, base.aberracao, p.aberracao, t);
        }
        misturar_f32(
            &mut res.bloom_intensidade,
            base.bloom_intensidade,
            vol.bloom_intensidade,
            t,
        );
        misturar_f32(
            &mut res.bloom_limiar,
            base.bloom_limiar,
            vol.bloom_limiar,
            t,
        );
        for (chave, &val) in &vol.parametros_pos {
            res.parametros_pos
                .entry(chave.clone())
                .and_modify(|(v, w)| {
                    *v += (val - *v) * t;
                    *w = (*w + t).clamp(0.0, 1.0);
                })
                .or_insert((val, t));
        }
    }
    res
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn volume_caixa_e_esfera_interpolam_suavemente_na_borda() {
        let vol = VolumeVisual {
            modo: ModoVolumeVisual::Caixa,
            peso: 1.0,
            distancia_transicao: 4.0,
            ..default()
        };
        let esc = Vec3::splat(4.0); // meia = 2.0
        // Dentro da caixa -> peso 1.0
        assert!(
            (vol.influencia(Vec3::new(1.0, 0.0, 0.0), esc, Quat::IDENTITY, Vec3::ZERO) - 1.0).abs()
                < 1e-4
        );
        // Metade da distância de transição (x = 4.0 -> dist = 2.0 / 4.0 = 0.5 -> smoothstep(0.5) = 0.5)
        assert!(
            (vol.influencia(Vec3::new(4.0, 0.0, 0.0), esc, Quat::IDENTITY, Vec3::ZERO) - 0.5).abs()
                < 1e-4
        );
        // Além da distância de transição -> 0.0
        assert_eq!(
            vol.influencia(Vec3::new(7.0, 0.0, 0.0), esc, Quat::IDENTITY, Vec3::ZERO),
            0.0
        );

        let esfera = VolumeVisual {
            modo: ModoVolumeVisual::Esfera,
            peso: 0.8,
            distancia_transicao: 2.0,
            ..default()
        };
        assert!(
            (esfera.influencia(Vec3::ZERO, Vec3::splat(6.0), Quat::IDENTITY, Vec3::ZERO) - 0.8)
                .abs()
                < 1e-4
        );
        assert!(
            (esfera.influencia(
                Vec3::new(4.0, 0.0, 0.0),
                Vec3::splat(6.0),
                Quat::IDENTITY,
                Vec3::ZERO
            ) - 0.4)
                .abs()
                < 1e-4
        );
    }

    #[test]
    fn prioridade_maior_prevalece_sobre_volume_global() {
        let global = VolumeVisual {
            modo: ModoVolumeVisual::Global,
            prioridade: 0,
            peso: 1.0,
            pos: Some(AjustePosVolume {
                exposicao: Some(-1.0),
                saturacao: Some(0.5),
                ..default()
            }),
            ..default()
        };
        let cripta = VolumeVisual {
            modo: ModoVolumeVisual::Caixa,
            prioridade: 10,
            peso: 1.0,
            distancia_transicao: 2.0,
            pos: Some(AjustePosVolume {
                exposicao: Some(-2.5),
                ..default()
            }),
            ..default()
        };
        let base = BaseVolumeVisual::default();
        let res = avaliar_volumes(
            Vec3::ZERO,
            &base,
            &[
                (Vec3::ONE, Quat::IDENTITY, Vec3::ZERO, &cripta),
                (Vec3::ONE, Quat::IDENTITY, Vec3::ZERO, &global),
            ],
        );
        assert!(res.tem_influencia);
        assert!((res.exposicao.unwrap() - (-2.5)).abs() < 1e-4);
        assert!((res.saturacao.unwrap() - 0.5).abs() < 1e-4);
    }
}
