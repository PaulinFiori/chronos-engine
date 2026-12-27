//! Painel Animador: as animações de um objeto como caixas e as transições como
//! setas, com misturas por valor e camadas por osso.

use std::f32::consts::FRAC_PI_6;

use bevy::prelude::Entity;
use bevy_egui::egui::{self, Color32, Pos2, Rect, Stroke, Vec2, pos2, vec2};

use super::tema;
use crate::animacao::{
    Animacao, CamadaDeOsso, Condicao, DA_ENGINE, DoModelo, MAXIMO_DE_CAMADAS, Mistura, Operador,
    Transicao,
};

const CAIXA: Vec2 = vec2(132.0, 34.0);
/// Nomes internos das caixas que não são animações.
const QUALQUER: &str = "*qualquer";
const NENHUMA: &str = "*nenhuma";

#[derive(Default, Clone, PartialEq)]
enum Escolha {
    #[default]
    Nada,
    Estado(String),
    Transicao(usize),
}

#[derive(Default)]
pub struct Animador {
    objeto: Option<Entity>,
    /// `None` é a base.
    camada: Option<usize>,
    escolha: Escolha,
    /// Quanto se arrastou o fundo para ver o resto.
    deslocamento: Vec2,
}

/// O que o painel precisa saber do objeto selecionado.
pub struct Contexto<'a> {
    pub entidade: Entity,
    pub nome: &'a str,
    pub modelo: &'a [DoModelo],
    pub ossos: &'a [String],
    /// (nome, como se lê).
    pub parametros: &'a [(String, String)],
}

/// Os valores que as condições e misturas podem olhar.
pub fn parametros(acoes: &[String], variaveis: &[String]) -> Vec<(String, String)> {
    let mut lista: Vec<(String, String)> = DA_ENGINE
        .iter()
        .map(|(n, r)| (n.to_string(), r.to_string()))
        .collect();
    for acao in acoes {
        lista.push((format!("acao:{acao}"), format!("Segurando {acao} (0 a 1)")));
        lista.push((format!("apertou:{acao}"), format!("Apertou {acao}")));
    }
    lista.extend(
        variaveis
            .iter()
            .map(|v| (v.clone(), format!("Variável {v}"))),
    );
    lista
}

