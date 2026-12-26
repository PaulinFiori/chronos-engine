//! Cores, fontes e peças visuais do editor: escuro, painéis em cartões e destaque laranja.

use bevy_egui::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    vec2,
};

/// O que aparece entre um painel e outro.
pub const JANELA: Color32 = Color32::from_rgb(20, 22, 26);
pub const FUNDO: Color32 = Color32::from_rgb(31, 34, 40);
pub const BARRA: Color32 = Color32::from_rgb(28, 30, 36);
pub const CARTAO: Color32 = Color32::from_rgb(36, 39, 46);
pub const CAMPO: Color32 = Color32::from_rgb(22, 24, 29);
pub const BOTAO: Color32 = Color32::from_rgb(41, 45, 53);
pub const BOTAO_SOBRE: Color32 = Color32::from_rgb(53, 58, 68);
pub const BORDA: Color32 = Color32::from_rgb(52, 56, 66);
pub const TEXTO: Color32 = Color32::from_rgb(208, 212, 220);
pub const FRACO: Color32 = Color32::from_rgb(138, 144, 156);
pub const DESTAQUE: Color32 = Color32::from_rgb(235, 163, 60);
pub const PERIGO: Color32 = Color32::from_rgb(218, 92, 92);
pub const PREFAB: Color32 = Color32::from_rgb(122, 176, 245);
pub const SELECAO: Color32 = Color32::from_rgb(62, 49, 33);

/// Família da fonte dos títulos. Só existe a partir do quadro seguinte a `aplicar`.
const FORTE: &str = "forte";

pub fn aplicar(ctx: &egui::Context) {
    ctx.set_fonts(fontes());
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|estilo| {
        estilo.spacing.item_spacing = vec2(6.0, 4.0);
        estilo.spacing.button_padding = vec2(9.0, 3.0);
        estilo.spacing.interact_size.y = 22.0;
        for (nome, fonte) in estilo.text_styles.iter_mut() {
            fonte.size = match nome {
                TextStyle::Small => 11.0,
                TextStyle::Monospace => 12.0,
                _ => 13.0,
            };
        }
        estilo.drag_value_text_style = TextStyle::Monospace;
        let visual = &mut estilo.visuals;
        visual.panel_fill = FUNDO;
        visual.window_fill = CARTAO;
        visual.window_stroke = Stroke::new(1.0, BORDA);
        visual.window_corner_radius = CornerRadius::same(8);
        visual.menu_corner_radius = CornerRadius::same(6);
        visual.extreme_bg_color = CAMPO;
        visual.weak_text_color = Some(FRACO);
        visual.selection.bg_fill = SELECAO;
        visual.selection.stroke = Stroke::new(1.0, DESTAQUE);
        let widgets = &mut visual.widgets;
        widgets.noninteractive.bg_stroke.color = BORDA;
        widgets.noninteractive.fg_stroke.color = TEXTO;
        widgets.inactive.bg_fill = BOTAO;
        widgets.inactive.weak_bg_fill = BOTAO;
        widgets.inactive.bg_stroke = Stroke::new(1.0, BORDA);
        widgets.inactive.fg_stroke.color = TEXTO;
        widgets.hovered.bg_fill = BOTAO_SOBRE;
        widgets.hovered.weak_bg_fill = BOTAO_SOBRE;
        widgets.hovered.bg_stroke = Stroke::new(1.0, FRACO);
        widgets.active.fg_stroke.color = Color32::WHITE;
        for estado in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            estado.corner_radius = CornerRadius::same(5);
        }
    });
}

/// Fontes embutidas (Noto, licença OFL em `fontes/`). As do egui ficam de reserva.
fn fontes() -> FontDefinitions {
    let mut fontes = FontDefinitions::default();
    let arquivos: [(&str, &'static [u8]); 3] = [
        ("sans", include_bytes!("../../fontes/NotoSans-Regular.ttf")),
        (FORTE, include_bytes!("../../fontes/NotoSans-Medium.ttf")),
        (
            "mono",
            include_bytes!("../../fontes/NotoSansMono-Regular.ttf"),
        ),
    ];
    for (nome, dados) in arquivos {
        fontes
            .font_data
            .insert(nome.into(), FontData::from_static(dados).into());
    }
    let mut na_frente = |familia: FontFamily, nome: &str| {
        let lista = fontes.families.entry(familia).or_default();
        lista.insert(0, nome.into());
    };
    na_frente(FontFamily::Proportional, "sans");
    na_frente(FontFamily::Monospace, "mono");
    let mut titulos = vec![FORTE.to_string()];
    titulos.extend(fontes.families[&FontFamily::Proportional].clone());
    fontes
        .families
        .insert(FontFamily::Name(FORTE.into()), titulos);
    fontes
}

pub fn fonte_forte(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Name(FORTE.into()))
}

pub fn titulo(texto: impl Into<String>) -> egui::RichText {
    egui::RichText::new(texto)
        .font(fonte_forte(13.0))
        .color(Color32::from_rgb(232, 234, 240))
}

pub fn barra() -> egui::Frame {
    egui::Frame::new().fill(BARRA).inner_margin(8)
}

/// Bloco com borda: componentes do inspetor e janelas.
pub fn cartao() -> egui::Frame {
    egui::Frame::new()
        .fill(CARTAO)
        .stroke(Stroke::new(1.0, BORDA))
        .corner_radius(6)
        .inner_margin(8)
}

