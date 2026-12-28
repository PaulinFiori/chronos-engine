//! A barra de cima: botões com ícones e o destaque de que o jogo está rodando.

use bevy_egui::egui::{self, Color32, Pos2, Rect, Stroke, pos2, vec2};

use super::{Comando, alcas::Ferramenta, tema};
use crate::jogo::Modo;

const VERDE: Color32 = Color32::from_rgb(52, 168, 83);
const AMARELO: Color32 = Color32::from_rgb(232, 163, 23);
const VERMELHO: Color32 = Color32::from_rgb(200, 62, 62);

#[derive(Clone, Copy)]
enum Icone {
    Salvar,
    Recarregar,
    Desfazer,
    Refazer,
    Play,
    Parar,
    Pausa,
    Quadro,
    Tudo,
    Mover,
    Girar,
    Escalar,
}

/// Cor do modo atual; `None` enquanto se edita.
pub fn cor_do_modo(modo: Modo) -> Option<Color32> {
    match modo {
        Modo::Editando => None,
        Modo::Jogando => Some(VERDE),
        Modo::Pausado => Some(AMARELO),
    }
}

/// A barra inteira muda de tom no Play.
pub fn moldura(modo: Modo) -> egui::Frame {
    let fundo = cor_do_modo(modo).map_or(tema::paleta().barra, |cor| {
        tema::paleta().barra.lerp_to_gamma(cor, 0.3)
    });
    tema::barra().fill(fundo)
}

/// Botões de um mesmo assunto, colados num bloco com borda.
fn grupo(ui: &mut egui::Ui, conteudo: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(tema::paleta().botao)
        .stroke(Stroke::new(1.0, tema::paleta().borda))
        .corner_radius(6)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            conteudo(ui);
        });
}

pub struct Ligados {
    pub salvar: bool,
    pub desfazer: bool,
    pub refazer: bool,
}

pub fn desenhar(
    ui: &mut egui::Ui,
    modo: Modo,
    ligados: Ligados,
    projeto: &str,
    cena: &str,
    alterada: bool,
) -> Option<Comando> {
    let mut comando = None;
    let editando = modo == Modo::Editando;
    let pausado = modo == Modo::Pausado;
    ui.horizontal(|ui| {
        let mut botao = |ui: &mut egui::Ui, icone, texto, dica, ligado, fundo, pedido| {
            if botao_com_icone(ui, icone, texto, ligado, fundo)
                .on_hover_text(dica)
                .clicked()
            {
                comando = Some(pedido);
            }
        };
        // A altura dos grupos, para o texto solto ficar no meio deles.
        ui.set_min_height(28.0);
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("CHRONOS")
                .font(tema::fonte_forte(15.0))
                .color(tema::paleta().titulo),
        );
        if !projeto.is_empty() && ui.available_width() > 640.0 {
            ui.label(
                egui::RichText::new(format!("· {projeto}"))
                    .size(12.0)
                    .color(tema::paleta().fraco),
            );
        }
        ui.add_space(14.0);
        grupo(ui, |ui| {
            botao(
                ui,
                Icone::Salvar,
                "Salvar",
                "Ctrl+S",
                ligados.salvar,
                None,
                Comando::Salvar,
            );
            botao(
                ui,
                Icone::Recarregar,
                "Recarregar",
                "Relê o arquivo",
                editando,
                None,
                Comando::Recarregar,
            );
        });
        ui.add_space(6.0);
        grupo(ui, |ui| {
            botao(
                ui,
                Icone::Desfazer,
                "Desfazer",
                "Ctrl+Z",
                ligados.desfazer,
                None,
                Comando::Desfazer,
            );
            botao(
                ui,
                Icone::Refazer,
                "Refazer",
                "Ctrl+Y",
                ligados.refazer,
                None,
                Comando::Refazer,
            );
        });

        // Controles de execução no meio da barra, dentro de cápsula destacada.
        let meio = ui.max_rect().center().x - 130.0;
        ui.add_space((meio - ui.cursor().left()).max(12.0));
        egui::Frame::new()
            .fill(tema::paleta().campo)
            .stroke(Stroke::new(1.0, tema::paleta().borda))
            .corner_radius(7)
            .inner_margin(2)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let (icone, texto, fundo) = if editando {
                    (Icone::Play, "Play", None)
                } else {
                    (Icone::Parar, "Parar", Some(VERMELHO))
                };
                botao(ui, icone, texto, "Ctrl+P", true, fundo, Comando::Jogar);
                let (icone, texto, fundo) = if pausado {
                    (Icone::Play, "Continuar", Some(AMARELO))
                } else {
                    (Icone::Pausa, "Pausar", None)
                };
                botao(
                    ui,
                    icone,
                    texto,
                    "Congela o jogo",
                    !editando,
                    fundo,
                    Comando::Pausar,
                );
                botao(
                    ui,
                    Icone::Quadro,
                    "Quadro",
                    "Avança 1/60 s",
                    pausado,
                    None,
                    Comando::Passo,
                );
            });
        if let Some(cor) = cor_do_modo(modo) {
            ui.add_space(12.0);
            selo(ui, pausado, cor);
        }

        // Nome do arquivo da cena no canto, se couber.
        if ui.available_width() > 140.0 {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let dica = if alterada {
                    "Alterações não salvas (Ctrl+S)"
                } else {
                    "Cena salva"
                };
                let resp = egui::Frame::new()
                    .fill(tema::paleta().cartao)
                    .stroke(Stroke::new(1.0, tema::paleta().borda))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(10, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if alterada {
                                let (ponto, _) =
                                    ui.allocate_exact_size(vec2(7.0, 7.0), egui::Sense::hover());
                                ui.painter().circle_filled(
                                    ponto.center(),
                                    3.5,
                                    tema::paleta().destaque,
                                );
                            }
                            ui.label(cena);
                        });
                    })
                    .response;
                resp.on_hover_text(dica);
            });
        }
    });
    comando
}

