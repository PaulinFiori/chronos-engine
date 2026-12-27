//! Vegetação e outros objetos espalhados em massa (grama, árvores, pedras):
//! um arquivo de `assets/vegetacao/` diz o que há para plantar e onde cada
//! muda está. Não são objetos da cena: não têm script nem aparecem na
//! Hierarquia.

mod desenho;
#[cfg(test)]
mod testes;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

pub use desenho::VegetacaoPlugin;

use crate::{
    fisica::Triangulos,
    guardados::{Dados, Guardados},
};

pub type Plantios = Guardados<Plantio>;

/// Quantas mudas cabem num arquivo.
pub const LIMITE: usize = 20_000;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum Forma {
    /// Duas placas cruzadas, para capim com textura recortada.
    #[default]
    Placas,
    Cone,
    Caixa,
    Esfera,
    Cilindro,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Especie {
    pub nome: String,
    /// Um `.glb` ou `.gltf`; com ele, a forma e o material não valem.
    pub modelo: String,
    pub forma: Forma,
    /// Largura e altura, em metros, das formas.
    pub tamanho: (f32, f32),
    pub cor: (u8, u8, u8),
    /// Um `.ron` de `materiais/`, sem shader; vazio é só a cor.
    pub material: String,
    /// Cada muda sorteia um tamanho neste intervalo.
    pub escala: (f32, f32),
    /// Raio do tronco que colide; zero é atravessável.
    pub colisor: f32,
    /// Além desta distância a muda não é desenhada; zero é sempre.
    pub distancia: f32,
    pub sombra: bool,
}

impl Default for Especie {
    fn default() -> Self {
        Self {
            nome: "Capim".into(),
            modelo: String::new(),
            forma: Forma::Placas,
            tamanho: (0.5, 0.5),
            cor: (90, 140, 60),
            material: String::new(),
            escala: (0.8, 1.2),
            colisor: 0.0,
            distancia: 0.0,
            sombra: true,
        }
    }
}

/// Uma muda plantada, em relação ao objeto.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Muda(
    /// Qual espécie.
    pub u8,
    pub f32,
    pub f32,
    pub f32,
    /// Giro em volta da vertical, em graus.
    pub f32,
    pub f32,
);

impl Muda {
    pub fn onde(&self) -> Vec3 {
        Vec3::new(self.1, self.2, self.3)
    }

    pub fn transform(&self) -> Transform {
        Transform::from_translation(self.onde())
            .with_rotation(Quat::from_rotation_y(self.4.to_radians()))
            .with_scale(Vec3::splat(self.5))
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Plantio {
    pub especies: Vec<Especie>,
    pub mudas: Vec<Muda>,
}

impl Dados for Plantio {
    fn conferir(&self) -> Result<(), String> {
        if self.especies.len() > 64 {
            return Err("são até 64 espécies".into());
        }
        if self.mudas.len() > LIMITE {
            return Err(format!("são até {LIMITE} mudas"));
        }
        let ruim = |e: &Especie| {
            !(e.tamanho.0 > 0.0
                && e.tamanho.1 > 0.0
                && e.escala.0 > 0.0
                && e.escala.1 >= e.escala.0)
                || !(e.colisor >= 0.0 && e.distancia >= 0.0)
        };
        if self.especies.iter().any(ruim) {
            return Err("tamanho e escala são maiores que zero, na ordem".into());
        }
        let numeros = |m: &Muda| [m.1, m.2, m.3, m.4, m.5].iter().all(|n| n.is_finite());
        if !self
            .mudas
            .iter()
            .all(|m| (m.0 as usize) < self.especies.len() && numeros(m))
        {
            return Err("há muda de uma espécie que não existe".into());
        }
        Ok(())
    }
}

impl Plantio {
    /// Espalha mudas das espécies dentro de um círculo, sobre o chão que
    /// `altura` devolver, sem juntar mais que `densidade` por metro quadrado.
    pub fn plantar(
        &mut self,
        especies: &[usize],
        centro: Vec2,
        raio: f32,
        densidade: f32,
        semente: u32,
        altura: impl Fn(Vec2) -> Option<f32>,
    ) -> usize {
        let especies: Vec<usize> = especies
            .iter()
            .copied()
            .filter(|&e| e < self.especies.len())
            .collect();
        if especies.is_empty() || densidade <= 0.0 {
            return 0;
        }
        let querem = (densidade * std::f32::consts::PI * raio * raio).ceil() as usize;
        // O menor espaço entre duas mudas que ainda cabe a densidade.
        let perto = 0.7 / densidade.sqrt();
        let mut ha = self
            .mudas
            .iter()
            .filter(|m| Vec2::new(m.1, m.3).distance(centro) <= raio)
            .count();
        let mut sorte = Sorte::nova(semente);
        let mut novas = 0;
        for _ in 0..querem * 4 {
            if ha >= querem || self.mudas.len() >= LIMITE {
                break;
            }
            let distancia = raio * sorte.proximo().sqrt();
            let angulo = sorte.proximo() * std::f32::consts::TAU;
            let p = centro + Vec2::from_angle(angulo) * distancia;
            if self
                .mudas
                .iter()
                .any(|m| Vec2::new(m.1, m.3).distance_squared(p) < perto * perto)
            {
                continue;
            }
            let Some(y) = altura(p) else {
                continue;
            };
            let qual =
                especies[(sorte.proximo() * especies.len() as f32) as usize % especies.len()];
            let (de, ate) = self.especies[qual].escala;
            let escala = de + (ate - de) * sorte.proximo();
            let giro = sorte.proximo() * 360.0;
            self.mudas.push(Muda(qual as u8, p.x, y, p.y, giro, escala));
            ha += 1;
            novas += 1;
        }
        novas
    }

    /// Arranca as mudas dentro do círculo.
    pub fn arrancar(&mut self, centro: Vec2, raio: f32) -> usize {
        let antes = self.mudas.len();
        self.mudas
            .retain(|m| Vec2::new(m.1, m.3).distance(centro) > raio);
        antes - self.mudas.len()
    }

    /// Os troncos que colidem, como prismas, para a física e a navegação.
    pub fn triangulos(&self) -> Triangulos {
        const LADOS: u32 = 6;
        let mut tudo = Triangulos::default();
        for muda in &self.mudas {
            let especie = &self.especies[muda.0 as usize];
            if especie.colisor <= 0.0 {
                continue;
            }
            let raio = especie.colisor * muda.5;
            let altura = especie.tamanho.1 * muda.5;
            let base = tudo.vertices.len() as u32;
            for andar in [0.0, altura] {
                for i in 0..LADOS {
                    let angulo = i as f32 / LADOS as f32 * std::f32::consts::TAU;
                    tudo.vertices.push(
                        muda.onde() + Vec3::new(angulo.cos() * raio, andar, angulo.sin() * raio),
                    );
                }
            }
            for i in 0..LADOS {
                let j = (i + 1) % LADOS;
                let (a, b) = (base + i, base + j);
                let (c, d) = (a + LADOS, b + LADOS);
                tudo.indices.extend([[a, c, b], [b, c, d]]);
            }
            for i in 1..LADOS - 1 {
                let topo = base + LADOS;
                tudo.indices.push([topo, topo + i + 1, topo + i]);
            }
        }
        tudo
    }
}

/// Números sorteados que se repetem com a mesma semente.
pub struct Sorte(u64);

impl Sorte {
    pub fn nova(semente: u32) -> Self {
        Self(0x9e37_79b9_7f4a_7c15 ^ (semente as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9))
    }

    /// De 0 a 1, sem o 1.
    pub fn proximo(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}
