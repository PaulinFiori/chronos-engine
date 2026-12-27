//! A área navegável como uma grade de pisos (pode haver vários por coluna) e a
//! busca de caminho nela. Só geometria: não sabe de objetos nem de física.

use std::{
    cmp::Ordering,
    collections::{BinaryHeap, HashMap, VecDeque},
};

use bevy::prelude::*;

use super::ConfigDaNavegacao;
use crate::fisica::Triangulos;

/// Teto de colunas, para uma cena enorme não travar o jogo.
const MAXIMO_DE_COLUNAS: usize = 1_500_000;
/// Pisos e tetos mais próximos que isto são o mesmo.
const JUNTOS: f32 = 0.05;

#[derive(Clone, Copy)]
struct No {
    coluna: (i32, i32),
    y: f32,
    /// Os oito vizinhos para onde se anda; `u32::MAX` é nenhum.
    vizinhos: [u32; 8],
}

const NENHUM: u32 = u32::MAX;
/// Os quatro primeiros são os retos.
const LADOS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// Uma caixa girada no mundo: obstáculo ou área.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caixa {
    pub centro: Vec3,
    pub meia: Vec3,
    pub giro: Quat,
}

impl Caixa {
    fn local(&self, ponto: Vec3) -> Vec3 {
        (self.giro.inverse() * (ponto - self.centro)).abs()
    }
}

/// Uma passagem que a grade não vê: salto ou descida. Pontos dos pés.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Salto {
    pub de: Vec3,
    pub ate: Vec3,
    pub ida_e_volta: bool,
    /// Quanto o arco sobe acima da linha reta.
    pub altura: f32,
}

/// O que muda durante o Play e não entra na grade.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Extras {
    pub obstaculos: Vec<Caixa>,
    /// A área e o multiplicador do custo de andar nela.
    pub areas: Vec<(Caixa, f32)>,
    pub saltos: Vec<Salto>,
}

/// Um ponto do caminho; com `salto`, chega-se a ele num arco dessa altura.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trecho {
    pub ponto: Vec3,
    pub salto: Option<f32>,
}

#[derive(Default)]
pub struct Grade {
    celula: f32,
    /// Medidas de quem anda nesta grade.
    raio: f32,
    altura: f32,
    origem: Vec2,
    colunas: (i32, i32),
    /// Os nós de cada coluna, em sequência: onde começam.
    inicio: Vec<u32>,
    nos: Vec<No>,
}

/// Um ponto da fila da busca, o de menor custo primeiro.
struct NaFila(f32, u32);

impl PartialEq for NaFila {
    fn eq(&self, outro: &Self) -> bool {
        self.cmp(outro) == Ordering::Equal
    }
}
impl Eq for NaFila {}
impl PartialOrd for NaFila {
    fn partial_cmp(&self, outro: &Self) -> Option<Ordering> {
        Some(self.cmp(outro))
    }
}
impl Ord for NaFila {
    fn cmp(&self, outro: &Self) -> Ordering {
        outro
            .0
            .total_cmp(&self.0)
            .then_with(|| outro.1.cmp(&self.1))
    }
}

/// Uma superfície atravessada pela vertical de uma coluna.
struct Superficie {
    y: f32,
    /// A componente vertical da normal: positiva é o lado de cima de um sólido.
    normal: f32,
}

impl Grade {
    pub fn construir(geometria: &Triangulos, config: &ConfigDaNavegacao) -> Self {
        let celula = config.celula.clamp(0.05, 2.0);
        let (mut minimo, mut maximo) = (Vec2::MAX, Vec2::MIN);
        for v in &geometria.vertices {
            minimo = minimo.min(v.xz());
            maximo = maximo.max(v.xz());
        }
        if geometria.indices.is_empty() || !minimo.is_finite() || !maximo.is_finite() {
            return Self::default();
        }
        let tamanho = ((maximo - minimo) / celula).ceil().max(Vec2::ONE);
        let colunas = (tamanho.x as i32, tamanho.y as i32);
        if colunas.0 as usize * colunas.1 as usize > MAXIMO_DE_COLUNAS {
            return Self::default();
        }
        let mut grade = Self {
            celula,
            raio: config.raio,
            altura: config.altura,
            origem: minimo,
            colunas,
            inicio: Vec::new(),
            nos: Vec::new(),
        };
        let superficies = grade.atravessar(geometria);
        grade.criar_nos(superficies, config);
        grade.ligar(config);
        grade.afastar_das_bordas(config.raio);
        grade.ligar(config);
        grade
    }

