//! Cores, fontes e peças visuais do editor e do Hub: painéis em cartões e
//! destaque âmbar, em tema escuro (carvão) ou claro (alumínio fosco).

use std::sync::atomic::{AtomicBool, Ordering};

use bevy_egui::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    vec2,
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tema {
    #[default]
    Escuro,
    Claro,
}

impl Tema {
    /// Para os controles de troca.
    pub const OPCOES: [(Self, &'static str); 2] =
        [(Self::Escuro, "Escuro"), (Self::Claro, "Claro")];

    /// `CHRONOS_TEMA=claro` (ou `escuro`) vale sobre o gravado, para as capturas.
    pub fn do_ambiente() -> Option<Self> {
        Self::de_nome(&std::env::var("CHRONOS_TEMA").ok()?)
    }

    fn de_nome(nome: &str) -> Option<Self> {
        Self::OPCOES
            .into_iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(nome))
            .map(|(tema, _)| tema)
    }
}

/// Todas as cores da interface, pelo papel de cada uma.
pub struct Paleta {
    /// O que aparece entre um painel e outro.
    pub janela: Color32,
    pub fundo: Color32,
    pub barra: Color32,
    pub cartao: Color32,
    pub campo: Color32,
    pub botao: Color32,
    pub botao_sobre: Color32,
    pub borda: Color32,
    pub texto: Color32,
    pub titulo: Color32,
    /// Texto de máximo contraste: aba ativa, botão apertado.
    pub forte: Color32,
    pub fraco: Color32,
    pub destaque: Color32,
    pub texto_no_destaque: Color32,
    pub perigo: Color32,
    pub prefab: Color32,
    pub selecao: Color32,
    /// Ícones de arquivos e marcas do código.
    pub sucesso: Color32,
    pub modelo: Color32,
    pub material: Color32,
    /// Erros e pontos de parada do painel Script.
    pub erro: Color32,
    /// A linha em que o depurador está.
    pub parado: Color32,
    pub linha_do_cursor: Color32,
    pub eixo_x: Color32,
    pub eixo_y: Color32,
    pub eixo_z: Color32,
}

const fn rgb(cor: u32) -> Color32 {
    Color32::from_rgb((cor >> 16) as u8, (cor >> 8) as u8, cor as u8)
}

/// Também vale para o que se desenha sobre a vista 3D, escura nos dois temas.
pub const ESCURA: Paleta = Paleta {
    janela: rgb(0x14161A),
    fundo: rgb(0x1F2228),
    barra: rgb(0x1C1E24),
    cartao: rgb(0x24272E),
    campo: rgb(0x16181D),
    botao: rgb(0x292D35),
    botao_sobre: rgb(0x353A44),
    borda: rgb(0x343842),
    texto: rgb(0xD0D4DC),
    titulo: rgb(0xE8EAF0),
    forte: Color32::WHITE,
    fraco: rgb(0x8A909C),
    destaque: rgb(0xEBA33C),
    texto_no_destaque: rgb(0x14161A),
    perigo: rgb(0xDA5C5C),
    prefab: rgb(0x7AB0F5),
    selecao: rgb(0x3E3121),
    sucesso: rgb(0x78C46E),
    modelo: rgb(0x5AC8C8),
    material: rgb(0xB26CD6),
    erro: rgb(0xFF6E64),
    parado: rgb(0xFFD65A),
    linha_do_cursor: Color32::from_rgba_premultiplied(8, 8, 8, 8),
    eixo_x: rgb(0xEB5A5A),
    eixo_y: rgb(0x6EC864),
    eixo_z: rgb(0x5F96F0),
};

const CLARA: Paleta = Paleta {
    janela: rgb(0xE5E7EC),
    fundo: rgb(0xF2F3F6),
    barra: rgb(0xECEEF2),
    cartao: rgb(0xFAFBFD),
    campo: rgb(0xFFFFFF),
    botao: rgb(0xE8EBF0),
    botao_sobre: rgb(0xDCE0E8),
    borda: rgb(0xCFD4DE),
    texto: rgb(0x1F242D),
    titulo: rgb(0x12151B),
    forte: rgb(0x12151B),
    fraco: rgb(0x626B7A),
    destaque: rgb(0xB86D10),
    texto_no_destaque: rgb(0xFAFBFD),
    perigo: rgb(0xC93B3B),
    prefab: rgb(0x2B6CB0),
    selecao: rgb(0xF6EAD8),
    sucesso: rgb(0x2F7D32),
    modelo: rgb(0x0E7C86),
    material: rgb(0x7E3FA8),
    erro: rgb(0xC62F2F),
    parado: rgb(0x8F6200),
    linha_do_cursor: Color32::from_rgba_premultiplied(0, 0, 0, 10),
    eixo_x: rgb(0xC43D3D),
    eixo_y: rgb(0x3A8A2F),
    eixo_z: rgb(0x2F66C4),
};

/// Texto sobre as cores cheias do Play (verde, amarelo, vermelho), iguais nos
/// dois temas.
pub const CLARO_SOBRE_COR: Color32 = Color32::WHITE;
pub const ESCURO_SOBRE_COR: Color32 = Color32::BLACK;

/// O tema em uso, para as funções de desenho não precisarem recebê-lo.
static CLARO: AtomicBool = AtomicBool::new(false);

pub fn atual() -> Tema {
    if CLARO.load(Ordering::Relaxed) {
        Tema::Claro
    } else {
        Tema::Escuro
    }
}

pub fn paleta() -> &'static Paleta {
    match atual() {
        Tema::Escuro => &ESCURA,
        Tema::Claro => &CLARA,
    }
}

