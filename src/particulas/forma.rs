//! Onde as partículas nascem e para onde saem.

use std::f32::consts::TAU;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::{Emissor, Particulas};
use crate::fisica::Triangulos;

/// `raio` vale para a esfera, a base do cone e o anel.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum FormaDeEmissao {
    #[default]
    Esfera,
    /// Nascem numa base redonda; as da borda saem mais abertas.
    Cone,
    Caixa {
        tamanho: (f32, f32, f32),
    },
    /// Na borda de um círculo, saindo para fora.
    Anel,
    /// Na superfície do próprio objeto, saindo dela.
    Malha,
}

impl FormaDeEmissao {
    pub fn e_esfera(&self) -> bool {
        *self == Self::Esfera
    }
}

/// Os triângulos de um objeto, para sortear pontos pela área.
pub struct Superficie {
    triangulos: Vec<[Vec3; 3]>,
    /// Área somada até cada um, inclusive.
    areas: Vec<f32>,
}

impl Superficie {
    pub fn de(t: &Triangulos) -> Self {
        let mut triangulos = Vec::with_capacity(t.indices.len());
        let mut areas = Vec::with_capacity(t.indices.len());
        let mut soma = 0.0;
        for indices in &t.indices {
            let [a, b, c] = indices.map(|i| t.vertices[i as usize]);
            soma += (b - a).cross(c - a).length() / 2.0;
            triangulos.push([a, b, c]);
            areas.push(soma);
        }
        Self { triangulos, areas }
    }

    /// Três números de 0 a 1 dão um ponto e a normal dele.
    fn ponto(&self, qual: f32, u: f32, v: f32) -> Option<(Vec3, Vec3)> {
        let alvo = qual * self.areas.last()?;
        let i = self.areas.partition_point(|a| *a < alvo);
        let [a, b, c] = *self.triangulos.get(i.min(self.triangulos.len() - 1))?;
        let (u, v) = if u + v > 1.0 {
            (1.0 - u, 1.0 - v)
        } else {
            (u, v)
        };
        let normal = (b - a).cross(c - a).normalize_or_zero();
        Some((a + (b - a) * u + (c - a) * v, normal))
    }
}

impl Emissor {
    /// Onde a próxima nasce (a partir do centro, já girado) e a direção em que
    /// sai (no espaço do objeto).
    pub(super) fn nascer(
        &mut self,
        p: &Particulas,
        objeto: &Transform,
        eixo: Vec3,
    ) -> (Vec3, Vec3) {
        // Dois eixos da base, perpendiculares à direção.
        let base = Quat::from_rotation_arc(Vec3::Y, eixo);
        match p.emissao {
            FormaDeEmissao::Esfera => {
                let desvio = if p.raio > 0.0 {
                    self.no_cone(Vec3::Y, 180.0) * p.raio * self.sortear().cbrt()
                } else {
                    Vec3::ZERO
                };
                (desvio, self.no_cone(eixo, p.abertura))
            }
            FormaDeEmissao::Cone => {
                let fora = self.sortear().sqrt();
                let volta = self.sortear() * TAU;
                let radial = base * Vec3::new(volta.cos(), 0.0, volta.sin());
                let angulo = p.abertura.clamp(0.0, 180.0).to_radians() * fora;
                let direcao = eixo * angulo.cos() + radial * angulo.sin();
                (objeto.rotation * (radial * p.raio * fora), direcao)
            }
            FormaDeEmissao::Caixa { tamanho } => {
                let mut lado = || self.sortear() - 0.5;
                let dentro = Vec3::new(lado(), lado(), lado()) * Vec3::from(tamanho);
                (objeto.rotation * dentro, self.no_cone(eixo, p.abertura))
            }
            FormaDeEmissao::Anel => {
                let volta = self.sortear() * TAU;
                let radial = base * Vec3::new(volta.cos(), 0.0, volta.sin());
                let direcao = self.no_cone(radial, p.abertura);
                (objeto.rotation * (radial * p.raio), direcao)
            }
            FormaDeEmissao::Malha => {
                let (qual, u, v) = (self.sortear(), self.sortear(), self.sortear());
                let ponto = self.superficie.as_ref().and_then(|s| s.ponto(qual, u, v));
                let Some((ponto, normal)) = ponto else {
                    return (Vec3::ZERO, self.no_cone(eixo, p.abertura));
                };
                let normal = normal.try_normalize().unwrap_or(eixo);
                let direcao = self.no_cone(normal, p.abertura);
                (objeto.rotation * (ponto * objeto.scale), direcao)
            }
        }
    }
}
