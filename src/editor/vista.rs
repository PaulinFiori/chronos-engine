//! A vista da cena: câmera livre, grade, seleção por clique e setas para mover.

use bevy::{camera::Viewport, prelude::*};
use bevy_egui::egui;

use super::{Objetos, Selecionado};
use crate::{
    cena::{NaCena, Tipo},
    config::Preferencias,
    fisica::{Fisica, Forma},
    jogo::Jogo,
};

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub enum Aba {
    #[default]
    Cena,
    Jogo,
}

/// Onde a cena é desenhada, em pontos da janela.
#[derive(Resource, Default)]
pub struct AreaDaVista(pub Option<egui::Rect>);

#[derive(Component)]
pub struct CameraDoEditor {
    alvo: Vec3,
    giro: f32,
    inclinacao: f32,
    distancia: f32,
}

impl CameraDoEditor {
    fn transform(&self) -> Transform {
        let rotacao = Quat::from_euler(EulerRot::YXZ, self.giro, self.inclinacao, 0.0);
        Transform {
            translation: self.alvo + rotacao * Vec3::new(0.0, 0.0, self.distancia),
            rotation: rotacao,
            ..default()
        }
    }
}

/// Setas desenhadas por cima dos objetos.
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct Frente;

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub enum Ferramenta {
    /// Setas e anéis juntos.
    #[default]
    Tudo,
    Mover,
    Girar,
}

impl Ferramenta {
    fn mostra_setas(self) -> bool {
        self != Self::Girar
    }

    fn mostra_aneis(self) -> bool {
        self != Self::Mover
    }
}

/// Junto com as setas, os anéis ficam menores para as pontas sobrarem de fora.
fn raio_do_anel(ferramenta: Ferramenta, tamanho: f32) -> f32 {
    if ferramenta.mostra_setas() {
        tamanho * 0.75
    } else {
        tamanho
    }
}

#[derive(Resource, Default)]
pub struct Arrasto(Option<Eixo>);

struct Eixo {
    entidade: Entity,
    direcao: Vec3,
    origem: Vec3,
    pegada: Pegada,
}

/// Onde o arrasto começou.
enum Pegada {
    Mover { inicio: f32 },
    Girar { angulo: f32, rotacao: Quat },
}

pub fn criar_camera(mut commands: Commands, mut gizmos: ResMut<GizmoConfigStore>) {
    gizmos.config_mut::<Frente>().0.depth_bias = -1.0;
    gizmos.config_mut::<Frente>().0.line.width = 4.0;
    let camera = CameraDoEditor {
        alvo: Vec3::new(0.0, 0.8, 0.0),
        giro: 0.5,
        inclinacao: -0.45,
        distancia: 11.0,
    };
    let fundo = Color::srgb_u8(32, 35, 42);
    commands.spawn((
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(fundo),
            ..default()
        },
        camera.transform(),
        camera,
    ));
}

/// Liga só a câmera da aba aberta e a encaixa na área central.
pub fn ajustar_cameras(
    aba: Res<Aba>,
    area: Res<AreaDaVista>,
    janela: Single<&Window>,
    mut cameras: Query<(&mut Camera, &mut Projection, Has<CameraDoEditor>), With<Camera3d>>,
) {
    let escala = janela.scale_factor();
    let tamanho = janela.physical_size();
    let viewport = area.0.and_then(|area| {
        let de = (Vec2::new(area.min.x, area.min.y) * escala).as_uvec2();
        let ate = (Vec2::new(area.max.x, area.max.y) * escala).as_uvec2();
        let medida = ate.min(tamanho).saturating_sub(de);
        (medida.x > 0 && medida.y > 0).then(|| Viewport {
            physical_position: de,
            physical_size: medida,
            ..default()
        })
    });
    for (mut camera, mut projecao, do_editor) in &mut cameras {
        camera.is_active = do_editor == (*aba == Aba::Cena);
        if let Some(viewport) = &viewport {
            camera.viewport = Some(viewport.clone());
            // Em área estreita, abre o ângulo vertical para não cortar os lados.
            let medida = viewport.physical_size.as_vec2();
            let proporcao = (medida.x / medida.y).min(1.0);
            let angulo = 2.0 * ((std::f32::consts::FRAC_PI_8).tan() / proporcao).atan();
            if let Projection::Perspective(p) = &mut *projecao {
                p.fov = angulo;
            }
        }
    }
}

