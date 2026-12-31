//! A vista da cena: câmera livre, grade, contornos e seleção por clique.

use std::f32::consts::FRAC_PI_2;

use bevy::{camera::Viewport, prelude::*};
use bevy_egui::egui;

use super::{
    Objetos,
    alcas::{self, Arrasto, Ferramenta, Frente},
    arrastar::{self, Solto},
    icones, orientacao,
    pincel::{self, Pintura},
    selecao::{self, Selecionado},
    tema,
};
use crate::{
    audio::Audio,
    cena::{Limites, NaCena, Tipo},
    config::ConfigDoProjeto,
    config::Preferencias,
    fisica::{Colisor, Fisica, Forma},
    fisica::{Malhas, Modelo},
    jogo::Jogo,
    navegacao::{self, Agentes, Mapa, Nav, area_de},
    projeto::{Item, Projeto},
    scripts::Scripts,
    terreno::Relevos,
    vegetacao::Plantios,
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

#[derive(Component, Clone, Debug, PartialEq)]
pub struct CameraDoEditor {
    alvo: Vec3,
    giro: f32,
    inclinacao: f32,
    distancia: f32,
    pub modo_2d: bool,
    pub altura_2d: f32,
}

impl CameraDoEditor {
    pub fn nova(modo_2d: bool) -> Self {
        Self {
            alvo: if modo_2d {
                Vec3::ZERO
            } else {
                Vec3::new(0.0, 0.8, 0.0)
            },
            giro: 0.5,
            inclinacao: -0.45,
            distancia: 11.0,
            modo_2d,
            altura_2d: 12.0,
        }
    }

    pub fn altura_2d(&self) -> Option<f32> {
        self.modo_2d.then_some(self.altura_2d)
    }

    /// Vira-se para um alvo (centro e tamanho); o que não se diz fica como está.
    /// Ângulos em graus.
    pub fn olhar(
        &mut self,
        alvo: Option<(Vec3, f32)>,
        distancia: Option<f32>,
        giro: Option<f32>,
        inclinacao: Option<f32>,
    ) {
        if let Some((centro, tamanho)) = alvo {
            self.alvo = centro;
            self.distancia = (tamanho * 2.2).clamp(2.0, 200.0);
            self.altura_2d = (tamanho * 2.0).clamp(2.0, 200.0);
        }
        if let Some(distancia) = distancia {
            self.distancia = distancia.clamp(0.1, 1000.0);
            self.altura_2d = self.distancia;
        }
        if let Some(giro) = giro {
            self.giro = giro.to_radians();
        }
        if let Some(inclinacao) = inclinacao {
            self.inclinacao = inclinacao.clamp(-89.0, 89.0).to_radians();
        }
    }

    pub fn transform(&self) -> Transform {
        if self.modo_2d {
            return Transform::from_xyz(self.alvo.x, self.alvo.y, 100.0);
        }
        let rotacao = Quat::from_euler(EulerRot::YXZ, self.giro, self.inclinacao, 0.0);
        Transform {
            translation: self.alvo + rotacao * Vec3::new(0.0, 0.0, self.distancia),
            rotation: rotacao,
            ..default()
        }
    }
}

pub fn criar_camera(
    mut commands: Commands,
    mut gizmos: ResMut<GizmoConfigStore>,
    config: Res<ConfigDoProjeto>,
) {
    gizmos.config_mut::<Frente>().0.depth_bias = -1.0;
    gizmos.config_mut::<Frente>().0.line.width = 4.0;
    let modo_2d = config.modo_2d;
    let camera = CameraDoEditor::nova(modo_2d);
    let fundo = Color::srgb_u8(32, 35, 42);
    let mut entidade = commands.spawn((
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(fundo),
            ..default()
        },
        camera.transform(),
        camera,
    ));
    if modo_2d {
        entidade.insert(crate::visual::projecao_ortografica(12.0));
    }
}

/// Liga só a câmera da aba aberta e a encaixa na área central.
pub fn ajustar_cameras(
    aba: Res<Aba>,
    area: Res<AreaDaVista>,
    janela: Single<&Window>,
    mut cameras: Query<(&mut Camera, &mut Projection, Option<&CameraDoEditor>), With<Camera3d>>,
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
    for (mut camera, mut projecao, editor) in &mut cameras {
        let do_editor = editor.is_some();
        // Com o painel da vista escondido, nenhuma câmera desenha.
        let ativa = area.0.is_some() && do_editor == (*aba == Aba::Cena);
        if camera.is_active != ativa {
            camera.is_active = ativa;
        }
        if let Some(editor) = editor {
            if editor.modo_2d {
                let altura = editor.altura_2d.max(0.5);
                let modo = bevy::camera::ScalingMode::FixedVertical {
                    viewport_height: altura,
                };
                match &mut *projecao {
                    Projection::Orthographic(o) => {
                        let mesmo_modo = matches!(
                            o.scaling_mode,
                            bevy::camera::ScalingMode::FixedVertical { viewport_height }
                                if (viewport_height - altura).abs() < 1e-4
                        );
                        if !mesmo_modo {
                            o.scaling_mode = modo;
                        }
                        if (o.near - -1000.0).abs() > 1e-3 {
                            o.near = -1000.0;
                        }
                        if (o.far - 1000.0).abs() > 1e-3 {
                            o.far = 1000.0;
                        }
                    }
                    _ => *projecao = crate::visual::projecao_ortografica(altura),
                }
            } else if !matches!(*projecao, Projection::Perspective(_)) {
                *projecao = Projection::Perspective(PerspectiveProjection::default());
            }
        }
        if let Some(viewport) = &viewport {
            let mesmo_vp = camera.viewport.as_ref().is_some_and(|v| {
                v.physical_position == viewport.physical_position
                    && v.physical_size == viewport.physical_size
                    && v.depth == viewport.depth
            });
            if !mesmo_vp {
                camera.viewport = Some(viewport.clone());
            }
            // Em área estreita, abre o ângulo vertical para não cortar os lados.
            let medida = viewport.physical_size.as_vec2();
            let proporcao = (medida.x / medida.y).min(1.0);
            let angulo = 2.0 * ((std::f32::consts::FRAC_PI_8).tan() / proporcao).atan();
            if let Projection::Perspective(p) = &*projecao
                && (p.fov - angulo).abs() > 1e-5
                && let Projection::Perspective(p_mut) = &mut *projecao
            {
                p_mut.fov = angulo;
            }
        }
    }
}

