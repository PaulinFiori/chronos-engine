//! A interface do jogo editada com o mouse, na aba Jogo: clicar seleciona,
//! arrastar move e as alças mudam o tamanho. Cada arrasto é um passo do Ctrl+Z.

use bevy::prelude::*;
use bevy_egui::egui;

use super::{
    Objetos,
    selecao::{self, Selecionado},
    tema,
};
use crate::{cena::Tipo, ui::Caixa};

/// Meio lado da alça e a folga para pegá-la, em pontos do egui.
const ALCA: f32 = 4.0;
const PEGA: f32 = 8.0;
/// O passo do Ctrl, em pixels da referência.
const PASSO: f32 = 10.0;

/// O arrasto em andamento, com tudo como estava no começo.
#[derive(Default)]
pub enum Gesto {
    #[default]
    Nenhum,
    Mover(Vec<(Entity, Vec3, f32)>),
    Redimensionar {
        caixa: Caixa,
        parte: Vec2,
        posicao: Vec3,
        tipo: Tipo,
    },
}

/// As alças: cantos e meios dos lados; o texto, que não estica, só os cantos.
fn alcas(caixa: &Caixa) -> impl Iterator<Item = Vec2> {
    let cantos = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let lados = [(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)];
    let quantos = if caixa.texto { 0 } else { 4 };
    cantos
        .into_iter()
        .chain(lados.into_iter().take(quantos))
        .map(|(x, y)| Vec2::new(x, y))
}

