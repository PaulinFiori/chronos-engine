//! Cores e espaçamentos do editor: cinza compacto, no estilo de editores de jogos.

use bevy_egui::egui::{self, Color32};

pub const FUNDO: Color32 = Color32::from_gray(56);
pub const BARRA: Color32 = Color32::from_gray(40);
const CAMPO: Color32 = Color32::from_gray(42);
const BOTAO: Color32 = Color32::from_gray(82);
const BORDA: Color32 = Color32::from_gray(30);
const TEXTO: Color32 = Color32::from_gray(212);
pub const DESTAQUE: Color32 = Color32::from_rgb(44, 93, 135);

pub fn aplicar(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|estilo| {
        estilo.spacing.item_spacing = egui::vec2(6.0, 3.0);
        estilo.spacing.button_padding = egui::vec2(8.0, 2.0);
        estilo.spacing.interact_size.y = 20.0;
        for fonte in estilo.text_styles.values_mut() {
            fonte.size = fonte.size.min(13.0);
        }
        let visual = &mut estilo.visuals;
        visual.panel_fill = FUNDO;
        visual.window_fill = FUNDO;
        visual.extreme_bg_color = CAMPO;
        visual.selection.bg_fill = DESTAQUE;
        visual.selection.stroke.color = Color32::WHITE;
        let widgets = &mut visual.widgets;
        widgets.noninteractive.bg_stroke.color = BORDA;
        widgets.noninteractive.fg_stroke.color = TEXTO;
        widgets.inactive.bg_fill = BOTAO;
        widgets.inactive.weak_bg_fill = BOTAO;
        widgets.inactive.fg_stroke.color = TEXTO;
        widgets.hovered.weak_bg_fill = Color32::from_gray(100);
        for estado in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            estado.corner_radius = egui::CornerRadius::same(3);
        }
    });
}

pub fn painel() -> egui::Frame {
    egui::Frame::new().fill(FUNDO).inner_margin(6)
}

pub fn barra() -> egui::Frame {
    egui::Frame::new().fill(BARRA).inner_margin(5)
}

/// Título de um painel, como a aba de uma janela.
pub fn aba(ui: &mut egui::Ui, titulo: &str) {
    egui::Frame::new()
        .fill(BARRA)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.strong(titulo);
        });
}
