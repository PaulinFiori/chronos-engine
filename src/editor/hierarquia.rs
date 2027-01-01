//! Lista de objetos da cena: busca, criação, duplicação e exclusão.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use bevy::prelude::*;
use bevy_egui::egui::{self, Color32};

use super::{
    Objetos, inspetor,
    selecao::{self, Selecionado},
    tema,
};
use crate::{
    animacao::{Animacao, NoOsso},
    audio::Audio,
    cena::{self, Cena, DoPrefab, Instantaneo, NaCena, Objeto, Tipo, UsaMaterial, UsaScripts},
    fisica::{Colisor, Fisica},
    fisica::{GerarColisor, PedeColisor},
    logica::Logica,
    navegacao::Nav,
    parentesco::{Pai, descende},
    particulas::Particulas,
    rede::comp::NaRede,
    ui::{
        Ancora,
        elementos::{Alinhamento, Direcao},
    },
    visual::Visual,
};

#[derive(Resource, Default)]
pub struct Busca(String);

pub enum Acao {
    Criar(&'static str, Tipo),
    Duplicar(Vec<Entity>),
    Excluir(Vec<Entity>),
    Colar(Vec<Copiado>),
    /// Um modelo importado, no ponto em que foi solto.
    Modelo(String, Vec3, Option<GerarColisor>),
    /// Um sprite criado ao arrastar uma imagem para a vista ou Hierarquia.
    Sprite(String, Vec3),
    /// Uma cópia nova de um prefab, deslocada do lugar gravado.
    Instanciar(Vec<Copiado>, Vec3),
    /// Põe os primeiros dentro do segundo; sem segundo, volta para a raiz da cena.
    Mover(Vec<Entity>, Option<Entity>),
}

/// O que ainda não foi para o arquivo.
pub struct Pendencias {
    /// A cena inteira difere do arquivo (vale também para o que foi excluído).
    pub cena: bool,
    /// O `NaCena` dos objetos novos ou alterados.
    pub objetos: HashSet<u32>,
}

/// Os objetos que não estão iguais no arquivo. Compara o pai pelo nome, porque
/// a posição dele na lista muda quando algo é excluído.
pub fn alterados(retrato: &Instantaneo, salvo: Option<&Cena>) -> HashSet<u32> {
    let sem_pai = |objeto: &Objeto| Objeto {
        pai: None,
        ..objeto.clone()
    };
    let salvos: Vec<(Objeto, Option<&str>)> = salvo
        .iter()
        .flat_map(|cena| {
            cena.objetos.iter().map(|o| {
                let pai = o.pai.and_then(|i| cena.objetos.get(i as usize));
                (sem_pai(o), pai.map(|p| p.nome.as_str()))
            })
        })
        .collect();
    let clima = cena::clima_gira_o_sol(retrato.0.iter().map(|(_, o)| o));
    retrato
        .0
        .iter()
        .filter(|(_, o)| {
            let pai = o
                .pai
                .and_then(|numero| retrato.0.iter().find(|item| item.0 == numero))
                .map(|item| item.1.nome.as_str());
            let atual = sem_pai(o);
            !salvos
                .iter()
                .any(|(salvo, pai_salvo)| *pai_salvo == pai && cena::iguais(&atual, salvo, clima))
        })
        .map(|(numero, _)| *numero)
        .collect()
}

pub fn desenhar(
    ui: &mut egui::Ui,
    objetos: &Objetos,
    selecionado: &mut Selecionado,
    busca: &mut Busca,
    cena: &str,
    pendencias: &Pendencias,
    modo_2d: bool,
) -> Option<Acao> {
    let mut acao = None;

    ui.horizontal(|ui| {
        ui.menu_button("+ Criar", |ui| {
            if let Some((nome, tipo)) = menu_criar(ui, modo_2d) {
                acao = Some(Acao::Criar(nome, tipo));
            }
        });
        ui.add(
            egui::TextEdit::singleline(&mut busca.0)
                .hint_text("Buscar...")
                .desired_width(f32::INFINITY),
        );
    });
    ui.separator();
    if pendencias.cena {
        aviso_de_nao_salvo(ui);
    }

    let filtro = busca.0.to_lowercase();
    let mut lista: Vec<_> = objetos
        .iter()
        .filter(|item| item.2.to_lowercase().contains(&filtro))
        .collect();
    lista.sort_by_key(|item| item.1.0);

    // Buscando, a lista é plana; sem busca, os filhos ficam dentro dos pais.
    let mut filhos: HashMap<Option<u32>, Vec<Item>> = HashMap::new();
    for (entidade, numero, nome, _, tipo, _, scripts, _, pai, _, prefab, ..) in &lista {
        let pai = pai.map(|p| p.numero).filter(|_| filtro.is_empty());
        filhos.entry(pai).or_default().push(Item {
            entidade: *entidade,
            numero: numero.0,
            nome: nome.as_str(),
            tipo,
            scripts: scripts.map_or(&[][..], |s| s.0.as_slice()),
            dentro: pai.is_some(),
            alterado: pendencias.objetos.contains(&numero.0),
            de_prefab: prefab.is_some(),
        });
    }

    // A ordem em que as linhas aparecem, para o Shift+clique.
    let mut visiveis = Vec::new();
    let mut clique = None;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            if lista.is_empty() {
                ui.weak("Nenhum objeto encontrado.");
            }
            let raiz = egui::CollapsingHeader::new(tema::titulo(cena)).default_open(true);
            let raiz = raiz.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let mut saida = Saida {
                    acao: &mut acao,
                    visiveis: &mut visiveis,
                    clique: &mut clique,
                };
                ramo(ui, None, &filhos, selecionado, &mut saida);
            });
            // Soltar no nome da cena tira o objeto de dentro do pai.
            if let Some(solto) = raiz.header_response.dnd_release_payload::<Entity>() {
                acao = Some(Acao::Mover(junto(selecionado, *solto), None));
            }
        });
    if let Some((entidade, direito)) = clique {
        let teclas = ui.input(|i| i.modifiers);
        match () {
            // O botão direito num selecionado mantém o grupo, para o menu.
            _ if direito && selecionado.contem(entidade) => selecionado.somar(entidade),
            _ if direito => selecionado.so(entidade),
            _ if teclas.shift => selecionado.estender(&visiveis, entidade),
            _ if teclas.command => selecionado.alternar(entidade),
            _ => selecionado.so(entidade),
        }
    }
    acao
}

struct Item<'a> {
    entidade: Entity,
    numero: u32,
    nome: &'a str,
    tipo: &'a Tipo,
    scripts: &'a [String],
    dentro: bool,
    alterado: bool,
    de_prefab: bool,
}

/// Faixa acima da árvore enquanto houver o que salvar.
fn aviso_de_nao_salvo(ui: &mut egui::Ui) {
    egui::Frame::new()
        .fill(tema::paleta().selecao)
        .stroke(egui::Stroke::new(1.0, tema::paleta().destaque))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.colored_label(tema::paleta().destaque, "Não salvo");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("Ctrl+S salva");
                });
            });
        });
}

