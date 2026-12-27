//! O cálculo da luz indireta, na CPU: cada ponto do atlas lança raios e soma o
//! céu que vê e a luz rebatida nas superfícies em volta. A luz direta das
//! lâmpadas e do Sol fica em tempo real e não entra no atlas.

use std::sync::atomic::{AtomicUsize, Ordering};

use bevy::prelude::*;

use crate::vegetacao::Sorte;

/// Um objeto parado: triângulos no mundo, com o segundo UV de cada canto.
pub struct Superficie {
    pub vertices: Vec<Vec3>,
    pub normais: Vec<Vec3>,
    /// De 0 a 1, dentro do retângulo do objeto no atlas.
    pub uvs: Vec<Vec2>,
    pub indices: Vec<[u32; 3]>,
    /// Quanto cada triângulo reflete.
    pub cores: Vec<Vec3>,
    /// Luz própria, em cd/m².
    pub emissao: Vec3,
    /// Lados do retângulo, em pontos do atlas. Zero só faz sombra e reflexo.
    pub lados: UVec2,
}

#[derive(Debug, Clone, Copy)]
pub enum Lampada {
    /// Direção para onde a luz vai e iluminância em lux.
    Sol { direcao: Vec3, forca: Vec3 },
    /// Intensidade em candelas; `cone` é a direção e os cossenos de dentro e
    /// de fora de um holofote.
    Ponto {
        posicao: Vec3,
        forca: Vec3,
        alcance: f32,
        cone: Option<(Vec3, f32, f32)>,
    },
}

/// O que vem do céu e do ambiente numa direção, em cd/m².
pub type Ceu = dyn Fn(Vec3) -> Vec3 + Sync;

#[derive(Debug, Clone, Copy)]
pub struct Ajustes {
    /// Raios por ponto.
    pub amostras: u32,
    /// Quantas vezes a luz rebate.
    pub rebotes: u32,
}

/// Onde cada superfície ficou e a imagem, em cd/m².
pub struct Atlas {
    pub lado: u32,
    /// Canto de cada superfície, na ordem delas.
    pub cantos: Vec<UVec2>,
    pub pontos: Vec<Vec3>,
}

/// Folga entre dois retângulos, para um não vazar no outro.
const FOLGA: u32 = 2;

/// Encaixa os retângulos em fileiras. `None` se não couberem.
pub fn empacotar(lados: &[UVec2], lado: u32) -> Option<Vec<UVec2>> {
    let mut ordem: Vec<usize> = (0..lados.len()).collect();
    ordem.sort_by_key(|&i| std::cmp::Reverse(lados[i].y));
    let mut cantos = vec![UVec2::ZERO; lados.len()];
    let (mut x, mut y, mut altura) = (0, 0, 0);
    for i in ordem {
        let tamanho = lados[i] + UVec2::splat(FOLGA);
        if lados[i] == UVec2::ZERO {
            continue;
        }
        if x + tamanho.x > lado {
            (x, y, altura) = (0, y + altura, 0);
        }
        if x + tamanho.x > lado || y + tamanho.y > lado {
            return None;
        }
        cantos[i] = UVec2::new(x + 1, y + 1);
        x += tamanho.x;
        altura = altura.max(tamanho.y);
    }
    Some(cantos)
}

struct Triangulo {
    a: Vec3,
    e1: Vec3,
    e2: Vec3,
    normal: Vec3,
    cor: Vec3,
    emissao: Vec3,
}

struct No {
    min: Vec3,
    max: Vec3,
    /// Folha: o primeiro triângulo e quantos. Senão, o segundo filho e zero
    /// (o primeiro é o nó seguinte).
    inicio: u32,
    quantos: u32,
}

/// Os triângulos numa árvore de caixas, para achar depressa o que um raio toca.
pub struct Arvore {
    triangulos: Vec<Triangulo>,
    nos: Vec<No>,
}

impl Arvore {
    pub fn nova(superficies: &[Superficie]) -> Self {
        let mut triangulos = Vec::new();
        for s in superficies {
            for (t, cor) in s.indices.iter().zip(&s.cores) {
                let [a, b, c] = t.map(|i| s.vertices[i as usize]);
                let (e1, e2) = (b - a, c - a);
                let normal = e1.cross(e2).normalize_or_zero();
                if normal == Vec3::ZERO {
                    continue;
                }
                triangulos.push(Triangulo {
                    a,
                    e1,
                    e2,
                    normal,
                    cor: *cor,
                    emissao: s.emissao,
                });
            }
        }
        let mut arvore = Self {
            triangulos,
            nos: Vec::new(),
        };
        let total = arvore.triangulos.len();
        arvore.dividir(0, total);
        arvore
    }

