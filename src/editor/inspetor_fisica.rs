//! Componentes de física no inspetor, com o menu "Adicionar componente".

use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, Stroke, vec2};

use super::{inspetor::secao, inspetor_particulas, tema};
use crate::{
    cena::Tipo,
    fisica::{
        Colisor, Corpo, Fisica, ForcaConstante, Forma, Junta, Personagem, TipoDeCorpo, TipoDeJunta,
    },
    particulas::Particulas,
};

const ROTULO: f32 = 96.0;

/// O que se pediu para mudar; quem aplica é quem chamou.
pub struct Mudanca {
    /// A física nova, se mudou (vazia é para remover).
    pub fisica: Option<Fisica>,
    pub audio: bool,
    pub particulas: Option<Particulas>,
    pub animacao: bool,
    pub preso: bool,
    pub navegacao: bool,
    pub rede: bool,
}

/// O que o objeto já tem, para o menu não oferecer de novo.
#[derive(Clone, Copy)]
pub struct Componentes {
    pub audio: bool,
    pub particulas: bool,
    pub animacao: bool,
    pub pode_prender: bool,
    pub navegacao: bool,
    pub rede: bool,
}

pub fn desenhar(
    ui: &mut egui::Ui,
    tipo: &Tipo,
    atual: Option<&Fisica>,
    nomes: &[String],
    tem: Componentes,
    modo_2d: bool,
) -> Mudanca {
    let mut adicionar_audio = false;
    let mut animacao = false;
    let mut preso = false;
    let mut navegacao = false;
    let mut rede = false;
    let mut particulas = None;
    let atual = atual.cloned().unwrap_or_default();
    let mut f = atual.clone();

    let em_2d = modo_2d || matches!(tipo, Tipo::Sprite { .. } | Tipo::MapaDeBlocos { .. });
    if let Some(corpo) = &mut f.corpo {
        let mut remover = false;
        secao(ui, if em_2d { "Rigidbody 2D" } else { "Rigidbody" }, |ui| {
            editar_corpo(ui, corpo, em_2d);
            remover = botao_remover(ui);
        });
        if remover {
            f.corpo = None;
        }
    }

    let mut removido = None;
    for (i, colisor) in f.colisores.iter_mut().enumerate() {
        ui.push_id(("colisor", i), |ui| {
            secao(ui, nome_da_forma(colisor.forma, em_2d, tipo), |ui| {
                editar_colisor(ui, colisor, em_2d, tipo);
                if botao_remover(ui) {
                    removido = Some(i);
                }
            });
        });
    }
    if let Some(i) = removido {
        f.colisores.remove(i);
    }

    if let Some(p) = &mut f.personagem {
        let mut remover = false;
        secao(ui, "Character Controller", |ui| {
            numero(ui, "Raio", &mut p.raio, 0.05..=100.0);
            numero(ui, "Altura", &mut p.altura, 0.1..=100.0);
            numero(
                ui,
                "Inclinação máxima",
                &mut p.inclinacao_maxima,
                0.0..=89.0,
            );
            numero(ui, "Degrau", &mut p.degrau, 0.0..=1.0);
            numero(ui, "Força de empurrão", &mut p.empurrao, 0.0..=100.0);
            ui.checkbox(&mut p.gravidade, "Usa gravidade");
            ui.checkbox(&mut p.ignora_camera_lenta, "Ignora a câmera lenta");
            remover = botao_remover(ui);
        });
        if remover {
            f.personagem = None;
        }
    }

    let mut removida = None;
    for (i, junta) in f.juntas.iter_mut().enumerate() {
        ui.push_id(("junta", i), |ui| {
            secao(ui, nome_da_junta(junta.tipo), |ui| {
                editar_junta(ui, junta, nomes);
                if botao_remover(ui) {
                    removida = Some(i);
                }
            });
        });
    }
    if let Some(i) = removida {
        f.juntas.remove(i);
    }

    if let Some(forca) = &mut f.forca {
        let mut remover = false;
        secao(ui, "Força constante", |ui| {
            vetor(ui, "Força", &mut forca.forca);
            vetor(ui, "Torque", &mut forca.torque);
            remover = botao_remover(ui);
        });
        if remover {
            f.forca = None;
        }
    }

    ui.add_space(8.0);
    let largura = ui.available_width();
    let botao = egui::Button::new(
        egui::RichText::new("+ Adicionar componente").color(tema::paleta().texto),
    )
    .fill(tema::paleta().botao)
    .stroke(Stroke::new(1.0, tema::paleta().borda))
    .corner_radius(6)
    .min_size(vec2(largura, 28.0));
    let (resposta, _) = ui
        .with_layout(
            egui::Layout::top_down_justified(egui::Align::Center),
            |ui| {
                egui::containers::menu::MenuButton::from_button(botao).ui(ui, |ui| {
                    menu(ui, &mut f, tipo, modo_2d);
                    ui.separator();
                    let botao = egui::Button::new("Fonte de áudio");
                    if ui.add_enabled(!tem.audio, botao).clicked() {
                        adicionar_audio = true;
                        ui.close();
                    }
                    if let Some(nova) = inspetor_particulas::menu(ui, !tem.particulas) {
                        particulas = Some(nova);
                    }
                    if ui
                        .add_enabled(!tem.animacao, egui::Button::new("Animação"))
                        .clicked()
                    {
                        animacao = true;
                        ui.close();
                    }
                    if ui
                        .add_enabled(!tem.navegacao, egui::Button::new("Navegação"))
                        .on_hover_text("Agente, obstáculo, salto ou área com custo")
                        .clicked()
                    {
                        navegacao = true;
                        ui.close();
                    }
                    if ui
                        .add_enabled(!tem.rede, egui::Button::new("Rede"))
                        .on_hover_text("Sincroniza o objeto no multiplayer")
                        .clicked()
                    {
                        rede = true;
                        ui.close();
                    }
                    if ui
                        .add_enabled(tem.pode_prender, egui::Button::new("Preso a um osso"))
                        .on_disabled_hover_text("Para objetos dentro de um Modelo 3D")
                        .clicked()
                    {
                        preso = true;
                        ui.close();
                    }
                })
            },
        )
        .inner;
    if resposta.hovered() {
        ui.painter().rect_stroke(
            resposta.rect,
            6.0,
            Stroke::new(1.0, tema::paleta().destaque),
            egui::StrokeKind::Inside,
        );
    }

    Mudanca {
        fisica: (f != atual).then_some(f),
        audio: adicionar_audio,
        particulas,
        animacao,
        preso,
        navegacao,
        rede,
    }
}