/// O que arrastar ou o menu de uma linha alcançam: a seleção inteira, se a
/// linha faz parte dela.
fn junto(selecionado: &Selecionado, entidade: Entity) -> Vec<Entity> {
    if selecionado.contem(entidade) {
        selecionado.todos().to_vec()
    } else {
        vec![entidade]
    }
}

/// O que as linhas devolvem.
struct Saida<'a> {
    acao: &'a mut Option<Acao>,
    visiveis: &'a mut Vec<Entity>,
    /// A linha clicada, e se foi com o botão direito.
    clique: &'a mut Option<(Entity, bool)>,
}

/// Os objetos que estão dentro de `pai`, cada um seguido dos seus.
fn ramo(
    ui: &mut egui::Ui,
    pai: Option<u32>,
    filhos: &HashMap<Option<u32>, Vec<Item>>,
    selecionado: &Selecionado,
    saida: &mut Saida,
) {
    let guia = ui.cursor().left() - 9.0;
    let topo_ramo = ui.cursor().top();
    let mut ultimo_y: Option<f32> = None;
    for item in filhos.get(&pai).into_iter().flatten() {
        let ramo_aberto = filhos.contains_key(&Some(item.numero));
        let mut desenhar_linha = |ui: &mut egui::Ui| {
            saida.visiveis.push(item.entidade);
            let marcado = selecionado.contem(item.entidade);
            let linha = linha(ui, item.nome, item.tipo, marcado, item.de_prefab);
            ultimo_y = Some(linha.rect.center().y);
            if item.alterado {
                let onde = linha.rect.right_center() - egui::vec2(10.0, 0.0);
                ui.painter()
                    .circle_filled(onde, 3.5, tema::paleta().destaque);
            }
            if !item.scripts.is_empty() {
                abrir_script(ui, linha.rect, item.entidade, item.scripts);
            }
            let traco = egui::Stroke::new(1.0, tema::paleta().borda);
            let fim = linha.rect.left() - 1.0;
            if !ramo_aberto {
                ui.painter().hline(guia..=fim, linha.rect.center().y, traco);
            }
            if linha.clicked() || linha.secondary_clicked() {
                *saida.clique = Some((item.entidade, linha.secondary_clicked()));
            }
            // Arrastar uma linha para cima de outra põe o objeto dentro dela.
            linha.dnd_set_drag_payload(item.entidade);
            if let Some(solto) = linha.dnd_hover_payload::<Entity>()
                && *solto != item.entidade
            {
                let borda = egui::Stroke::new(1.0, tema::paleta().destaque);
                ui.painter()
                    .rect_stroke(linha.rect, 4.0, borda, egui::StrokeKind::Inside);
            }
            if let Some(solto) = linha.dnd_release_payload::<Entity>() {
                let alvos = junto(selecionado, *solto);
                *saida.acao = Some(Acao::Mover(alvos, Some(item.entidade)));
            }
            let camera = *item.tipo == Tipo::Camera;
            if camera && !item.dentro {
                return;
            }
            linha.context_menu(|ui| {
                if item.dentro && ui.button("Tirar do pai").clicked() {
                    *saida.acao = Some(Acao::Mover(junto(selecionado, item.entidade), None));
                    ui.close();
                }
                if camera {
                    return;
                }
                if ui.button("Duplicar (Ctrl+D)").clicked() {
                    *saida.acao = Some(Acao::Duplicar(junto(selecionado, item.entidade)));
                    ui.close();
                }
                if ui.button("Excluir (Del)").clicked() {
                    *saida.acao = Some(Acao::Excluir(junto(selecionado, item.entidade)));
                    ui.close();
                }
            });
        };
        if ramo_aberto {
            let id = ui.make_persistent_id(("ramo", item.numero));
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
                .show_header(ui, desenhar_linha)
                .body(|ui| ramo(ui, Some(item.numero), filhos, selecionado, saida));
        } else if filhos.len() > 1 {
            // Há setas na árvore: quem não tem deixa o mesmo espaço, para alinhar.
            ui.horizontal(|ui| {
                ui.add_space(ui.spacing().indent);
                desenhar_linha(ui);
            });
        } else {
            desenhar_linha(ui);
        }
    }
    if pai.is_some()
        && let Some(fim_y) = ultimo_y
    {
        let traco = egui::Stroke::new(1.0, tema::paleta().borda);
        ui.painter().vline(guia, topo_ramo..=fim_y, traco);
    }
}