/// Centro e meia medida da caixa do objeto, nas medidas dele. `None` para o
/// que só tem ícone.
pub(crate) fn caixa(tipo: &Tipo, limites: Option<&Limites>) -> Option<(Vec3, Vec3)> {
    let meia = match *tipo {
        Tipo::Plano { tamanho, .. } => Vec3::new(tamanho / 2.0, 0.01, tamanho / 2.0),
        Tipo::Capsula {
            raio, comprimento, ..
        } => Vec3::new(raio, comprimento / 2.0 + raio, raio),
        Tipo::Caixa {
            tamanho: (x, y, z), ..
        } => Vec3::new(x, y, z) / 2.0,
        Tipo::Esfera { raio, .. } => Vec3::splat(raio),
        Tipo::Sprite {
            tamanho: (w, h), ..
        } => Vec3::new(w / 2.0, h / 2.0, 0.02),
        Tipo::Modelo { .. } => return limites.map(|l| (l.centro, l.meia)),
        _ => return None,
    };
    Some((Vec3::ZERO, meia))
}

/// Distância até o raio entrar na caixa do objeto, se ele a atingir.
fn atingir(raio: Ray3d, transform: &Transform, (centro, meia): (Vec3, Vec3)) -> Option<f32> {
    let local = transform.compute_affine().inverse();
    let origem = local.transform_point3(raio.origin) - centro;
    let direcao = local.transform_vector3(*raio.direction);
    let a = (-meia - origem) / direcao;
    let b = (meia - origem) / direcao;
    let entra = a.min(b).max_element();
    let sai = a.max(b).min_element();
    (entra <= sai && sai >= 0.0).then_some(entra.max(0.0))
}

/// Os oito cantos da caixa do objeto, no mundo.
fn cantos(transform: &Transform, (centro, meia): (Vec3, Vec3)) -> [Vec3; 8] {
    let matriz = transform.compute_affine();
    std::array::from_fn(|n| {
        let sinal = |bit: usize| if n & bit == 0 { -1.0 } else { 1.0 };
        matriz.transform_point3(centro + meia * Vec3::new(sinal(1), sinal(2), sinal(4)))
    })
}

/// As doze arestas, como pares de índices dos cantos.
fn arestas() -> impl Iterator<Item = (usize, usize)> {
    (0..8).flat_map(|n| {
        [1, 2, 4]
            .into_iter()
            .filter(move |bit| n & bit == 0)
            .map(move |bit| (n, n | bit))
    })
}