    fn dividir(&mut self, inicio: usize, fim: usize) {
        let (mut min, mut max) = (Vec3::MAX, Vec3::MIN);
        for t in &self.triangulos[inicio..fim] {
            for p in [t.a, t.a + t.e1, t.a + t.e2] {
                (min, max) = (min.min(p), max.max(p));
            }
        }
        let aqui = self.nos.len();
        self.nos.push(No {
            min,
            max,
            inicio: inicio as u32,
            quantos: (fim - inicio) as u32,
        });
        if fim - inicio <= 4 {
            return;
        }
        let tamanho = max - min;
        let eixo = if tamanho.x >= tamanho.y && tamanho.x >= tamanho.z {
            0
        } else if tamanho.y >= tamanho.z {
            1
        } else {
            2
        };
        let meio = (inicio + fim) / 2;
        let centro = |t: &Triangulo| t.a[eixo] * 3.0 + t.e1[eixo] + t.e2[eixo];
        self.triangulos[inicio..fim]
            .select_nth_unstable_by(meio - inicio, |a, b| centro(a).total_cmp(&centro(b)));
        self.dividir(inicio, meio);
        let segundo = self.nos.len() as u32;
        self.dividir(meio, fim);
        self.nos[aqui].inicio = segundo;
        self.nos[aqui].quantos = 0;
    }

    /// O triângulo mais perto que o raio toca antes de `ate`.
    fn tocar(&self, origem: Vec3, direcao: Vec3, ate: f32) -> Option<(f32, &Triangulo)> {
        if self.triangulos.is_empty() {
            return None;
        }
        let inverso = direcao.recip();
        let mut perto = ate;
        let mut achado = None;
        let mut pilha = [0u32; 64];
        let mut altura = 1;
        while altura > 0 {
            altura -= 1;
            let indice = pilha[altura] as usize;
            let no = &self.nos[indice];
            let a = (no.min - origem) * inverso;
            let b = (no.max - origem) * inverso;
            let entra = a.min(b).max_element().max(0.0);
            let sai = a.max(b).min_element();
            if entra > sai || entra > perto {
                continue;
            }
            if no.quantos == 0 {
                pilha[altura] = indice as u32 + 1;
                pilha[altura + 1] = no.inicio;
                altura += 2;
                continue;
            }
            let de = no.inicio as usize;
            for t in &self.triangulos[de..de + no.quantos as usize] {
                let p = direcao.cross(t.e2);
                let det = t.e1.dot(p);
                if det.abs() < 1e-9 {
                    continue;
                }
                let s = origem - t.a;
                let u = s.dot(p) / det;
                let q = s.cross(t.e1);
                let v = direcao.dot(q) / det;
                let d = t.e2.dot(q) / det;
                if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && d > 1e-4 && d < perto {
                    perto = d;
                    achado = Some(t);
                }
            }
        }
        achado.map(|t| (perto, t))
    }

    fn livre(&self, origem: Vec3, direcao: Vec3, ate: f32) -> bool {
        self.tocar(origem, direcao, ate).is_none()
    }
}

/// A iluminância que as lâmpadas dão a um ponto, em lux.
fn direta(arvore: &Arvore, lampadas: &[Lampada], ponto: Vec3, normal: Vec3) -> Vec3 {
    let origem = ponto + normal * 0.002;
    lampadas
        .iter()
        .map(|lampada| match *lampada {
            Lampada::Sol { direcao, forca } => {
                let para_a_luz = -direcao;
                let cos = normal.dot(para_a_luz);
                if cos <= 0.0 || !arvore.livre(origem, para_a_luz, f32::MAX) {
                    return Vec3::ZERO;
                }
                forca * cos
            }
            Lampada::Ponto {
                posicao,
                forca,
                alcance,
                cone,
            } => {
                let ate = posicao - origem;
                let distancia = ate.length().max(0.01);
                let para_a_luz = ate / distancia;
                let cos = normal.dot(para_a_luz);
                if cos <= 0.0 || distancia > alcance {
                    return Vec3::ZERO;
                }
                let abertura = cone.map_or(1.0, |(eixo, dentro, fora)| {
                    ((-para_a_luz.dot(eixo) - fora) / (dentro - fora).max(1e-4)).clamp(0.0, 1.0)
                });
                if abertura <= 0.0 || !arvore.livre(origem, para_a_luz, distancia) {
                    return Vec3::ZERO;
                }
                // A mesma queda do Bevy, que chega a zero no alcance.
                let janela = (1.0 - (distancia / alcance).powi(4))
                    .clamp(0.0, 1.0)
                    .powi(2);
                forca * (cos * abertura * janela / (distancia * distancia))
            }
        })
        .sum()
}

