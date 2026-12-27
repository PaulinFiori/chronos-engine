//! Seções de aparência: céu, luz ambiente, neblina, pós-processamento e
//! sombras na câmera; sombra nas luzes.

use bevy_egui::egui;

use super::{
    inspetor::{escolher, secao},
    tema,
};
use crate::{
    cena::Tipo,
    luz::{Luz, PedidoDeLuz},
    projeto::{Item, Projeto},
    visual::{
        Ambiente, Ceu, Desfoque, Fundo, Neblina, Pos, Qualidade, QuedaDaNeblina, Sombra,
        Suavizacao, Tom, Visual,
    },
};

/// O nome antes do controle, para não ser cortado num painel estreito.
pub(super) fn barra(
    ui: &mut egui::Ui,
    rotulo: &str,
    valor: &mut f32,
    faixa: std::ops::RangeInclusive<f32>,
) {
    ui.horizontal(|ui| {
        ui.label(rotulo);
        ui.add(egui::Slider::new(valor, faixa));
    });
}

pub(super) fn cor(ui: &mut egui::Ui, rotulo: &str, valor: &mut (u8, u8, u8)) {
    ui.horizontal(|ui| {
        ui.label(rotulo);
        let mut rgb = [valor.0, valor.1, valor.2];
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            *valor = (rgb[0], rgb[1], rgb[2]);
        }
    });
}

/// Uma seção com a caixa que liga e desliga aquela parte.
fn parte<T: Default>(
    ui: &mut egui::Ui,
    titulo: &str,
    valor: &mut Option<T>,
    conteudo: impl FnOnce(&mut egui::Ui, &mut T),
) {
    secao(ui, titulo, |ui| {
        let mut ligado = valor.is_some();
        if ui.checkbox(&mut ligado, "Ajustar").changed() {
            *valor = ligado.then(T::default);
        }
        if let Some(valor) = valor {
            conteudo(ui, valor);
        }
    });
}

/// Devolve o `visual` novo se algo mudou.
pub fn desenhar(
    ui: &mut egui::Ui,
    tipo: &Tipo,
    atual: Option<&Visual>,
    projeto: &Projeto,
) -> Option<Visual> {
    let mut visual = atual.cloned().unwrap_or_default();
    match tipo {
        Tipo::Camera => {
            secao(ui, "Projeção", |ui| {
                let mut e_orto = visual.ortografica.is_some();
                let antes = e_orto;
                ui.horizontal(|ui| {
                    ui.label("Tipo");
                    tema::segmentos(
                        ui,
                        &mut e_orto,
                        &[(false, "Perspectiva (3D)"), (true, "Ortográfica (2D)")],
                        tema::paleta().destaque,
                    );
                });
                if e_orto != antes {
                    visual.ortografica = e_orto.then_some(10.0);
                }
                if let Some(altura) = &mut visual.ortografica {
                    ui.horizontal(|ui| {
                        ui.label("Altura da vista");
                        ui.add(
                            egui::DragValue::new(altura)
                                .speed(0.1)
                                .range(0.5..=200.0)
                                .suffix(" u"),
                        );
                    });
                }
            });
            parte(ui, "Céu", &mut visual.ceu, |ui, c| ceu(ui, c, projeto));
            parte(ui, "Luz ambiente", &mut visual.ambiente, ambiente);
            parte(ui, "Neblina", &mut visual.neblina, neblina);
            parte(ui, "Pós-processamento", &mut visual.pos, pos);
            parte(
                ui,
                "Qualidade das sombras",
                &mut visual.qualidade,
                qualidade,
            );
        }
        Tipo::Sol { .. } | Tipo::LuzPontual { .. } | Tipo::Holofote { .. } => {
            secao(ui, "Sombra", |ui| {
                sombra(ui, &mut visual.sombra, matches!(tipo, Tipo::Sol { .. }));
            });
        }
        _ => return None,
    }
    (visual != atual.cloned().unwrap_or_default()).then_some(visual)
}