/// O ícone no fim da linha de quem tem script; um clique o abre.
fn abrir_script(ui: &mut egui::Ui, linha: egui::Rect, entidade: Entity, scripts: &[String]) {
    let area = egui::Rect::from_center_size(
        linha.right_center() - egui::vec2(28.0, 0.0),
        egui::vec2(20.0, 20.0),
    );
    let id = ui.id().with(("abrir_script", entidade));
    let resposta = ui
        .interact(area, id, egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if resposta.hovered() {
        ui.painter().rect_filled(area, 4.0, tema::paleta().botao);
    }
    inspetor::icone_script(ui.painter(), area.center());
    let clicado = if let [unico] = scripts {
        let clicou = resposta.clicked();
        resposta.on_hover_text(format!("Abrir {unico}"));
        clicou.then(|| unico.clone())
    } else {
        let mut escolhido = None;
        egui::Popup::menu(&resposta).show(|ui| {
            for arquivo in scripts {
                if ui.button(arquivo).clicked() {
                    escolhido = Some(arquivo.clone());
                }
            }
        });
        resposta.on_hover_text("Abrir um script");
        escolhido
    };
    if let Some(arquivo) = clicado {
        inspetor::pedir_script(ui.ctx(), arquivo);
    }
}

/// Uma linha inteira clicável, com o ícone do tipo antes do nome.
fn linha(
    ui: &mut egui::Ui,
    nome: &str,
    tipo: &Tipo,
    marcado: bool,
    de_prefab: bool,
) -> egui::Response {
    let tamanho = egui::vec2(ui.available_width(), 24.0);
    let (area, resposta) = ui.allocate_exact_size(tamanho, egui::Sense::click_and_drag());
    let fundo = if marcado {
        tema::paleta().selecao
    } else if resposta.hovered() {
        tema::paleta().botao
    } else {
        Color32::TRANSPARENT
    };
    let (cor_texto, cor_icone) = if marcado {
        (tema::paleta().destaque, tema::paleta().destaque)
    } else if de_prefab {
        // Cópias de prefab em azul, como na Unity.
        (tema::paleta().prefab, tema::paleta().prefab)
    } else {
        (tema::paleta().texto, tema::paleta().fraco)
    };
    let fonte = egui::TextStyle::Body.resolve(ui.style());
    let pintor = ui.painter_at(area);
    pintor.rect_filled(area, 4.0, fundo);
    if marcado {
        let faixa = egui::Rect::from_min_size(area.min, egui::vec2(3.0, area.height()));
        pintor.rect_filled(faixa, 1.0, tema::paleta().destaque);
    }
    icone(
        &pintor,
        area.left_center() + egui::vec2(16.0, 0.0),
        tipo,
        cor_icone,
    );
    pintor.text(
        area.left_center() + egui::vec2(32.0, 0.0),
        egui::Align2::LEFT_CENTER,
        nome,
        fonte,
        cor_texto,
    );
    resposta
}

/// Ícones de traço desenhados à mão, para não depender de símbolos da fonte.
pub fn icone(pintor: &egui::Painter, c: egui::Pos2, tipo: &Tipo, cor: Color32) {
    let p = |x: f32, y: f32| c + egui::vec2(x, y);
    let traco = egui::Stroke::new(1.3, cor);
    let linha = |pontos: Vec<egui::Pos2>| {
        pintor.add(egui::Shape::line(pontos, traco));
    };
    let fechada = |pontos: Vec<egui::Pos2>| {
        pintor.add(egui::Shape::closed_line(pontos, traco));
    };
    let contorno = |x: f32, y: f32, largura: f32, altura: f32, raio: f32| {
        let area = egui::Rect::from_min_size(p(x, y), egui::vec2(largura, altura));
        pintor.rect_stroke(area, raio, traco, egui::StrokeKind::Middle);
    };
    match tipo {
        Tipo::Plano { .. } => fechada(vec![p(-7.0, 0.0), p(0.0, -3.5), p(7.0, 0.0), p(0.0, 3.5)]),
        Tipo::Capsula { .. } => contorno(-4.0, -7.0, 8.0, 14.0, 4.0),
        Tipo::Caixa { .. } => {
            fechada(vec![
                p(0.0, -7.0),
                p(6.0, -3.5),
                p(6.0, 3.5),
                p(0.0, 7.0),
                p(-6.0, 3.5),
                p(-6.0, -3.5),
            ]);
            linha(vec![p(-6.0, -3.5), p(0.0, 0.0), p(6.0, -3.5)]);
            linha(vec![p(0.0, 0.0), p(0.0, 7.0)]);
        }
        Tipo::Esfera { .. } => {
            pintor.circle_stroke(c, 6.0, traco);
        }
        Tipo::Sol { .. } => {
            pintor.circle_stroke(c, 3.0, traco);
            for i in 0..8 {
                let direcao = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                pintor.line_segment([c + direcao * 5.0, c + direcao * 7.5], traco);
            }
        }
        Tipo::Terreno { .. } => {
            linha(vec![
                p(-7.0, 5.0),
                p(-2.0, -5.0),
                p(1.0, 1.0),
                p(3.0, -2.0),
                p(7.0, 5.0),
            ]);
            linha(vec![p(-7.0, 5.0), p(7.0, 5.0)]);
        }
        Tipo::Vegetacao { .. } => {
            fechada(vec![p(0.0, -7.0), p(5.0, 3.0), p(-5.0, 3.0)]);
            linha(vec![p(0.0, 3.0), p(0.0, 7.0)]);
        }
        Tipo::Trecho { .. } => {
            contorno(-7.0, -7.0, 6.0, 6.0, 1.0);
            contorno(1.0, -7.0, 6.0, 6.0, 1.0);
            contorno(-7.0, 1.0, 6.0, 6.0, 1.0);
            contorno(1.0, 1.0, 6.0, 6.0, 1.0);
        }
        Tipo::Vazio => {
            fechada(vec![p(0.0, -6.0), p(6.0, 0.0), p(0.0, 6.0), p(-6.0, 0.0)]);
        }
        Tipo::LuzPontual { .. } => {
            pintor.circle_stroke(p(0.0, -2.0), 4.5, traco);
            linha(vec![p(-2.0, 4.5), p(2.0, 4.5)]);
            linha(vec![p(-1.5, 7.0), p(1.5, 7.0)]);
        }
        Tipo::Holofote { .. } => {
            fechada(vec![p(-2.0, -6.0), p(2.0, -6.0), p(6.0, 5.0), p(-6.0, 5.0)]);
        }
        Tipo::Modelo { .. } => {
            fechada(vec![p(-6.0, 6.0), p(-1.0, -6.0), p(3.0, 2.0)]);
            fechada(vec![p(0.0, 6.0), p(4.0, -2.0), p(7.0, 6.0)]);
        }
        Tipo::Botao { .. } => {
            contorno(-7.0, -4.0, 14.0, 8.0, 3.0);
            linha(vec![p(-3.0, 0.0), p(3.0, 0.0)]);
        }
        Tipo::Barra { .. } => {
            linha(vec![p(-7.0, 0.0), p(7.0, 0.0)]);
            pintor.circle_filled(p(1.0, 0.0), 3.0, cor);
        }
        Tipo::Marcacao { .. } => {
            contorno(-6.0, -6.0, 12.0, 12.0, 2.0);
            linha(vec![p(-3.0, 0.0), p(-1.0, 3.0), p(4.0, -3.0)]);
        }
        Tipo::Lista { .. } => {
            linha(vec![p(-4.0, -4.0), p(-7.0, 0.0), p(-4.0, 4.0)]);
            linha(vec![p(4.0, -4.0), p(7.0, 0.0), p(4.0, 4.0)]);
        }
        Tipo::Grupo { .. } => {
            contorno(-6.0, -7.0, 12.0, 3.5, 0.0);
            contorno(-6.0, -1.75, 12.0, 3.5, 0.0);
            contorno(-6.0, 3.5, 12.0, 3.5, 0.0);
        }
        Tipo::Canvas { .. } => {
            contorno(-7.0, -5.0, 14.0, 10.0, 1.0);
            contorno(-4.0, -2.0, 8.0, 4.0, 0.0);
        }
        Tipo::Imagem { .. } | Tipo::Sprite { .. } => {
            contorno(-7.0, -6.0, 14.0, 12.0, 1.0);
            linha(vec![
                p(-5.0, 4.0),
                p(-1.0, -1.0),
                p(1.0, 2.0),
                p(3.0, 0.0),
                p(5.0, 4.0),
            ]);
        }
        Tipo::MapaDeBlocos { .. } => {
            contorno(-7.0, -7.0, 14.0, 14.0, 1.0);
            linha(vec![p(-7.0, 0.0), p(7.0, 0.0)]);
            linha(vec![p(0.0, -7.0), p(0.0, 7.0)]);
        }
        Tipo::Texto { .. } => {
            linha(vec![p(-5.0, -6.0), p(5.0, -6.0)]);
            linha(vec![p(0.0, -6.0), p(0.0, 6.0)]);
        }
        Tipo::Camera => {
            contorno(-7.0, -4.0, 9.0, 8.0, 1.0);
            fechada(vec![p(2.0, 0.0), p(7.0, -4.0), p(7.0, 4.0)]);
        }
    }
}

pub fn modelos() -> [(&'static str, Tipo); 26] {
    let cinza = (180, 180, 180);
    [
        (
            "Sprite",
            Tipo::Sprite {
                arquivo: String::new(),
                cor: (255, 255, 255),
                opacidade: 1.0,
                tamanho: (1.0, 1.0),
                camada: 0,
                ordem: 0,
                espelhar_x: false,
                espelhar_y: false,
                pixelado: false,
                folha: (1, 1),
                quadro: 0,
            },
        ),
        (
            "Mapa de blocos",
            Tipo::MapaDeBlocos {
                arquivo: String::new(),
                camada: -1,
                ordem: 0,
            },
        ),
        (
            "Caixa",
            Tipo::Caixa {
                tamanho: (1.0, 1.0, 1.0),
                cor: cinza,
            },
        ),
        (
            "Capsula",
            Tipo::Capsula {
                raio: 0.4,
                comprimento: 1.0,
                cor: cinza,
            },
        ),
        (
            "Plano",
            Tipo::Plano {
                tamanho: 5.0,
                cor: cinza,
            },
        ),
        (
            "Esfera",
            Tipo::Esfera {
                raio: 0.5,
                cor: cinza,
            },
        ),
        (
            "Sol",
            Tipo::Sol {
                lux: 10_000.0,
                cor: (255, 255, 255),
                ligada: true,
            },
        ),
        (
            "Luz pontual",
            Tipo::LuzPontual {
                lumens: 1_000_000.0,
                alcance: 20.0,
                cor: (255, 255, 255),
                raio: 0.0,
                ligada: true,
            },
        ),
        (
            "Holofote",
            Tipo::Holofote {
                lumens: 1_000_000.0,
                alcance: 20.0,
                angulo: 35.0,
                angulo_interno: None,
                cor: (255, 255, 255),
                raio: 0.0,
                ligada: true,
            },
        ),
        ("Vazio", Tipo::Vazio),
        (
            "Terreno",
            Tipo::Terreno {
                arquivo: String::new(),
            },
        ),
        (
            "Trecho",
            Tipo::Trecho {
                cena: String::new(),
                raio: 40.0,
                alvo: String::new(),
            },
        ),
        (
            "Vegetacao",
            Tipo::Vegetacao {
                arquivo: String::new(),
            },
        ),
        (
            "Canvas",
            Tipo::Canvas {
                largura: 1280.0,
                altura: 720.0,
            },
        ),
        (
            "Imagem",
            Tipo::Imagem {
                arquivo: String::new(),
                cor: (255, 255, 255),
                opacidade: 1.0,
                tamanho: (100.0, 100.0),
                preenchimento: 1.0,
                ancora: Ancora::Centro,
            },
        ),
        (
            "Texto",
            Tipo::Texto {
                texto: "Texto".into(),
                tipografia: String::new(),
                tamanho: 32.0,
                cor: (255, 255, 255),
                opacidade: 1.0,
                ancora: Ancora::Centro,
            },
        ),
        (
            "Botão",
            Tipo::Botao {
                texto: "Botão".into(),
                tipografia: String::new(),
                tamanho: (220.0, 52.0),
                ancora: Ancora::Centro,
                ativo: true,
                opcao: None,
                aparencia: default(),
            },
        ),
        (
            "Barra",
            Tipo::Barra {
                tamanho: (260.0, 32.0),
                ancora: Ancora::Centro,
                valor: 1.0,
                minimo: 0.0,
                maximo: 1.0,
                passo: 0.1,
                ativo: true,
                opcao: None,
                aparencia: default(),
            },
        ),
        (
            "Caixa de marcar",
            Tipo::Marcacao {
                texto: "Opção".into(),
                tipografia: String::new(),
                tamanho: (260.0, 40.0),
                ancora: Ancora::Centro,
                marcada: false,
                ativo: true,
                opcao: None,
                aparencia: default(),
            },
        ),
        (
            "Lista",
            Tipo::Lista {
                opcoes: vec!["Um".into(), "Dois".into(), "Três".into()],
                tipografia: String::new(),
                tamanho: (260.0, 44.0),
                ancora: Ancora::Centro,
                escolhida: 0,
                ativo: true,
                opcao: None,
                aparencia: default(),
            },
        ),
        (
            "Grupo",
            Tipo::Grupo {
                direcao: Direcao::Coluna,
                espacamento: 12.0,
                margem: 24.0,
                alinhamento: Alinhamento::Centro,
                tamanho: (400.0, 420.0),
                tela_inteira: false,
                cor: (20, 22, 30),
                opacidade: 0.85,
                ancora: Ancora::Centro,
            },
        ),
        ("Decal", Tipo::Vazio),
        ("Volume visual", Tipo::Vazio),
        ("Sonda de luz", Tipo::Vazio),
        ("Água", Tipo::Vazio),
        ("Luz 2D", Tipo::Vazio),
    ]
}

/// Itens agrupados do menu de criação: `(nome_base_em_modelos, rotulo_exibido)`.
const OBJETOS_2D: &[(&str, &str)] = &[("Sprite", "Sprite"), ("Mapa de blocos", "Mapa de blocos")];
const OBJETOS_3D: &[(&str, &str)] = &[
    ("Caixa", "Caixa"),
    ("Esfera", "Esfera"),
    ("Capsula", "Cápsula"),
    ("Plano", "Plano"),
];
const LUZES: &[(&str, &str)] = &[
    ("Sol", "Sol (direcional)"),
    ("Luz pontual", "Luz pontual"),
    ("Holofote", "Holofote"),
    ("Luz 2D", "Luz 2D"),
];
const MUNDO: &[(&str, &str)] = &[
    ("Terreno", "Terreno"),
    ("Vegetacao", "Vegetação"),
    ("Água", "Água (superfície)"),
    ("Trecho", "Trecho (carregado aos poucos)"),
    ("Decal", "Decal 3D"),
    ("Volume visual", "Volume visual (área)"),
    ("Sonda de luz", "Sonda de luz / reflexo"),
];
const UI_CONTAINERS: &[(&str, &str)] = &[("Canvas", "Canvas")];
const UI_BASICOS: &[(&str, &str)] = &[
    ("Imagem", "Imagem"),
    ("Texto", "Texto"),
    ("Grupo", "Grupo (layout)"),
];
const UI_CONTROLES: &[(&str, &str)] = &[
    ("Botão", "Botão"),
    ("Barra", "Barra"),
    ("Caixa de marcar", "Caixa de marcar"),
    ("Lista", "Lista"),
];

/// Linha de item clicável com ícone vetorial dentro do menu de criação.
fn item_criar(ui: &mut egui::Ui, rotulo: &str, tipo: &Tipo) -> bool {
    let cores = tema::paleta();
    let altura = 24.0;
    let largura = ui.available_width().max(170.0);
    let (area, resp) = ui.allocate_exact_size(egui::vec2(largura, altura), egui::Sense::click());
    let sobre = resp.hovered() || resp.has_focus();
    if sobre {
        ui.painter().rect_filled(area, 4.0, cores.botao_sobre);
    }
    let cor_icone = if sobre { cores.destaque } else { cores.fraco };
    let cor_texto = if sobre { cores.titulo } else { cores.texto };
    let centro_icone = egui::pos2(area.left() + 13.0, area.center().y);
    icone(ui.painter(), centro_icone, tipo, cor_icone);
    let fonte = egui::TextStyle::Button.resolve(ui.style());
    ui.painter().text(
        egui::pos2(area.left() + 28.0, area.center().y),
        egui::Align2::LEFT_CENTER,
        rotulo,
        fonte,
        cor_texto,
    );
    resp.clicked()
}

/// Menu categorizado com submenus e ícones usado tanto em `+ Criar` (Hierarquia)
/// quanto no menu superior `Objeto`. Prioriza `Objeto 2D` quando `modo_2d` está ativo.
pub fn menu_criar(ui: &mut egui::Ui, modo_2d: bool) -> Option<(&'static str, Tipo)> {
    ui.set_min_width(185.0);
    let lista = modelos();
    let mut escolhido = None;

    let mut por_chave = |ui: &mut egui::Ui, chave: &str, rotulo: &str| {
        if let Some((nome, tipo)) = lista.iter().find(|m| m.0 == chave)
            && item_criar(ui, rotulo, tipo)
        {
            escolhido = Some((*nome, tipo.clone()));
            ui.close();
        }
    };

    por_chave(ui, "Vazio", "Objeto vazio");
    ui.separator();

    let grupos_principais: [(&str, &[(&str, &str)]); 2] = if modo_2d {
        [("Objeto 2D", OBJETOS_2D), ("Objeto 3D", OBJETOS_3D)]
    } else {
        [("Objeto 3D", OBJETOS_3D), ("Objeto 2D", OBJETOS_2D)]
    };

    for (titulo, itens) in grupos_principais
        .into_iter()
        .chain([("Luz", LUZES), ("Mundo", MUNDO)])
    {
        ui.menu_button(titulo, |ui| {
            ui.set_min_width(195.0);
            for &(chave, rotulo) in itens {
                por_chave(ui, chave, rotulo);
            }
        });
    }

    ui.separator();
    ui.menu_button("Interface (UI)", |ui| {
        ui.set_min_width(195.0);
        for &(chave, rotulo) in UI_CONTAINERS {
            por_chave(ui, chave, rotulo);
        }
        ui.separator();
        for &(chave, rotulo) in UI_BASICOS {
            por_chave(ui, chave, rotulo);
        }
        ui.separator();
        for &(chave, rotulo) in UI_CONTROLES {
            por_chave(ui, chave, rotulo);
        }
    });

    escolhido
}

pub fn executar(
    acao: Acao,
    commands: &mut Commands,
    objetos: &Objetos,
    selecionado: &mut Selecionado,
) {
    let ordem = NaCena(objetos.iter().map(|item| item.1.0 + 1).max().unwrap_or(0));
    match acao {
        Acao::Criar(nome_base, tipo) => {
            let nome = nome_livre(objetos, &HashSet::new(), nome_base);
            let mut posicao = Transform::from_xyz(0.0, 1.0, 0.0);
            let mut visual_inicial = None;
            match nome_base {
                "Decal" => {
                    posicao =
                        Transform::from_xyz(0.0, 0.25, 0.0).with_scale(Vec3::new(2.0, 0.5, 2.0));
                    visual_inicial = Some(Visual {
                        decal: Some(crate::visual::ConfigDecal::default()),
                        ..default()
                    });
                }
                "Volume visual" => {
                    posicao =
                        Transform::from_xyz(0.0, 2.0, 0.0).with_scale(Vec3::new(8.0, 4.0, 8.0));
                    visual_inicial = Some(Visual {
                        volume_visual: Some(crate::visual::VolumeVisual::default()),
                        ..default()
                    });
                }
                "Sonda de luz" => {
                    posicao =
                        Transform::from_xyz(0.0, 2.5, 0.0).with_scale(Vec3::new(10.0, 6.0, 10.0));
                    visual_inicial = Some(Visual {
                        sonda: Some(crate::visual::SondaDeLuz::default()),
                        ..default()
                    });
                }
                "Água" => {
                    posicao = Transform::from_xyz(0.0, 0.0, 0.0);
                    visual_inicial = Some(Visual {
                        agua: Some(crate::visual::ConfigAgua::default()),
                        ..default()
                    });
                }
                "Luz 2D" => {
                    posicao = Transform::from_xyz(0.0, 0.0, 0.0);
                    visual_inicial = Some(Visual {
                        luz_2d: Some(crate::visual::Luz2d::default()),
                        ..default()
                    });
                }
                _ => {}
            }
            // O holofote nasce acima, apontado para o chão.
            if matches!(tipo, Tipo::Holofote { .. }) {
                posicao = Transform::from_xyz(0.0, 4.0, 0.0)
                    .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2));
            }
            // Como na Unity, as formas já nascem com colisor.
            // Terreno e vegetação nascem na origem do chão, e já colidem.
            let de_dados = matches!(
                tipo,
                Tipo::Terreno { .. } | Tipo::Vegetacao { .. } | Tipo::MapaDeBlocos { .. }
            );
            if de_dados {
                posicao = Transform::default();
            }
            if matches!(tipo, Tipo::Trecho { .. }) {
                posicao = Transform::default();
            }
            let fisica = (tipo.tem_malha() || de_dados).then(|| Fisica {
                colisores: vec![Colisor::do_tipo(&tipo)],
                ..default()
            });
            let mut ordem = ordem;
            let mut pai = None;
            // A interface nasce na âncora, dentro da interface selecionada ou
            // de um Canvas, que é criado se a cena não tiver.
            if tipo.e_interface() {
                posicao = Transform::default();
                if !matches!(tipo, Tipo::Canvas { .. }) {
                    let escolhido = selecionado
                        .principal()
                        .and_then(|e| objetos.get(e).ok())
                        .filter(|o| o.4.e_interface());
                    let canvas = objetos.iter().find(|o| matches!(o.4, Tipo::Canvas { .. }));
                    pai = Some(match escolhido.or(canvas) {
                        Some(o) => o.1.0,
                        None => {
                            let numero = ordem.0;
                            let nome = nome_livre(objetos, &HashSet::new(), "Canvas");
                            let canvas = modelos()
                                .into_iter()
                                .find(|m| m.0 == "Canvas")
                                .map_or(Tipo::Vazio, |m| m.1);
                            let posicao = Transform::default();
                            commands.spawn((NaCena(numero), Name::new(nome), posicao, canvas));
                            ordem = NaCena(numero + 1);
                            numero
                        }
                    });
                }
            }
            let mut novo = commands.spawn((ordem, Name::new(nome), posicao, tipo));
            if let Some(pai) = pai {
                novo.insert(Pai::novo(pai));
            }
            if let Some(fisica) = fisica {
                novo.insert(fisica);
            }
            if let Some(visual) = visual_inicial {
                novo.insert(visual);
            }
            selecionado.so(novo.id());
        }
        Acao::Duplicar(alvos) => {
            let copiados = copiar(objetos, &alvos);
            colar(commands, objetos, selecionado, ordem.0, &copiados, Vec3::X);
        }
        Acao::Colar(copiados) => {
            colar(
                commands,
                objetos,
                selecionado,
                ordem.0,
                &copiados,
                Vec3::ZERO,
            );
        }
        Acao::Modelo(arquivo, onde, colisor) => {
            let base = Path::new(&arquivo).file_stem().unwrap_or_default();
            let nome = nome_livre(objetos, &HashSet::new(), &base.to_string_lossy());
            let posicao = Transform::from_translation(onde);
            let tipo = Tipo::Modelo { arquivo };
            let mut novo = commands.spawn((ordem, Name::new(nome), posicao, tipo));
            if let Some(colisor) = colisor {
                novo.insert(PedeColisor(colisor));
            }
            selecionado.so(novo.id());
        }
        Acao::Sprite(arquivo, onde) => {
            let base = Path::new(&arquivo).file_stem().unwrap_or_default();
            let nome = nome_livre(objetos, &HashSet::new(), &base.to_string_lossy());
            let posicao = Transform::from_translation(onde);
            let tipo = Tipo::Sprite {
                arquivo,
                cor: (255, 255, 255),
                opacidade: 1.0,
                tamanho: (1.0, 1.0),
                camada: 0,
                ordem: 0,
                espelhar_x: false,
                espelhar_y: false,
                pixelado: false,
                folha: (1, 1),
                quadro: 0,
            };
            let novo = commands.spawn((ordem, Name::new(nome), posicao, tipo));
            selecionado.so(novo.id());
        }
        Acao::Instanciar(copiados, deslocamento) => {
            colar(
                commands,
                objetos,
                selecionado,
                ordem.0,
                &copiados,
                deslocamento,
            );
        }
        Acao::Excluir(alvos) => {
            // A cena não vive sem câmera: ela só sai de dentro.
            let raizes: Vec<u32> = alvos
                .iter()
                .filter_map(|&e| objetos.get(e).ok())
                .filter(|item| *item.4 != Tipo::Camera)
                .map(|item| item.1.0)
                .collect();
            if raizes.is_empty() {
                return;
            }
            let pai_de = pais(objetos);
            for item in objetos {
                if !raizes.iter().any(|&r| descende(&pai_de, item.1.0, r)) {
                    continue;
                }
                if *item.4 == Tipo::Camera {
                    commands.entity(item.0).remove::<Pai>();
                } else {
                    commands.entity(item.0).despawn();
                }
            }
            selecionado.limpar();
        }
        Acao::Mover(filhos, novo) => {
            let mut pai_de = pais(objetos);
            for filho in selecao::raizes(objetos, &filhos) {
                let Ok(item) = objetos.get(filho) else {
                    continue;
                };
                let Some(novo) = novo else {
                    commands.entity(filho).remove::<Pai>();
                    continue;
                };
                let Ok(pai) = objetos.get(novo) else {
                    return;
                };
                // Ninguém entra em si mesmo nem em algo que está dentro dele.
                let ja_e = item.8.is_some_and(|p| p.numero == pai.1.0);
                if !ja_e && !descende(&pai_de, pai.1.0, item.1.0) {
                    commands.entity(filho).insert(Pai::novo(pai.1.0));
                    pai_de.insert(item.1.0, pai.1.0);
                    if !selecionado.contem(filho) {
                        selecionado.so(filho);
                    }
                }
            }
        }
    }
}