    fn centro(&self, (i, k): (i32, i32)) -> Vec2 {
        self.origem + (Vec2::new(i as f32, k as f32) + 0.5) * self.celula
    }

    fn indice(&self, (i, k): (i32, i32)) -> Option<usize> {
        (i >= 0 && k >= 0 && i < self.colunas.0 && k < self.colunas.1)
            .then(|| (k * self.colunas.0 + i) as usize)
    }

    fn nos_de(&self, coluna: (i32, i32)) -> std::ops::Range<u32> {
        self.indice(coluna)
            .map_or(0..0, |i| self.inicio[i]..self.inicio[i + 1])
    }

    fn atravessar(&self, geometria: &Triangulos) -> Vec<Vec<Superficie>> {
        let total = self.colunas.0 as usize * self.colunas.1 as usize;
        let mut colunas: Vec<Vec<Superficie>> = (0..total).map(|_| Vec::new()).collect();
        for t in &geometria.indices {
            let [a, b, c] = t.map(|i| geometria.vertices[i as usize]);
            let Some(normal) = (b - a).cross(c - a).try_normalize() else {
                continue;
            };
            // Parede em pé não é atravessada pela vertical.
            let area = (b.xz() - a.xz()).perp_dot(c.xz() - a.xz());
            if area.abs() < 1e-8 {
                continue;
            }
            let coluna = |p: Vec2| ((p - self.origem) / self.celula - 0.5).to_array();
            let [x0, z0] = coluna(a.xz().min(b.xz()).min(c.xz()));
            let [x1, z1] = coluna(a.xz().max(b.xz()).max(c.xz()));
            for k in (z0.ceil() as i32)..=(z1.floor() as i32) {
                for i in (x0.ceil() as i32)..=(x1.floor() as i32) {
                    let Some(indice) = self.indice((i, k)) else {
                        continue;
                    };
                    let p = self.centro((i, k));
                    let u = (p - a.xz()).perp_dot(c.xz() - a.xz()) / area;
                    let v = (b.xz() - a.xz()).perp_dot(p - a.xz()) / area;
                    if u < -1e-4 || v < -1e-4 || u + v > 1.0 + 1e-4 {
                        continue;
                    }
                    colunas[indice].push(Superficie {
                        y: a.y + (b.y - a.y) * u + (c.y - a.y) * v,
                        normal: normal.y,
                    });
                }
            }
        }
        colunas
    }

    /// Piso é um lado de cima pouco inclinado, fora de outro sólido e com
    /// altura livre.
    fn criar_nos(&mut self, mut colunas: Vec<Vec<Superficie>>, config: &ConfigDaNavegacao) {
        let inclinado = config.inclinacao.to_radians().cos() - 1e-3;
        for k in 0..self.colunas.1 {
            for i in 0..self.colunas.0 {
                self.inicio.push(self.nos.len() as u32);
                let superficies = &mut colunas[(k * self.colunas.0 + i) as usize];
                superficies.sort_by(|a, b| a.y.total_cmp(&b.y));
                let mut ultimo = f32::MIN;
                for (n, s) in superficies.iter().enumerate() {
                    if s.normal < inclinado || s.y - ultimo < JUNTOS {
                        continue;
                    }
                    let acima = superficies[n + 1..].iter().find(|o| o.y > s.y + JUNTOS);
                    // Ver o lado de cima de algo por baixo é estar dentro dele.
                    if acima.is_some_and(|o| o.normal > 0.0 || o.y - s.y < config.altura) {
                        continue;
                    }
                    ultimo = s.y;
                    self.nos.push(No {
                        coluna: (i, k),
                        y: s.y,
                        vizinhos: [NENHUM; 8],
                    });
                }
            }
        }
        self.inicio.push(self.nos.len() as u32);
    }

