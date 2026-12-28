//! Terreno: um campo de alturas com até quatro camadas de textura, guardado em
//! `assets/terrenos/`. A geometria e os pincéis ficam aqui; o desenho, em
//! `terreno/desenho.rs`.

mod desenho;
#[cfg(test)]
mod testes;

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use serde::{Deserialize, Serialize};

pub use desenho::TerrenoPlugin;

use crate::{
    fisica::Triangulos,
    guardados::{Dados, Guardados},
};

/// Os terrenos do projeto, lidos uma vez.
pub type Relevos = Guardados<Relevo>;

/// Quantos vértices um lado pode ter.
pub const RESOLUCOES: [u32; 4] = [65, 129, 257, 513];
pub const CAMADAS: usize = 4;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Camada {
    /// Relativo a `assets/`; vazio é só a cor.
    pub textura: String,
    /// Multiplica a textura.
    pub cor: (u8, u8, u8),
    /// Quantos metros uma repetição da textura cobre.
    pub metros: f32,
}

impl Default for Camada {
    fn default() -> Self {
        Self {
            textura: String::new(),
            cor: (110, 140, 80),
            metros: 4.0,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Relevo {
    /// Lado do quadrado, em metros, centrado no objeto.
    pub tamanho: f32,
    /// Vértices de cada lado.
    pub resolucao: u32,
    /// Linha a linha, de -z para +z e, nela, de -x para +x.
    pub alturas: Vec<f32>,
    #[serde(default)]
    pub camadas: Vec<Camada>,
    /// Quanto de cada camada há em cada vértice. Vazio é tudo na primeira.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pesos: Vec<(u8, u8, u8, u8)>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Pincel {
    Elevar,
    Baixar,
    /// Aproxima cada ponto da média dos vizinhos.
    Suavizar,
    /// Leva o relevo à altura dada.
    Nivelar(f32),
    /// Pinta a camada, de 0 a 3.
    Pintar(usize),
}

impl Relevo {
    pub fn novo(tamanho: f32, resolucao: u32) -> Self {
        let camada = |cor, metros| Camada {
            cor,
            metros,
            ..default()
        };
        Self {
            tamanho,
            resolucao,
            alturas: vec![0.0; (resolucao * resolucao) as usize],
            camadas: vec![
                camada((110, 140, 80), 4.0),
                camada((140, 110, 80), 4.0),
                camada((130, 130, 130), 6.0),
                camada((225, 215, 180), 4.0),
            ],
            pesos: Vec::new(),
        }
    }

    pub fn conferir(&self) -> Result<(), String> {
        if !(self.tamanho >= 1.0 && self.tamanho <= 4096.0) {
            return Err("o tamanho vai de 1 a 4096 metros".into());
        }
        if !RESOLUCOES.contains(&self.resolucao) {
            return Err(format!("a resolução é uma de {RESOLUCOES:?}"));
        }
        let total = (self.resolucao * self.resolucao) as usize;
        if self.alturas.len() != total || self.alturas.iter().any(|a| !a.is_finite()) {
            return Err(format!("são {total} alturas, todas números"));
        }
        if !self.pesos.is_empty() && self.pesos.len() != total {
            return Err(format!("são {total} pesos, ou nenhum"));
        }
        if self.camadas.len() > CAMADAS
            || self
                .camadas
                .iter()
                .any(|c| c.metros.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater))
        {
            return Err("são até 4 camadas, com `metros` maior que zero".into());
        }
        Ok(())
    }

    /// Distância entre dois vértices vizinhos.
    pub fn passo(&self) -> f32 {
        self.tamanho / (self.resolucao - 1) as f32
    }

    fn indice(&self, x: u32, z: u32) -> usize {
        (z * self.resolucao + x) as usize
    }

    fn altura(&self, x: u32, z: u32) -> f32 {
        self.alturas[self.indice(x, z)]
    }

    /// Onde fica um vértice, em relação ao objeto.
    pub fn ponto(&self, x: u32, z: u32) -> Vec3 {
        let meio = self.tamanho / 2.0;
        Vec3::new(
            x as f32 * self.passo() - meio,
            self.altura(x, z),
            z as f32 * self.passo() - meio,
        )
    }

    /// A altura num ponto qualquer, pelos mesmos triângulos da malha. `None`
    /// fora do terreno.
    pub fn altura_em(&self, x: f32, z: f32) -> Option<f32> {
        let meio = self.tamanho / 2.0;
        let (u, v) = ((x + meio) / self.passo(), (z + meio) / self.passo());
        let ultimo = (self.resolucao - 1) as f32;
        if !(0.0..=ultimo).contains(&u) || !(0.0..=ultimo).contains(&v) {
            return None;
        }
        let (i, k) = (
            (u as u32).min(self.resolucao - 2),
            (v as u32).min(self.resolucao - 2),
        );
        let (fu, fv) = (u - i as f32, v - k as f32);
        let (b, c) = (self.altura(i + 1, k), self.altura(i, k + 1));
        Some(if fu + fv <= 1.0 {
            let a = self.altura(i, k);
            a + (b - a) * fu + (c - a) * fv
        } else {
            let d = self.altura(i + 1, k + 1);
            d + (c - d) * (1.0 - fu) + (b - d) * (1.0 - fv)
        })
    }

    pub fn normal(&self, x: u32, z: u32) -> Vec3 {
        let ultimo = self.resolucao - 1;
        let (a, b) = (x.saturating_sub(1), (x + 1).min(ultimo));
        let (c, d) = (z.saturating_sub(1), (z + 1).min(ultimo));
        let inclina_x = (self.altura(b, z) - self.altura(a, z)) / ((b - a) as f32 * self.passo());
        let inclina_z = (self.altura(x, d) - self.altura(x, c)) / ((d - c) as f32 * self.passo());
        Vec3::new(-inclina_x, 1.0, -inclina_z).normalize()
    }

    /// Onde um raio (nas medidas do objeto) toca o relevo.
    pub fn atingir(&self, origem: Vec3, direcao: Vec3) -> Option<Vec3> {
        let direcao = direcao.normalize_or_zero();
        let passo = self.passo() / 2.0;
        let alcance = self.tamanho * 3.0 + origem.length();
        let mut antes: Option<Vec3> = None;
        let mut t = 0.0;
        while t < alcance {
            let p = origem + direcao * t;
            let abaixo = self.altura_em(p.x, p.z).is_some_and(|h| p.y <= h);
            if abaixo {
                // Entre o último ponto acima e este, por bissecção.
                let (mut a, mut b) = (antes?, p);
                for _ in 0..12 {
                    let m = a.lerp(b, 0.5);
                    if self.altura_em(m.x, m.z).is_some_and(|h| m.y <= h) {
                        b = m;
                    } else {
                        a = m;
                    }
                }
                return Some(b);
            }
            antes = Some(p);
            t += passo;
        }
        None
    }

    fn peso(&self, i: usize) -> [f32; 4] {
        let (a, b, c, d) = self.pesos.get(i).copied().unwrap_or((255, 0, 0, 0));
        [a, b, c, d].map(|p| p as f32 / 255.0)
    }

    /// Uma pincelada. `centro` é (x, z) nas medidas do objeto; `forca` é quanto
    /// anda no meio do pincel: metros ao elevar e baixar, fração nos outros.
    pub fn pincelar(&mut self, pincel: Pincel, centro: Vec2, raio: f32, forca: f32) {
        let meio = self.tamanho / 2.0;
        let passo = self.passo();
        let ultimo = self.resolucao as i64 - 1;
        let faixa = |c: f32| {
            let de = ((c - raio + meio) / passo).ceil() as i64;
            let ate = ((c + raio + meio) / passo).floor() as i64;
            de.max(0)..=ate.min(ultimo)
        };
        // Suavizar lê os vizinhos como estavam antes da pincelada.
        let antes = (pincel == Pincel::Suavizar).then(|| self.alturas.clone());
        if matches!(pincel, Pincel::Pintar(_)) && self.pesos.is_empty() {
            self.pesos = vec![(255, 0, 0, 0); self.alturas.len()];
        }
        for z in faixa(centro.y) {
            for x in faixa(centro.x) {
                let (x, z) = (x as u32, z as u32);
                let onde = Vec2::new(x as f32 * passo - meio, z as f32 * passo - meio);
                let longe = onde.distance(centro) / raio.max(0.001);
                if longe > 1.0 {
                    continue;
                }
                // Cheio no meio e zero na borda, sem quina.
                let queda = 1.0 - longe * longe * (3.0 - 2.0 * longe);
                let parte = (forca * queda).clamp(0.0, 1.0);
                let i = self.indice(x, z);
                match pincel {
                    Pincel::Elevar => self.alturas[i] += forca * queda,
                    Pincel::Baixar => self.alturas[i] -= forca * queda,
                    Pincel::Nivelar(alvo) => {
                        self.alturas[i] += (alvo - self.alturas[i]) * parte;
                    }
                    Pincel::Suavizar => {
                        let antes = antes.as_ref().unwrap_or(&self.alturas);
                        let (mut soma, mut n) = (0.0, 0.0);
                        for (dx, dz) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1), (0, 0)] {
                            let (vx, vz) = (x as i64 + dx, z as i64 + dz);
                            if (0..=ultimo).contains(&vx) && (0..=ultimo).contains(&vz) {
                                soma += antes[self.indice(vx as u32, vz as u32)];
                                n += 1.0;
                            }
                        }
                        self.alturas[i] += (soma / n - self.alturas[i]) * parte;
                    }
                    Pincel::Pintar(camada) => {
                        let mut p = self.peso(i);
                        let camada = camada.min(CAMADAS - 1);
                        for (n, v) in p.iter_mut().enumerate() {
                            let alvo = if n == camada { 1.0 } else { 0.0 };
                            *v += (alvo - *v) * parte;
                        }
                        let soma: f32 = p.iter().sum();
                        let [a, b, c, d] = p.map(|v| (v / soma * 255.0).round() as u8);
                        self.pesos[i] = (a, b, c, d);
                    }
                }
            }
        }
    }

