//! Seção Rede: o que é sincronizado e quem controla.

use bevy_egui::egui;

use super::inspetor::secao;
use crate::rede::comp::{JOGADORES_MAXIMOS, NaRede};

/// Devolve o componente novo (`None` dentro é para remover), se mudou.
pub fn desenhar(ui: &mut egui::Ui, atual: &NaRede) -> Option<Option<NaRede>> {
    let mut novo = atual.clone();
    let mut remover = false;
    secao(ui, "Rede", |ui| {
        egui::Grid::new("rede").num_columns(2).show(ui, |ui| {
            ui.label("Quem controla");
            let nome = |dono: u8| match dono {
                0 => "Anfitrião".to_string(),
                n => format!("Jogador {n}"),
            };
            egui::ComboBox::from_id_salt("dono")
                .selected_text(nome(novo.dono))
                .show_ui(ui, |ui| {
                    for dono in 0..=JOGADORES_MAXIMOS {
                        ui.selectable_value(&mut novo.dono, dono, nome(dono));
                    }
                });
            ui.end_row();
        });
        ui.checkbox(&mut novo.posicao, "Sincronizar posição e rotação");
        ui.checkbox(&mut novo.animacao, "Sincronizar animação");
        ui.checkbox(&mut novo.prever, "Predição no dono")
            .on_hover_text(
                "O dono move o objeto na hora, na função mover, e o anfitrião corrige. \
                 Use com Character Controller.",
            );
        ui.checkbox(&mut novo.so_com_jogador, "Só com jogador")
            .on_hover_text("Vaga vazia: o objeto fica escondido e sem colisão");
        ui.label("Variáveis sincronizadas");
        let mut texto = novo.variaveis.join(", ");
        // O texto é guardado enquanto se digita, para a vírgula não sumir.
        let id = ui.id().with("variaveis");
        let digitando = ui.data(|d| d.get_temp::<String>(id));
        if let Some(digitado) = &digitando {
            texto = digitado.clone();
        }
        let campo = ui
            .add(egui::TextEdit::singleline(&mut texto).hint_text("vida, pontos"))
            .on_hover_text("Campos do obj, separados por vírgula");
        if campo.changed() {
            novo.variaveis = texto
                .split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(String::from)
                .collect();
        }
        if campo.has_focus() {
            ui.data_mut(|d| d.insert_temp(id, texto));
        } else {
            ui.data_mut(|d| d.remove_temp::<String>(id));
        }
        if ui.button("Remover").clicked() {
            remover = true;
        }
    });
    if remover {
        Some(None)
    } else {
        (novo != *atual).then_some(Some(novo))
    }
}