/// Divisória horizontal, sem o espaço do `separator`.
pub fn linha(ui: &mut egui::Ui) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(area, 0.0, BORDA);
}

/// Botões colados num só bloco; o escolhido fica aceso com a cor `acesa`.
pub fn segmentos<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    atual: &mut T,
    opcoes: &[(T, &str)],
    acesa: Color32,
) {
    egui::Frame::new()
        .fill(CAMPO)
        .stroke(Stroke::new(1.0, BORDA))
        .corner_radius(6)
        .inner_margin(2)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for &(valor, texto) in opcoes {
                let marcado = *atual == valor;
                let (area, resposta) = opcao(ui, texto, 22.0);
                if resposta.clicked() {
                    *atual = valor;
                }
                if marcado || resposta.hovered() || resposta.has_focus() {
                    let fundo = if marcado { BOTAO_SOBRE } else { BOTAO };
                    ui.painter().rect_filled(area, 4.0, fundo);
                }
                escrever(ui, area, texto, if marcado { acesa } else { FRACO });
            }
        });
}

fn opcao(ui: &mut egui::Ui, texto: &str, altura: f32) -> (egui::Rect, egui::Response) {
    let fonte = TextStyle::Button.resolve(ui.style());
    let letras = ui.painter().layout_no_wrap(texto.into(), fonte, TEXTO);
    let tamanho = vec2(letras.size().x + 20.0, altura);
    let (area, resposta) = ui.allocate_exact_size(tamanho, egui::Sense::click());
    resposta.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), texto)
    });
    (area, resposta)
}

fn escrever(ui: &egui::Ui, area: egui::Rect, texto: &str, cor: Color32) {
    let fonte = TextStyle::Button.resolve(ui.style());
    let centro = egui::Align2::CENTER_CENTER;
    ui.painter().text(area.center(), centro, texto, fonte, cor);
}

/// Botão principal (laranja com texto escuro), para a ação de maior destaque.
#[allow(dead_code)]
pub fn botao_destaque(ui: &mut egui::Ui, texto: &str, ligado: bool) -> egui::Response {
    let fonte = fonte_forte(13.0);
    let letras = ui
        .painter()
        .layout_no_wrap(texto.to_string(), fonte, Color32::PLACEHOLDER);
    let tamanho = vec2(letras.size().x + 24.0, 26.0);
    let sentido = if ligado {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (area, resposta) = ui.allocate_exact_size(tamanho, sentido);
    resposta.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ligado, texto));
    let (fundo, cor_texto) = if !ligado {
        (BOTAO, FRACO.gamma_multiply(0.6))
    } else if resposta.is_pointer_button_down_on() {
        (DESTAQUE.gamma_multiply(0.88), JANELA)
    } else if resposta.hovered() || resposta.has_focus() {
        (DESTAQUE.lerp_to_gamma(Color32::WHITE, 0.12), JANELA)
    } else {
        (DESTAQUE, JANELA)
    };
    let pintor = ui.painter();
    pintor.rect_filled(area, 5.0, fundo);
    let onde = egui::pos2(
        area.center().x - letras.size().x / 2.0,
        area.center().y - letras.size().y / 2.0,
    );
    pintor.galley(onde, letras, cor_texto);
    resposta
}

/// Botão discreto de fechar/remover (×); acende em vermelho suave ao passar o mouse.
pub fn botao_fechar(ui: &mut egui::Ui, tamanho: f32, dica: &str) -> egui::Response {
    let (area, resposta) = ui.allocate_exact_size(vec2(tamanho, tamanho), egui::Sense::click());
    let sobre = resposta.hovered() || resposta.has_focus();
    let pintor = ui.painter();
    if sobre {
        pintor.rect_filled(area, 4.0, PERIGO.gamma_multiply(0.18));
    }
    let cor = if sobre { PERIGO } else { FRACO };
    let r = (tamanho * 0.22).clamp(3.0, 4.5);
    let c = area.center();
    let traco = Stroke::new(1.4, cor);
    pintor.line_segment([c + vec2(-r, -r), c + vec2(r, r)], traco);
    pintor.line_segment([c + vec2(r, -r), c + vec2(-r, r)], traco);
    resposta.on_hover_text(dica)
}

/// Borda tracejada ao redor de um retângulo (botões "+ Adicionar...").
pub fn tracejado(pintor: &egui::Painter, area: egui::Rect, aceso: bool) {
    let cor = if aceso {
        DESTAQUE
    } else {
        FRACO.gamma_multiply(0.55)
    };
    let area = area.shrink(0.5);
    let cantos = vec![
        area.left_top(),
        area.right_top(),
        area.right_bottom(),
        area.left_bottom(),
        area.left_top(),
    ];
    let traco = Stroke::new(1.0, cor);
    pintor.extend(egui::Shape::dashed_line(&cantos, traco, 4.0, 3.0));
}

/// Etiqueta pequena em formato de pílula.
#[allow(dead_code)]
pub fn selo(ui: &mut egui::Ui, texto: &str, fundo: Color32, cor_texto: Color32) {
    egui::Frame::new()
        .fill(fundo)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(8, 1))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(texto).size(11.0).color(cor_texto));
        });
}