    /// Troca o relevo por morros: ruído somado em quatro escalas.
    pub fn gerar(&mut self, semente: u32, altura: f32, largura_dos_morros: f32) {
        let largura = largura_dos_morros.max(self.passo());
        for z in 0..self.resolucao {
            for x in 0..self.resolucao {
                let p = self.ponto(x, z);
                let (mut soma, mut peso, mut escala) = (0.0, 1.0, 1.0 / largura);
                for oitava in 0..4 {
                    soma += ruido(p.x * escala, p.z * escala, semente + oitava) * peso;
                    peso *= 0.5;
                    escala *= 2.0;
                }
                let i = self.indice(x, z);
                self.alturas[i] = soma / 1.875 * altura;
            }
        }
    }

    /// Muda o número de vértices, mantendo o relevo e a pintura.
    pub fn redimensionar(&mut self, resolucao: u32) {
        let antigo = self.clone();
        self.resolucao = resolucao;
        let total = (resolucao * resolucao) as usize;
        self.alturas = vec![0.0; total];
        self.pesos = Vec::new();
        if !antigo.pesos.is_empty() {
            self.pesos = vec![(255, 0, 0, 0); total];
        }
        let meio = self.tamanho / 2.0;
        for z in 0..resolucao {
            for x in 0..resolucao {
                let i = self.indice(x, z);
                let (px, pz) = (
                    (x as f32 * self.passo() - meio).clamp(-meio, meio),
                    (z as f32 * self.passo() - meio).clamp(-meio, meio),
                );
                self.alturas[i] = antigo.altura_em(px, pz).unwrap_or(0.0);
                if !antigo.pesos.is_empty() {
                    let perto = |c: f32| {
                        ((c + meio) / antigo.passo())
                            .round()
                            .clamp(0.0, (antigo.resolucao - 1) as f32)
                            as u32
                    };
                    self.pesos[i] = antigo.pesos[antigo.indice(perto(px), perto(pz))];
                }
            }
        }
    }