    fn ligar(&mut self, config: &ConfigDaNavegacao) {
        let subida = self.celula * config.inclinacao.to_radians().tan();
        let limite = config.degrau.max(subida) + 0.02;
        for n in 0..self.nos.len() {
            let No { coluna, y, .. } = self.nos[n];
            let mut vizinhos = [NENHUM; 8];
            for (lado, (di, dk)) in LADOS.iter().enumerate() {
                let outra = (coluna.0 + di, coluna.1 + dk);
                let mais_perto = self
                    .nos_de(outra)
                    .map(|v| (v, (self.nos[v as usize].y - y).abs()))
                    .filter(|(_, d)| *d <= limite)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((v, _)) = mais_perto {
                    vizinhos[lado] = v;
                }
            }
            // Na diagonal só se passa com os dois lados livres.
            for lado in 4..8 {
                let (di, dk) = LADOS[lado];
                let reto = |alvo: (i32, i32)| {
                    let n = LADOS.iter().position(|&l| l == alvo).unwrap_or(0);
                    vizinhos[n] != NENHUM
                };
                if !reto((di, 0)) || !reto((0, dk)) {
                    vizinhos[lado] = NENHUM;
                }
            }
            self.nos[n].vizinhos = vizinhos;
        }
    }

    /// Tira os nós em que o corpo do inimigo bateria numa parede ou beirada.
    fn afastar_das_bordas(&mut self, raio: f32) {
        let mut distancia = vec![f32::MAX; self.nos.len()];
        let mut fila = VecDeque::new();
        for (n, no) in self.nos.iter().enumerate() {
            if no.vizinhos[..4].contains(&NENHUM) {
                distancia[n] = self.celula / 2.0;
                fila.push_back(n);
            }
        }
        while let Some(n) = fila.pop_front() {
            for (lado, &v) in self.nos[n].vizinhos.iter().enumerate() {
                if v == NENHUM {
                    continue;
                }
                let passo = if lado < 4 { 1.0 } else { 1.414 };
                let nova = distancia[n] + passo * self.celula;
                if nova < distancia[v as usize] && nova < raio + self.celula {
                    distancia[v as usize] = nova;
                    fila.push_back(v as usize);
                }
            }
        }
        // Um quarto de célula de folga, para portas estreitas não sumirem.
        let minimo = raio - self.celula / 4.0;
        let mut ficam = Vec::new();
        let mut inicio = Vec::with_capacity(self.inicio.len());
        for coluna in self.inicio.windows(2) {
            inicio.push(ficam.len() as u32);
            let nos = coluna[0] as usize..coluna[1] as usize;
            ficam.extend(nos.filter(|&n| distancia[n] >= minimo).map(|n| self.nos[n]));
        }
        inicio.push(ficam.len() as u32);
        self.nos = ficam;
        self.inicio = inicio;
    }

    fn posicao(&self, n: u32) -> Vec3 {
        let no = self.nos[n as usize];
        let c = self.centro(no.coluna);
        Vec3::new(c.x, no.y, c.y)
    }

    fn coluna_de(&self, x: f32, z: f32) -> (i32, i32) {
        let c = (Vec2::new(x, z) - self.origem) / self.celula;
        (c.x.floor() as i32, c.y.floor() as i32)
    }