/// Um objeto guardado para colar ou duplicar.
#[derive(Clone)]
pub struct Copiado {
    numero: u32,
    nome: String,
    transform: Transform,
    tipo: Tipo,
    material: Option<UsaMaterial>,
    scripts: Option<UsaScripts>,
    fisica: Option<Fisica>,
    pai: Option<u32>,
    audio: Option<Audio>,
    prefab: Option<DoPrefab>,
    logica: Option<Logica>,
    animacao: Option<Animacao>,
    particulas: Option<Particulas>,
    no_osso: Option<NoOsso>,
    navegacao: Option<Nav>,
    visual: Option<Visual>,
    rede: Option<NaRede>,
}

/// Gira o conjunto em volta da vertical, pelo primeiro objeto (a raiz).
pub fn girar(copiados: &mut [Copiado], graus: f32) {
    let Some(centro) = copiados.first().map(Copiado::posicao) else {
        return;
    };
    let giro = Quat::from_rotation_y(graus.to_radians());
    for c in copiados {
        c.transform.translation = centro + giro * (c.transform.translation - centro);
        c.transform.rotation = giro * c.transform.rotation;
    }
}

/// Os objetos e tudo o que está dentro deles, sempre o pai antes do filho.
/// A câmera fica de fora: a cena só aceita uma.
pub fn copiar(objetos: &Objetos, alvos: &[Entity]) -> Vec<Copiado> {
    // Quem já está dentro de outro escolhido vem junto com ele, uma vez só.
    let mut ramo = selecao::raizes(objetos, alvos);
    let mut copiados = Vec::new();
    let mut i = 0;
    while i < ramo.len() {
        if let Ok((
            _,
            numero,
            nome,
            transform,
            tipo,
            material,
            scripts,
            fisica,
            pai,
            audio,
            prefab,
            logica,
            animacao,
            particulas,
            (no_osso, nav, visual, rede),
        )) = objetos.get(ramo[i])
            && *tipo != Tipo::Camera
        {
            let dentro = objetos
                .iter()
                .filter(|o| o.8.is_some_and(|p| p.numero == numero.0));
            ramo.extend(dentro.map(|o| o.0));
            copiados.push(Copiado {
                numero: numero.0,
                nome: nome.to_string(),
                transform: *transform,
                tipo: tipo.clone(),
                material: material.cloned(),
                scripts: scripts.cloned(),
                fisica: fisica.cloned(),
                pai: pai.map(|p| p.numero),
                audio: audio.cloned(),
                prefab: prefab.cloned(),
                logica: logica.cloned(),
                animacao: animacao.cloned(),
                particulas: particulas.cloned(),
                no_osso: no_osso.cloned(),
                navegacao: nav.cloned(),
                visual: visual.cloned(),
                rede: rede.cloned(),
            });
        }
        i += 1;
    }
    soltar_partes(&mut copiados);
    copiados
}