/// Calcular a luz indireta dos objetos parados.
pub fn luz_assada(ui: &mut egui::Ui, luz: &mut Luz) {
    secao(ui, "Luz pré-calculada", |ui| {
        ui.weak(
            "A luz do céu e a rebatida ficam gravadas nos objetos parados. \
             O Sol e as lâmpadas continuam em tempo real.",
        );
        if let Some(andamento) = luz.andamento() {
            ui.add(egui::ProgressBar::new(andamento).show_percentage());
            ui.ctx().request_repaint();
            return;
        }
        let q = &mut luz.qualidade;
        ui.add(
            egui::Slider::new(&mut q.pontos_por_metro, 0.25..=32.0)
                .logarithmic(true)
                .text("Pontos por metro"),
        );
        ui.add(
            egui::Slider::new(&mut q.amostras, 1..=1024)
                .logarithmic(true)
                .text("Raios por ponto"),
        );
        ui.add(egui::Slider::new(&mut q.rebotes, 0..=6).text("Rebotes"));
        ui.horizontal(|ui| {
            if ui.button("Calcular").clicked() {
                luz.pedido = Some(PedidoDeLuz::Calcular);
            }
            if luz.tem_atlas() && ui.button("Apagar").clicked() {
                luz.pedido = Some(PedidoDeLuz::Apagar);
            }
        });
        if luz.velhos > 0 {
            ui.label(format!(
                "{} objeto(s) mudaram desde o cálculo: calcule de novo.",
                luz.velhos
            ));
        }
    });
}

/// Sem ajuste, a luz faz sombra com os valores padrão.
pub fn sombra(ui: &mut egui::Ui, atual: &mut Option<Sombra>, do_sol: bool) {
    let mut s = atual.clone().unwrap_or_default();
    let antes = s.clone();
    ui.checkbox(&mut s.ligada, "Faz sombra");
    if s.ligada {
        if do_sol {
            barra(ui, "Alcance (m)", &mut s.distancia, 5.0..=1000.0);
        }
        barra(ui, "Viés", &mut s.vies, 0.0..=5.0);
    }
    if s != antes {
        *atual = (s != Sombra::default()).then_some(s);
    }
}

fn ceu(ui: &mut egui::Ui, c: &mut Ceu, projeto: &Projeto) {
    let nome = match c.fundo {
        Fundo::Cor(_) => "Uma cor",
        Fundo::Degrade { .. } => "Degradê",
        Fundo::Imagem(_) => "Panorama",
    };
    egui::ComboBox::from_id_salt("fundo_do_ceu")
        .selected_text(nome)
        .show_ui(ui, |ui| {
            let opcoes = [
                ("Uma cor", Fundo::Cor((120, 170, 230))),
                ("Degradê", Fundo::default()),
                ("Panorama", Fundo::Imagem(String::new())),
            ];
            for (rotulo, novo) in opcoes {
                if ui.selectable_label(rotulo == nome, rotulo).clicked() && rotulo != nome {
                    c.fundo = novo;
                }
            }
        });
    match &mut c.fundo {
        Fundo::Cor(valor) => cor(ui, "Cor", valor),
        Fundo::Degrade {
            alto,
            horizonte,
            chao,
        } => {
            cor(ui, "Alto", alto);
            cor(ui, "Horizonte", horizonte);
            cor(ui, "Chão", chao);
        }
        Fundo::Imagem(arquivo) => {
            let atual = (!arquivo.is_empty()).then(|| arquivo.clone());
            let opcoes = projeto.todos(Item::Imagem);
            if let Some(novo) = escolher(ui, "panorama", atual, opcoes, false) {
                *arquivo = novo.unwrap_or_default();
            }
            ui.weak("360°, com o dobro da largura da altura (.png ou .hdr).");
        }
    }
    barra(ui, "Brilho", &mut c.brilho, 0.0..=3.0);
    if matches!(c.fundo, Fundo::Imagem(_)) {
        barra(ui, "Giro", &mut c.giro, -180.0..=180.0);
    }
    barra(ui, "Ilumina os objetos", &mut c.luz, 0.0..=3.0);
}

