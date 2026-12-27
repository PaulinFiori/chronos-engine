//! Seção Navegação: agente, obstáculo, salto e área com custo.

use bevy_egui::egui;

use super::inspetor::secao;
use crate::navegacao::{Agente, Destino, Nav, SaltoNav};

/// Lista de nomes de objetos; devolve se mudou.
fn objeto(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    atual: &mut String,
    nomes: &[String],
) {
    let texto = if atual.is_empty() {
        "Nenhum"
    } else {
        atual.as_str()
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(texto)
        .show_ui(ui, |ui| {
            for nome in nomes {
                ui.selectable_value(atual, nome.clone(), nome);
            }
        });
}

fn arrastar(ui: &mut egui::Ui, valor: &mut f32, minimo: f32, maximo: f32) {
    ui.add(
        egui::DragValue::new(valor)
            .speed(0.05)
            .range(minimo..=maximo),
    );
}

fn do_agente(ui: &mut egui::Ui, agente: &mut Agente, nomes: &[String]) {
    egui::Grid::new("agente").num_columns(2).show(ui, |ui| {
        ui.label("Destino");
        let modo = match agente.destino {
            Destino::Parado => "Parado",
            Destino::Objeto(_) => "Seguir objeto",
            Destino::Ponto(_) => "Ir até um ponto",
            Destino::Patrulha => "Patrulhar",
        };
        egui::ComboBox::from_id_salt("destino")
            .selected_text(modo)
            .show_ui(ui, |ui| {
                let opcoes = [
                    ("Parado", Destino::Parado),
                    ("Seguir objeto", Destino::Objeto(String::new())),
                    ("Ir até um ponto", Destino::Ponto((0.0, 0.0, 0.0))),
                    ("Patrulhar", Destino::Patrulha),
                ];
                for (nome, novo) in opcoes {
                    if ui.selectable_label(nome == modo, nome).clicked() && nome != modo {
                        agente.destino = novo;
                    }
                }
            });
        ui.end_row();
        match &mut agente.destino {
            Destino::Objeto(alvo) => {
                ui.label("Objeto");
                objeto(ui, "alvo", alvo, nomes);
                ui.end_row();
            }
            Destino::Ponto((x, y, z)) => {
                ui.label("Ponto");
                ui.horizontal(|ui| {
                    for v in [x, y, z] {
                        arrastar(ui, v, -10000.0, 10000.0);
                    }
                });
                ui.end_row();
            }
            _ => {}
        }
        ui.label("Velocidade");
        arrastar(ui, &mut agente.velocidade, 0.0, 100.0);
        ui.end_row();
        ui.label("Distância de parada");
        arrastar(ui, &mut agente.parada, 0.0, 100.0);
        ui.end_row();
        ui.label("Raio");
        arrastar(ui, &mut agente.raio, 0.05, 10.0);
        ui.end_row();
        ui.label("Altura");
        arrastar(ui, &mut agente.altura, 0.1, 20.0);
        ui.end_row();
        ui.label("Desviar de agentes");
        ui.checkbox(&mut agente.desviar, "");
        ui.end_row();
        ui.label("Virar para a frente");
        ui.checkbox(&mut agente.girar, "");
        ui.end_row();
    });
    ui.add_space(4.0);
    ui.label("Patrulha (objetos, em ordem)");
    let mut remover = None;
    for (i, ponto) in agente.patrulha.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            objeto(ui, ("ponto", i), ponto, nomes);
            if ui.small_button("x").clicked() {
                remover = Some(i);
            }
        });
    }
    if let Some(i) = remover {
        agente.patrulha.remove(i);
    }
    ui.horizontal(|ui| {
        if ui.button("+ Ponto").clicked() {
            agente.patrulha.push(String::new());
        }
        if !agente.patrulha.is_empty() {
            ui.label("Espera (s)");
            arrastar(ui, &mut agente.espera, 0.0, 600.0);
        }
    });
}

/// Devolve o componente novo se mudou (`None` por dentro é para remover).
pub fn desenhar(ui: &mut egui::Ui, atual: &Nav, nomes: &[String]) -> Option<Option<Nav>> {
    let mut nav = atual.clone();
    let mut remover = false;
    secao(ui, "Navegação", |ui| {
        let mut agente = nav.agente.is_some();
        if ui
            .checkbox(&mut agente, "Agente (anda até o destino)")
            .changed()
        {
            nav.agente = agente.then(Agente::default);
        }
        if let Some(agente) = &mut nav.agente {
            do_agente(ui, agente, nomes);
            ui.separator();
        }
        ui.checkbox(&mut nav.obstaculo, "Obstáculo")
            .on_hover_text("Fecha a passagem onde estiver, mesmo em movimento");
        let mut salto = nav.salto.is_some();
        if ui
            .checkbox(&mut salto, "Ligação de salto")
            .on_hover_text("Os agentes pulam ou descem daqui até outro objeto")
            .changed()
        {
            nav.salto = salto.then(SaltoNav::default);
        }
        if let Some(salto) = &mut nav.salto {
            egui::Grid::new("salto").num_columns(2).show(ui, |ui| {
                ui.label("Até");
                objeto(ui, "ate", &mut salto.ate, nomes);
                ui.end_row();
                ui.label("Ida e volta");
                ui.checkbox(&mut salto.ida_e_volta, "");
                ui.end_row();
                ui.label("Altura do arco");
                arrastar(ui, &mut salto.altura, 0.0, 50.0);
                ui.end_row();
            });
        }
        let mut area = nav.area.is_some();
        if ui
            .checkbox(&mut area, "Área com custo")
            .on_hover_text("Vale dentro da caixa do objeto (num vazio, a escala)")
            .changed()
        {
            nav.area = area.then_some(4.0);
        }
        if let Some(custo) = &mut nav.area {
            ui.horizontal(|ui| {
                ui.label("Custo");
                arrastar(ui, custo, 0.1, 1000.0);
                ui.weak("1 é o chão normal");
            });
        }
        ui.add_space(4.0);
        remover = ui.button("Remover navegação").clicked();
    });
    if remover {
        Some(None)
    } else {
        (nav != *atual).then_some(Some(nav))
    }
}