/// Um pedaço de prefab copiado sem a raiz deixa de ser parte dele.
fn soltar_partes(copiados: &mut [Copiado]) {
    let com_raiz: Vec<bool> = copiados
        .iter()
        .map(|copiado| {
            let Some(ligacao) = &copiado.prefab else {
                return false;
            };
            let mut atual = Some(copiado);
            while let Some(c) = atual {
                if c.prefab
                    .as_ref()
                    .is_some_and(|p| p.parte == 0 && p.arquivo == ligacao.arquivo)
                {
                    return true;
                }
                atual = c.pai.and_then(|n| copiados.iter().find(|o| o.numero == n));
            }
            false
        })
        .collect();
    for (copiado, com_raiz) in copiados.iter_mut().zip(com_raiz) {
        if !com_raiz {
            copiado.prefab = None;
        }
    }
    // Se uma raiz de prefab aninhado foi copiada sem o pai, deixa de ser aninhada.
    let presentes: HashSet<u32> = copiados.iter().map(|c| c.numero).collect();
    for copiado in copiados.iter_mut() {
        if let Some(p) = &mut copiado.prefab
            && p.no_pai.is_some()
            && copiado.pai.is_none_or(|pai| !presentes.contains(&pai))
        {
            p.no_pai = None;
        }
    }
}