/// Família da fonte dos títulos. Só existe a partir do quadro seguinte a `aplicar`.
const FORTE: &str = "forte";

/// Põe fontes, medidas e cores. Pode ser chamada de novo para trocar o tema.
pub fn aplicar(ctx: &egui::Context, tema: Tema) {
    CLARO.store(tema == Tema::Claro, Ordering::Relaxed);
    let p = paleta();
    let do_egui = match tema {
        Tema::Escuro => egui::Theme::Dark,
        Tema::Claro => egui::Theme::Light,
    };
    ctx.set_fonts(fontes());
    ctx.set_theme(do_egui);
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
    });
    ctx.style_mut_of(do_egui, |estilo| {
        let visual = &mut estilo.visuals;
        visual.panel_fill = p.fundo;
        visual.window_fill = p.cartao;
        visual.window_stroke = Stroke::new(1.0, p.borda);
        visual.window_corner_radius = CornerRadius::same(8);
        visual.menu_corner_radius = CornerRadius::same(6);
        visual.extreme_bg_color = p.campo;
        visual.weak_text_color = Some(p.fraco);
        visual.selection.bg_fill = p.selecao;
        visual.selection.stroke = Stroke::new(1.0, p.destaque);
        visual.popup_shadow = match tema {
            Tema::Escuro => egui::Shadow {
                offset: [0, 6],
                blur: 18,
                spread: 0,
                color: Color32::from_black_alpha(95),
            },
            Tema::Claro => egui::Shadow {
                offset: [0, 4],
                blur: 14,
                spread: 0,
                color: Color32::from_black_alpha(32),
            },
        };
        let widgets = &mut visual.widgets;
        widgets.noninteractive.bg_stroke.color = p.borda;
        widgets.noninteractive.fg_stroke.color = p.texto;
        widgets.inactive.bg_fill = p.botao;
        widgets.inactive.weak_bg_fill = p.botao;
        widgets.inactive.bg_stroke = Stroke::new(1.0, p.borda);
        widgets.inactive.fg_stroke.color = p.texto;
        widgets.hovered.bg_fill = p.botao_sobre;
        widgets.hovered.weak_bg_fill = p.botao_sobre;
        widgets.hovered.bg_stroke = Stroke::new(1.0, p.fraco);
        widgets.active.fg_stroke.color = p.forte;
        // Os padrões claros do egui são cinzas e azuis que destoam daqui.
        if tema == Tema::Claro {
            // Trilho das barras deslizantes e caixas, visíveis sobre o cartão.
            widgets.inactive.bg_fill = p.botao_sobre;
            widgets.noninteractive.bg_fill = p.fundo;
            widgets.noninteractive.weak_bg_fill = p.fundo;
            widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.borda);
            widgets.hovered.fg_stroke.color = p.titulo;
            widgets.active.bg_fill = p.borda;
            widgets.active.weak_bg_fill = p.borda;
            widgets.active.bg_stroke = Stroke::new(1.0, p.fraco);
            widgets.open.bg_fill = p.botao;
            widgets.open.weak_bg_fill = p.botao;
            widgets.open.bg_stroke = Stroke::new(1.0, p.borda);
            widgets.open.fg_stroke.color = p.texto;
            visual.faint_bg_color = p.barra;
            visual.code_bg_color = p.botao;
            visual.hyperlink_color = p.prefab;
            visual.warn_fg_color = p.destaque;
            visual.error_fg_color = p.erro;
            visual.text_cursor.stroke.color = p.titulo;
        }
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
        (
            "sans",
            include_bytes!("../../../fontes/NotoSans-Regular.ttf"),
        ),
        (FORTE, include_bytes!("../../../fontes/NotoSans-Medium.ttf")),
        (
            "mono",
            include_bytes!("../../../fontes/NotoSansMono-Regular.ttf"),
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
        .color(paleta().titulo)
}

pub fn barra() -> egui::Frame {
    egui::Frame::new().fill(paleta().barra).inner_margin(8)
}

/// Bloco com borda: componentes do inspetor e janelas.
pub fn cartao() -> egui::Frame {
    egui::Frame::new()
        .fill(paleta().cartao)
        .stroke(Stroke::new(1.0, paleta().borda))
        .corner_radius(6)
        .inner_margin(8)
}

/// Moldura padrão dos modais, com sombra suave e respiro interno.
pub fn moldura_modal() -> egui::Frame {
    let sombra = match atual() {
        Tema::Escuro => Color32::from_black_alpha(120),
        Tema::Claro => Color32::from_black_alpha(45),
    };
    egui::Frame::new()
        .fill(paleta().cartao)
        .stroke(Stroke::new(1.0, paleta().borda))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(20, 16))
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: sombra,
        })
}