fn meia_medida(tipo: &Tipo) -> Vec3 {
    match *tipo {
        Tipo::Plano { tamanho, .. } => Vec3::new(tamanho / 2.0, 0.01, tamanho / 2.0),
        Tipo::Capsula {
            raio, comprimento, ..
        } => Vec3::new(raio, comprimento / 2.0 + raio, raio),
        Tipo::Caixa {
            tamanho: (x, y, z), ..
        } => Vec3::new(x, y, z) / 2.0,
        Tipo::Esfera { raio, .. } => Vec3::splat(raio),
        _ => Vec3::splat(0.3),
    }
}

/// Distância até o raio entrar na caixa do objeto, se ele a atingir.
fn atingir(raio: Ray3d, transform: &Transform, meia: Vec3) -> Option<f32> {
    let local = transform.compute_affine().inverse();
    let origem = local.transform_point3(raio.origin);
    let direcao = local.transform_vector3(*raio.direction);
    let a = (-meia - origem) / direcao;
    let b = (meia - origem) / direcao;
    let entra = a.min(b).max_element();
    let sai = a.max(b).min_element();
    (entra <= sai && sai >= 0.0).then_some(entra.max(0.0))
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

fn tamanho_das_setas(camera: Vec3, alvo: Vec3) -> f32 {
    camera.distance(alvo) * 0.13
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

const EIXOS: [(Vec3, Color); 3] = [
    (Vec3::X, Color::srgb(0.92, 0.35, 0.35)),
    (Vec3::Y, Color::srgb(0.45, 0.8, 0.4)),
    (Vec3::Z, Color::srgb(0.37, 0.59, 0.94)),
];

#[allow(clippy::too_many_arguments)]
pub fn usar_mouse(
    ui: &egui::Ui,
    resposta: &egui::Response,
    camera: (&Camera, &GlobalTransform),
    controle: &mut CameraDoEditor,
    transform_da_camera: &mut Transform,
    objetos: &mut Objetos,
    selecionado: &mut Selecionado,
    arrasto: &mut Arrasto,
    editavel: bool,
    ferramenta: Ferramenta,
    preferencias: &Preferencias,
) {
    let (camera, global) = camera;
    // Com a interface ampliada, um ponto do egui vale mais que um da janela.
    let escala = ui.ctx().zoom_factor();
    let ponto = |p: egui::Pos2| Vec2::new(p.x, p.y) * escala;
    let raio = |p: egui::Pos2| camera.viewport_to_world(global, ponto(p)).ok();

    // Câmera: botão direito gira, botão do meio desliza, rolagem aproxima.
    let delta = resposta.drag_delta();
    if resposta.dragged_by(egui::PointerButton::Secondary) {
        let giro = 0.008 * preferencias.sensibilidade;
        controle.giro -= delta.x * giro;
        controle.inclinacao = (controle.inclinacao - delta.y * giro).clamp(-1.5, 1.5);
    }
    if resposta.dragged_by(egui::PointerButton::Middle) {
        let passo = controle.distancia * 0.0015;
        let rotacao = controle.transform().rotation;
        controle.alvo += rotacao * Vec3::new(-delta.x, delta.y, 0.0) * passo;
    }
    if resposta.hovered() {
        let rolagem = ui.input(|i| i.smooth_scroll_delta().y);
        controle.distancia =
            (controle.distancia * (-rolagem * 0.003 * preferencias.zoom).exp()).clamp(2.0, 80.0);
    }
    *transform_da_camera = controle.transform();

    if !editavel || !resposta.dragged_by(egui::PointerButton::Primary) {
        arrasto.0 = None;
    }
    if editavel && resposta.drag_started_by(egui::PointerButton::Primary) {
        let inicio = ui.input(|i| i.pointer.press_origin());
        arrasto.0 = inicio.and_then(|p| {
            let entidade = selecionado.0?;
            let item = objetos.get(entidade).ok()?;
            let (origem, rotacao) = (item.3.translation, item.3.rotation);
            let tamanho = tamanho_das_setas(global.translation(), origem);
            let na_tela = |v: Vec3| camera.world_to_viewport(global, v).ok();
            // Distância na tela entre o clique e uma linha desenhada.
            let distancia = |pontos: Vec<Vec3>| {
                let pontos: Vec<Vec2> = pontos.into_iter().filter_map(na_tela).collect();
                pontos
                    .windows(2)
                    .map(|par| distancia_ao_segmento(ponto(p), par[0], par[1]))
                    .min_by(f32::total_cmp)
            };
            let raio_anel = raio_do_anel(ferramenta, tamanho);
            let mut alcas = Vec::new();
            for (direcao, _) in EIXOS {
                if ferramenta.mostra_setas() {
                    let seta = vec![origem, origem + direcao * tamanho];
                    alcas.extend(distancia(seta).map(|d| (d, direcao, false)));
                }
                if ferramenta.mostra_aneis() {
                    let pontos = anel(origem, direcao, raio_anel).collect();
                    alcas.extend(distancia(pontos).map(|d| (d, direcao, true)));
                }
            }
            let (perto, direcao, girando) = alcas.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
            (perto < 12.0).then_some(())?;
            let pegada = if girando {
                Pegada::Girar {
                    angulo: angulo_na_tela(na_tela(origem)?, ponto(p)),
                    rotacao,
                }
            } else {
                Pegada::Mover {
                    inicio: no_eixo(raio(p)?, origem, direcao)?,
                }
            };
            Some(Eixo {
                entidade,
                direcao,
                origem,
                pegada,
            })
        });
    }
    if let (Some(eixo), Some(p)) = (&arrasto.0, resposta.interact_pointer_pos()) {
        if let Ok(mut item) = objetos.get_mut(eixo.entidade) {
            match eixo.pegada {
                Pegada::Mover { inicio } => {
                    let atual = raio(p).and_then(|r| no_eixo(r, eixo.origem, eixo.direcao));
                    if let Some(t) = atual {
                        item.3.translation = eixo.origem + eixo.direcao * (t - inicio);
                    }
                }
                Pegada::Girar { angulo, rotacao } => {
                    if let Ok(centro) = camera.world_to_viewport(global, eixo.origem) {
                        let de_frente = eixo.direcao.dot(global.translation() - eixo.origem) >= 0.0;
                        let mut giro = angulo_do_giro(centro, angulo, ponto(p), de_frente);
                        // Com Ctrl, gira em passos.
                        if ui.input(|i| i.modifiers.ctrl) {
                            let passo = preferencias.passo_do_giro.max(1.0).to_radians();
                            giro = (giro / passo).round() * passo;
                        }
                        item.3.rotation = Quat::from_axis_angle(eixo.direcao, giro) * rotacao;
                    }
                }
            }
        }
    }

    if resposta.clicked() {
        if let Some(raio) = resposta.interact_pointer_pos().and_then(raio) {
            selecionado.0 = objetos
                .iter()
                .filter_map(|item| atingir(raio, item.3, meia_medida(item.4)).map(|d| (item.0, d)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(entidade, _)| entidade);
        }
    }
}

/// Centraliza a câmera no objeto (tecla F).
pub fn focar(controle: &mut CameraDoEditor, alvo: Vec3) {
    controle.alvo = alvo;
}

pub fn desenhar_guias(
    mut grade: Gizmos,
    mut frente: Gizmos<Frente>,
    aba: Res<Aba>,
    jogo: Res<Jogo>,
    ferramenta: Res<Ferramenta>,
    selecionado: Res<Selecionado>,
    camera: Single<&Transform, With<CameraDoEditor>>,
    objetos: Query<(Entity, &Transform, &Tipo), With<NaCena>>,
    preferencias: Res<Preferencias>,
    fisicas: Query<&Fisica>,
) {
    if *aba != Aba::Cena {
        return;
    }
    let cinza = Color::srgba(0.62, 0.66, 0.76, 0.14);
    for i in (-10..=10).filter(|_| preferencias.grade) {
        let i = i as f32;
        grade.line(Vec3::new(i, 0.01, -10.0), Vec3::new(i, 0.01, 10.0), cinza);
        grade.line(Vec3::new(-10.0, 0.01, i), Vec3::new(10.0, 0.01, i), cinza);
    }
    for (entidade, transform, tipo) in &objetos {
        let marcado = selecionado.0 == Some(entidade);
        if let Some(fisica) = fisicas.get(entidade).ok().filter(|_| marcado) {
            desenhar_colisores(&mut frente, transform, fisica);
        }
        // Sol e câmera não têm malha: sem contorno não dariam para clicar.
        if !marcado && tipo.tem_malha() {
            continue;
        }
        let cor = if marcado {
            Color::srgb(1.0, 0.6, 0.1)
        } else {
            Color::srgb(0.8, 0.8, 0.8)
        };
        let meia = meia_medida(tipo);
        let matriz = transform.compute_affine();
        let canto = |n: u32| {
            let sinal = |bit: u32| if n & bit == 0 { -1.0 } else { 1.0 };
            matriz.transform_point3(meia * Vec3::new(sinal(1), sinal(2), sinal(4)))
        };
        for n in 0..8 {
            for bit in [1, 2, 4] {
                if n & bit == 0 {
                    frente.line(canto(n), canto(n | bit), cor);
                }
            }
        }
        if marcado && !jogo.rodando() {
            let origem = transform.translation;
            let tamanho = tamanho_das_setas(camera.translation, origem);
            for (direcao, cor) in EIXOS {
                if ferramenta.mostra_setas() {
                    frente.arrow(origem, origem + direcao * tamanho, cor);
                }
                if ferramenta.mostra_aneis() {
                    let raio = raio_do_anel(*ferramenta, tamanho);
                    frente.linestrip(anel(origem, direcao, raio), cor);
                }
            }
        }
    }
}

/// Contorno verde dos colisores, como na Unity.
fn desenhar_colisores(gizmos: &mut Gizmos<Frente>, transform: &Transform, fisica: &Fisica) {
    let verde = Color::srgb(0.35, 0.95, 0.45);
    let escala = transform.scale.abs();
    let horizontal = escala.x.max(escala.z);
    let em = |centro: Vec3| {
        Isometry3d::new(
            transform.translation + transform.rotation * (centro * transform.scale),
            transform.rotation,
        )
    };
    let capsula = |raio: f32, altura: f32| {
        let raio = raio * horizontal;
        Capsule3d::new(raio, (altura * escala.y - 2.0 * raio).max(0.0))
    };
    for colisor in &fisica.colisores {
        let onde = em(colisor.centro.into());
        match colisor.forma {
            Forma::Caixa { tamanho: (x, y, z) } => {
                gizmos.primitive_3d(&Cuboid::from_size(Vec3::new(x, y, z) * escala), onde, verde);
            }
            Forma::Esfera { raio } => {
                gizmos.sphere(onde, raio * escala.max_element(), verde);
            }
            Forma::Capsula { raio, altura } => {
                gizmos.primitive_3d(&capsula(raio, altura), onde, verde);
            }
            Forma::Cilindro { raio, altura } => {
                let forma = Cylinder::new(raio * horizontal, altura * escala.y);
                gizmos.primitive_3d(&forma, onde, verde);
            }
            // A malha é o próprio objeto, que já tem contorno.
            Forma::Malha { .. } => {}
        }
    }
    if let Some(p) = fisica.personagem {
        gizmos.primitive_3d(&capsula(p.raio, p.altura), em(Vec3::ZERO), verde);
    }
    for junta in &fisica.juntas {
        gizmos.sphere(em(junta.ancora.into()), 0.08, Color::srgb(1.0, 0.9, 0.2));
    }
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
    fn clique_acerta_a_caixa_escalada() {
        let transform = Transform::from_xyz(2.0, 0.0, 0.0).with_scale(Vec3::splat(2.0));
        let meia = Vec3::splat(0.5);
        let de_frente = raio(Vec3::new(2.9, 0.0, 10.0), Vec3::NEG_Z);
        assert!((atingir(de_frente, &transform, meia).unwrap() - 9.0).abs() < 1e-4);
        let ao_lado = raio(Vec3::new(3.1, 0.0, 10.0), Vec3::NEG_Z);
        assert_eq!(atingir(ao_lado, &transform, meia), None);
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
}