/// Os componentes que dá para adicionar; também usado no menu Componente.
pub fn menu(ui: &mut egui::Ui, f: &mut Fisica, tipo: &Tipo, modo_2d: bool) {
    let mut fechar = false;
    let mut item = |ui: &mut egui::Ui, ligado: bool, nome: &str| {
        let clicou = ui.add_enabled(ligado, egui::Button::new(nome)).clicked();
        fechar |= clicou;
        clicou
    };
    let em_2d = modo_2d || matches!(tipo, Tipo::Sprite { .. } | Tipo::MapaDeBlocos { .. });
    // O personagem tem movimento próprio: não combina com Rigidbody.
    let sem_movimento = f.corpo.is_none() && f.personagem.is_none();
    if item(
        ui,
        sem_movimento,
        if em_2d { "Rigidbody 2D" } else { "Rigidbody" },
    ) {
        f.corpo = Some(Corpo::default());
    }
    if item(ui, sem_movimento, "Character Controller") {
        let mut p = Personagem::default();
        match *tipo {
            Tipo::Capsula {
                raio, comprimento, ..
            } => {
                p.raio = raio;
                p.altura = comprimento + 2.0 * raio;
            }
            Tipo::Sprite {
                tamanho: (w, h), ..
            } => {
                p.raio = (w * 0.45).max(0.05);
                p.altura = h.max(p.raio * 2.0);
            }
            _ => {}
        }
        f.personagem = Some(p);
        // A cápsula dele substitui os colisores sólidos.
        f.colisores.retain(|c| c.gatilho);
    }
    ui.separator();
    let formas = [
        Forma::Caixa {
            tamanho: (1.0, 1.0, 1.0),
        },
        Forma::Esfera { raio: 0.5 },
        Forma::Capsula {
            raio: 0.5,
            altura: 2.0,
        },
        Forma::Cilindro {
            raio: 0.5,
            altura: 2.0,
        },
        Forma::Malha { convexa: true },
        Forma::Decomposta,
    ];
    for forma in formas {
        if em_2d && matches!(forma, Forma::Cilindro { .. } | Forma::Decomposta) {
            continue;
        }
        let com_malha = tipo.tem_malha()
            || matches!(
                tipo,
                Tipo::Modelo { .. } | Tipo::MapaDeBlocos { .. } | Tipo::Terreno { .. }
            );
        let pode = match forma {
            Forma::Malha { .. } => com_malha,
            Forma::Decomposta => matches!(tipo, Tipo::Modelo { .. }),
            _ => true,
        };
        if item(ui, pode, nome_da_forma(forma, em_2d, tipo)) {
            f.colisores.push(Colisor::ajustado(forma, tipo));
        }
    }
    ui.separator();
    let juntas = [
        TipoDeJunta::Fixa,
        TipoDeJunta::Dobradica {
            eixo: (0.0, 0.0, 1.0),
            limites: None,
        },
        TipoDeJunta::Esferica,
        TipoDeJunta::Mola {
            distancia: 1.0,
            rigidez: 100.0,
        },
        TipoDeJunta::Distancia {
            minima: 0.0,
            maxima: 2.0,
        },
        TipoDeJunta::Deslizante {
            eixo: (1.0, 0.0, 0.0),
            limites: None,
        },
    ];
    for junta in juntas {
        if item(ui, f.personagem.is_none(), nome_da_junta(junta)) {
            // Junta só faz sentido em um corpo.
            f.corpo.get_or_insert_default();
            f.juntas.push(Junta {
                tipo: junta,
                com: None,
                ancora: (0.0, 0.0, 0.0),
            });
        }
    }
    ui.separator();
    if item(ui, f.forca.is_none(), "Força constante") {
        f.corpo.get_or_insert_default();
        f.forca = Some(ForcaConstante::default());
    }
    if fechar {
        ui.close();
    }
}