pub fn usar_mouse(
    ui: &mut egui::Ui,
    resposta: &egui::Response,
    caixas: &[Caixa],
    objetos: &mut Objetos,
    selecionado: &mut Selecionado,
    gesto: &mut Gesto,
) {
    let zoom = ui.ctx().zoom_factor();
    let canto = resposta.rect.min;
    let na_vista = |p: egui::Pos2| Vec2::new(p.x - canto.x, p.y - canto.y) * zoom;
    let na_tela = |v: Vec2| canto + egui::vec2(v.x, v.y) / zoom;
    let em = |p: Vec2| caixas.iter().rev().find(|c| c.contem(p)).copied();
    let principal = selecionado
        .principal()
        .and_then(|e| caixas.iter().find(|c| c.entidade == e))
        .copied();
    let alca_em = |p: Vec2| {
        let caixa = principal?;
        alcas(&caixa)
            .find(|&parte| caixa.na_vista(parte).distance(p) <= PEGA * zoom)
            .map(|parte| (caixa, parte))
    };
    let (ctrl, shift) = ui.input(|i| (i.modifiers.ctrl, i.modifiers.shift));
    let primario = egui::PointerButton::Primary;

    if resposta.clicked() {
        if let Some(p) = resposta.interact_pointer_pos().map(na_vista) {
            match em(p) {
                Some(c) if ctrl || shift => selecionado.alternar(c.entidade),
                Some(c) => selecionado.so(c.entidade),
                None if !ctrl && !shift => selecionado.limpar(),
                None => {}
            }
        }
    }

    if !resposta.dragged_by(primario) {
        *gesto = Gesto::Nenhum;
    }
    let inicio = ui.input(|i| i.pointer.press_origin()).map(na_vista);
    if resposta.drag_started_by(primario)
        && let Some(p) = inicio
    {
        if let Some((caixa, parte)) = alca_em(p) {
            if let Ok(item) = objetos.get(caixa.entidade) {
                *gesto = Gesto::Redimensionar {
                    caixa,
                    parte,
                    posicao: item.3.translation,
                    tipo: item.4.clone(),
                };
            }
        } else if let Some(caixa) = em(p) {
            if !selecionado.contem(caixa.entidade) {
                selecionado.so(caixa.entidade);
            }
            // O que está dentro de outro escolhido já anda com ele. O Canvas
            // fica parado.
            let movidos: Vec<Entity> = selecionado
                .todos()
                .iter()
                .copied()
                // Quem um Grupo arruma não se arrasta: a posição é a fila.
                .filter(|&e| caixas.iter().any(|c| c.entidade == e && !c.arrumado))
                .collect();
            *gesto = Gesto::Mover(
                selecao::raizes(objetos, &movidos)
                    .into_iter()
                    .filter_map(|e| Some((e, objetos.get(e).ok()?.3.translation, caixa.fator)))
                    .collect(),
            );
        }
    }

    if let (Some(inicio), Some(agora)) = (inicio, resposta.interact_pointer_pos()) {
        let delta = na_vista(agora) - inicio;
        let encaixar = |v: f32| match ctrl {
            true => (v / PASSO).round() * PASSO,
            false => v.round(),
        };
        match gesto {
            Gesto::Nenhum => {}
            Gesto::Mover(iniciais) => {
                for &(entidade, posicao, fator) in iniciais.iter() {
                    if let Ok(mut item) = objetos.get_mut(entidade) {
                        let mut nova = posicao;
                        nova.x += encaixar(delta.x / fator);
                        nova.y += encaixar(-delta.y / fator);
                        if item.3.translation != nova {
                            item.3.translation = nova;
                        }
                    }
                }
            }
            Gesto::Redimensionar {
                caixa,
                parte,
                posicao,
                tipo,
            } => {
                let (tamanho, anda) = caixa.redimensionar(*parte, delta);
                let mut novo = tipo.clone();
                match &mut novo {
                    Tipo::Imagem { tamanho: t, .. }
                    | Tipo::Botao { tamanho: t, .. }
                    | Tipo::Barra { tamanho: t, .. }
                    | Tipo::Marcacao { tamanho: t, .. }
                    | Tipo::Lista { tamanho: t, .. }
                    | Tipo::Grupo { tamanho: t, .. } => {
                        // Um eixo que não foi puxado fica como estava.
                        if parte.x != 0.5 {
                            t.0 = encaixar(tamanho.x).max(1.0);
                        }
                        if parte.y != 0.5 {
                            t.1 = encaixar(tamanho.y).max(1.0);
                        }
                    }
                    Tipo::Texto { tamanho: t, .. } => {
                        let antes = caixa.tamanho.y / caixa.fator;
                        *t = (*t * tamanho.y / antes).round().max(1.0);
                    }
                    _ => {}
                }
                if let Ok(mut item) = objetos.get_mut(caixa.entidade) {
                    let nova = *posicao + anda.round().extend(0.0);
                    if item.3.translation != nova {
                        item.3.translation = nova;
                    }
                    if *item.4 != novo {
                        *item.4 = novo;
                    }
                }
            }
        }
    }

    // Contornos por cima do jogo.
    let pintor = ui.painter_at(resposta.rect);
    let cor = tema::ESCURA.destaque;
    let traco = egui::Stroke::new(1.5, cor);
    let contorno = |caixa: &Caixa, traco: egui::Stroke| {
        let pontos = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
        let pontos = pontos.map(|p| na_tela(caixa.na_vista(p))).to_vec();
        pintor.add(egui::Shape::closed_line(pontos, traco));
    };
    let sobre = resposta.hover_pos().map(na_vista);
    if let Some(caixa) = sobre.and_then(em) {
        if !selecionado.contem(caixa.entidade) {
            contorno(&caixa, egui::Stroke::new(1.0, cor.gamma_multiply(0.6)));
        }
    }
    for caixa in caixas {
        if selecionado.contem(caixa.entidade) {
            contorno(caixa, traco);
        }
    }
    if let Some(caixa) = principal {
        for parte in alcas(&caixa) {
            let centro = na_tela(caixa.na_vista(parte));
            let area = egui::Rect::from_center_size(centro, egui::Vec2::splat(ALCA * 2.0));
            pintor.rect_filled(area, 1.0, cor);
        }
    }
    if let Some(p) = sobre {
        if alca_em(p).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        } else if em(p).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
        }
    }
}