/// "● RODANDO", com a bolinha piscando devagar.
fn selo(ui: &mut egui::Ui, pausado: bool, cor: Color32) {
    let texto = if pausado { "PAUSADO" } else { "RODANDO" };
    egui::Frame::new()
        .fill(cor)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(10, 2))
        .show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(vec2(8.0, 16.0), egui::Sense::hover());
            let tempo = ui.input(|i| i.time);
            let brilho = if pausado {
                1.0
            } else {
                0.65 + 0.35 * (tempo * 4.0).sin() as f32
            };
            let pintor = ui.painter();
            pintor.circle_filled(
                area.center(),
                4.0,
                tema::ESCURO_SOBRE_COR.gamma_multiply(brilho),
            );
            ui.label(
                egui::RichText::new(texto)
                    .strong()
                    .color(tema::ESCURO_SOBRE_COR),
            );
        });
}

/// Borda colorida em volta da vista, para o Play não passar despercebido.
pub fn contornar(pintor: &egui::Painter, area: Rect, modo: Modo) {
    if let Some(cor) = cor_do_modo(modo) {
        pintor.rect_stroke(area, 0.0, Stroke::new(3.0, cor), egui::StrokeKind::Inside);
    }
}

/// O seletor de ferramentas da vista, só com os ícones.
pub fn ferramentas(ui: &mut egui::Ui, atual: &mut Ferramenta) {
    let opcoes = [
        (Ferramenta::Tudo, Icone::Tudo, "Tudo: mover e girar (T)"),
        (Ferramenta::Mover, Icone::Mover, "Mover (W)"),
        (Ferramenta::Girar, Icone::Girar, "Girar (E)"),
        (Ferramenta::Escalar, Icone::Escalar, "Escalar (R)"),
    ];
    grupo(ui, |ui| {
        for (valor, icone, nome) in opcoes {
            let (area, resposta) = ui.allocate_exact_size(vec2(30.0, 24.0), egui::Sense::click());
            resposta.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), nome)
            });
            if resposta.clicked() {
                *atual = valor;
            }
            let marcado = *atual == valor;
            if marcado || resposta.hovered() || resposta.has_focus() {
                let fundo = if marcado {
                    tema::paleta().selecao
                } else {
                    tema::paleta().borda
                };
                ui.painter().rect_filled(area, 5.0, fundo);
            }
            let cor = if marcado {
                tema::paleta().destaque
            } else {
                tema::paleta().texto
            };
            desenhar_icone(ui.painter(), area.center(), icone, cor);
            resposta.on_hover_text(nome);
        }
    });
}