fn nome_da_forma(forma: Forma, em_2d: bool, tipo: &Tipo) -> &'static str {
    match forma {
        Forma::Caixa { .. } if em_2d => "Colisor retangular (2D)",
        Forma::Esfera { .. } if em_2d => "Colisor circular (2D)",
        Forma::Capsula { .. } if em_2d => "Colisor cápsula (2D)",
        Forma::Malha { .. } if matches!(tipo, Tipo::MapaDeBlocos { .. }) => "Colisor dos blocos",
        Forma::Caixa { .. } => "Box Collider",
        Forma::Esfera { .. } => "Sphere Collider",
        Forma::Capsula { .. } => "Capsule Collider",
        Forma::Cilindro { .. } => "Cylinder Collider",
        Forma::Malha { .. } => "Mesh Collider",
        Forma::Decomposta => "Colisor em partes convexas",
    }
}

fn nome_da_junta(tipo: TipoDeJunta) -> &'static str {
    match tipo {
        TipoDeJunta::Fixa => "Fixed Joint",
        TipoDeJunta::Dobradica { .. } => "Hinge Joint",
        TipoDeJunta::Esferica => "Ball Joint",
        TipoDeJunta::Mola { .. } => "Spring Joint",
        TipoDeJunta::Distancia { .. } => "Distance Joint",
        TipoDeJunta::Deslizante { .. } => "Slider Joint",
    }
}

pub fn botao_remover(ui: &mut egui::Ui) -> bool {
    ui.add_space(6.0);
    tema::linha(ui);
    ui.add_space(4.0);
    let mut clicou = false;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let fonte = egui::TextStyle::Small.resolve(ui.style());
            let texto = "Remover componente";
            let letras =
                ui.painter()
                    .layout_no_wrap(texto.to_string(), fonte, Color32::PLACEHOLDER);
            let tamanho = vec2(letras.size().x + 16.0, 20.0);
            let (area, resposta) = ui.allocate_exact_size(tamanho, egui::Sense::click());
            let sobre = resposta.hovered() || resposta.has_focus();
            let pintor = ui.painter();
            if sobre {
                pintor.rect_filled(area, 4.0, tema::paleta().perigo.gamma_multiply(0.16));
                pintor.rect_stroke(
                    area,
                    4.0,
                    Stroke::new(1.0, tema::paleta().perigo.gamma_multiply(0.6)),
                    egui::StrokeKind::Inside,
                );
            }
            let cor = if sobre {
                tema::paleta().perigo
            } else {
                tema::paleta().fraco
            };
            let onde = egui::pos2(
                area.center().x - letras.size().x / 2.0,
                area.center().y - letras.size().y / 2.0,
            );
            pintor.galley(onde, letras, cor);
            clicou = resposta.clicked();
        });
    });
    clicou
}