#[allow(clippy::too_many_arguments)]
pub fn usar_mouse(
    ui: &mut egui::Ui,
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
    limites: &Query<&Limites>,
    pintura: &mut Pintura,
    projeto: &Projeto,
) -> Option<Solto> {
    let (camera, global) = camera;
    // Com a interface ampliada, um ponto do egui vale mais que um da janela.
    let escala = ui.ctx().zoom_factor();
    let ponto = |p: egui::Pos2| Vec2::new(p.x, p.y) * escala;
    let raio = |p: egui::Pos2| camera.viewport_to_world(global, ponto(p)).ok();

    // Câmera: em 2D direito ou meio desliza e rolagem aproxima; em 3D direito gira.
    let delta = resposta.drag_delta();
    if controle.modo_2d {
        if resposta.dragged_by(egui::PointerButton::Secondary)
            || resposta.dragged_by(egui::PointerButton::Middle)
        {
            let passo = controle.altura_2d / resposta.rect.height().max(1.0);
            controle.alvo.x -= delta.x * passo;
            controle.alvo.y += delta.y * passo;
        }
        if resposta.hovered() {
            let rolagem = ui.input(|i| i.smooth_scroll_delta().y);
            controle.altura_2d = (controle.altura_2d
                * (-rolagem * 0.003 * preferencias.zoom).exp())
            .clamp(1.0, 200.0);
        }
    } else {
        if resposta.dragged_by(egui::PointerButton::Secondary) {
            let giro = 0.008 * preferencias.sensibilidade;
            controle.giro -= delta.x * giro;
            controle.inclinacao =
                (controle.inclinacao - delta.y * giro).clamp(-FRAC_PI_2, FRAC_PI_2);
        }
        if resposta.dragged_by(egui::PointerButton::Middle) {
            let passo = controle.distancia * 0.0015;
            let rotacao = controle.transform().rotation;
            controle.alvo += rotacao * Vec3::new(-delta.x, delta.y, 0.0) * passo;
        }
        if resposta.hovered() {
            let rolagem = ui.input(|i| i.smooth_scroll_delta().y);
            controle.distancia = (controle.distancia
                * (-rolagem * 0.003 * preferencias.zoom).exp())
            .clamp(2.0, 80.0);
        }
    }
    *transform_da_camera = controle.transform();

    // Com um pincel escolhido, o botão esquerdo pinta em vez de selecionar.
    let principal = selecionado.principal();
    let pintando = editavel && pintura.ativo(objetos, principal);
    pintura.pincel.mira = None;
    pintura.pincel.celula = None;
    if let (true, Some(principal)) = (pintando, principal) {
        let mira = resposta
            .hover_pos()
            .or_else(|| resposta.interact_pointer_pos())
            .and_then(raio)
            .and_then(|r| pintura.apontar(objetos, principal, projeto, r));
        pintura.pincel.mira = mira;
        let (apertado, dt, shift) = ui.input(|i| {
            (
                i.pointer.primary_down(),
                i.stable_dt.min(0.05),
                i.modifiers.shift,
            )
        });
        match mira {
            Some(ponto) if apertado && resposta.is_pointer_button_down_on() => {
                pintura.aplicar(objetos, principal, projeto, ponto, dt, shift);
                ui.ctx().request_repaint();
            }
            _ => pintura.soltar(),
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            pintura.pincel.modo = pincel::Modo::Nenhum;
        }
    }

    if !editavel || !resposta.dragged_by(egui::PointerButton::Primary) {
        alcas::soltar(arrasto);
    }
    if editavel && !pintando && resposta.drag_started_by(egui::PointerButton::Primary) {
        let inicio = ui.input(|i| i.pointer.press_origin());
        let principal = selecionado
            .principal()
            .filter(|&e| objetos.get(e).is_ok_and(|o| !o.4.e_interface()));
        if let (Some(p), Some(principal)) = (inicio, principal) {
            let alvos = selecao::alvos(objetos, selecionado.todos());
            alcas::pegar(
                arrasto,
                ferramenta,
                (camera, global),
                objetos,
                principal,
                &alvos,
                ponto(p),
                controle.altura_2d(),
            );
        }
    }
    if let Some(p) = resposta.interact_pointer_pos() {
        let encaixe = ui.input(|i| i.modifiers.ctrl);
        alcas::arrastar(
            arrasto,
            (camera, global),
            objetos,
            ponto(p),
            encaixe,
            preferencias,
        );
    }
    let na_cena = icones::achar((camera, global), objetos, limites, escala);
    let pintor = ui.painter_at(resposta.rect);
    icones::desenhar(&pintor, &na_cena, objetos, |e| selecionado.contem(e));

    // O quadrado da escala é desenhado pelo egui, para ficar por cima de tudo.
    if editavel && ferramenta == Ferramenta::Escalar {
        let centro = selecionado
            .principal()
            .and_then(|e| objetos.get(e).ok())
            .filter(|item| !item.4.e_interface())
            .and_then(|item| camera.world_to_viewport(global, item.3.translation).ok());
        if let Some(c) = centro {
            alcas::desenhar_centro(&pintor, egui::pos2(c.x, c.y) / escala, escala);
        }
    }

    // Por cima da vista 3D, então ganha o clique e o arrasto ali.
    if !controle.modo_2d
        && let Some(lado) = orientacao::desenhar(ui, resposta.rect, controle.transform().rotation)
    {
        (controle.giro, controle.inclinacao) = orientacao::angulos_da_vista(lado);
        *transform_da_camera = controle.transform();
    }

    // Um arquivo vindo do Projeto cai no objeto debaixo do mouse.
    let mut solto = None;
    let arrastado = arrastar::arrastado(ui.ctx())
        .filter(|(item, _)| *item != Item::Cena && !arrastar::cria_objeto(*item));
    if let (true, Some((item, caminho))) = (editavel, arrastado) {
        let sobre = ui.rect_contains_pointer(resposta.rect);
        let alvo = ui
            .ctx()
            .pointer_latest_pos()
            .filter(|_| sobre)
            .and_then(|p| icones::em(&na_cena, p).or_else(|| no_raio(objetos, limites, raio(p)?)))
            .filter(|&alvo| arrastar::aceita(item, objetos, alvo));
        let mut destino = None;
        if let Some(objeto) = alvo.and_then(|e| objetos.get(e).ok()) {
            destino = Some(objeto.2.to_string());
            if let Some(caixa) = caixa(objeto.4, limites.get(objeto.0).ok()) {
                contornar(&pintor, (camera, global), &cantos(objeto.3, caixa), escala);
            }
        }
        if sobre {
            arrastar::etiqueta(ui.ctx(), destino.as_deref());
        }
        if arrastar::zona(ui, resposta.rect) {
            solto = alvo.map(|alvo| Solto {
                item,
                caminho,
                alvos: vec![alvo],
                ponto: None,
            });
        }
    }

    // Prefab e modelo se soltam em qualquer lugar: num objeto ou no chão.
    if editavel
        && let Some((item, caminho)) = arrastar::arrastado(ui.ctx())
        && arrastar::cria_objeto(item)
    {
        let mouse = ui.ctx().pointer_latest_pos();
        if ui.rect_contains_pointer(resposta.rect) {
            arrastar::etiqueta(ui.ctx(), None);
        }
        if arrastar::zona(ui, resposta.rect) {
            let ponto = mouse.and_then(raio).map(|r| {
                if controle.modo_2d {
                    let t = r
                        .intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Z))
                        .unwrap_or(100.0);
                    let p = r.get_point(t);
                    Vec3::new(p.x, p.y, 0.0)
                } else {
                    pincel::no_terreno(objetos, &pintura.relevos, projeto, r)
                        .map_or_else(|| onde_cai(objetos, limites, r, controle.alvo), |t| t.1)
                }
            });
            solto = Some(Solto {
                item,
                caminho,
                alvos: Vec::new(),
                ponto,
            });
        }
    }

    if !pintando
        && resposta.clicked()
        && let Some(p) = resposta.interact_pointer_pos()
    {
        // O terreno fica por último: está debaixo de tudo.
        let achado = icones::em(&na_cena, p)
            .or_else(|| no_raio(objetos, limites, raio(p)?))
            .or_else(|| {
                pincel::no_terreno(objetos, &pintura.relevos, projeto, raio(p)?).map(|t| t.0)
            })
            .or_else(|| no_mapa(objetos, &pintura.mapas, projeto, raio(p)?));
        let teclas = ui.input(|i| i.modifiers);
        match achado {
            Some(e) if teclas.command => selecionado.alternar(e),
            Some(e) if teclas.shift => selecionado.somar(e),
            Some(e) => selecionado.so(e),
            // Errar o alvo com Ctrl ou Shift não joga a seleção fora.
            None if teclas.command || teclas.shift => {}
            None => selecionado.limpar(),
        }
    }
    solto
}

