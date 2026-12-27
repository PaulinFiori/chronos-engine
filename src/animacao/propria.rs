//! Animações montadas no editor, com quadros-chave de posição, giro, escala e
//! cor, para objetos com ou sem modelo. Os valores são em relação ao começo.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Propria {
    /// Segundos.
    pub duracao: f32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chaves: Vec<Chave>,
}

impl Default for Propria {
    fn default() -> Self {
        Self {
            duracao: 1.0,
            chaves: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Chave {
    /// Segundos desde o começo.
    pub tempo: f32,
    /// Quanto se desloca, em unidades do mundo.
    pub posicao: (f32, f32, f32),
    /// Quanto gira, em graus (ordem YXZ).
    pub giro: (f32, f32, f32),
    /// Quantas vezes o tamanho do começo.
    pub escala: (f32, f32, f32),
    /// Sem cor, fica a do objeto.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cor: Option<(u8, u8, u8)>,
    /// Acelera e freia até a próxima chave.
    pub suave: bool,
}

impl Default for Chave {
    fn default() -> Self {
        Self {
            tempo: 0.0,
            posicao: (0.0, 0.0, 0.0),
            giro: (0.0, 0.0, 0.0),
            escala: (1.0, 1.0, 1.0),
            cor: None,
            suave: false,
        }
    }
}

/// Onde a animação está num instante.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Valores {
    pub posicao: Vec3,
    /// Graus.
    pub giro: Vec3,
    pub escala: Vec3,
    pub cor: Option<Vec3>,
}

impl Default for Valores {
    fn default() -> Self {
        Self {
            posicao: Vec3::ZERO,
            giro: Vec3::ZERO,
            escala: Vec3::ONE,
            cor: None,
        }
    }
}

impl Valores {
    pub fn rotacao(&self) -> Quat {
        let g = self.giro;
        Quat::from_euler(
            EulerRot::YXZ,
            g.y.to_radians(),
            g.x.to_radians(),
            g.z.to_radians(),
        )
    }

    /// Aproxima de `outro` pela fração `f`.
    pub fn misturar(&mut self, outro: Valores, f: f32) {
        self.posicao = self.posicao.lerp(outro.posicao, f);
        self.giro = self.giro.lerp(outro.giro, f);
        self.escala = self.escala.lerp(outro.escala, f);
        self.cor = match (self.cor, outro.cor) {
            (Some(a), Some(b)) => Some(a.lerp(b, f)),
            (a, b) => b.or(a),
        };
    }
}

fn valores_da(chave: &Chave) -> Valores {
    let cor = |c: (u8, u8, u8)| Vec3::new(c.0.into(), c.1.into(), c.2.into());
    Valores {
        posicao: chave.posicao.into(),
        giro: chave.giro.into(),
        escala: chave.escala.into(),
        cor: chave.cor.map(cor),
    }
}

impl Propria {
    /// Sobe e desce em um segundo: um ponto de partida que já se vê.
    pub fn pulando() -> Self {
        let chave = |tempo, y| Chave {
            tempo,
            posicao: (0.0, y, 0.0),
            suave: true,
            ..Default::default()
        };
        Self {
            duracao: 1.0,
            chaves: vec![chave(0.0, 0.0), chave(0.5, 0.5), chave(1.0, 0.0)],
        }
    }

    pub fn em(&self, tempo: f32) -> Valores {
        let mut chaves: Vec<&Chave> = self.chaves.iter().collect();
        chaves.sort_by(|a, b| a.tempo.total_cmp(&b.tempo));
        let Some(proxima) = chaves.iter().position(|c| c.tempo > tempo) else {
            return chaves
                .last()
                .map_or_else(Valores::default, |c| valores_da(c));
        };
        if proxima == 0 {
            return valores_da(chaves[0]);
        }
        let (antes, depois) = (chaves[proxima - 1], chaves[proxima]);
        let mut f = (tempo - antes.tempo) / (depois.tempo - antes.tempo).max(1e-5);
        if antes.suave {
            f = f * f * (3.0 - 2.0 * f);
        }
        let mut valores = valores_da(antes);
        valores.misturar(valores_da(depois), f);
        valores
    }
}