fn rotulo(ui: &mut egui::Ui, texto: &str, largura: f32) {
    ui.allocate_ui_with_layout(
        vec2(largura, 22.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(largura);
            ui.label(egui::RichText::new(texto).color(tema::paleta().fraco));
        },
    );
}

fn numero(ui: &mut egui::Ui, texto: &str, valor: &mut f32, faixa: std::ops::RangeInclusive<f32>) {
    ui.horizontal(|ui| {
        rotulo(ui, texto, ROTULO);
        let largura = ui.available_width().max(56.0);
        let campo = egui::DragValue::new(valor)
            .speed(0.05)
            .max_decimals(3)
            .range(faixa);
        ui.add_sized([largura, 22.0], campo);
    });
}

fn vetor(ui: &mut egui::Ui, texto: &str, v: &mut (f32, f32, f32)) {
    let desenhar_campos = |ui: &mut egui::Ui, v: &mut (f32, f32, f32)| {
        let largura = ((ui.available_width() - 48.0) / 3.0).max(36.0);
        let eixos = [
            ("X", &mut v.0, tema::paleta().eixo_x),
            ("Y", &mut v.1, tema::paleta().eixo_y),
            ("Z", &mut v.2, tema::paleta().eixo_z),
        ];
        for (eixo, valor, cor) in eixos {
            ui.colored_label(cor, eixo);
            let campo = egui::DragValue::new(valor).speed(0.05).max_decimals(2);
            let resposta = ui.add_sized([largura, 22.0], campo);
            let faixa =
                egui::Rect::from_min_size(resposta.rect.min, vec2(2.5, resposta.rect.height()));
            ui.painter().rect_filled(faixa, 1.0, cor);
        }
    };
    if texto.chars().count() > 10 {
        ui.label(egui::RichText::new(texto).color(tema::paleta().fraco));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            desenhar_campos(ui, v);
        });
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            rotulo(ui, texto, 56.0);
            desenhar_campos(ui, v);
        });
    }
}

fn eixos(ui: &mut egui::Ui, texto: &str, v: &mut (bool, bool, bool)) {
    ui.horizontal(|ui| {
        rotulo(ui, texto, ROTULO);
        ui.spacing_mut().item_spacing.x = 4.0;
        let largura = ((ui.available_width() - 8.0) / 3.0).max(28.0);
        for (nome, ligado, cor) in [
            ("X", &mut v.0, tema::paleta().eixo_x),
            ("Y", &mut v.1, tema::paleta().eixo_y),
            ("Z", &mut v.2, tema::paleta().eixo_z),
        ] {
            if chip(ui, nome, *ligado, cor, largura).clicked() {
                *ligado = !*ligado;
            }
        }
    });
}

/// Botão compacto de alternância (usado em camadas e travas de eixo).
fn chip(
    ui: &mut egui::Ui,
    texto: &str,
    ligado: bool,
    cor_acesa: Color32,
    largura: f32,
) -> egui::Response {
    let (area, resposta) = ui.allocate_exact_size(vec2(largura, 22.0), egui::Sense::click());
    let sobre = resposta.hovered() || resposta.has_focus();
    let (fundo, borda, cor_texto) = if ligado {
        (cor_acesa.gamma_multiply(0.22), cor_acesa, cor_acesa)
    } else if sobre {
        (
            tema::paleta().botao_sobre,
            tema::paleta().fraco,
            tema::paleta().texto,
        )
    } else {
        (
            tema::paleta().campo,
            tema::paleta().borda,
            tema::paleta().fraco,
        )
    };
    let pintor = ui.painter();
    pintor.rect_filled(area, 4.0, fundo);
    pintor.rect_stroke(area, 4.0, Stroke::new(1.0, borda), egui::StrokeKind::Inside);
    let fonte = egui::TextStyle::Monospace.resolve(ui.style());
    pintor.text(
        area.center(),
        egui::Align2::CENTER_CENTER,
        texto,
        fonte,
        cor_texto,
    );
    resposta
}