    /// O nó mais perto de um ponto dos pés, a até `alcance` de lado.
    fn mais_perto(&self, pes: Vec3, alcance: f32, acima: f32) -> Option<u32> {
        let raio = (alcance / self.celula).ceil() as i32;
        let (i, k) = self.coluna_de(pes.x, pes.z);
        let mut melhor: Option<(u32, f32)> = None;
        for dk in -raio..=raio {
            for di in -raio..=raio {
                for n in self.nos_de((i + di, k + dk)) {
                    let p = self.posicao(n);
                    let lado = p.xz().distance(pes.xz());
                    // Só o chão de baixo (quem pula ou voa) ou um pouco acima.
                    if lado > alcance || p.y > pes.y + acima {
                        continue;
                    }
                    let nota = lado + 2.0 * (p.y - pes.y).abs();
                    if melhor.is_none_or(|(_, m)| nota < m) {
                        melhor = Some((n, nota));
                    }
                }
            }
        }
        melhor.map(|(n, _)| n)
    }

    fn bloqueado(&self, n: u32, extras: &Extras) -> bool {
        let pes = self.posicao(n);
        extras.obstaculos.iter().any(|o| {
            // O obstáculo tem de cruzar a altura do corpo.
            let meio = pes + Vec3::Y * self.altura / 2.0;
            let d = o.local(Vec3::new(pes.x, o.centro.y, pes.z));
            d.x <= o.meia.x + self.raio
                && d.z <= o.meia.z + self.raio
                && (meio.y - o.centro.y).abs() < o.meia.y + self.altura / 2.0 - 0.1
        })
    }

    fn custo(&self, n: u32, extras: &Extras) -> f32 {
        let pes = self.posicao(n);
        extras
            .areas
            .iter()
            .filter(|(a, _)| {
                let d = a.local(pes);
                d.x <= a.meia.x && d.z <= a.meia.z && d.y <= a.meia.y + 0.3
            })
            .map(|(_, custo)| custo.max(0.1))
            .reduce(f32::max)
            .unwrap_or(1.0)
    }

    /// A rota em nós, cada um com o arco do salto que leva a ele.
    fn buscar(&self, de: u32, ate: u32, extras: &Extras) -> Option<Vec<(u32, Option<f32>)>> {
        let mut saltos: HashMap<u32, Vec<(u32, f32)>> = HashMap::new();
        for salto in &extras.saltos {
            let perto = |p: Vec3| self.mais_perto(p, 1.0, self.altura);
            let (Some(a), Some(b)) = (perto(salto.de), perto(salto.ate)) else {
                continue;
            };
            saltos.entry(a).or_default().push((b, salto.altura));
            if salto.ida_e_volta {
                saltos.entry(b).or_default().push((a, salto.altura));
            }
        }
        // A estimativa não pode passar do custo real: áreas baratas a encurtam.
        let barato = extras.areas.iter().fold(1.0f32, |m, a| m.min(a.1.max(0.1)));
        let alvo = self.posicao(ate);
        let mut custo = vec![f32::MAX; self.nos.len()];
        let mut veio = vec![(NENHUM, None); self.nos.len()];
        let mut fila = BinaryHeap::new();
        custo[de as usize] = 0.0;
        fila.push(NaFila(self.posicao(de).distance(alvo) * barato, de));
        while let Some(NaFila(_, n)) = fila.pop() {
            if n == ate {
                let mut rota = vec![(n, veio[n as usize].1)];
                let mut atual = n;
                while veio[atual as usize].0 != NENHUM {
                    atual = veio[atual as usize].0;
                    rota.push((atual, veio[atual as usize].1));
                }
                rota.reverse();
                return Some(rota);
            }
            let aqui = self.posicao(n);
            let andando = self.nos[n as usize]
                .vizinhos
                .into_iter()
                .filter(|&v| v != NENHUM)
                .map(|v| (v, None));
            let saltando = saltos
                .get(&n)
                .into_iter()
                .flatten()
                .map(|&(v, altura)| (v, Some(altura)));
            for (v, salto) in andando.chain(saltando) {
                if !extras.obstaculos.is_empty() && self.bloqueado(v, extras) {
                    continue;
                }
                let p = self.posicao(v);
                let peso = if extras.areas.is_empty() {
                    1.0
                } else {
                    self.custo(v, extras)
                };
                let novo = custo[n as usize] + aqui.distance(p) * peso;
                if novo < custo[v as usize] {
                    custo[v as usize] = novo;
                    veio[v as usize] = (n, salto);
                    fila.push(NaFila(novo + p.distance(alvo) * barato, v));
                }
            }
        }
        None
    }