/// A caixa do objeto desenhada pelo egui, para mostrar onde vai soltar.
fn contornar(
    pintor: &egui::Painter,
    camera: (&Camera, &GlobalTransform),
    cantos: &[Vec3; 8],
    zoom: f32,
) {
    let na_tela = |ponto| {
        let p = camera.0.world_to_viewport(camera.1, ponto).ok()?;
        Some(egui::pos2(p.x, p.y) / zoom)
    };
    let traco = egui::Stroke::new(2.0, tema::ESCURA.destaque);
    for (a, b) in arestas() {
        if let (Some(a), Some(b)) = (na_tela(cantos[a]), na_tela(cantos[b])) {
            pintor.line_segment([a, b], traco);
        }
    }
}

/// Onde o raio bate: num objeto ou no chão. Olhando para o céu, na altura do
/// ponto que a câmera mira.
fn onde_cai(objetos: &Objetos, limites: &Query<&Limites>, raio: Ray3d, mira: Vec3) -> Vec3 {
    let objeto = objetos
        .iter()
        .filter_map(|item| atingir(raio, item.3, caixa(item.4, limites.get(item.0).ok())?))
        .min_by(f32::total_cmp);
    let chao = raio.intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y));
    let distancia = objeto.or(chao).filter(|d| *d < 200.0);
    let distancia = distancia.unwrap_or_else(|| raio.origin.distance(mira));
    raio.get_point(distancia)
}