impl Animador {
    /// Devolve o componente como deve ficar, se algo mudou.
    pub fn desenhar(
        &mut self,
        ui: &mut egui::Ui,
        contexto: &Contexto,
        atual: Option<&Animacao>,
    ) -> Option<Animacao> {
        let mut animacao = atual.cloned().unwrap_or_default();
        let antes = animacao.clone();
        if self.objeto != Some(contexto.entidade) {
            *self = Self {
                objeto: Some(contexto.entidade),
                ..Default::default()
            };
            self.da_captura();
        }
        if animacao.estados(contexto.modelo).is_empty() {
            ui.weak("Este objeto ainda não tem animações.");
            ui.weak("Adicione o componente Animação no Inspetor, ou use um modelo que as tenha.");
            return None;
        }
        if self.camada.is_some_and(|c| c >= animacao.camadas.len()) {
            self.camada = None;
        }
        self.barra(ui, contexto, &mut animacao);
        let area = ui.available_rect_before_wrap();
        let largura = (area.width() * 0.42).clamp(220.0, 320.0);
        let meio = area.right() - largura;
        let esquerda = Rect::from_min_max(area.min, pos2(meio - 6.0, area.bottom()));
        let direita = Rect::from_min_max(pos2(meio, area.top()), area.max);
        ui.allocate_rect(area, egui::Sense::hover());
        let mut tela = ui.new_child(egui::UiBuilder::new().max_rect(esquerda));
        tela.set_clip_rect(esquerda.intersect(ui.clip_rect()));
        self.quadro(&mut tela, esquerda, contexto, &mut animacao);
        let mut lado = ui.new_child(egui::UiBuilder::new().max_rect(direita));
        lado.set_clip_rect(direita.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt("animador_lado")
            .auto_shrink(false)
            .show(&mut lado, |ui| {
                self.propriedades(ui, contexto, &mut animacao);
            });
        (animacao != antes).then_some(animacao)
    }

    /// `CHRONOS_ANIMADOR=1:0` abre a camada 1 (0 é a base) com a transição 0
    /// escolhida; com um nome depois dos dois pontos, escolhe a caixa.
    fn da_captura(&mut self) {
        let Ok(pedido) = std::env::var("CHRONOS_ANIMADOR") else {
            return;
        };
        let (camada, escolha) = pedido.split_once(':').unwrap_or((&pedido, ""));
        self.camada = camada.parse::<usize>().ok().and_then(|c| c.checked_sub(1));
        self.escolha = match escolha.parse() {
            Ok(i) => Escolha::Transicao(i),
            Err(_) if !escolha.is_empty() => Escolha::Estado(escolha.to_string()),
            Err(_) => Escolha::Nada,
        };
    }

    /// Base e camadas, e o que se cria.
    fn barra(&mut self, ui: &mut egui::Ui, contexto: &Contexto, animacao: &mut Animacao) {
        ui.horizontal_wrapped(|ui| {
            ui.label(tema::titulo(contexto.nome));
            if ui.selectable_label(self.camada.is_none(), "Base").clicked() {
                self.camada = None;
                self.escolha = Escolha::Nada;
            }
            for (i, camada) in animacao.camadas.iter().enumerate() {
                let marcada = self.camada == Some(i);
                if ui.selectable_label(marcada, &camada.nome).clicked() {
                    self.camada = Some(i);
                    self.escolha = Escolha::Nada;
                }
            }
            let cabe = animacao.camadas.len() < MAXIMO_DE_CAMADAS && !contexto.ossos.is_empty();
            if ui
                .add_enabled(cabe, egui::Button::new("+ Camada"))
                .on_hover_text("Toca por cima, só a partir de um osso (atacar andando)")
                .on_disabled_hover_text("Precisa de um modelo com ossos (até 5 camadas)")
                .clicked()
            {
                let nome = (1..)
                    .map(|n| format!("camada {n}"))
                    .find(|n| animacao.camadas.iter().all(|c| c.nome != *n))
                    .unwrap_or_default();
                animacao.camadas.push(CamadaDeOsso {
                    nome,
                    osso: contexto.ossos[0].clone(),
                    ..Default::default()
                });
                self.camada = Some(animacao.camadas.len() - 1);
                self.escolha = Escolha::Nada;
            }
            if ui
                .button("+ Mistura")
                .on_hover_text("Várias animações escolhidas por um valor (andar e correr)")
                .clicked()
            {
                let nome = animacao.nome_livre(contexto.modelo, "mistura");
                let primeira = animacao.lista(contexto.modelo)[0].nome.clone();
                let mistura = Mistura {
                    parametro: "velocidade".into(),
                    pontos: vec![(0.0, primeira)],
                };
                animacao.misturas.insert(nome.clone(), mistura);
                self.escolha = Escolha::Estado(nome);
            }
        });
        ui.add_space(4.0);
    }

    fn transicoes<'a>(&self, animacao: &'a mut Animacao) -> &'a mut Vec<Transicao> {
        match self.camada {
            Some(c) => &mut animacao.camadas[c].transicoes,
            None => &mut animacao.transicoes,
        }
    }

    /// As caixas e setas.
    fn quadro(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        contexto: &Contexto,
        animacao: &mut Animacao,
    ) {
        let paleta = tema::paleta();
        ui.painter().rect_filled(area, 6.0, paleta.campo);
        let fundo = ui.interact(area, ui.id().with("fundo"), egui::Sense::click_and_drag());
        if fundo.dragged() {
            self.deslocamento = (self.deslocamento + fundo.drag_delta()).min(Vec2::ZERO);
        }
        let origem_do_quadro = area.min + self.deslocamento;

        let mut caixas = vec![QUALQUER.to_string()];
        if self.camada.is_some() {
            caixas.push(NENHUMA.to_string());
        }
        let especiais = caixas.len();
        caixas.extend(animacao.estados(contexto.modelo));
        let colunas = ((area.width() / (CAIXA.x + 36.0)).floor() as usize).max(1);
        let lugar = |animacao: &Animacao, i: usize, nome: &str| -> Rect {
            let guardado = animacao.posicoes.get(nome).map(|&(x, y)| vec2(x, y));
            let padrao = || {
                if i < especiais {
                    vec2(12.0 + i as f32 * (CAIXA.x + 36.0), 12.0)
                } else {
                    let j = i - especiais;
                    // Alterna a altura, para as setas não se esconderem.
                    let desce = if j % 2 == 1 { 26.0 } else { 0.0 };
                    vec2(
                        12.0 + (j % colunas) as f32 * (CAIXA.x + 36.0),
                        82.0 + (j / colunas) as f32 * 92.0 + desce,
                    )
                }
            };
            Rect::from_min_size(origem_do_quadro + guardado.unwrap_or_else(padrao), CAIXA)
        };
        let lugares: Vec<Rect> = caixas
            .iter()
            .enumerate()
            .map(|(i, n)| lugar(animacao, i, n))
            .collect();
        let centro = |nome: &str| {
            caixas
                .iter()
                .position(|c| c == nome)
                .map(|i| lugares[i].center())
        };

        // Setas primeiro, por baixo das caixas.
        let clique = fundo
            .clicked()
            .then(|| fundo.interact_pointer_pos())
            .flatten();
        let mut acertou = false;
        let pintor = ui.painter().clone();
        for (i, t) in self.transicoes(animacao).iter().enumerate() {
            let de = if t.de.is_empty() { QUALQUER } else { &t.de };
            let para = if t.para.is_empty() { NENHUMA } else { &t.para };
            let (Some(a), Some(b)) = (centro(de), centro(para)) else {
                continue;
            };
            let direcao = (b - a).normalized();
            // Ida e volta não ficam uma em cima da outra.
            let lado = direcao.rot90() * 6.0;
            let (a, b) = (a + lado, b + lado);
            if let Some(p) = clique
                && distancia(p, a, b) < 6.0
            {
                self.escolha = Escolha::Transicao(i);
                acertou = true;
            }
            let cor = if self.escolha == Escolha::Transicao(i) {
                paleta.destaque
            } else {
                paleta.fraco
            };
            let risco = Stroke::new(1.5, cor);
            pintor.line_segment([a, b], risco);
            let ponta = a + (b - a) * 0.55;
            for angulo in [FRAC_PI_6, -FRAC_PI_6] {
                let asa = bevy_egui::egui::emath::Rot2::from_angle(angulo) * direcao;
                pintor.line_segment([ponta, ponta - asa * 10.0], risco);
            }
        }
        if fundo.clicked() && !acertou {
            self.escolha = Escolha::Nada;
        }

        let mut criar = None;
        for (i, nome) in caixas.iter().enumerate() {
            let caixa = lugares[i];
            let id = ui.id().with(("caixa", nome));
            let resposta = ui.interact(caixa, id, egui::Sense::click_and_drag());
            if resposta.dragged() {
                let novo = (caixa.min + resposta.drag_delta() - origem_do_quadro).max(Vec2::ZERO);
                animacao.posicoes.insert(nome.clone(), (novo.x, novo.y));
            }
            if resposta.clicked() && i >= especiais {
                self.escolha = Escolha::Estado(nome.clone());
            }
            let origem = if nome == QUALQUER { "" } else { nome };
            if nome != NENHUMA {
                resposta.context_menu(|ui| {
                    ui.label(tema::titulo("Transição para"));
                    for (j, destino) in caixas.iter().enumerate() {
                        if destino == nome || destino == QUALQUER {
                            continue;
                        }
                        let (texto, para) = if j < especiais {
                            ("Nenhuma", String::new())
                        } else {
                            (destino.as_str(), destino.clone())
                        };
                        if ui.button(texto).clicked() {
                            criar = Some((origem.to_string(), para));
                            ui.close();
                        }
                    }
                });
            }
            let inicial = self.camada.is_none() && animacao.inicial.as_deref() == Some(nome);
            let escolhida = matches!(&self.escolha, Escolha::Estado(e) if e == nome);
            let preenchimento = if inicial {
                paleta.destaque
            } else if resposta.hovered() {
                paleta.botao_sobre
            } else {
                paleta.botao
            };
            let borda = if escolhida {
                Stroke::new(2.0, paleta.forte)
            } else {
                Stroke::new(1.0, paleta.borda)
            };
            let pintor = ui.painter();
            pintor.rect(caixa, 6.0, preenchimento, borda, egui::StrokeKind::Inside);
            let texto = match nome.as_str() {
                QUALQUER => "Qualquer uma".to_string(),
                NENHUMA => "Nenhuma (desliga)".to_string(),
                n if animacao.misturas.contains_key(n) => format!("{n} (mistura)"),
                n => n.to_string(),
            };
            let cor = if inicial {
                Color32::WHITE
            } else {
                paleta.texto
            };
            pintor
                .with_clip_rect(caixa.intersect(pintor.clip_rect()))
                .text(
                    caixa.center(),
                    egui::Align2::CENTER_CENTER,
                    texto,
                    egui::FontId::proportional(13.0),
                    cor,
                );
        }
        if let Some((de, para)) = criar {
            self.criar(animacao, de, para);
        }
        ui.painter().text(
            area.left_bottom() + vec2(8.0, -8.0),
            egui::Align2::LEFT_BOTTOM,
            "Botão direito: criar transição. Arraste.",
            egui::FontId::proportional(11.0),
            paleta.fraco,
        );
    }

    fn criar(&mut self, animacao: &mut Animacao, de: String, para: String) {
        let lista = self.transicoes(animacao);
        lista.push(Transicao {
            de,
            para,
            // Sem condição nenhuma, não trocaria nunca.
            condicoes: vec![Condicao {
                parametro: "velocidade".into(),
                operador: Operador::Maior,
                valor: 0.1,
            }],
            ..Default::default()
        });
        self.escolha = Escolha::Transicao(lista.len() - 1);
    }

    fn propriedades(&mut self, ui: &mut egui::Ui, contexto: &Contexto, animacao: &mut Animacao) {
        if let Some(c) = self.camada {
            let mut remover = false;
            tema::cartao().show(ui, |ui| {
                ui.label(tema::titulo("Camada"));
                let camada = &mut animacao.camadas[c];
                ui.horizontal(|ui| {
                    ui.label("Nome");
                    ui.add(egui::TextEdit::singleline(&mut camada.nome).desired_width(120.0));
                });
                ui.horizontal(|ui| {
                    ui.label("A partir do osso");
                    egui::ComboBox::from_id_salt("osso_da_camada")
                        .selected_text(&camada.osso)
                        .show_ui(ui, |ui| {
                            for osso in contexto.ossos {
                                ui.selectable_value(&mut camada.osso, osso.clone(), osso);
                            }
                        });
                });
                ui.add(egui::Slider::new(&mut camada.peso, 0.0..=1.0).text("peso"));
                remover = ui.button("Remover a camada").clicked();
            });
            if remover {
                animacao.camadas.remove(c);
                self.camada = None;
                self.escolha = Escolha::Nada;
                return;
            }
        }
        match self.escolha.clone() {
            Escolha::Estado(nome) => self.estado(ui, contexto, animacao, &nome),
            Escolha::Transicao(i) => self.transicao(ui, contexto, animacao, i),
            Escolha::Nada => {}
        }
        ui.add_space(6.0);
        ui.label(tema::titulo("Transições"));
        let lista = self.transicoes(animacao);
        if lista.is_empty() {
            ui.weak("Nenhuma: só os scripts e os eventos trocam.");
        }
        for (i, t) in lista.iter().enumerate() {
            let de = if t.de.is_empty() { "Qualquer" } else { &t.de };
            let para = if t.para.is_empty() {
                "Nenhuma"
            } else {
                &t.para
            };
            let texto = format!("{de} » {para}");
            if ui
                .selectable_label(self.escolha == Escolha::Transicao(i), texto)
                .clicked()
            {
                self.escolha = Escolha::Transicao(i);
            }
        }
    }

    /// A caixa escolhida: a mistura, se for uma.
    fn estado(
        &mut self,
        ui: &mut egui::Ui,
        contexto: &Contexto,
        animacao: &mut Animacao,
        nome: &str,
    ) {
        if !animacao.estados(contexto.modelo).iter().any(|n| n == nome) {
            self.escolha = Escolha::Nada;
            return;
        }
        let animacoes: Vec<String> = animacao
            .lista(contexto.modelo)
            .into_iter()
            .map(|c| c.nome)
            .collect();
        let estados = animacao.estados(contexto.modelo);
        let mut novo_nome = nome.to_string();
        let mut criar = None;
        let mut remover = false;
        tema::cartao().show(ui, |ui| {
            ui.label(tema::titulo(nome));
            if self.camada.is_none() {
                let mut inicial = animacao.inicial.as_deref() == Some(nome);
                if ui.checkbox(&mut inicial, "Inicial").changed() {
                    animacao.inicial = inicial.then(|| nome.to_string());
                }
            }
            egui::ComboBox::from_id_salt("transicao_daqui")
                .selected_text("+ Transição daqui")
                .show_ui(ui, |ui| {
                    for destino in estados.iter().filter(|d| *d != nome) {
                        if ui.selectable_label(false, destino).clicked() {
                            criar = Some(destino.clone());
                        }
                    }
                    if self.camada.is_some() && ui.selectable_label(false, "Nenhuma").clicked() {
                        criar = Some(String::new());
                    }
                });
            let Some(mistura) = animacao.misturas.get_mut(nome) else {
                return;
            };
            ui.horizontal(|ui| {
                ui.label("Nome");
                ui.add(egui::TextEdit::singleline(&mut novo_nome).desired_width(120.0));
            });
            ui.horizontal(|ui| {
                ui.label("Pelo valor");
                escolher_parametro(ui, "parametro_da_mistura", &mut mistura.parametro, contexto);
            });
            let mut fora = None;
            for (i, (valor, clipe)) in mistura.pontos.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(valor).speed(0.05))
                        .on_hover_text("Valor em que esta animação vale sozinha");
                    egui::ComboBox::from_id_salt(("ponto", i))
                        .selected_text(clipe.as_str())
                        .show_ui(ui, |ui| {
                            for a in &animacoes {
                                ui.selectable_value(clipe, a.clone(), a);
                            }
                        });
                    if ui.small_button("✖").clicked() {
                        fora = Some(i);
                    }
                });
            }
            if let Some(i) = fora {
                mistura.pontos.remove(i);
            }
            if ui.button("+ Ponto").clicked()
                && let Some(primeira) = animacoes.first()
            {
                let valor = mistura.pontos.last().map_or(0.0, |p| p.0 + 1.0);
                mistura.pontos.push((valor, primeira.clone()));
            }
            remover = ui.button("Remover a mistura").clicked();
        });
        if let Some(para) = criar {
            self.criar(animacao, nome.to_string(), para);
        }
        if remover {
            animacao.misturas.remove(nome);
            animacao.posicoes.remove(nome);
            self.escolha = Escolha::Nada;
            return;
        }
        let novo_nome = novo_nome.trim();
        if novo_nome != nome && !novo_nome.is_empty() && !estados.iter().any(|n| n == novo_nome) {
            animacao.renomear(nome, novo_nome);
            self.escolha = Escolha::Estado(novo_nome.to_string());
        }
    }

    fn transicao(
        &mut self,
        ui: &mut egui::Ui,
        contexto: &Contexto,
        animacao: &mut Animacao,
        indice: usize,
    ) {
        let estados = animacao.estados(contexto.modelo);
        let padrao = animacao.transicao;
        let camada = self.camada.is_some();
        let Some(t) = self.transicoes(animacao).get_mut(indice) else {
            self.escolha = Escolha::Nada;
            return;
        };
        let mut remover = false;
        tema::cartao().show(ui, |ui| {
            ui.label(tema::titulo("Transição"));
            let ponta = |ui: &mut egui::Ui, rotulo: &str, valor: &mut String, vazio: &str| {
                ui.horizontal(|ui| {
                    ui.label(rotulo);
                    let texto = if valor.is_empty() {
                        vazio.to_string()
                    } else {
                        valor.clone()
                    };
                    egui::ComboBox::from_id_salt(("ponta", rotulo))
                        .selected_text(texto)
                        .show_ui(ui, |ui| {
                            if !vazio.is_empty() {
                                ui.selectable_value(valor, String::new(), vazio);
                            }
                            for e in &estados {
                                ui.selectable_value(valor, e.clone(), e);
                            }
                        });
                });
            };
            ponta(ui, "De", &mut t.de, "Qualquer uma");
            let vazio = if camada { "Nenhuma" } else { "" };
            ponta(ui, "Para", &mut t.para, vazio);
            ui.label("Quando todas valem:");
            let mut fora = None;
            for (i, c) in t.condicoes.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        escolher_parametro(ui, "parametro", &mut c.parametro, contexto);
                        egui::ComboBox::from_id_salt("operador")
                            .width(44.0)
                            .selected_text(c.operador.sinal())
                            .show_ui(ui, |ui| {
                                for o in Operador::TODOS {
                                    ui.selectable_value(&mut c.operador, o, o.sinal());
                                }
                            });
                        ui.add(egui::DragValue::new(&mut c.valor).speed(0.05));
                        if ui.small_button("✖").clicked() {
                            fora = Some(i);
                        }
                    });
                });
            }
            if let Some(i) = fora {
                t.condicoes.remove(i);
            }
            if ui.button("+ Condição").clicked() {
                t.condicoes.push(Condicao {
                    parametro: "velocidade".into(),
                    ..Default::default()
                });
            }
            ui.checkbox(&mut t.ao_terminar, "Só quando a de origem terminar")
                .on_hover_text("Para animações que não repetem");
            if t.condicoes.is_empty() && !t.ao_terminar {
                ui.colored_label(tema::paleta().parado, "Sem condição, não troca nunca.");
            }
            ui.horizontal(|ui| {
                let mut propria = t.duracao.is_some();
                if ui.checkbox(&mut propria, "Mistura (s)").changed() {
                    t.duracao = propria.then_some(padrao);
                }
                if let Some(d) = &mut t.duracao {
                    ui.add(egui::DragValue::new(d).speed(0.01).range(0.0..=5.0));
                }
            });
            remover = ui.button("Remover a transição").clicked();
        });
        if remover {
            self.transicoes(animacao).remove(indice);
            self.escolha = Escolha::Nada;
        }
    }
}

fn escolher_parametro(ui: &mut egui::Ui, id: &str, valor: &mut String, contexto: &Contexto) {
    let rotulo = contexto
        .parametros
        .iter()
        .find(|(n, _)| n == valor)
        .map_or(valor.as_str(), |p| &p.1);
    egui::ComboBox::from_id_salt(id)
        .selected_text(rotulo.to_string())
        .show_ui(ui, |ui| {
            for (nome, rotulo) in contexto.parametros {
                ui.selectable_value(valor, nome.clone(), rotulo);
            }
        });
}

/// Do ponto ao trecho entre `a` e `b`.
fn distancia(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    (a + ab * t - p).length()
}