    /// Dá para ir em linha reta de um nó ao outro sem sair da área, sem bater
    /// num obstáculo e sem mudar de custo?
    fn em_linha(&self, de: u32, ate: u32, extras: &Extras) -> bool {
        let (a, b) = (self.posicao(de), self.posicao(ate));
        let passos = (a.xz().distance(b.xz()) / (self.celula / 4.0)).ceil() as u32;
        let peso = self.custo(de, extras);
        let mut atual = de;
        for passo in 1..=passos {
            let p = a.xz().lerp(b.xz(), passo as f32 / passos as f32);
            let coluna = self.coluna_de(p.x, p.y);
            let aqui = self.nos[atual as usize].coluna;
            if coluna == aqui {
                continue;
            }
            let lado = LADOS
                .iter()
                .position(|&(di, dk)| (aqui.0 + di, aqui.1 + dk) == coluna);
            match lado.map(|l| self.nos[atual as usize].vizinhos[l]) {
                Some(v)
                    if v != NENHUM
                        && !self.bloqueado(v, extras)
                        && self.custo(v, extras) == peso =>
                {
                    atual = v
                }
                _ => return false,
            }
        }
        atual == ate
    }

    /// Há chão para este ponto dos pés, a até uma célula e pouco?
    pub fn tem_chao(&self, pes: Vec3) -> bool {
        self.mais_perto(pes, self.celula * 1.5, self.celula + 0.3)
            .is_some()
    }

    /// Os pontos (dos pés) a percorrer de `de` até `ate`, sem o de partida.
    /// `acima` é quanto o chão pode estar acima do ponto pedido.
    pub fn rota(&self, de: Vec3, ate: Vec3, acima: f32, extras: &Extras) -> Option<Vec<Trecho>> {
        let inicio = self.mais_perto(de, 1.5, acima)?;
        let fim = self.mais_perto(ate, 1.0, acima)?;
        let rota = self.buscar(inicio, fim, extras)?;
        let andar = |n: u32| Trecho {
            ponto: self.posicao(n),
            salto: None,
        };
        // Puxa a corda: só ficam as quinas e os saltos.
        let mut pontos = Vec::new();
        let mut ancora = 0;
        for i in 1..rota.len() {
            if let Some(altura) = rota[i].1 {
                if i - 1 > ancora {
                    pontos.push(andar(rota[i - 1].0));
                }
                pontos.push(Trecho {
                    ponto: self.posicao(rota[i].0),
                    salto: Some(altura),
                });
                ancora = i;
            } else if !self.em_linha(rota[ancora].0, rota[i].0, extras) {
                ancora = (i - 1).max(ancora + 1);
                pontos.push(andar(rota[ancora].0));
            }
        }
        // Termina no ponto pedido, se ele está na área; senão, na borda dela.
        let final_ = self.posicao(fim);
        let exato = final_.xz().distance(ate.xz()) <= self.celula;
        pontos.push(Trecho {
            ponto: if exato {
                Vec3::new(ate.x, final_.y, ate.z)
            } else {
                final_
            },
            salto: None,
        });
        // Quem já está em cima de uma quina segue para a próxima.
        if pontos.len() > 1
            && pontos[0].salto.is_none()
            && pontos[0].ponto.xz().distance(de.xz()) < self.celula
        {
            pontos.remove(0);
        }
        Some(pontos)
    }

    /// Os trechos entre nós vizinhos, para o editor desenhar.
    pub fn arestas(&self) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
        (0..self.nos.len() as u32).flat_map(move |n| {
            // Só para +x e +z, para cada trecho sair uma vez.
            [0, 2].into_iter().filter_map(move |lado| {
                let v = self.nos[n as usize].vizinhos[lado];
                (v != NENHUM).then(|| (self.posicao(n), self.posicao(v)))
            })
        })
    }
}