/// Modal padrão do Editor e do Hub, com fundo escurecido e moldura unificada.
pub fn modal(id: impl Into<egui::Id>) -> egui::Modal {
    let fundo = match atual() {
        Tema::Escuro => Color32::from_black_alpha(145),
        Tema::Claro => Color32::from_black_alpha(85),
    };
    egui::Modal::new(id.into())
        .frame(moldura_modal())
        .backdrop_color(fundo)
}

/// Limita a largura de um modal para nunca ultrapassar a janela do editor.
pub fn largura_modal(ctx: &egui::Context, desejada: f32) -> f32 {
    desejada.min((ctx.content_rect().width() - 48.0).max(260.0))
}

/// Limita a altura do corpo rolável de um modal descontando cabeçalho e rodapé.
pub fn altura_corpo_modal(ctx: &egui::Context, maxima: f32, reservado: f32) -> f32 {
    (ctx.content_rect().height() - reservado)
        .max(120.0)
        .min(maxima)
}

/// Cabeçalho unificado de modal com título, subtítulo opcional e botão fechar.
/// Devolve `true` se o usuário clicou no botão `×`.
pub fn cabecalho_modal(
    ui: &mut egui::Ui,
    titulo: &str,
    subtitulo: Option<&str>,
    fechavel: bool,
) -> bool {
    let mut fechar = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(titulo)
                .font(fonte_forte(16.0))
                .color(paleta().titulo),
        );
        if fechavel {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                fechar = botao_fechar(ui, 24.0, "Fechar (Esc)").clicked();
            });
        }
    });
    if let Some(texto) = subtitulo {
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(egui::RichText::new(texto).size(12.0).color(paleta().fraco)).wrap(),
        );
    }
    ui.add_space(10.0);
    linha(ui);
    ui.add_space(12.0);
    fechar
}

/// Rodapé unificado de modal com botões alinhados à direita.
pub fn rodape_modal(ui: &mut egui::Ui, direita: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(12.0);
    linha(ui);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), direita);
    });
}

/// Rodapé unificado de modal com ações auxiliares à esquerda e principais à direita.
pub fn rodape_modal_dividido(
    ui: &mut egui::Ui,
    esquerda: impl FnOnce(&mut egui::Ui),
    direita: impl FnOnce(&mut egui::Ui),
) {
    ui.add_space(12.0);
    linha(ui);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        esquerda(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), direita);
    });
}