/// Os objetos de um arquivo de prefab, prontos para instanciar.
pub fn do_prefab(caminho: &Path) -> Result<Vec<Copiado>, String> {
    let cena = cena::ler_objetos(caminho)?;
    Ok((0..)
        .zip(cena.objetos)
        .map(|(numero, o)| Copiado {
            numero,
            transform: cena::transform_de(&o),
            nome: o.nome,
            tipo: o.tipo,
            material: o.material.map(UsaMaterial),
            scripts: (!o.scripts.is_empty()).then_some(UsaScripts(o.scripts)),
            fisica: o.fisica,
            pai: o.pai,
            audio: o.audio,
            prefab: o.prefab,
            logica: o.logica,
            animacao: o.animacao,
            particulas: o.particulas,
            no_osso: o.no_osso,
            navegacao: o.navegacao,
            visual: o.visual,
            rede: o.rede,
        })
        .collect())
}

impl Copiado {
    /// Onde o primeiro da lista está gravado.
    pub fn posicao(&self) -> Vec3 {
        self.transform.translation
    }
}

/// Esquece o pai que não veio junto na cópia, ao trocar de cena.
pub fn soltar_da_cena(copiados: &mut [Copiado]) {
    let numeros: HashSet<u32> = copiados.iter().map(|c| c.numero).collect();
    for copiado in copiados {
        copiado.pai = copiado.pai.filter(|pai| numeros.contains(pai));
    }
}