/// Uma direção na meia esfera, mais provável perto da normal.
fn sortear(sorte: &mut Sorte, normal: Vec3) -> Vec3 {
    let raio = sorte.proximo().sqrt();
    let angulo = sorte.proximo() * std::f32::consts::TAU;
    let (lado, frente) = normal.any_orthonormal_pair();
    let cima = (1.0 - raio * raio).max(0.0).sqrt();
    (lado * (raio * angulo.cos()) + frente * (raio * angulo.sin()) + normal * cima).normalize()
}

/// A luz que chega a um ponto vinda de uma direção.
fn caminho(
    arvore: &Arvore,
    lampadas: &[Lampada],
    ceu: &Ceu,
    mut origem: Vec3,
    mut direcao: Vec3,
    rebotes: u32,
    sorte: &mut Sorte,
) -> Vec3 {
    let (mut soma, mut peso) = (Vec3::ZERO, Vec3::ONE);
    for rebote in 0..=rebotes {
        let Some((distancia, t)) = arvore.tocar(origem, direcao, f32::MAX) else {
            return soma + peso * ceu(direcao);
        };
        // Do lado de trás não há luz: o ponto está dentro de um objeto.
        if t.normal.dot(direcao) > 0.0 {
            break;
        }
        soma += peso * t.emissao;
        if rebote == rebotes {
            break;
        }
        let ponto = origem + direcao * distancia;
        peso *= t.cor;
        soma += peso * direta(arvore, lampadas, ponto, t.normal) / std::f32::consts::PI;
        origem = ponto + t.normal * 0.002;
        direcao = sortear(sorte, t.normal);
    }
    soma
}

/// Um ponto do atlas que precisa de luz.
struct Amostra {
    onde: usize,
    ponto: Vec3,
    normal: Vec3,
}

/// Os pontos do mundo que caem no meio de cada quadradinho do atlas.
fn amostras(superficies: &[Superficie], cantos: &[UVec2], lado: u32) -> Vec<Amostra> {
    let mut donas: Vec<Option<Amostra>> = (0..lado * lado).map(|_| None).collect();
    let mut perto: Vec<f32> = vec![f32::MAX; donas.len()];
    for (s, canto) in superficies.iter().zip(cantos) {
        if s.lados == UVec2::ZERO {
            continue;
        }
        for t in &s.indices {
            let uv = t.map(|i| canto.as_vec2() + s.uvs[i as usize] * s.lados.as_vec2());
            let [a, b, c] = uv;
            let area = (b - a).perp_dot(c - a);
            if area.abs() < 1e-8 {
                continue;
            }
            let min = a.min(b).min(c).floor().max(Vec2::ZERO).as_uvec2();
            let max = a.max(b).max(c).ceil().as_uvec2().min(UVec2::splat(lado));
            for y in min.y..max.y {
                for x in min.x..max.x {
                    let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let v = (p - a).perp_dot(c - a) / area;
                    let w = (b - a).perp_dot(p - a) / area;
                    let u = 1.0 - v - w;
                    // Um pouco para fora ainda vale, para cobrir as bordas.
                    let fora = -u.min(v).min(w);
                    let i = (y * lado + x) as usize;
                    if fora > 0.3 || fora.max(0.0) >= perto[i] {
                        continue;
                    }
                    let (u, v, w) = (u.max(0.0), v.max(0.0), w.max(0.0));
                    let soma = u + v + w;
                    let mistura = |l: &[Vec3]| {
                        let [a, b, c] = t.map(|i| l[i as usize]);
                        (a * u + b * v + c * w) / soma
                    };
                    perto[i] = fora.max(0.0);
                    donas[i] = Some(Amostra {
                        onde: i,
                        ponto: mistura(&s.vertices),
                        normal: mistura(&s.normais).normalize_or_zero(),
                    });
                }
            }
        }
    }
    donas.into_iter().flatten().collect()
}