fn ambiente(ui: &mut egui::Ui, a: &mut Ambiente) {
    cor(ui, "Cor", &mut a.cor);
    barra(ui, "Intensidade", &mut a.intensidade, 0.0..=10.0);
}

fn neblina(ui: &mut egui::Ui, n: &mut Neblina) {
    cor(ui, "Cor", &mut n.cor);
    let mut linear = matches!(n.queda, QuedaDaNeblina::Linear { .. });
    let antes = linear;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut linear, true, "Por distância");
        ui.selectable_value(&mut linear, false, "Por densidade");
    });
    if linear != antes {
        n.queda = if linear {
            QuedaDaNeblina::default()
        } else {
            QuedaDaNeblina::Densidade(0.03)
        };
    }
    match &mut n.queda {
        QuedaDaNeblina::Linear { inicio, fim } => {
            barra(ui, "Começa (m)", inicio, 0.0..=500.0);
            barra(ui, "Cobre tudo (m)", fim, 1.0..=1000.0);
            *fim = fim.max(*inicio);
        }
        QuedaDaNeblina::Densidade(d) => barra(ui, "Densidade", d, 0.0..=0.5),
    }
    let mut brilho = n.cor_do_sol.is_some();
    if ui.checkbox(&mut brilho, "Brilho do sol").changed() {
        n.cor_do_sol = brilho.then_some((255, 220, 170));
    }
    if let Some(valor) = &mut n.cor_do_sol {
        cor(ui, "Cor do brilho", valor);
    }
    ui.weak("O céu não recebe neblina: combine a cor dela com o horizonte.");
}

fn pos(ui: &mut egui::Ui, p: &mut Pos) {
    egui::ComboBox::from_label("Tons")
        .selected_text(p.tom.nome())
        .show_ui(ui, |ui| {
            for tom in Tom::TODOS {
                ui.selectable_value(&mut p.tom, tom, tom.nome());
            }
        });
    barra(ui, "Exposição", &mut p.exposicao, -4.0..=4.0);
    barra(ui, "Saturação", &mut p.saturacao, 0.0..=2.0);
    barra(ui, "Contraste", &mut p.contraste, 0.5..=1.5);
    barra(ui, "Temperatura", &mut p.temperatura, -0.3..=0.3);
    barra(ui, "Matiz", &mut p.matiz, -0.3..=0.3);
    barra(ui, "Vinheta", &mut p.vinheta, 0.0..=1.0);
    barra(ui, "Aberração", &mut p.aberracao, 0.0..=0.05);
    egui::ComboBox::from_label("Bordas")
        .selected_text(p.suavizacao.nome())
        .show_ui(ui, |ui| {
            for s in Suavizacao::TODAS {
                ui.selectable_value(&mut p.suavizacao, s, s.nome());
            }
        });
    ui.checkbox(&mut p.oclusao, "Sombrear cantos (SSAO)")
        .on_hover_text("Desliga o MSAA");
    let mut desfoque = p.desfoque.is_some();
    if ui
        .checkbox(&mut desfoque, "Profundidade de campo")
        .changed()
    {
        p.desfoque = desfoque.then(Desfoque::default);
    }
    if let Some(d) = &mut p.desfoque {
        barra(ui, "Foco (m)", &mut d.distancia, 0.5..=100.0);
        barra(ui, "Abertura f/", &mut d.abertura, 0.1..=16.0);
    }
    ui.weak("O brilho ao redor (bloom) fica nas Configurações do projeto.");
}

fn qualidade(ui: &mut egui::Ui, q: &mut Qualidade) {
    egui::ComboBox::from_label("Resolução")
        .selected_text(q.resolucao.to_string())
        .show_ui(ui, |ui| {
            for r in [512, 1024, 2048, 4096, 8192] {
                ui.selectable_value(&mut q.resolucao, r, r.to_string());
            }
        });
    ui.checkbox(&mut q.suave, "Bordas suaves");
}