/// Cartão de seção dentro de modais com título e borda suave.
pub fn secao_modal(ui: &mut egui::Ui, titulo: &str, conteudo: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(paleta().fundo)
        .stroke(Stroke::new(1.0, paleta().borda))
        .corner_radius(6)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(titulo)
                    .font(fonte_forte(13.0))
                    .color(paleta().titulo),
            );
            ui.add_space(6.0);
            conteudo(ui);
        });
}

/// Divisória horizontal, sem o espaço do `separator`.
pub fn linha(ui: &mut egui::Ui) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(area, 0.0, paleta().borda);
}

/// Botões colados num só bloco; o escolhido fica aceso com a cor `acesa`.
pub fn segmentos<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    atual: &mut T,
    opcoes: &[(T, &str)],
    acesa: Color32,
) {
    egui::Frame::new()
        .fill(paleta().campo)
        .stroke(Stroke::new(1.0, paleta().borda))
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
                    let fundo = if marcado {
                        paleta().botao_sobre
                    } else {
                        paleta().botao
                    };
                    ui.painter().rect_filled(area, 4.0, fundo);
                }
                escrever(
                    ui,
                    area,
                    texto,
                    if marcado { acesa } else { paleta().fraco },
                );
            }
        });
}

fn opcao(ui: &mut egui::Ui, texto: &str, altura: f32) -> (egui::Rect, egui::Response) {
    let fonte = TextStyle::Button.resolve(ui.style());
    let letras = ui
        .painter()
        .layout_no_wrap(texto.into(), fonte, paleta().texto);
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
    let texto = paleta().texto_no_destaque;
    let (fundo, cor_texto) = if !ligado {
        (paleta().botao, paleta().fraco.gamma_multiply(0.6))
    } else if resposta.is_pointer_button_down_on() {
        (paleta().destaque.gamma_multiply(0.88), texto)
    } else if resposta.hovered() || resposta.has_focus() {
        (paleta().destaque.lerp_to_gamma(Color32::WHITE, 0.12), texto)
    } else {
        (paleta().destaque, texto)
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

/// Botão secundário com a mesma altura visual de `botao_destaque`.
pub fn botao_secundario(ui: &mut egui::Ui, texto: &str) -> egui::Response {
    ui.add(
        egui::Button::new(texto)
            .min_size(vec2(0.0, 26.0))
            .corner_radius(5),
    )
}

/// Botão para ações destrutivas (excluir, sair sem salvar, substituir em lote).
pub fn botao_perigo(ui: &mut egui::Ui, texto: &str, ligado: bool) -> egui::Response {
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
        (paleta().botao, paleta().fraco.gamma_multiply(0.6))
    } else if resposta.is_pointer_button_down_on() {
        (paleta().perigo.gamma_multiply(0.86), CLARO_SOBRE_COR)
    } else if resposta.hovered() || resposta.has_focus() {
        (
            paleta().perigo.lerp_to_gamma(Color32::WHITE, 0.12),
            CLARO_SOBRE_COR,
        )
    } else {
        (paleta().perigo, CLARO_SOBRE_COR)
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
        pintor.rect_filled(area, 4.0, paleta().perigo.gamma_multiply(0.18));
    }
    let cor = if sobre {
        paleta().perigo
    } else {
        paleta().fraco
    };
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
        paleta().destaque
    } else {
        paleta().fraco.gamma_multiply(0.55)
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
pub fn selo(ui: &mut egui::Ui, texto: &str, fundo: Color32, cor_texto: Color32) {
    egui::Frame::new()
        .fill(fundo)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(8, 1))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(texto).size(11.0).color(cor_texto));
        });
}

/// Ação disparada pela barra de título integrada (Editor e Hub).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcaoDaJanela {
    Minimizar,
    AlternarTelaCheia,
    Fechar,
    Arrastar,
}

/// Borda ou canto da janela sem moldura para redimensionamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BordaDaJanela {
    Norte,
    Sul,
    Leste,
    Oeste,
    Nordeste,
    Noroeste,
    Sudeste,
    Sudoeste,
}