    fn indices(&self) -> Vec<u32> {
        let mut indices = Vec::new();
        for z in 0..self.resolucao - 1 {
            for x in 0..self.resolucao - 1 {
                let a = z * self.resolucao + x;
                let (b, c, d) = (a + 1, a + self.resolucao, a + self.resolucao + 1);
                indices.extend([a, c, b, b, c, d]);
            }
        }
        indices
    }

    fn vertices(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        (0..self.resolucao).flat_map(move |z| (0..self.resolucao).map(move |x| (x, z)))
    }

    pub fn triangulos(&self) -> Triangulos {
        Triangulos {
            vertices: self.vertices().map(|(x, z)| self.ponto(x, z)).collect(),
            indices: self.indices().as_chunks::<3>().0.to_vec(),
        }
    }

    /// A malha desenhada. Os pesos das camadas vão na cor dos vértices; o
    /// segundo UV serve à luz pré-calculada.
    pub fn malha(&self) -> Mesh {
        let ultimo = (self.resolucao - 1) as f32;
        let uv: Vec<[f32; 2]> = self
            .vertices()
            .map(|(x, z)| [x as f32 / ultimo, z as f32 / ultimo])
            .collect();
        let mut malha = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            self.vertices()
                .map(|(x, z)| self.ponto(x, z).to_array())
                .collect::<Vec<_>>(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            self.vertices()
                .map(|(x, z)| self.normal(x, z).to_array())
                .collect::<Vec<_>>(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, uv)
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_COLOR,
            (0..self.alturas.len())
                .map(|i| self.peso(i))
                .collect::<Vec<_>>(),
        )
        .with_inserted_indices(Indices::U32(self.indices()));
        if let Err(erro) = malha.generate_tangents() {
            warn!("tangentes do terreno: {erro}");
        }
        malha
    }
}

/// Ruído suave entre -1 e 1.
pub fn ruido(x: f32, z: f32, semente: u32) -> f32 {
    let canto = |i: i32, k: i32| {
        let mut h = (i as u32).wrapping_mul(0x8da6_b343)
            ^ (k as u32).wrapping_mul(0xd816_3841)
            ^ semente.wrapping_mul(0xcb1a_b31f);
        h ^= h >> 13;
        h = h.wrapping_mul(0x7e3f_97a5);
        h ^= h >> 16;
        h as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let (i, k) = (x.floor() as i32, z.floor() as i32);
    let suave = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (suave(x - i as f32), suave(z - k as f32));
    let a = canto(i, k).lerp(canto(i + 1, k), u);
    let b = canto(i, k + 1).lerp(canto(i + 1, k + 1), u);
    a.lerp(b, v)
}

impl Dados for Relevo {
    fn conferir(&self) -> Result<(), String> {
        Relevo::conferir(self)
    }
}