/// Espalha cada ponto calculado para os vizinhos vazios, para a filtragem da
/// GPU não puxar preto nas bordas.
fn dilatar(pontos: &mut [Vec3], cheios: &mut [bool], lado: u32) {
    for _ in 0..FOLGA {
        let antes = cheios.to_vec();
        for y in 0..lado as i64 {
            for x in 0..lado as i64 {
                let i = (y * lado as i64 + x) as usize;
                if antes[i] {
                    continue;
                }
                let (mut soma, mut n) = (Vec3::ZERO, 0.0);
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let (vx, vy) = (x + dx, y + dy);
                    let dentro = (0..lado as i64).contains(&vx) && (0..lado as i64).contains(&vy);
                    let j = (vy * lado as i64 + vx) as usize;
                    if dentro && antes[j] {
                        soma += pontos[j];
                        n += 1.0;
                    }
                }
                if n > 0.0 {
                    pontos[i] = soma / n;
                    cheios[i] = true;
                }
            }
        }
    }
}

/// Média com os vizinhos da mesma superfície, para tirar o granulado.
fn alisar(pontos: &mut [Vec3], cheios: &[bool], lado: u32) {
    let antes = pontos.to_vec();
    let largura = lado as i64;
    for y in 0..largura {
        for x in 0..largura {
            let i = (y * largura + x) as usize;
            if !cheios[i] {
                continue;
            }
            let (mut soma, mut n) = (Vec3::ZERO, 0.0);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (vx, vy) = (x + dx, y + dy);
                    let j = (vy * largura + vx) as usize;
                    if (0..largura).contains(&vx) && (0..largura).contains(&vy) && cheios[j] {
                        let peso = if (dx, dy) == (0, 0) { 4.0 } else { 1.0 };
                        soma += antes[j] * peso;
                        n += peso;
                    }
                }
            }
            pontos[i] = soma / n;
        }
    }
}

/// Calcula o atlas. `feito` e `total` acompanham o andamento; `None` se as
/// superfícies não couberem em nenhum tamanho de atlas.
pub fn calcular(
    superficies: &[Superficie],
    lampadas: &[Lampada],
    ceu: &Ceu,
    ajustes: Ajustes,
    feito: &AtomicUsize,
    total: &AtomicUsize,
) -> Option<Atlas> {
    let lados: Vec<UVec2> = superficies.iter().map(|s| s.lados).collect();
    let (lado, cantos) = [128, 256, 512, 1024, 2048, 4096]
        .into_iter()
        .find_map(|lado| Some((lado, empacotar(&lados, lado)?)))?;
    let arvore = Arvore::nova(superficies);
    let amostras = amostras(superficies, &cantos, lado);
    total.store(amostras.len(), Ordering::Relaxed);
    let linhas = std::thread::available_parallelism().map_or(4, |n| n.get());
    // Deixa um núcleo para o editor continuar respondendo.
    let linhas = linhas.saturating_sub(1).max(1);
    let parte = amostras.len().div_ceil(linhas).max(1);
    let calculados: Vec<Vec<Vec3>> = std::thread::scope(|escopo| {
        let tarefas: Vec<_> = amostras
            .chunks(parte)
            .map(|parte| {
                let arvore = &arvore;
                escopo.spawn(move || {
                    parte
                        .iter()
                        .map(|a| {
                            let mut sorte = Sorte::nova(a.onde as u32);
                            let origem = a.ponto + a.normal * 0.002;
                            let soma: Vec3 = (0..ajustes.amostras)
                                .map(|_| {
                                    let direcao = sortear(&mut sorte, a.normal);
                                    let c = caminho(
                                        arvore,
                                        lampadas,
                                        ceu,
                                        origem,
                                        direcao,
                                        ajustes.rebotes,
                                        &mut sorte,
                                    );
                                    // Um raio de sorte não vira um ponto brilhante.
                                    c.min(Vec3::splat(60_000.0))
                                })
                                .sum();
                            feito.fetch_add(1, Ordering::Relaxed);
                            soma / ajustes.amostras.max(1) as f32
                        })
                        .collect()
                })
            })
            .collect();
        tarefas
            .into_iter()
            .map(|t| t.join().unwrap_or_default())
            .collect()
    });
    let mut pontos = vec![Vec3::ZERO; (lado * lado) as usize];
    let mut cheios = vec![false; pontos.len()];
    for (amostra, cor) in amostras.iter().zip(calculados.into_iter().flatten()) {
        pontos[amostra.onde] = cor;
        cheios[amostra.onde] = true;
    }
    alisar(&mut pontos, &cheios, lado);
    dilatar(&mut pontos, &mut cheios, lado);
    Some(Atlas {
        lado,
        cantos,
        pontos,
    })
}
