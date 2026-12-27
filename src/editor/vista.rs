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
        // Com o painel da vista escondido, nenhuma câmera desenha.
        camera.is_active = area.0.is_some() && do_editor == (*aba == Aba::Cena);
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

/// Centro e meia medida da caixa do objeto, nas medidas dele. `None` para o
/// que só tem ícone.
fn caixa(tipo: &Tipo, limites: Option<&Limites>) -> Option<(Vec3, Vec3)> {
    let meia = match *tipo {
        Tipo::Plano { tamanho, .. } => Vec3::new(tamanho / 2.0, 0.01, tamanho / 2.0),
        Tipo::Capsula {
            raio, comprimento, ..
        } => Vec3::new(raio, comprimento / 2.0 + raio, raio),
        Tipo::Caixa {
            tamanho: (x, y, z), ..
        } => Vec3::new(x, y, z) / 2.0,
        Tipo::Esfera { raio, .. } => Vec3::splat(raio),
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

    // Câmera: botão direito gira, botão do meio desliza, rolagem aproxima.
    let delta = resposta.drag_delta();
    if resposta.dragged_by(egui::PointerButton::Secondary) {
        let giro = 0.008 * preferencias.sensibilidade;
        controle.giro -= delta.x * giro;
        controle.inclinacao = (controle.inclinacao - delta.y * giro).clamp(-FRAC_PI_2, FRAC_PI_2);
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

    // Com um pincel escolhido, o botão esquerdo pinta em vez de selecionar.
    let principal = selecionado.principal();
    let pintando = editavel && pintura.ativo(objetos, principal);
    pintura.pincel.mira = None;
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

    // Por cima da vista, então ganha o clique e o arrasto ali.
    if let Some(lado) = orientacao::desenhar(ui, resposta.rect, controle.transform().rotation) {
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
                pincel::no_terreno(objetos, &pintura.relevos, projeto, r)
                    .map_or_else(|| onde_cai(objetos, limites, r, controle.alvo), |t| t.1)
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
            });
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

/// O objeto mais perto que o raio atinge. Os sem caixa têm ícone.
pub fn no_raio(objetos: &Objetos, limites: &Query<&Limites>, raio: Ray3d) -> Option<Entity> {
    objetos
        .iter()
        .filter_map(|item| {
            let caixa = caixa(item.4, limites.get(item.0).ok())?;
            atingir(raio, item.3, caixa).map(|d| (item.0, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(entidade, _)| entidade)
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
    limites: Query<&Limites>,
    malhas: Malhas,
    pincel: Res<pincel::Pincel>,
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
    // No Play os colisores de todos aparecem nas duas abas, se pedido.
    let todos = jogo.rodando() && preferencias.colisores_no_play;
    if todos {
        for (entidade, transform, tipo) in &objetos {
            let Ok(fisica) = fisicas.get(entidade) else {
                continue;
            };
            desenhar_colisores(&mut frente, transform, fisica);
            if fisica.colisores.iter().any(de_malha) {
                desenhar_malha(&mut frente, entidade, transform, tipo, fisica);
            }
        }
    }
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
        let marcado = selecionado.contem(entidade);
        // O alcance de um trecho aparece sempre, mais forte se selecionado.
        if let Tipo::Trecho { raio, .. } = tipo {
            let deitado = Quat::from_rotation_x(FRAC_PI_2);
            let cor = Color::srgba(0.7, 0.5, 1.0, if marcado { 1.0 } else { 0.35 });
            let onde = Isometry3d::new(transform.translation, deitado);
            frente.circle(onde, *raio, cor).resolution(96);
        }
        if let Some(fisica) = fisicas.get(entidade).ok().filter(|_| marcado && !todos) {
            desenhar_colisores(&mut frente, transform, fisica);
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
            alcas::desenhar(&mut frente, *ferramenta, camera.translation, transform);
        }
    }
}

/// Acima disso os triângulos deixam o editor lento.
const MAXIMO_DE_TRIANGULOS: usize = 5000;

const AZUL_DA_AREA: Color = Color::srgba(0.25, 0.65, 1.0, 0.55);

/// O cenário de que a área desenhada foi calculada.
type Cenario = Vec<(Entity, Transform, Tipo, Fisica)>;

/// A área navegável na aba Cena (Janela > Área navegável) e, no Play, o
/// caminho que o selecionado pediu.
pub fn desenhar_navegacao(
    mut gizmos: Gizmos,
    aba: Res<Aba>,
    jogo: Res<Jogo>,
    preferencias: Res<Preferencias>,
    selecionado: Res<Selecionado>,
    scripts: Res<Scripts>,
    config: Res<ConfigDoProjeto>,
    objetos: navegacao::Objetos,
    malhas: Malhas,
    agentes: Res<Agentes>,
    relevos: Res<Relevos>,
    plantios: Res<Plantios>,
    mut feita: Local<Option<(Cenario, Mapa)>>,
    mut versoes: Local<(u64, u64)>,
) {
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

/// Área com custo, salto, patrulha e alcance do som 3D do que está selecionado.
pub fn desenhar_ligacoes(
    mut gizmos: Gizmos<Frente>,
    aba: Res<Aba>,
    selecionado: Res<Selecionado>,
    objetos: Query<(Entity, &Name, &Transform, &Tipo, Option<&Nav>), With<NaCena>>,
    sons: Query<(Entity, &Transform, &Audio), With<NaCena>>,
) {
    if *aba != Aba::Cena {
        return;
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

/// Contorno verde dos colisores, como na Unity.
fn desenhar_colisores(gizmos: &mut Gizmos<Frente>, transform: &Transform, fisica: &Fisica) {
    let verde = VERDE_DO_COLISOR;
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
            Forma::Malha { .. } | Forma::Decomposta => {}
        }
    }
    // A cápsula do personagem usa as medidas dele, sem a escala.
    if let Some(p) = fisica.personagem {
        let forma = Capsule3d::new(p.raio, (p.altura - 2.0 * p.raio).max(0.0));
        gizmos.primitive_3d(&forma, em(Vec3::ZERO), verde);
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
        assert!((atingir(de_frente, &transform, (Vec3::ZERO, meia)).unwrap() - 9.0).abs() < 1e-4);
        let ao_lado = raio(Vec3::new(3.1, 0.0, 10.0), Vec3::NEG_Z);
        assert_eq!(atingir(ao_lado, &transform, (Vec3::ZERO, meia)), None);
    }
}