fn colar(
    commands: &mut Commands,
    objetos: &Objetos,
    selecionado: &mut Selecionado,
    primeiro: u32,
    copiados: &[Copiado],
    deslocamento: Vec3,
) {
    let existentes: HashSet<u32> = objetos.iter().map(|o| o.1.0).collect();
    let mut numeros = HashMap::new();
    let mut usados = HashSet::new();
    // Os nomes de antes, para as juntas entre os copiados irem para as cópias.
    let mut nomes = HashMap::new();
    for copiado in copiados {
        let nome = nome_livre(objetos, &usados, &copiado.nome);
        usados.insert(nome.clone());
        nomes.insert(copiado.nome.clone(), nome);
    }
    let mut colados = Vec::new();
    let origem: HashSet<u32> = copiados.iter().map(|c| c.numero).collect();
    for (numero, copiado) in (primeiro..).zip(copiados) {
        numeros.insert(copiado.numero, numero);
        let mut transform = copiado.transform;
        transform.translation += deslocamento;
        let nome = nomes[&copiado.nome].clone();
        let mut novo = commands.spawn((
            NaCena(numero),
            Name::new(nome),
            transform,
            copiado.tipo.clone(),
        ));
        // A cópia de um filho fica dentro da cópia do pai.
        let pai = copiado.pai.and_then(|pai| {
            let copia = numeros.get(&pai).copied();
            copia.or_else(|| existentes.contains(&pai).then_some(pai))
        });
        if let Some(pai) = pai {
            novo.insert(Pai::novo(pai));
        }
        if let Some(audio) = &copiado.audio {
            novo.insert(audio.clone());
        }
        if let Some(material) = &copiado.material {
            novo.insert(material.clone());
        }
        if let Some(scripts) = &copiado.scripts {
            novo.insert(scripts.clone());
        }
        if let Some(fisica) = &copiado.fisica {
            let mut fisica = fisica.clone();
            for junta in &mut fisica.juntas {
                if let Some(nome) = junta.com.as_ref().and_then(|c| nomes.get(c)) {
                    junta.com = Some(nome.clone());
                }
            }
            novo.insert(fisica);
        }
        if let Some(prefab) = &copiado.prefab {
            novo.insert(prefab.clone());
        }
        if let Some(animacao) = &copiado.animacao {
            novo.insert(animacao.clone());
        }
        if let Some(no_osso) = &copiado.no_osso {
            novo.insert(no_osso.clone());
        }
        if let Some(rede) = &copiado.rede {
            novo.insert(rede.clone());
        }
        if let Some(nav) = &copiado.navegacao {
            novo.insert(nav.clone());
        }
        if let Some(particulas) = &copiado.particulas {
            novo.insert(particulas.clone());
        }
        if let Some(visual) = &copiado.visual {
            novo.insert(visual.clone());
        }
        if let Some(logica) = &copiado.logica {
            let mut logica = logica.clone();
            for ligacao in &mut logica.eventos {
                if let Some(nome) = nomes.get(&ligacao.alvo) {
                    ligacao.alvo = nome.clone();
                }
            }
            novo.insert(logica);
        }
        // Ficam selecionadas as cópias de fora, sem os filhos que vieram junto.
        if copiado.pai.is_none_or(|pai| !origem.contains(&pai)) {
            colados.push(novo.id());
        }
    }
    // A primeira da lista vira a principal.
    colados.reverse();
    if !colados.is_empty() {
        selecionado.definir(colados);
    }
}

/// O número do pai de cada objeto que está dentro de outro.
fn pais(objetos: &Objetos) -> HashMap<u32, u32> {
    objetos
        .iter()
        .filter_map(|item| Some((item.1.0, item.8?.numero)))
        .collect()
}

/// "Caixa", "Caixa 2", "Caixa 3"...
fn nome_livre(objetos: &Objetos, novos: &HashSet<String>, base: &str) -> String {
    let existe =
        |nome: &str| novos.contains(nome) || objetos.iter().any(|item| item.2.as_str() == nome);
    // Um número no nome do arquivo ("casa2") só sai se o nome já existir.
    if !existe(base) {
        return base.to_string();
    }
    let base = base
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .trim_end();
    if !existe(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|nome| !existe(nome))
        .expect("sempre há um número livre")
}

#[cfg(test)]
mod testes {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn rodar(mundo: &mut World, acao: Acao) -> Option<Entity> {
        mundo
            .run_system_once_with(
                |In(acao): In<Acao>, mut commands: Commands, objetos: Objetos| {
                    let mut selecionado = Selecionado::default();
                    executar(acao, &mut commands, &objetos, &mut selecionado);
                    selecionado.principal()
                },
                acao,
            )
            .unwrap()
    }

