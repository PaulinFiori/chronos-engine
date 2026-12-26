//! O gizmo no canto da vista: os eixos giram junto com a câmera, e clicar num
//! deles olha a cena daquele lado.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, Stroke};

use super::{alcas::EIXOS, tema};

const RAIO: f32 = 34.0;
const BOLA: f32 = 9.0;

/// Giro e inclinação da câmera que olha a cena vindo do lado `de`.
pub fn angulos_da_vista(de: Vec3) -> (f32, f32) {
    if de.y != 0.0 {
        return (0.0, -FRAC_PI_2 * de.y.signum());
    }
    let giro = match de {
        _ if de.x > 0.0 => FRAC_PI_2,
        _ if de.x < 0.0 => -FRAC_PI_2,
        _ if de.z < 0.0 => PI,
        _ => 0.0,
    };
    (giro, 0.0)
}

fn nome_do_lado(de: Vec3) -> &'static str {
    match de {
        _ if de.x > 0.0 => "Ver da direita (+X)",
        _ if de.x < 0.0 => "Ver da esquerda (-X)",
        _ if de.y > 0.0 => "Ver de cima (+Y)",
        _ if de.y < 0.0 => "Ver de baixo (-Y)",
        _ if de.z > 0.0 => "Ver de frente (+Z)",
        _ => "Ver de trás (-Z)",
    }
}

/// Desenha no canto superior direito de `area` e devolve o lado clicado.
pub fn desenhar(ui: &mut egui::Ui, area: egui::Rect, camera: Quat) -> Option<Vec3> {
    if area.width() < 160.0 || area.height() < 140.0 {
        return None;
    }
    let centro = area.right_top() + egui::vec2(-RAIO - BOLA - 8.0, RAIO + BOLA + 8.0);
    // Cada ponta, com a posição na tela e o quanto está virada para quem olha.
    let mut pontas: Vec<(Vec3, usize, egui::Pos2, f32)> = EIXOS
        .iter()
        .enumerate()
        .flat_map(|(i, (eixo, _))| [(*eixo, i), (-*eixo, i)])
        .map(|(de, i)| {
            let visto = camera.inverse() * de;
            let onde = centro + egui::vec2(visto.x, -visto.y) * RAIO;
            (de, i, onde, visto.z)
        })
        .collect();
    pontas.sort_by(|a, b| a.3.total_cmp(&b.3));

    let pintor = ui.painter_at(area);
    let fundo = egui::Rect::from_center_size(centro, egui::Vec2::splat(2.0 * (RAIO + BOLA)));
    let sobre = ui.rect_contains_pointer(fundo);
    if sobre {
        let cor = Color32::from_white_alpha(14);
        pintor.circle_filled(centro, RAIO + BOLA, cor);
    }
    let mut clicada = None;
    for (de, i, onde, _) in pontas {
        let [r, g, b, _] = EIXOS[i].1.to_srgba().to_u8_array();
        let cor = Color32::from_rgb(r, g, b);
        let positivo = de.element_sum() > 0.0;
        // O que vem depois na lista fica por cima, e também ganha o clique.
        let alvo = egui::Rect::from_center_size(onde, egui::Vec2::splat(2.0 * BOLA));
        let id = ui.id().with(("orientacao", i, positivo));
        let resposta = ui.interact(alvo, id, egui::Sense::click());
        resposta.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, nome_do_lado(de))
        });
        let borda = if resposta.hovered() {
            Stroke::new(1.5, Color32::WHITE)
        } else {
            Stroke::new(1.5, cor)
        };
        if positivo {
            pintor.line_segment([centro, onde], Stroke::new(2.0, cor));
            pintor.circle(onde, BOLA, cor, borda);
            pintor.text(
                onde,
                egui::Align2::CENTER_CENTER,
                ["X", "Y", "Z"][i],
                tema::fonte_forte(11.0),
                Color32::BLACK,
            );
        } else {
            pintor.circle(onde, BOLA * 0.65, cor.gamma_multiply(0.35), borda);
        }
        if resposta.clicked() {
            clicada = Some(de);
        }
        resposta.on_hover_text(nome_do_lado(de));
    }
    clicada
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cada_lado_poe_a_camera_naquele_eixo() {
        for (eixo, _) in EIXOS {
            for de in [eixo, -eixo] {
                let (giro, inclinacao) = angulos_da_vista(de);
                let rotacao = Quat::from_euler(EulerRot::YXZ, giro, inclinacao, 0.0);
                // A câmera fica em +Z dela mesma.
                assert!((rotacao * Vec3::Z).distance(de) < 1e-5, "{de}");
            }
        }
    }
}