fn editar_corpo(ui: &mut egui::Ui, corpo: &mut Corpo, em_2d: bool) {
    ui.horizontal(|ui| {
        rotulo(ui, "Tipo", 44.0);
        let opcoes = [
            (TipoDeCorpo::Dinamico, "Dinâmico"),
            (TipoDeCorpo::Cinematico, "Cinemático"),
            (TipoDeCorpo::Estatico, "Estático"),
        ];
        tema::segmentos(ui, &mut corpo.tipo, &opcoes, tema::paleta().destaque);
    });
    if corpo.tipo != TipoDeCorpo::Dinamico {
        return;
    }
    ui.add_space(2.0);
    numero(ui, "Massa (kg)", &mut corpo.massa, 0.001..=100_000.0);
    numero(ui, "Arrasto", &mut corpo.arrasto, 0.0..=100.0);
    numero(
        ui,
        "Arrasto angular",
        &mut corpo.arrasto_angular,
        0.0..=100.0,
    );
    numero(ui, "Gravidade", &mut corpo.gravidade, -10.0..=10.0);
    ui.checkbox(&mut corpo.deteccao_continua, "Detecção contínua");
    if em_2d {
        ui.horizontal(|ui| {
            rotulo(ui, "Travar", ROTULO);
            ui.checkbox(&mut corpo.travar_posicao.0, "X");
            ui.checkbox(&mut corpo.travar_posicao.1, "Y");
            ui.checkbox(&mut corpo.travar_rotacao.2, "Rotação");
        });
        ui.horizontal(|ui| {
            rotulo(ui, "Velocidade", ROTULO);
            ui.add(
                egui::DragValue::new(&mut corpo.velocidade_inicial.0)
                    .speed(0.05)
                    .prefix("X: "),
            );
            ui.add(
                egui::DragValue::new(&mut corpo.velocidade_inicial.1)
                    .speed(0.05)
                    .prefix("Y: "),
            );
        });
    } else {
        eixos(ui, "Travar posição", &mut corpo.travar_posicao);
        eixos(ui, "Travar rotação", &mut corpo.travar_rotacao);
        vetor(ui, "Velocidade inicial", &mut corpo.velocidade_inicial);
    }
}