    #[test]
    fn criar_duplicar_e_excluir() {
        let mut mundo = World::new();
        let caixa = modelos()[0].1.clone();
        let primeira = rodar(&mut mundo, Acao::Criar("Caixa", caixa.clone())).unwrap();
        let segunda = rodar(&mut mundo, Acao::Criar("Caixa", caixa)).unwrap();
        let copia = rodar(&mut mundo, Acao::Duplicar(vec![segunda])).unwrap();

        let nome = |mundo: &World, e| mundo.get::<Name>(e).unwrap().to_string();
        assert_eq!(nome(&mundo, primeira), "Caixa");
        assert_eq!(nome(&mundo, segunda), "Caixa 2");
        assert_eq!(nome(&mundo, copia), "Caixa 3");

        rodar(&mut mundo, Acao::Excluir(vec![primeira]));
        assert!(mundo.get_entity(primeira).is_err());
    }

    #[test]
    fn a_camera_nao_pode_ser_excluida_nem_duplicada() {
        let mut mundo = World::new();
        let camera = mundo
            .spawn((
                NaCena(0),
                Name::new("Camera"),
                Transform::default(),
                Tipo::Camera,
            ))
            .id();

        assert_eq!(rodar(&mut mundo, Acao::Duplicar(vec![camera])), None);
        rodar(&mut mundo, Acao::Excluir(vec![camera]));
        assert!(mundo.get_entity(camera).is_ok());
    }

    #[test]
    fn filhos_vao_junto_e_a_camera_sobrevive_ao_pai() {
        let mut mundo = World::new();
        let caixa = modelos()[0].1.clone();
        let pai = rodar(&mut mundo, Acao::Criar("Caixa", caixa.clone())).unwrap();
        let filho = rodar(&mut mundo, Acao::Criar("Caixa", caixa)).unwrap();
        let camera = mundo
            .spawn((
                NaCena(9),
                Name::new("Camera"),
                Transform::default(),
                Tipo::Camera,
            ))
            .id();
        rodar(&mut mundo, Acao::Mover(vec![filho], Some(pai)));
        rodar(&mut mundo, Acao::Mover(vec![camera], Some(filho)));
        // Um ciclo é recusado.
        rodar(&mut mundo, Acao::Mover(vec![pai], Some(filho)));
        assert!(mundo.get::<Pai>(pai).is_none());

        let copia = rodar(&mut mundo, Acao::Duplicar(vec![pai])).unwrap();
        let numero = mundo.get::<NaCena>(copia).unwrap().0;
        let mut consulta = mundo.query::<&Pai>();
        let dentro_da_copia = consulta.iter(&mundo).filter(|p| p.numero == numero);
        assert_eq!(dentro_da_copia.count(), 1);

        rodar(&mut mundo, Acao::Excluir(vec![pai]));
        assert!(mundo.get_entity(filho).is_err());
        assert!(mundo.get_entity(camera).is_ok());
        assert!(mundo.get::<Pai>(camera).is_none());
    }

    #[test]
    fn marca_so_o_que_difere_do_arquivo() {
        let objeto = |nome: &str, pai| Objeto {
            nome: nome.into(),
            pai,
            material: None,
            scripts: Vec::new(),
            script: None,
            papel: None,
            posicao: (0.0, 0.0, 0.0),
            rotacao: (0.0, 0.0, 0.0),
            escala: (1.0, 1.0, 1.0),
            tipo: Tipo::Camera,
            fisica: None,
            audio: None,
            animacao: None,
            particulas: None,
            no_osso: None,
            navegacao: None,
            rede: None,
            visual: None,
            prefab: None,
            logica: None,
        };
        let salvo = Cena {
            objetos: vec![objeto("a", None), objeto("b", None), objeto("c", Some(1))],
        };
        // "a" foi excluído: "b" e "c" seguem iguais, mesmo mudando de posição.
        let mut retrato = Instantaneo(vec![(1, objeto("b", None)), (2, objeto("c", Some(1)))]);
        assert!(alterados(&retrato, Some(&salvo)).is_empty());
        retrato.0[1].1.posicao.0 = 1.0;
        assert_eq!(alterados(&retrato, Some(&salvo)), HashSet::from([2]));
    }

    #[test]
    fn recortar_e_colar_traz_o_objeto_com_o_que_estava_dentro() {
        let mut mundo = World::new();
        let caixa = modelos()[0].1.clone();
        let pai = rodar(&mut mundo, Acao::Criar("Caixa", caixa.clone())).unwrap();
        let filho = rodar(&mut mundo, Acao::Criar("Caixa", caixa)).unwrap();
        rodar(&mut mundo, Acao::Mover(vec![filho], Some(pai)));
        let copiados = mundo
            .run_system_once_with(
                |In(alvo): In<Entity>, objetos: Objetos| copiar(&objetos, &[alvo]),
                pai,
            )
            .unwrap();
        rodar(&mut mundo, Acao::Excluir(vec![pai]));

        let colado = rodar(&mut mundo, Acao::Colar(copiados)).unwrap();
        assert_eq!(mundo.get::<Name>(colado).unwrap().as_str(), "Caixa");
        let numero = mundo.get::<NaCena>(colado).unwrap().0;
        let mut consulta = mundo.query::<&Pai>();
        let pais: Vec<u32> = consulta.iter(&mundo).map(|p| p.numero).collect();
        assert_eq!(pais, [numero]);
    }

    #[test]
    fn pai_e_filho_escolhidos_juntos_valem_uma_vez_so() {
        let mut mundo = World::new();
        let caixa = modelos()[0].1.clone();
        let pai = rodar(&mut mundo, Acao::Criar("Caixa", caixa.clone())).unwrap();
        let filho = rodar(&mut mundo, Acao::Criar("Caixa", caixa.clone())).unwrap();
        let solta = rodar(&mut mundo, Acao::Criar("Caixa", caixa)).unwrap();
        rodar(&mut mundo, Acao::Mover(vec![filho], Some(pai)));
        let total = |mundo: &mut World| mundo.query::<&NaCena>().iter(mundo).count();

        rodar(&mut mundo, Acao::Duplicar(vec![filho, pai, solta]));
        assert_eq!(total(&mut mundo), 6);
        assert_eq!(mundo.query::<&Pai>().iter(&mundo).count(), 2);

        rodar(&mut mundo, Acao::Excluir(vec![pai, filho, solta]));
        assert_eq!(total(&mut mundo), 3);
    }

    #[test]
    fn menu_criar_cobre_todos_os_modelos() {
        let mut cobertos: HashSet<&str> = HashSet::new();
        cobertos.insert("Vazio");
        for lista in [
            OBJETOS_2D,
            OBJETOS_3D,
            LUZES,
            MUNDO,
            UI_CONTAINERS,
            UI_BASICOS,
            UI_CONTROLES,
        ] {
            for &(chave, _) in lista {
                assert!(cobertos.insert(chave), "modelo duplicado no menu: {chave}");
            }
        }
        for (nome, _) in modelos() {
            assert!(cobertos.contains(nome), "modelo fora do menu criar: {nome}");
        }
        assert_eq!(cobertos.len(), modelos().len());
    }
}
