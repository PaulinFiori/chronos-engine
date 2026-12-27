//! As alças de mover, girar e escalar: desenho, clique e arrasto.

use bevy::prelude::*;
use bevy_egui::egui;

use super::Objetos;
use crate::config::Preferencias;

/// Setas desenhadas por cima dos objetos.
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct Frente;

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ferramenta {
    /// Setas e anéis juntos.
    #[default]
    Tudo,
    Mover,
    Girar,
    Escalar,
}

impl Ferramenta {
    fn mostra_setas(self) -> bool {
        matches!(self, Self::Tudo | Self::Mover)
    }

    fn mostra_aneis(self) -> bool {
        matches!(self, Self::Tudo | Self::Girar)
    }
}

pub const EIXOS: [(Vec3, Color); 3] = [
    (Vec3::X, Color::srgb(0.92, 0.35, 0.35)),
    (Vec3::Y, Color::srgb(0.45, 0.8, 0.4)),
    (Vec3::Z, Color::srgb(0.37, 0.59, 0.94)),
];

/// Metade do lado do quadrado central da escala, em pontos da janela.
const CENTRO: f32 = 7.0;

/// O arrasto em andamento numa alça.
#[derive(Resource, Default)]
pub struct Arrasto(Option<Gesto>);

impl Arrasto {
    pub fn ativo(&self) -> bool {
        self.0.is_some()
    }
}

struct Gesto {
    origem: Vec3,
    pegada: Pegada,
    /// Como cada objeto estava quando o arrasto começou.
    iniciais: Vec<(Alvo, Transform)>,
}

/// O que se pegou, e onde o arrasto começou.
#[derive(Clone, Copy)]
enum Pegada {
    Mover {
        direcao: Vec3,
        inicio: f32,
    },
    /// Arrasto livre no plano XY (modo 2D).
    MoverPlano {
        z: f32,
        inicio: Vec2,
    },
    Girar {
        direcao: Vec3,
        angulo: f32,
    },
    /// `eixo` é o do próprio objeto (0, 1 ou 2), como a escala.
    Escalar {
        eixo: usize,
        direcao: Vec3,
        inicio: f32,
        tamanho: f32,
    },
    EscalarTudo {
        mouse: Vec2,
        modo_2d: bool,
    },
}

/// Junto com as setas, os anéis ficam menores para as pontas sobrarem de fora.
fn raio_do_anel(ferramenta: Ferramenta, tamanho: f32) -> f32 {
    if ferramenta.mostra_setas() {
        tamanho * 0.75
    } else {
        tamanho
    }
}

pub fn tamanho_das_setas(camera: Vec3, alvo: Vec3, altura_2d: Option<f32>) -> f32 {
    match altura_2d {
        Some(altura) => altura * 0.13,
        None => camera.distance(alvo) * 0.13,
    }
}

/// Ponto do plano XY (em `z`) onde o raio do mouse encosta.
fn no_plano_xy(raio: Ray3d, z: f32) -> Option<Vec2> {
    let t = raio.intersect_plane(Vec3::Z * z, InfinitePlane3d::new(Vec3::Z))?;
    let p = raio.get_point(t);
    Some(Vec2::new(p.x, p.y))
}

/// Ponto do eixo (distância desde `origem`) mais próximo do raio do mouse.
fn no_eixo(raio: Ray3d, origem: Vec3, eixo: Vec3) -> Option<f32> {
    let d = *raio.direction;
    let w = origem - raio.origin;
    let b = eixo.dot(d);
    let divisor = 1.0 - b * b;
    (divisor > 1e-3).then(|| (b * d.dot(w) - eixo.dot(w)) / divisor)
}

