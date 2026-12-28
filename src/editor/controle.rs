//! Painel Controle: mostra ao vivo o que cada controle está mandando.

use std::time::Duration;

use bevy::{
    ecs::system::SystemParam,
    input::gamepad::{GamepadRumbleIntensity, GamepadRumbleRequest},
    prelude::*,
};
use bevy_egui::egui;

use super::tema;
use crate::cena::NaCena;
use crate::entrada::{CONTROLE, Entradas, Marca, botao_extra, sem_zona_morta};

#[derive(SystemParam)]
pub struct Controles<'w, 's> {
    ligados: Query<'w, 's, (Entity, &'static Gamepad, Option<&'static Name>), Without<NaCena>>,
    pub entradas: Res<'w, Entradas>,
    vibrar: MessageWriter<'w, GamepadRumbleRequest>,
}

impl Controles<'_, '_> {
    pub fn desenhar(&mut self, ui: &mut egui::Ui, zona_morta: f32) {
        let mut ligados: Vec<_> = self.ligados.iter().collect();
        ligados.sort_by_key(|c| self.entradas.vaga(c.0).unwrap_or(usize::MAX));
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                if ligados.is_empty() {
                    tema::estado_vazio(
                        ui,
                        "Nenhum controle conectado",
                        "Conecte um controle (USB ou Bluetooth) e aperte qualquer botão.",
                    );
                    return;
                }
                // Fora do Play os toques valem só por um quadro.
                ui.ctx().request_repaint();
                for (entidade, controle, nome) in ligados {
                    let nome = nome.map_or("sem nome", Name::as_str);
                    let marca = Marca::de(controle.vendor_id(), nome);
                    let vaga = self.entradas.vaga(entidade);
                    let titulo = vaga
                        .map_or_else(|| "Sem vaga".to_string(), |v| format!("Jogador {}", v + 1));
                    ui.label(tema::titulo(format!("{titulo}: {nome}")));
                    ui.weak(format!(
                        "Tipo {}, fabricante {}, produto {}",
                        marca.codigo(),
                        numero_usb(controle.vendor_id()),
                        numero_usb(controle.product_id()),
                    ));
                    botoes(ui, controle, marca);
                    ui.horizontal_wrapped(|ui| {
                        analogico(ui, "Esquerdo", controle.left_stick(), zona_morta);
                        analogico(ui, "Direito", controle.right_stick(), zona_morta);
                    });
                    for (botao, entrada) in [
                        (GamepadButton::LeftTrigger2, "controle_lt"),
                        (GamepadButton::RightTrigger2, "controle_rt"),
                    ] {
                        let valor = controle.get(botao).unwrap_or(0.0);
                        ui.add(
                            egui::ProgressBar::new(valor)
                                .desired_width(220.0)
                                .text(format!("{} {valor:.2}", marca.rotulo(entrada))),
                        );
                    }
                    let outros: Vec<String> = controle
                        .digital()
                        .get_pressed()
                        .filter_map(|b| match b {
                            GamepadButton::Other(c) => Some(format!("{}", c & 0xffff)),
                            _ => None,
                        })
                        .collect();
                    if !outros.is_empty() {
                        ui.label(format!("Códigos sem nome apertados: {}", outros.join(", ")));
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Testar vibração").clicked() {
                            self.vibrar.write(GamepadRumbleRequest::Add {
                                gamepad: entidade,
                                duration: Duration::from_millis(400),
                                intensity: GamepadRumbleIntensity {
                                    weak_motor: 0.8,
                                    strong_motor: 0.8,
                                },
                            });
                        }
                    });
                    ui.weak("Se nada tremer, o controle ou o driver não tem vibração.");
                    tema::linha(ui);
                }
            });
    }
}

fn numero_usb(n: Option<u16>) -> String {
    n.map_or_else(|| "?".into(), |n| format!("{n:04x}"))
}

/// Todos os botões com nome; os apertados acendem.
fn botoes(ui: &mut egui::Ui, controle: &Gamepad, marca: Marca) {
    use crate::entrada::DoControle::{Botao, Extra};
    ui.horizontal_wrapped(|ui| {
        for &(nome, _, fonte) in CONTROLE {
            let botao = match fonte {
                Botao(b) => b,
                Extra(c) => botao_extra(c),
                _ => continue,
            };
            let apertado = controle.pressed(botao);
            // Extras que o controle não tem ficam fora, para não encher a tela.
            if matches!(fonte, Extra(_)) && !apertado {
                continue;
            }
            let paleta = tema::paleta();
            let (fundo, texto) = if apertado {
                (paleta.destaque, paleta.texto_no_destaque)
            } else {
                (paleta.campo, paleta.texto)
            };
            let rotulo = egui::RichText::new(marca.rotulo(nome)).color(texto);
            ui.add(
                egui::Button::new(rotulo)
                    .fill(fundo)
                    .sense(egui::Sense::hover()),
            );
        }
    });
}

/// O círculo do analógico, com a zona morta e onde ele está.
fn analogico(ui: &mut egui::Ui, nome: &str, bruto: Vec2, zona_morta: f32) {
    let paleta = tema::paleta();
    ui.vertical(|ui| {
        let (area, _) = ui.allocate_exact_size(egui::vec2(100.0, 100.0), egui::Sense::hover());
        let centro = area.center();
        let traco = egui::Stroke::new(1.0, paleta.fraco);
        let pincel = ui.painter();
        pincel.circle_stroke(centro, 46.0, traco);
        pincel.circle_stroke(centro, 46.0 * zona_morta, traco);
        let ponto = centro + egui::vec2(bruto.x, -bruto.y) * 46.0;
        let vale = sem_zona_morta(bruto, zona_morta) != Vec2::ZERO;
        let cor = if vale { paleta.destaque } else { paleta.fraco };
        pincel.circle_filled(ponto, 6.0, cor);
        ui.weak(format!("{nome} {:.2} {:.2}", bruto.x, bruto.y));
    });
}