fn botao_com_icone(
    ui: &mut egui::Ui,
    icone: Icone,
    texto: &str,
    ligado: bool,
    fundo: Option<Color32>,
) -> egui::Response {
    let fonte = egui::TextStyle::Button.resolve(ui.style());
    let letras = ui
        .painter()
        .layout_no_wrap(texto.to_string(), fonte, Color32::PLACEHOLDER);
    let tamanho = vec2(letras.size().x + 38.0, 26.0);
    let sentido = if ligado {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (area, resposta) = ui.allocate_exact_size(tamanho, sentido);
    let visual = ui.style().interact(&resposta);
    let (fundo, cor) = match fundo {
        _ if !ligado => (
            Color32::TRANSPARENT,
            tema::paleta().fraco.gamma_multiply(0.6),
        ),
        Some(fundo) if resposta.hovered() => (
            fundo.lerp_to_gamma(tema::CLARO_SOBRE_COR, 0.15),
            tema::CLARO_SOBRE_COR,
        ),
        Some(fundo) => (fundo, tema::CLARO_SOBRE_COR),
        None => (visual.weak_bg_fill, visual.fg_stroke.color),
    };
    let pintor = ui.painter();
    pintor.rect_filled(area, 5.0, fundo);
    desenhar_icone(pintor, area.left_center() + vec2(16.0, 0.0), icone, cor);
    let onde = pos2(area.left() + 29.0, area.center().y - letras.size().y / 2.0);
    pintor.galley(onde, letras, cor);
    resposta
}

/// Ícones desenhados à mão, para não depender de símbolos da fonte.
fn desenhar_icone(pintor: &egui::Painter, c: Pos2, icone: Icone, cor: Color32) {
    let p = |x: f32, y: f32| c + vec2(x, y);
    let traco = Stroke::new(1.6, cor);
    let linha = |pontos: Vec<Pos2>| {
        pintor.add(egui::Shape::line(pontos, traco));
    };
    let cheio = |pontos: Vec<Pos2>| {
        pintor.add(egui::Shape::convex_polygon(pontos, cor, Stroke::NONE));
    };
    let bloco = |x: f32, y: f32, l: f32, a: f32| {
        pintor.rect_filled(Rect::from_min_size(p(x, y), vec2(l, a)), 1.0, cor);
    };
    // Arco em graus, no sentido horário da tela, com o zero à direita.
    let arco = |de: f32, ate: f32| -> Vec<Pos2> {
        (0..=20)
            .map(|i| {
                let angulo = (de + (ate - de) * i as f32 / 20.0).to_radians();
                p(5.0 * angulo.cos(), 5.0 * angulo.sin())
            })
            .collect()
    };
    match icone {
        Icone::Salvar => {
            linha(vec![
                p(-6.0, -6.0),
                p(3.0, -6.0),
                p(6.0, -3.0),
                p(6.0, 6.0),
                p(-6.0, 6.0),
                p(-6.0, -6.0),
            ]);
            bloco(-3.0, -5.0, 5.0, 3.0);
            bloco(-3.0, 1.0, 6.0, 4.0);
        }
        Icone::Recarregar => {
            linha(arco(-30.0, 270.0));
            cheio(vec![p(0.0, -8.0), p(4.5, -5.0), p(0.0, -2.0)]);
        }
        Icone::Desfazer => {
            linha(arco(-150.0, 60.0));
            cheio(vec![p(-7.0, -4.5), p(-1.5, -3.5), p(-5.5, 1.0)]);
        }
        Icone::Refazer => {
            linha(arco(-30.0, -240.0));
            cheio(vec![p(7.0, -4.5), p(1.5, -3.5), p(5.5, 1.0)]);
        }
        Icone::Play => cheio(vec![p(-4.0, -6.0), p(6.0, 0.0), p(-4.0, 6.0)]),
        Icone::Parar => bloco(-5.0, -5.0, 10.0, 10.0),
        Icone::Pausa => {
            bloco(-5.0, -5.5, 3.5, 11.0);
            bloco(1.5, -5.5, 3.5, 11.0);
        }
        Icone::Quadro => {
            cheio(vec![p(-5.0, -5.5), p(3.0, 0.0), p(-5.0, 5.5)]);
            bloco(3.5, -5.5, 2.5, 11.0);
        }
        Icone::Tudo => {
            linha(arco(-60.0, 240.0));
            linha(vec![p(-3.0, 0.0), p(3.0, 0.0)]);
            linha(vec![p(0.0, -3.0), p(0.0, 3.0)]);
            cheio(vec![p(0.0, -8.0), p(3.0, -4.5), p(-3.0, -4.5)]);
        }
        Icone::Mover => {
            linha(vec![p(-5.0, 0.0), p(5.0, 0.0)]);
            linha(vec![p(0.0, -5.0), p(0.0, 5.0)]);
            cheio(vec![p(0.0, -8.0), p(3.0, -4.5), p(-3.0, -4.5)]);
            cheio(vec![p(8.0, 0.0), p(4.5, 3.0), p(4.5, -3.0)]);
            cheio(vec![p(0.0, 8.0), p(-3.0, 4.5), p(3.0, 4.5)]);
            cheio(vec![p(-8.0, 0.0), p(-4.5, -3.0), p(-4.5, 3.0)]);
        }
        Icone::Girar => {
            linha(arco(-20.0, 140.0));
            linha(arco(160.0, 320.0));
            cheio(vec![p(7.5, -2.0), p(2.0, -2.5), p(5.5, 2.0)]);
            cheio(vec![p(-7.5, 2.0), p(-2.0, 2.5), p(-5.5, -2.0)]);
        }
        Icone::Escalar => {
            bloco(-7.0, 1.0, 6.0, 6.0);
            linha(vec![p(-2.0, 2.0), p(5.0, -5.0)]);
            cheio(vec![p(7.0, -7.0), p(6.0, -1.5), p(1.5, -6.0)]);
        }
    }
}