/// O mapa de blocos cujo retângulo contém o ponto onde o raio cruza o plano dele.
fn no_mapa(
    objetos: &Objetos,
    mapas: &crate::mapa::Mapas,
    projeto: &Projeto,
    raio: Ray3d,
) -> Option<Entity> {
    objetos
        .iter()
        .filter_map(|item| {
            let Tipo::MapaDeBlocos { arquivo, .. } = item.4 else {
                return None;
            };
            let (mapa, _) = mapas.obter(&projeto.raiz, arquivo)?;
            let normal = item.3.rotation * Vec3::Z;
            let t = raio.intersect_plane(item.3.translation, InfinitePlane3d::new(normal))?;
            let ponto = raio.get_point(t);
            let local = item.3.compute_affine().inverse().transform_point3(ponto);
            mapa.celula_em(Vec2::new(local.x, local.y))?;
            Some((item.0, t))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// O objeto mais perto que o raio atinge. Os sem caixa têm ícone.
pub fn no_raio(objetos: &Objetos, limites: &Query<&Limites>, raio: Ray3d) -> Option<Entity> {
    objetos
        .iter()
        .filter_map(|item| {
            let caixa = caixa(item.4, limites.get(item.0).ok())?;
            let mut transform = *item.3;
            if let Tipo::Sprite { camada, ordem, .. } = *item.4 {
                transform.translation.z += crate::sprite::profundidade(camada, ordem, item.1.0);
            }
            atingir(raio, &transform, caixa).map(|d| (item.0, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(entidade, _)| entidade)
}

/// Centraliza a câmera no objeto (tecla F).
pub fn focar(controle: &mut CameraDoEditor, alvo: Vec3) {
    controle.alvo = alvo;
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct Guias2d<'w, 's> {
    visuais: Query<'w, 's, &'static crate::visual::Visual>,
    config: Res<'w, ConfigDoProjeto>,
    mapas: Res<'w, crate::mapa::Mapas>,
    mapas_play: Res<'w, crate::mapa::MapasNoPlay>,
    projeto: Res<'w, Projeto>,
}

#[allow(clippy::too_many_arguments)]
pub fn desenhar_guias(
    mut grade: Gizmos,
    mut frente: Gizmos<Frente>,
    aba: Res<Aba>,
    jogo: Res<Jogo>,
    ferramenta: Res<Ferramenta>,
    selecionado: Res<Selecionado>,
    camera: Single<(&Transform, &CameraDoEditor)>,
    objetos: Query<(Entity, &Transform, &Tipo), With<NaCena>>,
    preferencias: Res<Preferencias>,
    fisicas: Query<&Fisica>,
    limites: Query<&Limites>,
    malhas: Malhas,
    pincel: Res<pincel::Pincel>,
    guias2d: Guias2d,
) {
    let de_malha = |c: &Colisor| matches!(c.forma, Forma::Malha { .. } | Forma::Decomposta);
    // O colisor de malha de um modelo aparece pelos triângulos dele. Muito
    // pesado para desenhar, ou de outra forma, mostra a caixa.
    let desenhar_malha = |gizmos: &mut Gizmos<Frente>,
                          entidade,
                          transform: &Transform,
                          tipo: &Tipo,
                          fisica: &Fisica| {
        let centro = fisica
            .colisores
            .iter()
            .find(|c| de_malha(c))
            .map_or(Vec3::ZERO, |c| c.centro.into());
        if matches!(tipo, Tipo::Modelo { .. })
            && let Modelo::Pronto(t) = malhas.do_modelo(entidade)
            && t.indices.len() <= MAXIMO_DE_TRIANGULOS
        {
            for triangulo in &t.indices {
                let [a, b, c] =
                    triangulo.map(|i| transform.transform_point(t.vertices[i as usize] + centro));
                gizmos.linestrip([a, b, c, a], VERDE_DO_COLISOR);
            }
        } else if let Some(caixa) = caixa(tipo, limites.get(entidade).ok()) {
            let cantos = cantos(transform, caixa);
            for (a, b) in arestas() {
                gizmos.line(cantos[a], cantos[b], VERDE_DO_COLISOR);
            }
        }
    };
    let (camera_transform, controle) = *camera;
    let em_2d_do = |tipo: &Tipo| {
        controle.modo_2d
            || guias2d.config.modo_2d
            || matches!(tipo, Tipo::Sprite { .. } | Tipo::MapaDeBlocos { .. })
    };
    let desenhar_colisores_do_mapa =
        |gizmos: &mut Gizmos<Frente>, entidade: Entity, transform: &Transform, arquivo: &str| {
            let mapa_play = jogo
                .rodando()
                .then(|| guias2d.mapas_play.alterados.get(&entidade).map(|(m, _)| m))
                .flatten();
            let mapa_arq = if mapa_play.is_none() {
                guias2d
                    .mapas
                    .obter(&guias2d.projeto.raiz, arquivo)
                    .map(|(m, _)| m)
            } else {
                None
            };
            let Some(mapa) = mapa_play.or(mapa_arq.as_deref()) else {
                return;
            };
            let p = |x, y| transform.transform_point(Vec3::new(x, y, 0.0));
            for (c, tam) in mapa.retangulos_solidos() {
                let (mx, my) = (tam.x * 0.5, tam.y * 0.5);
                gizmos.linestrip(
                    [
                        p(c.x - mx, c.y - my),
                        p(c.x + mx, c.y - my),
                        p(c.x + mx, c.y + my),
                        p(c.x - mx, c.y + my),
                        p(c.x - mx, c.y - my),
                    ],
                    VERDE_DO_COLISOR,
                );
            }
        };
    // No Play os colisores de todos aparecem nas duas abas, se pedido.
    let todos = jogo.rodando() && preferencias.colisores_no_play;
    if todos {
        for (entidade, transform, tipo) in &objetos {
            let Ok(fisica) = fisicas.get(entidade) else {
                continue;
            };
            desenhar_colisores(&mut frente, transform, fisica, em_2d_do(tipo));
            if let Tipo::MapaDeBlocos { arquivo, .. } = tipo
                && !fisica.colisores.is_empty()
            {
                desenhar_colisores_do_mapa(&mut frente, entidade, transform, arquivo);
            } else if fisica.colisores.iter().any(de_malha) {
                desenhar_malha(&mut frente, entidade, transform, tipo, fisica);
            }
        }
    }
    if *aba != Aba::Cena {
        return;
    }
    let cinza = Color::srgba(0.62, 0.66, 0.76, 0.14);
    if preferencias.grade {
        if controle.modo_2d {
            // Grade 2D no plano XY, atrás dos sprites.
            let passo = if controle.altura_2d > 60.0 {
                5.0
            } else if controle.altura_2d > 25.0 {
                2.0
            } else {
                1.0
            };
            let alcance = (controle.altura_2d * 1.5).max(16.0);
            let cx = (controle.alvo.x / passo).floor() * passo;
            let cy = (controle.alvo.y / passo).floor() * passo;
            let n = (alcance / passo).ceil() as i32;
            let z = -50.0;
            let (x0, x1) = (cx - n as f32 * passo, cx + n as f32 * passo);
            let (y0, y1) = (cy - n as f32 * passo, cy + n as f32 * passo);
            for i in -n..=n {
                let x = cx + i as f32 * passo;
                let y = cy + i as f32 * passo;
                let cor_x = if x.abs() < 1e-4 {
                    Color::srgba(0.45, 0.8, 0.4, 0.4)
                } else {
                    cinza
                };
                let cor_y = if y.abs() < 1e-4 {
                    Color::srgba(0.92, 0.35, 0.35, 0.4)
                } else {
                    cinza
                };
                grade.line(Vec3::new(x, y0, z), Vec3::new(x, y1, z), cor_x);
                grade.line(Vec3::new(x0, y, z), Vec3::new(x1, y, z), cor_y);
            }
        } else {
            for i in -10..=10 {
                let i = i as f32;
                grade.line(Vec3::new(i, 0.01, -10.0), Vec3::new(i, 0.01, 10.0), cinza);
                grade.line(Vec3::new(-10.0, 0.01, i), Vec3::new(10.0, 0.01, i), cinza);
            }
        }
    }
    for (entidade, transform, tipo) in &objetos {
        let marcado = selecionado.contem(entidade);
        // Na vista 2D, mostra o enquadramento da câmera ortográfica da cena.
        if controle.modo_2d
            && *tipo == Tipo::Camera
            && let Some(altura) = guias2d
                .visuais
                .get(entidade)
                .ok()
                .and_then(|v| v.ortografica)
        {
            let proporcao =
                guias2d.config.largura.max(1) as f32 / guias2d.config.altura.max(1) as f32;
            let meia_x = altura * proporcao * 0.5;
            let meia_y = altura * 0.5;
            let c = Vec3::new(transform.translation.x, transform.translation.y, 0.0);
            let cor_cam = if marcado {
                Color::srgb(1.0, 0.6, 0.1)
            } else {
                Color::srgba(0.85, 0.88, 0.95, 0.55)
            };
            let a = c + Vec3::new(-meia_x, -meia_y, 0.0);
            let b = c + Vec3::new(meia_x, -meia_y, 0.0);
            let d = c + Vec3::new(meia_x, meia_y, 0.0);
            let e = c + Vec3::new(-meia_x, meia_y, 0.0);
            frente.linestrip([a, b, d, e, a], cor_cam);
        }
        if let Tipo::MapaDeBlocos { arquivo, .. } = tipo
            && let Some((mapa, _)) = guias2d.mapas.obter(&guias2d.projeto.raiz, arquivo)
        {
            let meia = mapa.tamanho_total() * 0.5;
            let p = |x, y| transform.transform_point(Vec3::new(x, y, 0.0));
            let borda = if marcado {
                Color::srgb(1.0, 0.6, 0.1)
            } else if controle.modo_2d {
                Color::srgba(0.6, 0.7, 0.85, 0.25)
            } else {
                Color::NONE
            };
            if borda != Color::NONE {
                frente.linestrip(
                    [
                        p(-meia.x, -meia.y),
                        p(meia.x, -meia.y),
                        p(meia.x, meia.y),
                        p(-meia.x, meia.y),
                        p(-meia.x, -meia.y),
                    ],
                    borda,
                );
            }
            if marcado && !todos && fisicas.get(entidade).is_ok_and(|f| !f.colisores.is_empty()) {
                desenhar_colisores_do_mapa(&mut frente, entidade, transform, arquivo);
            }
        }
        // O alcance de um trecho aparece sempre, mais forte se selecionado.
        if let Tipo::Trecho { raio, .. } = tipo {
            let deitado = Quat::from_rotation_x(FRAC_PI_2);
            let cor = Color::srgba(0.7, 0.5, 1.0, if marcado { 1.0 } else { 0.35 });
            let onde = Isometry3d::new(transform.translation, deitado);
            frente.circle(onde, *raio, cor).resolution(96);
        }
        if let Some(fisica) = fisicas.get(entidade).ok().filter(|_| marcado && !todos) {
            desenhar_colisores(&mut frente, transform, fisica, em_2d_do(tipo));
            // Nas formas simples o contorno da seleção já mostra a malha.
            if matches!(tipo, Tipo::Modelo { .. }) && fisica.colisores.iter().any(de_malha) {
                desenhar_malha(&mut frente, entidade, transform, tipo, fisica);
            }
        }
        if !marcado {
            continue;
        }
        let cor = Color::srgb(1.0, 0.6, 0.1);
        // Sem caixa não há contorno: o ícone já mostra a seleção.
        if let Some(caixa) = caixa(tipo, limites.get(entidade).ok()) {
            let cantos = cantos(transform, caixa);
            for (a, b) in arestas() {
                frente.line(cantos[a], cantos[b], cor);
            }
        }
        // A interface não tem lugar no mundo: nada de setas.
        if selecionado.principal() == Some(entidade)
            && !jogo.rodando()
            && !tipo.e_interface()
            && !pincel.modo.serve(tipo)
        {
            alcas::desenhar(
                &mut frente,
                *ferramenta,
                camera_transform.translation,
                transform,
                controle.altura_2d(),
            );
        }
    }
}

/// Acima disso os triângulos deixam o editor lento.
const MAXIMO_DE_TRIANGULOS: usize = 5000;

const AZUL_DA_AREA: Color = Color::srgba(0.25, 0.65, 1.0, 0.55);

/// O cenário de que a área desenhada foi calculada.
type Cenario = Vec<(Entity, Transform, Tipo, Fisica)>;

#[derive(bevy::ecs::system::SystemParam)]
pub struct EstadoNavegacao<'w, 's> {
    aba: Res<'w, Aba>,
    jogo: Res<'w, Jogo>,
    preferencias: Res<'w, Preferencias>,
    selecionado: Res<'w, Selecionado>,
    scripts: Res<'w, Scripts>,
    config: Res<'w, ConfigDoProjeto>,
    objetos: navegacao::Objetos<'w, 's>,
    malhas: Malhas<'w, 's>,
    agentes: Res<'w, Agentes>,
    relevos: Res<'w, Relevos>,
    plantios: Res<'w, Plantios>,
}

/// A área navegável na aba Cena (Janela > Área navegável) e, no Play, o
/// caminho que o selecionado pediu.
pub fn desenhar_navegacao(
    mut gizmos: Gizmos,
    nav: EstadoNavegacao,
    mut feita: Local<Option<(Cenario, Mapa)>>,
    mut versoes: Local<(u64, u64)>,
) {
    let EstadoNavegacao {
        aba,
        jogo,
        preferencias,
        selecionado,
        scripts,
        config,
        objetos,
        malhas,
        agentes,
        relevos,
        plantios,
    } = nav;
    // Um relevo ou uma vegetação pintados mudam a área sem mudar a cena.
    let agora = (relevos.ultima_versao(), plantios.ultima_versao());
    if std::mem::replace(&mut *versoes, agora) != agora {
        *feita = None;
    }
    // Um pouco acima do chão, para não sumir nele.
    let acima = Vec3::Y * 0.05;
    if jogo.rodando()
        && let Some(pontos) = selecionado.principal().and_then(|e| scripts.caminho_de(e))
    {
        gizmos.linestrip(pontos, Color::srgb(1.0, 0.85, 0.2));
    }
    // O que falta do caminho do agente selecionado.
    if jogo.rodando()
        && let Some(pontos) = selecionado.principal().and_then(|e| agentes.caminho(e))
    {
        let linha = pontos.into_iter().map(|p| p + acima);
        gizmos.linestrip(linha, Color::srgb(1.0, 0.85, 0.2));
    }
    if !preferencias.area_navegavel || *aba != Aba::Cena {
        *feita = None;
        return;
    }
    let cenario: Cenario = objetos
        .iter()
        .filter(|o| navegacao::e_cenario(o.3, o.4))
        .map(|o| (o.0, *o.1, o.2.clone(), o.3.clone()))
        .collect();
    let mudou = feita
        .as_ref()
        .is_none_or(|(antes, mapa)| *antes != cenario || mapa.config != config.navegacao);
    // Durante o Play fica a área do começo dele.
    if mudou && (!jogo.rodando() || feita.is_none()) {
        *feita = navegacao::reunir(&objetos, &malhas)
            .map(|g| (cenario, Mapa::novo(g, config.navegacao)));
    }
    if let Some((_, mapa)) = &*feita {
        for (a, b) in mapa.grade().arestas() {
            gizmos.line(a + acima, b + acima, AZUL_DA_AREA);
        }
    }
}

type ObjetoDaLigacao<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Name,
        &'static Transform,
        &'static Tipo,
        Option<&'static Nav>,
    ),
    With<NaCena>,
>;

/// Área com custo, salto, patrulha, alcance do som 3D e gizmos de Decal, Volume Visual e Sonda de Luz.
pub fn desenhar_ligacoes(
    mut gizmos: Gizmos<Frente>,
    aba: Res<Aba>,
    selecionado: Res<Selecionado>,
    objetos: ObjetoDaLigacao,
    sons: Query<(Entity, &Transform, &Audio), With<NaCena>>,
    visuais: Query<
        (
            Entity,
            &Transform,
            Option<&GlobalTransform>,
            &crate::visual::Visual,
        ),
        With<NaCena>,
    >,
) {
    if *aba != Aba::Cena {
        return;
    }
    for (entidade, tr, gt, vis) in &visuais {
        let sel = selecionado.contem(entidade);
        let (esc, rot, pos) = gt.map_or((tr.scale, tr.rotation, tr.translation), |g| {
            g.to_scale_rotation_translation()
        });
        let pose = Isometry3d::new(pos, rot);
        // Gizmo de Decal 3D (G19): caixa de projeção + seta direcional -Y.
        if let Some(d) = vis.decal.as_ref().filter(|d| d.ativo) {
            let cor = if sel {
                Color::srgb(0.25, 0.92, 1.0)
            } else {
                Color::srgba(0.25, 0.85, 0.95, 0.35)
            };
            let _ = d;
            gizmos.primitive_3d(&Cuboid::from_size(esc.abs()), pose, cor);
            let topo = pos + rot * Vec3::new(0.0, esc.y.abs() * 0.45, 0.0);
            let base = pos + rot * Vec3::new(0.0, -esc.y.abs() * 0.45, 0.0);
            gizmos.arrow(topo, base, cor);
        }
        // Gizmo de Volume Visual (G20): caixa/esfera interna + margem de transição externa.
        if let Some(vol) = vis.volume_visual.as_ref().filter(|v| v.ativo)
            && vol.modo != crate::visual::ModoVolumeVisual::Global
        {
            let cor_int = if sel {
                Color::srgb(0.88, 0.35, 1.0)
            } else {
                Color::srgba(0.85, 0.35, 1.0, 0.35)
            };
            let cor_ext = cor_int.with_alpha(if sel { 0.45 } else { 0.16 });
            match vol.modo {
                crate::visual::ModoVolumeVisual::Caixa => {
                    let tam = esc.abs();
                    gizmos.primitive_3d(&Cuboid::from_size(tam), pose, cor_int);
                    if vol.distancia_transicao > 0.01 {
                        let ext = tam + Vec3::splat(vol.distancia_transicao * 2.0);
                        gizmos.primitive_3d(&Cuboid::from_size(ext), pose, cor_ext);
                    }
                }
                crate::visual::ModoVolumeVisual::Esfera => {
                    let raio = esc.abs().max_element() * 0.5;
                    gizmos.sphere(pose, raio, cor_int);
                    if vol.distancia_transicao > 0.01 {
                        gizmos.sphere(pose, raio + vol.distancia_transicao, cor_ext);
                    }
                }
                crate::visual::ModoVolumeVisual::Global => {}
            }
        }
        // Gizmo de Sonda de Luz / Reflexo (G21): volume de influência, borda de falloff e esfera central.
        if let Some(sonda) = vis.sonda.as_ref().filter(|s| s.ativa) {
            let cor = if sel {
                Color::srgb(1.0, 0.82, 0.25)
            } else {
                Color::srgba(1.0, 0.8, 0.25, 0.4)
            };
            let tam = esc.abs();
            gizmos.sphere(pose, 0.28, cor);
            if sel {
                gizmos.primitive_3d(&Cuboid::from_size(tam), pose, cor);
                let inner = Vec3::new(
                    tam.x * (1.0 - sonda.suavizacao_borda.0.clamp(0.0, 0.98)),
                    tam.y * (1.0 - sonda.suavizacao_borda.1.clamp(0.0, 0.98)),
                    tam.z * (1.0 - sonda.suavizacao_borda.2.clamp(0.0, 0.98)),
                );
                gizmos.primitive_3d(&Cuboid::from_size(inner), pose, cor.with_alpha(0.45));
            }
        }
        // Gizmo de Volume de Neblina (quando selecionado).
        if sel && let Some(neb) = vis.volume_de_neblina.as_ref().filter(|n| n.ativo) {
            let cor = Color::srgba(0.7, 0.85, 0.95, 0.65);
            match neb.forma {
                crate::visual::FormaDoVolumeDeNeblina::Caixa => {
                    gizmos.primitive_3d(&Cuboid::from_size(esc.abs()), pose, cor);
                }
                crate::visual::FormaDoVolumeDeNeblina::Esfera => {
                    gizmos.sphere(pose, esc.abs().max_element() * 0.5, cor);
                }
            }
        }
        // Gizmo de Superfície de Água (G23): contorno horizontal em ciano quando selecionada.
        if sel && let Some(ag) = vis.agua.as_ref().filter(|a| a.ativo) {
            let cor = Color::srgb(0.2, 0.82, 0.98);
            let tam = Vec3::new(
                ag.tamanho.0.max(0.1) * esc.x.abs(),
                0.08,
                ag.tamanho.1.max(0.1) * esc.z.abs(),
            );
            gizmos.primitive_3d(&Cuboid::from_size(tam), pose, cor);
        }
        // Gizmo de Luz 2D (G24): círculo de alcance no plano XY + cone para holofote.
        if let Some(l2d) = vis.luz_2d.as_ref().filter(|l| l.ligada) {
            let base_c = Color::srgb_u8(l2d.cor.0, l2d.cor.1, l2d.cor.2);
            let cor = if sel { base_c } else { base_c.with_alpha(0.35) };
            gizmos.circle(Isometry3d::from_translation(pos), 0.22, cor);
            if sel && l2d.tipo != crate::visual::TipoLuz2d::Ambiente {
                let r = l2d.alcance.max(0.05);
                gizmos.circle(Isometry3d::from_translation(pos), r, cor.with_alpha(0.65));
                if l2d.tipo == crate::visual::TipoLuz2d::Holofote {
                    let dir = (rot * Vec3::X).truncate().normalize_or(Vec2::X);
                    let ang = (l2d.angulo * 0.5).to_radians();
                    for sinal in [-1.0_f32, 1.0] {
                        let (s, c) = (sinal * ang).sin_cos();
                        let v = Vec3::new(dir.x * c - dir.y * s, dir.x * s + dir.y * c, 0.0);
                        gizmos.line(pos, pos + v * r, cor);
                    }
                }
            }
        }
    }
    for (entidade, transform, audio) in &sons {
        if !audio.espacial || !selecionado.contem(entidade) {
            continue;
        }
        let onde = Isometry3d::from_translation(transform.translation);
        let azul = Color::srgb(0.35, 0.7, 1.0);
        gizmos.sphere(onde, audio.distancia_minima, azul);
        gizmos.sphere(onde, audio.distancia_maxima, azul.with_alpha(0.45));
    }
    let onde = |nome: &str| {
        objetos
            .iter()
            .find(|o| o.1.as_str() == nome)
            .map(|o| o.2.translation)
    };
    for (entidade, _, transform, tipo, nav) in &objetos {
        let Some(nav) = nav.filter(|_| selecionado.contem(entidade)) else {
            continue;
        };
        let cor = Color::srgb(1.0, 0.85, 0.2);
        if nav.area.is_some() {
            let caixa = area_de(tipo, transform);
            let forma = Cuboid::from_size(caixa.meia * 2.0);
            let pose = Isometry3d::new(caixa.centro, caixa.giro);
            gizmos.primitive_3d(&forma, pose, cor);
        }
        if let Some(salto) = &nav.salto
            && let Some(ate) = onde(&salto.ate)
        {
            let meio = transform.translation.lerp(ate, 0.5) + Vec3::Y * salto.altura * 2.0;
            let curva = (0..=16).map(|i| {
                let t = i as f32 / 16.0;
                transform
                    .translation
                    .lerp(meio, t)
                    .lerp(meio.lerp(ate, t), t)
            });
            gizmos.linestrip(curva, cor);
            gizmos.sphere(Isometry3d::from_translation(ate), 0.15, cor);
        }
        if let Some(agente) = &nav.agente {
            let pontos: Vec<Vec3> = agente.patrulha.iter().filter_map(|n| onde(n)).collect();
            for (i, &p) in pontos.iter().enumerate() {
                gizmos.sphere(Isometry3d::from_translation(p), 0.2, cor);
                gizmos.line(p, pontos[(i + 1) % pontos.len()], cor);
            }
        }
    }
}

const VERDE_DO_COLISOR: Color = Color::srgb(0.35, 0.95, 0.45);

/// Contorno verde dos colisores, como na Unity. Em 2D desenha formas limpas no plano XY.
fn desenhar_colisores(
    gizmos: &mut Gizmos<Frente>,
    transform: &Transform,
    fisica: &Fisica,
    em_2d: bool,
) {
    let verde = VERDE_DO_COLISOR;
    let escala = transform.scale.abs();
    let horizontal = escala.x.max(escala.z);
    let em = |centro: Vec3| {
        Isometry3d::new(
            transform.translation + transform.rotation * (centro * transform.scale),
            transform.rotation,
        )
    };
    let capsula_2d = |gizmos: &mut Gizmos<Frente>, onde: Isometry3d, raio: f32, altura: f32| {
        let metade = ((altura - 2.0 * raio).max(0.0)) * 0.5;
        let pt =
            |x: f32, y: f32| Vec3::from(onde.translation) + onde.rotation * Vec3::new(x, y, 0.0);
        let passos = 16;
        let mut pontos = Vec::with_capacity((passos + 1) * 2 + 1);
        for i in 0..=passos {
            let a = std::f32::consts::PI * (i as f32 / passos as f32);
            pontos.push(pt(a.cos() * raio, metade + a.sin() * raio));
        }
        for i in 0..=passos {
            let a = std::f32::consts::PI + std::f32::consts::PI * (i as f32 / passos as f32);
            pontos.push(pt(a.cos() * raio, -metade + a.sin() * raio));
        }
        if let Some(&primeiro) = pontos.first() {
            pontos.push(primeiro);
        }
        gizmos.linestrip(pontos, verde);
    };
    let capsula = |raio: f32, altura: f32| {
        let raio = raio * horizontal;
        Capsule3d::new(raio, (altura * escala.y - 2.0 * raio).max(0.0))
    };
    for colisor in &fisica.colisores {
        let onde = em(colisor.centro.into());
        if em_2d {
            match colisor.forma {
                Forma::Caixa { tamanho: (x, y, _) } => {
                    let (mx, my) = (x * escala.x * 0.5, y * escala.y * 0.5);
                    let pt = |px: f32, py: f32| {
                        Vec3::from(onde.translation) + onde.rotation * Vec3::new(px, py, 0.0)
                    };
                    gizmos.linestrip(
                        [
                            pt(-mx, -my),
                            pt(mx, -my),
                            pt(mx, my),
                            pt(-mx, my),
                            pt(-mx, -my),
                        ],
                        verde,
                    );
                }
                Forma::Esfera { raio } => {
                    gizmos
                        .circle(onde, raio * escala.x.max(escala.y), verde)
                        .resolution(48);
                }
                Forma::Capsula { raio, altura } | Forma::Cilindro { raio, altura } => {
                    capsula_2d(gizmos, onde, raio * escala.x, altura * escala.y);
                }
                Forma::Malha { .. } | Forma::Decomposta => {}
            }
            continue;
        }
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
            Forma::Malha { .. } | Forma::Decomposta => {}
        }
    }
    // A cápsula do personagem usa as medidas dele, sem a escala.
    if let Some(p) = fisica.personagem {
        if em_2d {
            capsula_2d(gizmos, em(Vec3::ZERO), p.raio, p.altura);
        } else {
            let forma = Capsule3d::new(p.raio, (p.altura - 2.0 * p.raio).max(0.0));
            gizmos.primitive_3d(&forma, em(Vec3::ZERO), verde);
        }
    }
    for junta in &fisica.juntas {
        if em_2d {
            gizmos
                .circle(em(junta.ancora.into()), 0.08, Color::srgb(1.0, 0.9, 0.2))
                .resolution(20);
        } else {
            gizmos.sphere(em(junta.ancora.into()), 0.08, Color::srgb(1.0, 0.9, 0.2));
        }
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
        assert!((atingir(de_frente, &transform, (Vec3::ZERO, meia)).unwrap() - 9.0).abs() < 1e-4);
        let ao_lado = raio(Vec3::new(3.1, 0.0, 10.0), Vec3::NEG_Z);
        assert_eq!(atingir(ao_lado, &transform, (Vec3::ZERO, meia)), None);
    }
}