impl BordaDaJanela {
    /// Converte a borda ou canto para a direção de redimensionamento do Bevy.
    pub fn octante(self) -> bevy_math::CompassOctant {
        match self {
            Self::Norte => bevy_math::CompassOctant::North,
            Self::Sul => bevy_math::CompassOctant::South,
            Self::Leste => bevy_math::CompassOctant::East,
            Self::Oeste => bevy_math::CompassOctant::West,
            Self::Nordeste => bevy_math::CompassOctant::NorthEast,
            Self::Noroeste => bevy_math::CompassOctant::NorthWest,
            Self::Sudeste => bevy_math::CompassOctant::SouthEast,
            Self::Sudoeste => bevy_math::CompassOctant::SouthWest,
        }
    }
}

impl From<BordaDaJanela> for bevy_math::CompassOctant {
    fn from(borda: BordaDaJanela) -> Self {
        borda.octante()
    }
}

/// Borda externa sutil de 1 px ao redor da janela sem moldura (modo janela).
pub fn contorno_da_janela(ctx: &egui::Context, tela_cheia: bool) {
    if tela_cheia {
        return;
    }
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("borda_janela"));
    let painter = ctx.layer_painter(layer);
    painter.rect_stroke(
        ctx.viewport_rect(),
        0.0,
        Stroke::new(1.0, paleta().borda),
        egui::StrokeKind::Inside,
    );
}

/// Bloco de estado vazio centralizado com ícone circular tracejado discreto.
pub fn estado_vazio(ui: &mut egui::Ui, titulo: &str, descricao: &str) {
    let cores = paleta();
    let altura_sobra = ui.available_height();
    if altura_sobra > 120.0 {
        ui.add_space(((altura_sobra - 110.0) * 0.35).max(16.0));
    } else {
        ui.add_space(16.0);
    }
    ui.vertical_centered(|ui| {
        let (area, _) = ui.allocate_exact_size(vec2(36.0, 36.0), egui::Sense::hover());
        let c = area.center();
        let pintor = ui.painter();
        pintor.circle_filled(c, 18.0, cores.campo);
        tracejado(pintor, area.shrink(1.0), false);
        pintor.circle_stroke(c, 6.0, Stroke::new(1.5, cores.fraco));
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(titulo)
                .font(fonte_forte(13.5))
                .color(cores.texto),
        );
        ui.add_space(3.0);
        ui.add_sized(
            [(ui.available_width() - 24.0).clamp(120.0, 260.0), 0.0],
            egui::Label::new(egui::RichText::new(descricao).size(12.0).color(cores.fraco)).wrap(),
        );
    });
}