fn distancia_ao_segmento(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Pontos do anel de giro em volta de um eixo.
fn anel(origem: Vec3, eixo: Vec3, raio: f32) -> impl Iterator<Item = Vec3> {
    let (a, b) = eixo.any_orthonormal_pair();
    (0..=48).map(move |i| {
        let (seno, cosseno) = (i as f32 / 48.0 * std::f32::consts::TAU).sin_cos();
        origem + (a * cosseno + b * seno) * raio
    })
}

/// Quanto girar quando o mouse dá a volta no centro do objeto, na tela.
/// `de_frente` diz se o eixo aponta para o lado da câmera.
fn angulo_do_giro(centro: Vec2, inicio: f32, mouse: Vec2, de_frente: bool) -> f32 {
    let angulo = angulo_na_tela(centro, mouse) - inicio;
    if de_frente { angulo } else { -angulo }
}

/// Ângulo anti-horário visto na tela (o Y da janela cresce para baixo).
fn angulo_na_tela(centro: Vec2, ponto: Vec2) -> f32 {
    let d = ponto - centro;
    (-d.y).atan2(d.x)
}

/// Arredonda para o múltiplo de `passo` mais próximo.
fn encaixar(valor: f32, passo: f32) -> f32 {
    (valor / passo).round() * passo
}

/// Por quanto multiplicar a escala. Com `passo`, anda de passo em passo e não
/// chega a zero.
fn fator_de_escala(bruto: f32, passo: Option<f32>) -> f32 {
    match passo {
        Some(passo) => (1.0 + encaixar(bruto - 1.0, passo)).max(passo),
        None => bruto.max(0.01),
    }
}

/// Um objeto que o arrasto altera. `de_fora` é falso quando algum pai dele
/// também está selecionado: aí ele só muda de escala, porque segue o pai.
#[derive(Clone, Copy)]
pub struct Alvo {
    pub entidade: Entity,
    pub de_fora: bool,
}

/// Começa o arrasto se o clique caiu numa alça. `principal` é onde elas estão.
#[allow(clippy::too_many_arguments)]
pub fn pegar(
    arrasto: &mut Arrasto,
    ferramenta: Ferramenta,
    camera: (&Camera, &GlobalTransform),
    objetos: &Objetos,
    principal: Entity,
    alvos: &[Alvo],
    mouse: Vec2,
    altura_2d: Option<f32>,
) -> bool {
    let (camera, global) = camera;
    let modo_2d = altura_2d.is_some();
    let gesto = (|| {
        let transform = *objetos.get(principal).ok()?.3;
        let origem = transform.translation;
        let tamanho = tamanho_das_setas(global.translation(), origem, altura_2d);
        let na_tela = |v: Vec3| camera.world_to_viewport(global, v).ok();
        let raio = camera.viewport_to_world(global, mouse).ok()?;
        // Distância na tela entre o clique e uma linha desenhada.
        let distancia = |pontos: Vec<Vec3>| {
            let pontos: Vec<Vec2> = pontos.into_iter().filter_map(na_tela).collect();
            pontos
                .windows(2)
                .map(|par| distancia_ao_segmento(mouse, par[0], par[1]))
                .min_by(f32::total_cmp)
        };
        let mut alcas: Vec<(f32, Pegada)> = Vec::new();
        for (i, (direcao, _)) in EIXOS.into_iter().enumerate() {
            if ferramenta.mostra_setas() && (!modo_2d || i != 2) {
                let seta = vec![origem, origem + direcao * tamanho];
                if let (Some(d), Some(inicio)) = (distancia(seta), no_eixo(raio, origem, direcao)) {
                    alcas.push((d, Pegada::Mover { direcao, inicio }));
                }
            }
            if ferramenta.mostra_aneis() && (!modo_2d || i == 2) {
                let pontos = anel(origem, direcao, raio_do_anel(ferramenta, tamanho)).collect();
                if let (Some(d), Some(centro)) = (distancia(pontos), na_tela(origem)) {
                    let angulo = angulo_na_tela(centro, mouse);
                    alcas.push((d, Pegada::Girar { direcao, angulo }));
                }
            }
            if ferramenta == Ferramenta::Escalar && (!modo_2d || i != 2) {
                let direcao = transform.rotation * direcao;
                let haste = vec![origem, origem + direcao * tamanho];
                if let (Some(d), Some(inicio)) = (distancia(haste), no_eixo(raio, origem, direcao))
                {
                    let pegada = Pegada::Escalar {
                        eixo: i,
                        direcao,
                        inicio,
                        tamanho,
                    };
                    alcas.push((d, pegada));
                }
            }
        }
        // Em 2D, o quadrado entre X e Y move livremente no plano.
        let no_plano = modo_2d
            && ferramenta.mostra_setas()
            && no_plano_xy(raio, origem.z).is_some_and(|p| {
                let d = p - Vec2::new(origem.x, origem.y);
                let de = tamanho * 0.15;
                let ate = tamanho * 0.42;
                (de..=ate).contains(&d.x) && (de..=ate).contains(&d.y)
            });
        // O quadrado do meio ganha das hastes, que começam debaixo dele.
        let no_centro = ferramenta == Ferramenta::Escalar
            && na_tela(origem).is_some_and(|c| (mouse - c).abs().max_element() <= CENTRO + 3.0);
        let pegada = if no_centro {
            Pegada::EscalarTudo { mouse, modo_2d }
        } else if no_plano {
            Pegada::MoverPlano {
                z: origem.z,
                inicio: no_plano_xy(raio, origem.z)?,
            }
        } else {
            let (perto, pegada) = alcas.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
            (perto < 12.0).then_some(pegada)?
        };
        let iniciais = alvos
            .iter()
            .filter_map(|&alvo| Some((alvo, *objetos.get(alvo.entidade).ok()?.3)))
            .collect();
        Some(Gesto {
            origem,
            pegada,
            iniciais,
        })
    })();
    let pegou = gesto.is_some();
    arrasto.0 = gesto;
    pegou
}

pub fn soltar(arrasto: &mut Arrasto) {
    arrasto.0 = None;
}

/// Aplica o arrasto. `encaixe` é o Ctrl: anda em passos.
pub fn arrastar(
    arrasto: &Arrasto,
    camera: (&Camera, &GlobalTransform),
    objetos: &mut Objetos,
    mouse: Vec2,
    encaixe: bool,
    preferencias: &Preferencias,
) {
    let Some(gesto) = &arrasto.0 else {
        return;
    };
    let (camera, global) = camera;
    let no_mundo = |direcao| {
        let raio = camera.viewport_to_world(global, mouse).ok()?;
        no_eixo(raio, gesto.origem, direcao)
    };
    let passo_da_escala = encaixe.then(|| preferencias.passo_da_escala.max(0.01));
    let mudanca = match gesto.pegada {
        Pegada::Mover { direcao, inicio } => no_mundo(direcao).map(|t| {
            let mut distancia = t - inicio;
            if encaixe {
                distancia = encaixar(distancia, preferencias.passo_do_movimento.max(0.01));
            }
            Mudanca::Mover(direcao * distancia)
        }),
        Pegada::MoverPlano { z, inicio } => camera
            .viewport_to_world(global, mouse)
            .ok()
            .and_then(|r| no_plano_xy(r, z))
            .map(|p| {
                let mut d = p - inicio;
                if encaixe {
                    let passo = preferencias.passo_do_movimento.max(0.01);
                    d.x = encaixar(d.x, passo);
                    d.y = encaixar(d.y, passo);
                }
                Mudanca::Mover(Vec3::new(d.x, d.y, 0.0))
            }),
        Pegada::Girar { direcao, angulo } => {
            let centro = camera.world_to_viewport(global, gesto.origem).ok();
            centro.map(|centro| {
                let de_frente = direcao.dot(global.translation() - gesto.origem) >= 0.0;
                let mut giro = angulo_do_giro(centro, angulo, mouse, de_frente);
                if encaixe {
                    let passo = preferencias.passo_do_giro.max(1.0).to_radians();
                    giro = encaixar(giro, passo);
                }
                Mudanca::Girar(Quat::from_axis_angle(direcao, giro))
            })
        }
        Pegada::Escalar {
            eixo,
            direcao,
            inicio,
            tamanho,
        } => no_mundo(direcao).map(|t| {
            let fator = fator_de_escala(1.0 + (t - inicio) / tamanho, passo_da_escala);
            let mut escala = Vec3::ONE;
            escala[eixo] = fator;
            Mudanca::Escalar(escala)
        }),
        Pegada::EscalarTudo {
            mouse: inicio,
            modo_2d,
        } => {
            // Para a direita ou para cima, aumenta.
            let andou = mouse - inicio;
            let bruto = 1.0 + (andou.x - andou.y) / 100.0;
            let fator = fator_de_escala(bruto, passo_da_escala);
            let escala = if modo_2d {
                Vec3::new(fator, fator, 1.0)
            } else {
                Vec3::splat(fator)
            };
            Some(Mudanca::Escalar(escala))
        }
    };
    let Some(mudanca) = mudanca else {
        return;
    };
    for &(alvo, inicial) in &gesto.iniciais {
        // A escala não passa para os filhos; mover e girar, passam.
        if !alvo.de_fora && !matches!(mudanca, Mudanca::Escalar(_)) {
            continue;
        }
        let Ok(mut item) = objetos.get_mut(alvo.entidade) else {
            continue;
        };
        // Cada mudança mexe só no seu campo, para não desfazer o que o pai fez.
        match mudanca {
            Mudanca::Mover(quanto) => item.3.translation = inicial.translation + quanto,
            Mudanca::Girar(giro) => {
                item.3.translation = gesto.origem + giro * (inicial.translation - gesto.origem);
                item.3.rotation = giro * inicial.rotation;
            }
            Mudanca::Escalar(fator) => item.3.scale = inicial.scale * fator,
        }
    }
}

#[derive(Clone, Copy)]
enum Mudanca {
    Mover(Vec3),
    Girar(Quat),
    Escalar(Vec3),
}

/// Desenha as alças da ferramenta no objeto. O quadrado central da escala é
/// desenhado pela vista, por cima dos ícones.
pub fn desenhar(
    gizmos: &mut Gizmos<Frente>,
    ferramenta: Ferramenta,
    camera: Vec3,
    transform: &Transform,
    altura_2d: Option<f32>,
) {
    let modo_2d = altura_2d.is_some();
    let origem = transform.translation;
    let tamanho = tamanho_das_setas(camera, origem, altura_2d);
    for (i, (direcao, cor)) in EIXOS.into_iter().enumerate() {
        if ferramenta.mostra_setas() && (!modo_2d || i != 2) {
            gizmos.arrow(origem, origem + direcao * tamanho, cor);
        }
        if ferramenta.mostra_aneis() && (!modo_2d || i == 2) {
            let raio = raio_do_anel(ferramenta, tamanho);
            gizmos.linestrip(anel(origem, direcao, raio), cor);
        }
        if ferramenta == Ferramenta::Escalar && (!modo_2d || i != 2) {
            let ponta = origem + transform.rotation * direcao * tamanho;
            gizmos.line(origem, ponta, cor);
            let cubo = Transform::from_translation(ponta)
                .with_rotation(transform.rotation)
                .with_scale(Vec3::splat(tamanho * 0.1));
            gizmos.cube(cubo, cor);
        }
    }
    if modo_2d && ferramenta.mostra_setas() {
        let de = tamanho * 0.18;
        let ate = tamanho * 0.40;
        let a = origem + Vec3::new(de, de, 0.0);
        let b = origem + Vec3::new(ate, de, 0.0);
        let c = origem + Vec3::new(ate, ate, 0.0);
        let d = origem + Vec3::new(de, ate, 0.0);
        gizmos.linestrip([a, b, c, d, a], Color::srgb(0.95, 0.85, 0.35));
    }
}

/// O quadrado do meio, que escala tudo junto. `centro` é em pontos do egui.
pub fn desenhar_centro(pintor: &egui::Painter, centro: egui::Pos2, zoom: f32) {
    let area = egui::Rect::from_center_size(centro, egui::Vec2::splat(2.0 * CENTRO / zoom));
    pintor.rect(
        area,
        1.0,
        egui::Color32::from_gray(225),
        egui::Stroke::new(1.0, egui::Color32::from_gray(60)),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod testes {
    use super::*;

    fn raio(origem: Vec3, direcao: Vec3) -> Ray3d {
        Ray3d {
            origin: origem,
            direction: Dir3::new(direcao).unwrap(),
        }
    }

    #[test]
    fn giro_segue_o_mouse_dos_dois_lados_do_eixo() {
        let centro = Vec2::new(100.0, 100.0);
        let inicio = angulo_na_tela(centro, Vec2::new(150.0, 100.0));
        // Um quarto de volta: da direita para cima.
        let acima = Vec2::new(100.0, 50.0);
        let quarto = std::f32::consts::FRAC_PI_2;
        assert!((angulo_do_giro(centro, inicio, acima, true) - quarto).abs() < 1e-5);
        assert!((angulo_do_giro(centro, inicio, acima, false) + quarto).abs() < 1e-5);
    }

    #[test]
    fn arrasto_segue_o_eixo() {
        let olhando = raio(Vec3::new(3.0, 1.0, 10.0), Vec3::NEG_Z);
        assert!((no_eixo(olhando, Vec3::ZERO, Vec3::X).unwrap() - 3.0).abs() < 1e-4);
        // Eixo apontado para a câmera: não há como saber a distância.
        assert_eq!(no_eixo(olhando, Vec3::ZERO, Vec3::Z), None);
    }

    #[test]
    fn encaixe_anda_em_passos_e_a_escala_nao_zera() {
        assert_eq!(encaixar(1.3, 0.5), 1.5);
        assert_eq!(encaixar(-0.2, 0.5), 0.0);
        assert_eq!(fator_de_escala(1.6, Some(0.25)), 1.5);
        assert_eq!(fator_de_escala(-3.0, Some(0.25)), 0.25);
        assert_eq!(fator_de_escala(-3.0, None), 0.01);
    }
}