#[cfg(test)]
mod testes {
    use bevy::ecs::system::SystemState;

    use super::*;
    use crate::{cena::NaCena, ui::Ancora};

    /// Um quadro da vista, de 400 por 300, com estes eventos do mouse.
    fn quadro(
        ctx: &egui::Context,
        mundo: &mut World,
        caixas: &[Caixa],
        selecionado: &mut Selecionado,
        gesto: &mut Gesto,
        eventos: Vec<egui::Event>,
    ) {
        let entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 300.0),
            )),
            events: eventos,
            ..default()
        };
        let mut estado = SystemState::<Objetos>::new(mundo);
        let mut objetos = estado.get_mut(mundo).unwrap();
        let mut saida = ctx.run_ui(entrada, |ui| {
            let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0));
            let resposta = ui.interact(area, "vista".into(), egui::Sense::click_and_drag());
            usar_mouse(ui, &resposta, caixas, &mut objetos, selecionado, gesto);
        });
        // Sem janela, não há quem aplique as texturas.
        saida.textures_delta.clear();
    }

    fn arrastar(
        mundo: &mut World,
        caixas: &[Caixa],
        selecionado: &mut Selecionado,
        de: (f32, f32),
        ate: (f32, f32),
    ) {
        let ctx = egui::Context::default();
        let mut gesto = Gesto::Nenhum;
        let de = egui::pos2(de.0, de.1);
        let ate = egui::pos2(ate.0, ate.1);
        let botao = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: default(),
        };
        for eventos in [
            vec![egui::Event::PointerMoved(de)],
            vec![botao(de, true)],
            vec![egui::Event::PointerMoved(ate)],
            vec![egui::Event::PointerMoved(ate)],
            vec![botao(ate, false)],
        ] {
            quadro(&ctx, mundo, caixas, selecionado, &mut gesto, eventos);
        }
    }

    #[test]
    fn arrastar_move_a_imagem_e_a_alca_muda_o_tamanho() {
        let mut mundo = World::new();
        let tipo = Tipo::Imagem {
            arquivo: String::new(),
            cor: (255, 255, 255),
            opacidade: 1.0,
            tamanho: (100.0, 40.0),
            preenchimento: 1.0,
            ancora: Ancora::Centro,
        };
        let imagem = mundo
            .spawn((NaCena(0), Name::new("Barra"), Transform::default(), tipo))
            .id();
        // Metade da resolução de referência: 1 ponto na vista são 2 pixels.
        let caixa = Caixa {
            entidade: imagem,
            ponto: Vec2::new(200.0, 150.0),
            fracao: Vec2::splat(0.5),
            giro: 0.0,
            escala: Vec2::ONE,
            tamanho: Vec2::new(50.0, 20.0),
            fator: 0.5,
            texto: false,
            arrumado: false,
        };
        let mut selecionado = Selecionado::default();

        arrastar(
            &mut mundo,
            &[caixa],
            &mut selecionado,
            (200.0, 150.0),
            (230.0, 130.0),
        );
        assert_eq!(selecionado.principal(), Some(imagem));
        let posicao = mundo.get::<Transform>(imagem).unwrap().translation;
        assert_eq!(posicao, Vec3::new(60.0, 40.0, 0.0));

        // A alça do canto de baixo à direita, com a caixa de volta ao centro.
        mundo.get_mut::<Transform>(imagem).unwrap().translation = Vec3::ZERO;
        arrastar(
            &mut mundo,
            &[caixa],
            &mut selecionado,
            (225.0, 160.0),
            (245.0, 170.0),
        );
        let Some(Tipo::Imagem { tamanho, .. }) = mundo.get::<Tipo>(imagem) else {
            panic!("não é imagem");
        };
        assert_eq!(*tamanho, (140.0, 60.0));
        let posicao = mundo.get::<Transform>(imagem).unwrap().translation;
        assert_eq!(posicao, Vec3::new(20.0, -10.0, 0.0));
    }
}