/// Botões vetoriais de Minimizar, Tela cheia e Fechar, sempre na ordem da esquerda para a direita.
pub fn controles_da_janela(ui: &mut egui::Ui, tela_cheia: bool) -> Option<AcaoDaJanela> {
    let mut acao = None;
    let p = paleta();
    let tamanho = vec2(30.0, 22.0);
    // Força `left_to_right` com largura fixa para manter [Minimizar, Tela cheia, Fechar]
    // mesmo quando chamado dentro de `right_to_left`.
    ui.allocate_ui_with_layout(
        vec2(tamanho.x * 3.0 + 4.0, tamanho.y),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;

            // Minimizar
            let (area, resp) = ui.allocate_exact_size(tamanho, egui::Sense::click());
            let sobre = resp.hovered() || resp.has_focus();
            let t = ui.ctx().animate_bool(ui.id().with("win_min"), sobre);
            if t > 0.01 {
                ui.painter()
                    .rect_filled(area, 4.0, p.botao_sobre.gamma_multiply(t));
            }
            let cor = p.fraco.lerp_to_gamma(p.titulo, t);
            let c = area.center() + vec2(0.0, 3.0);
            ui.painter().line_segment(
                [c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)],
                Stroke::new(1.4, cor),
            );
            if resp.on_hover_text("Minimizar").clicked() {
                acao = Some(AcaoDaJanela::Minimizar);
            }

            // Tela cheia / restaurar
            let (area, resp) = ui.allocate_exact_size(tamanho, egui::Sense::click());
            let sobre = resp.hovered() || resp.has_focus();
            let t = ui.ctx().animate_bool(ui.id().with("win_fs"), sobre);
            if t > 0.01 {
                ui.painter()
                    .rect_filled(area, 4.0, p.botao_sobre.gamma_multiply(t));
            }
            let cor = if tela_cheia {
                p.destaque
            } else {
                p.fraco.lerp_to_gamma(p.titulo, t)
            };
            let traco = Stroke::new(1.3, cor);
            let c = area.center();
            let pintor = ui.painter();
            if !tela_cheia {
                // Quatro cantoneiras apontando para fora (expandir).
                let d = 4.5;
                let l = 3.0;
                for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    let canto = c + vec2(sx * d, sy * d);
                    pintor.line_segment([canto, canto + vec2(-sx * l, 0.0)], traco);
                    pintor.line_segment([canto, canto + vec2(0.0, -sy * l)], traco);
                }
            } else {
                // Dois quadrados sobrepostos (sair da tela cheia).
                let tras = egui::Rect::from_center_size(c + vec2(1.5, -1.5), vec2(7.0, 7.0));
                let frente = egui::Rect::from_center_size(c + vec2(-1.5, 1.5), vec2(7.0, 7.0));
                pintor.line_segment([tras.left_top(), tras.right_top()], traco);
                pintor.line_segment([tras.right_top(), tras.right_bottom()], traco);
                pintor.rect_stroke(frente, 1.0, traco, egui::StrokeKind::Inside);
            }
            let dica = if tela_cheia {
                "Sair da tela cheia"
            } else {
                "Tela cheia"
            };
            if resp.on_hover_text(dica).clicked() {
                acao = Some(AcaoDaJanela::AlternarTelaCheia);
            }

            // Fechar
            let (area, resp) = ui.allocate_exact_size(tamanho, egui::Sense::click());
            let sobre = resp.hovered() || resp.has_focus();
            let t = ui.ctx().animate_bool(ui.id().with("win_cls"), sobre);
            if t > 0.01 {
                ui.painter()
                    .rect_filled(area, 4.0, p.perigo.gamma_multiply(t));
            }
            let cor = p.fraco.lerp_to_gamma(CLARO_SOBRE_COR, t);
            let c = area.center();
            let r = 4.2;
            let traco = Stroke::new(1.4, cor);
            ui.painter()
                .line_segment([c + vec2(-r, -r), c + vec2(r, r)], traco);
            ui.painter()
                .line_segment([c + vec2(r, -r), c + vec2(-r, r)], traco);
            if resp.on_hover_text("Fechar").clicked() {
                acao = Some(AcaoDaJanela::Fechar);
            }
        },
    );
    acao
}

/// Faixa vazia da barra de título para arrastar a janela e alternar tela cheia com duplo clique.
pub fn area_de_arrasto_da_janela(
    ui: &mut egui::Ui,
    largura: f32,
    altura: f32,
) -> Option<AcaoDaJanela> {
    if largura <= 0.0 {
        return None;
    }
    let (_, resp) = ui.allocate_exact_size(vec2(largura, altura), egui::Sense::click_and_drag());
    if resp.double_clicked_by(egui::PointerButton::Primary) {
        Some(AcaoDaJanela::AlternarTelaCheia)
    } else if resp.drag_started_by(egui::PointerButton::Primary) {
        Some(AcaoDaJanela::Arrastar)
    } else {
        None
    }
}

/// Detecta qual borda ou canto contém `pos` dentro de `retangulo`.
pub fn detectar_borda(retangulo: egui::Rect, pos: egui::Pos2) -> Option<BordaDaJanela> {
    if !retangulo.contains(pos) {
        return None;
    }
    let margem = 5.0;
    let canto = 10.0;
    let esq = pos.x - retangulo.left();
    let dir = retangulo.right() - pos.x;
    let topo = pos.y - retangulo.top();
    let base = retangulo.bottom() - pos.y;

    let na_borda = esq < margem || dir < margem || topo < margem || base < margem;
    if !na_borda {
        return None;
    }

    if esq < canto && topo < canto {
        Some(BordaDaJanela::Noroeste)
    } else if dir < canto && topo < canto {
        Some(BordaDaJanela::Nordeste)
    } else if esq < canto && base < canto {
        Some(BordaDaJanela::Sudoeste)
    } else if dir < canto && base < canto {
        Some(BordaDaJanela::Sudeste)
    } else if topo < margem {
        Some(BordaDaJanela::Norte)
    } else if base < margem {
        Some(BordaDaJanela::Sul)
    } else if esq < margem {
        Some(BordaDaJanela::Oeste)
    } else {
        Some(BordaDaJanela::Leste)
    }
}