fn editar_colisor(ui: &mut egui::Ui, colisor: &mut Colisor, em_2d: bool, tipo: &Tipo) {
    ui.horizontal(|ui| {
        rotulo(ui, "Gatilho", ROTULO);
        ui.checkbox(&mut colisor.gatilho, "Is Trigger");
    });
    ui.horizontal(|ui| {
        rotulo(ui, "No começo", ROTULO);
        ui.checkbox(&mut colisor.desligado, "Desligado")
            .on_hover_text("Liga com a ação \"Ligar colisor\" ou obj.colisor_ligado = true");
    });
    if em_2d {
        ui.horizontal(|ui| {
            rotulo(ui, "Centro", ROTULO);
            ui.add(
                egui::DragValue::new(&mut colisor.centro.0)
                    .speed(0.05)
                    .prefix("X: "),
            );
            ui.add(
                egui::DragValue::new(&mut colisor.centro.1)
                    .speed(0.05)
                    .prefix("Y: "),
            );
        });
    } else {
        vetor(ui, "Centro", &mut colisor.centro);
    }
    let faixa = 0.01..=1000.0;
    match &mut colisor.forma {
        Forma::Caixa { tamanho } if em_2d => {
            numero(ui, "Largura", &mut tamanho.0, faixa.clone());
            numero(ui, "Altura", &mut tamanho.1, faixa);
        }
        Forma::Caixa { tamanho } => vetor(ui, "Tamanho", tamanho),
        Forma::Esfera { raio } => numero(ui, "Raio", raio, faixa),
        Forma::Capsula { raio, altura } | Forma::Cilindro { raio, altura } => {
            numero(ui, "Raio", raio, faixa.clone());
            numero(ui, "Altura", altura, faixa);
        }
        Forma::Malha { .. } if matches!(tipo, Tipo::MapaDeBlocos { .. }) => {
            ui.weak("Usa os blocos sólidos do mapa.");
        }
        Forma::Malha { convexa } => {
            ui.horizontal(|ui| {
                rotulo(ui, "Malha", ROTULO);
                ui.checkbox(convexa, "Convexa");
            });
        }
        Forma::Decomposta => {
            ui.weak("Segue a forma côncava do modelo, também em Rigidbody.");
        }
    }

    ui.add_space(3.0);
    tema::linha(ui);
    ui.add_space(3.0);

    numero(ui, "Atrito", &mut colisor.atrito, 0.0..=10.0);
    numero(ui, "Elasticidade", &mut colisor.elasticidade, 0.0..=1.0);

    ui.add_space(3.0);
    tema::linha(ui);
    ui.add_space(3.0);

    ui.label(
        egui::RichText::new("Camada")
            .size(11.5)
            .color(tema::paleta().fraco),
    );
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let largura = ((ui.available_width() - 21.0) / 8.0).max(20.0);
        for camada in 0..8u8 {
            let ligado = colisor.camada == camada;
            if chip(
                ui,
                &camada.to_string(),
                ligado,
                tema::paleta().destaque,
                largura,
            )
            .on_hover_text(format!("Definir camada {camada}"))
            .clicked()
            {
                colisor.camada = camada;
            }
        }
    });

    ui.add_space(2.0);
    ui.label(
        egui::RichText::new("Colide com")
            .size(11.5)
            .color(tema::paleta().fraco),
    );
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let largura = ((ui.available_width() - 21.0) / 8.0).max(20.0);
        for camada in 0..8u8 {
            let bit = 1u8 << camada;
            let ligado = colisor.colide_com & bit != 0;
            if chip(
                ui,
                &camada.to_string(),
                ligado,
                tema::paleta().destaque,
                largura,
            )
            .on_hover_text(format!("Colidir com camada {camada}"))
            .clicked()
            {
                colisor.colide_com ^= bit;
            }
        }
    });
}

fn editar_junta(ui: &mut egui::Ui, junta: &mut Junta, nomes: &[String]) {
    ui.horizontal(|ui| {
        ui.label("Ligada a");
        egui::ComboBox::from_id_salt("com")
            .selected_text(junta.com.as_deref().unwrap_or("Mundo"))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut junta.com, None, "Mundo");
                for nome in nomes {
                    ui.selectable_value(&mut junta.com, Some(nome.clone()), nome);
                }
            });
    });
    vetor(ui, "Âncora", &mut junta.ancora);
    match &mut junta.tipo {
        TipoDeJunta::Fixa | TipoDeJunta::Esferica => {}
        TipoDeJunta::Dobradica { eixo, limites } => {
            vetor(ui, "Eixo", eixo);
            editar_limites(ui, "Limites (graus)", limites, (-90.0, 90.0));
        }
        TipoDeJunta::Deslizante { eixo, limites } => {
            vetor(ui, "Eixo", eixo);
            editar_limites(ui, "Limites (m)", limites, (-1.0, 1.0));
        }
        TipoDeJunta::Mola { distancia, rigidez } => {
            numero(ui, "Distância", distancia, 0.0..=1000.0);
            numero(ui, "Rigidez", rigidez, 0.1..=100_000.0);
        }
        TipoDeJunta::Distancia { minima, maxima } => {
            numero(ui, "Mínima", minima, 0.0..=1000.0);
            numero(ui, "Máxima", maxima, 0.0..=1000.0);
        }
    }
}

fn editar_limites(
    ui: &mut egui::Ui,
    rotulo: &str,
    limites: &mut Option<(f32, f32)>,
    padrao: (f32, f32),
) {
    let mut ligado = limites.is_some();
    if ui.checkbox(&mut ligado, rotulo).changed() {
        *limites = ligado.then_some(padrao);
    }
    if let Some((minimo, maximo)) = limites {
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(minimo).speed(0.5).prefix("mín "));
            ui.add(egui::DragValue::new(maximo).speed(0.5).prefix("máx "));
        });
    }
}