/// Atualiza o cursor nas bordas da janela sem moldura e devolve a borda ao iniciar clique.
pub fn bordas_de_redimensionamento(ctx: &egui::Context, ativo: bool) -> Option<BordaDaJanela> {
    if !ativo || ctx.egui_is_using_pointer() {
        return None;
    }
    let (pos, clicou) = ctx.input(|i| (i.pointer.hover_pos(), i.pointer.primary_pressed()));
    let borda = detectar_borda(ctx.viewport_rect(), pos?)?;
    let icone = match borda {
        BordaDaJanela::Norte | BordaDaJanela::Sul => egui::CursorIcon::ResizeVertical,
        BordaDaJanela::Leste | BordaDaJanela::Oeste => egui::CursorIcon::ResizeHorizontal,
        BordaDaJanela::Noroeste | BordaDaJanela::Sudeste => egui::CursorIcon::ResizeNwSe,
        BordaDaJanela::Nordeste | BordaDaJanela::Sudoeste => egui::CursorIcon::ResizeNeSw,
    };
    ctx.set_cursor_icon(icone);
    clicou.then_some(borda)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_tema_se_le_pelo_nome() {
        assert_eq!(Tema::de_nome("claro"), Some(Tema::Claro));
        assert_eq!(Tema::de_nome("Escuro"), Some(Tema::Escuro));
        assert_eq!(Tema::de_nome("azul"), None);
    }

    #[test]
    fn detecta_bordas_e_cantos_da_janela() {
        let r = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(100.0, 100.0));
        assert_eq!(
            detectar_borda(r, egui::pos2(2.0, 2.0)),
            Some(BordaDaJanela::Noroeste)
        );
        assert_eq!(
            detectar_borda(r, egui::pos2(98.0, 2.0)),
            Some(BordaDaJanela::Nordeste)
        );
        assert_eq!(
            detectar_borda(r, egui::pos2(2.0, 98.0)),
            Some(BordaDaJanela::Sudoeste)
        );
        assert_eq!(
            detectar_borda(r, egui::pos2(98.0, 98.0)),
            Some(BordaDaJanela::Sudeste)
        );
        assert_eq!(
            detectar_borda(r, egui::pos2(50.0, 2.0)),
            Some(BordaDaJanela::Norte)
        );
        assert_eq!(
            detectar_borda(r, egui::pos2(50.0, 98.0)),
            Some(BordaDaJanela::Sul)
        );
        assert_eq!(
            detectar_borda(r, egui::pos2(2.0, 50.0)),
            Some(BordaDaJanela::Oeste)
        );
        assert_eq!(
            detectar_borda(r, egui::pos2(98.0, 50.0)),
            Some(BordaDaJanela::Leste)
        );
        assert_eq!(detectar_borda(r, egui::pos2(50.0, 50.0)), None);
        assert_eq!(detectar_borda(r, egui::pos2(-1.0, 50.0)), None);
    }

    #[test]
    fn converte_borda_para_octante() {
        assert_eq!(
            BordaDaJanela::Norte.octante(),
            bevy_math::CompassOctant::North
        );
        assert_eq!(
            BordaDaJanela::Sul.octante(),
            bevy_math::CompassOctant::South
        );
        assert_eq!(
            BordaDaJanela::Leste.octante(),
            bevy_math::CompassOctant::East
        );
        assert_eq!(
            BordaDaJanela::Oeste.octante(),
            bevy_math::CompassOctant::West
        );
        assert_eq!(
            BordaDaJanela::Nordeste.octante(),
            bevy_math::CompassOctant::NorthEast
        );
        assert_eq!(
            BordaDaJanela::Noroeste.octante(),
            bevy_math::CompassOctant::NorthWest
        );
        assert_eq!(
            BordaDaJanela::Sudeste.octante(),
            bevy_math::CompassOctant::SouthEast
        );
        assert_eq!(
            bevy_math::CompassOctant::from(BordaDaJanela::Sudoeste),
            bevy_math::CompassOctant::SouthWest
        );
    }
}
