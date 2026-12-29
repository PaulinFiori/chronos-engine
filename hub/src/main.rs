//! Chronos Hub: a lista de projetos e de editores. Abrir um projeto inicia o
//! editor da versão dele, apontando para a pasta.
// Sem uma janela de terminal junto, no Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod baixar;
mod dados;
mod versoes;
use chronos_ui::{seletor, tema};

use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
};

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::{RequestRedraw, WindowMode},
    winit::WinitSettings,
};
use bevy_egui::{
    EguiContexts, EguiPlugin, EguiPrimaryContextPass,
    egui::{self, Color32, Stroke, pos2, vec2},
};

use dados::{AoAbrir, Lista, Versionamento, agora};
use seletor::Alvo;
use tema::Tema;

const LARGURA_MENU: f32 = 220.0;
const LARGURA_MAXIMA: f32 = 960.0;

#[derive(Default, Clone, Copy, PartialEq)]
enum Aba {
    #[default]
    Projetos,
    Editores,
}

#[derive(Default)]
enum Janela {
    #[default]
    Nenhuma,
    Novo {
        nome: String,
        onde: String,
        versao: String,
        modo_2d: bool,
        versionamento: Versionamento,
        /// Chave do projeto-modelo; `None` num editor que não os tem.
        modelo: Option<String>,
    },
    AdicionarProjeto(String),
    AdicionarEditor(String),
}

#[derive(Resource, Default)]
struct Hub {
    lista: Lista,
    arquivo: PathBuf,
    aba: Aba,
    /// O gravado, ou o de `CHRONOS_TEMA` até trocarem.
    tema: Tema,
    busca: String,
    janela: Janela,
    /// Erro ou notícia da última ação.
    mensagem: String,
    abertos: Vec<Child>,
    versoes: versoes::Versoes,
    /// Os modelos de cada versão, perguntados ao editor uma vez.
    modelos: std::collections::HashMap<String, Vec<dados::Modelo>>,
}

impl Hub {
    fn carregar() -> Self {
        let arquivo = Lista::caminho().unwrap_or_else(|| "hub.ron".into());
        let (mut lista, aviso) = Lista::carregar(&arquivo);
        // Compilado junto com o editor, o Hub já o encontra ao lado.
        if lista.editores.is_empty()
            && let Some(vizinho) = vizinho()
            && let Ok(editor) = dados::ler_editor(&vizinho)
        {
            lista.adicionar_editor(editor);
        }
        let aba = match std::env::var("CHRONOS_HUB_ABA").as_deref() {
            Ok("editores") => Aba::Editores,
            _ => Aba::Projetos,
        };
        let mut hub = Self {
            tema: Tema::do_ambiente().unwrap_or(lista.tema),
            lista,
            arquivo,
            aba,
            modelos: Default::default(),
            mensagem: aviso.unwrap_or_default(),
            ..default()
        };
        versoes::do_ambiente(&mut hub);
        if hub.lista.editores.is_empty() {
            hub.aba = Aba::Editores;
            versoes::baixar_o_primeiro(&mut hub);
        }
        hub
    }

    fn gravar(&mut self) {
        if let Err(erro) = self.lista.gravar(&self.arquivo) {
            self.mensagem = format!("Erro ao gravar a lista: {erro}");
        }
    }

    /// Inicia o editor no projeto. Devolve se abriu.
    fn abrir(&mut self, indice: usize) -> bool {
        let projeto = &self.lista.projetos[indice];
        let versao = self.lista.resumo(projeto).versao;
        let Some(editor) = self.lista.editor(&versao) else {
            return false;
        };
        let filho = Command::new(&editor.executavel)
            .arg("--projeto")
            .arg(&projeto.pasta)
            // O que for do Hub não passa para o editor.
            .env_remove("CHRONOS_CENA")
            .env_remove("CHRONOS_SCREENSHOT")
            .spawn();
        match filho {
            Ok(filho) => {
                self.abertos.push(filho);
                self.mensagem.clear();
                self.lista.projetos[indice].aberto = agora();
                self.gravar();
                true
            }
            Err(erro) => {
                self.mensagem = format!("Erro ao abrir o editor: {erro}");
                false
            }
        }
    }
}

/// O editor que está na mesma pasta do Hub, como depois de um `cargo build`.
fn vizinho() -> Option<PathBuf> {
    let nome = format!("chronos_engine{}", std::env::consts::EXE_SUFFIX);
    let caminho = std::env::current_exe().ok()?.with_file_name(nome);
    caminho.is_file().then_some(caminho)
}

fn main() {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Chronos Hub".into(),
            resolution: (1000, 640).into(),
            decorations: false,
            ..default()
        }),
        ..default()
    }))
    .add_plugins(EguiPlugin::default())
    .insert_resource(Hub::carregar())
    .add_systems(Startup, |mut commands: Commands| {
        commands.spawn(Camera2d);
    })
    .add_systems(Update, (vigiar_editores, acompanhar_downloads))
    .add_systems(EguiPrimaryContextPass, desenhar);

    // `CHRONOS_SCREENSHOT=hub.png` salva uma imagem e fecha.
    match std::env::var_os("CHRONOS_SCREENSHOT") {
        Some(caminho) => {
            app.insert_resource(Captura(caminho.into()))
                .add_systems(Update, capturar_e_sair);
        }
        // Parado, o Hub quase não gasta processador.
        None => {
            app.insert_resource(WinitSettings::desktop_app());
        }
    }
    app.run();
}

/// Avisa se um editor aberto daqui saiu com erro.
fn vigiar_editores(mut hub: ResMut<Hub>) {
    if hub.abertos.is_empty() {
        return;
    }
    let mut falha = None;
    hub.bypass_change_detection()
        .abertos
        .retain_mut(|filho| match filho.try_wait() {
            Ok(None) => true,
            Ok(Some(status)) => {
                if !status.success() {
                    falha = Some(status);
                }
                false
            }
            Err(_) => false,
        });
    if let Some(status) = falha {
        hub.mensagem = format!("O editor saiu com erro ({status}).");
    }
}

/// Com o índice ou um pacote a caminho, a tela precisa continuar se redesenhando.
fn acompanhar_downloads(mut hub: ResMut<Hub>, mut redesenhar: MessageWriter<RequestRedraw>) {
    if hub.versoes.ocupado() {
        redesenhar.write(RequestRedraw);
        versoes::acompanhar(&mut hub);
    }
}

#[derive(Resource)]
struct Captura(PathBuf);

fn capturar_e_sair(
    mut commands: Commands,
    captura: Res<Captura>,
    mut quadro: Local<u32>,
    mut sair: MessageWriter<AppExit>,
) {
    *quadro += 1;
    if *quadro == 60 {
        let _ = std::fs::remove_file(&captura.0);
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(captura.0.clone()));
    } else if (*quadro > 90 && captura.0.exists()) || *quadro > 600 {
        sair.write(AppExit::Success);
    }
}

fn desenhar(
    mut contexts: EguiContexts,
    mut hub: ResMut<Hub>,
    mut janela: Single<&mut Window>,
    mut sair: MessageWriter<AppExit>,
    mut preparado: Local<bool>,
    mut fundo: ResMut<ClearColor>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if !*preparado {
        aplicar_tema(ctx, hub.tema, &mut fundo);
        *preparado = true;
        // As fontes novas só valem no quadro seguinte.
        return Ok(());
    }
    if hub.tema != tema::atual() {
        aplicar_tema(ctx, hub.tema, &mut fundo);
    }
    let mut tela = egui::Ui::new(
        ctx.clone(),
        "hub".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );

    let tela_cheia = !matches!(janela.mode, WindowMode::Windowed);
    let mut acao_janela = None;
    egui::Panel::top("barra_janela")
        .frame(
            egui::Frame::new()
                .fill(tema::paleta().janela)
                .inner_margin(egui::Margin::symmetric(10, 4)),
        )
        .show_separator_line(true)
        .show(&mut tela, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                        .monospace()
                        .size(11.5)
                        .color(tema::paleta().fraco),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(acao) = tema::controles_da_janela(ui, tela_cheia) {
                        acao_janela = Some(acao);
                    }
                    let largura_livre = ui.available_width();
                    if let Some(acao) = tema::area_de_arrasto_da_janela(ui, largura_livre, 22.0) {
                        acao_janela = Some(acao);
                    }
                });
            });
        });

    if !hub.mensagem.is_empty() {
        egui::Panel::bottom("mensagem")
            .frame(
                egui::Frame::new()
                    .fill(tema::paleta().barra)
                    .stroke(Stroke::new(1.0, tema::paleta().borda))
                    .inner_margin(egui::Margin::symmetric(14, 8)),
            )
            .show(&mut tela, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(tema::paleta().destaque, &hub.mensagem);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if tema::botao_fechar(ui, 20.0, "Fechar aviso").clicked() {
                            hub.mensagem.clear();
                        }
                    });
                });
            });
    }

    egui::Panel::left("menu")
        .exact_size(LARGURA_MENU)
        .frame(
            egui::Frame::new()
                .fill(tema::paleta().barra)
                .stroke(Stroke::new(1.0, tema::paleta().borda))
                .inner_margin(egui::Margin::symmetric(14, 16)),
        )
        .show(&mut tela, |ui| barra_lateral(ui, &mut hub));

    let mut abrir = None;
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(tema::paleta().janela))
        .show(&mut tela, |ui| match hub.aba {
            Aba::Projetos => abrir = projetos(ui, &mut hub),
            Aba::Editores => editores(ui, &mut hub),
        });

    janelas(ctx, &mut hub);
    if abrir.is_some_and(|indice| hub.abrir(indice)) {
        match hub.lista.ao_abrir {
            // Fechar agora interromperia o download.
            AoAbrir::Fechar if !hub.versoes.ocupado() => {
                sair.write(AppExit::Success);
            }
            _ => janela.set_minimized(true),
        }
    }
    if let Some(acao) = acao_janela {
        match acao {
            tema::AcaoDaJanela::Minimizar => janela.set_minimized(true),
            tema::AcaoDaJanela::AlternarTelaCheia => {
                janela.mode = match janela.mode {
                    WindowMode::Windowed => {
                        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                    }
                    _ => WindowMode::Windowed,
                };
            }
            tema::AcaoDaJanela::Fechar => {
                sair.write(AppExit::Success);
            }
            tema::AcaoDaJanela::Arrastar => janela.start_drag_move(),
        }
    }
    if let Some(borda) =
        tema::bordas_de_redimensionamento(ctx, matches!(janela.mode, WindowMode::Windowed))
    {
        janela.start_drag_resize(borda.octante());
    }
    tema::contorno_da_janela(ctx, tela_cheia);
    Ok(())
}

/// Aplica as cores na interface e no fundo da janela.
fn aplicar_tema(ctx: &egui::Context, tema: Tema, fundo: &mut ClearColor) {
    tema::aplicar(ctx, tema);
    let [r, g, b, _] = tema::paleta().janela.to_array();
    fundo.0 = Color::srgb_u8(r, g, b);
}

fn barra_lateral(ui: &mut egui::Ui, hub: &mut Hub) {
    // Identidade Chronos Hub no topo da lateral.
    ui.horizontal(|ui| {
        let (area, _) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
        icone_marca(ui.painter(), area.center());
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new("CHRONOS")
                .font(tema::fonte_forte(15.0))
                .color(tema::paleta().titulo),
        );
        tema::selo(ui, "HUB", tema::paleta().selecao, tema::paleta().destaque);
    });
    ui.add_space(12.0);
    tema::linha(ui);
    ui.add_space(12.0);

    if item_menu(
        ui,
        "Projetos",
        hub.lista.projetos.len(),
        hub.aba == Aba::Projetos,
        IconeMenu::Projetos,
    ) {
        hub.aba = Aba::Projetos;
    }
    ui.add_space(4.0);
    if item_menu(
        ui,
        "Editores",
        hub.lista.editores.len(),
        hub.aba == Aba::Editores,
        IconeMenu::Editores,
    ) {
        hub.aba = Aba::Editores;
    }

    // Empurra as preferências agrupadas para o rodapé da barra lateral.
    let rodape = if hub.lista.padrao.is_empty() {
        152.0
    } else {
        178.0
    };
    let sobra = (ui.available_height() - rodape).max(16.0);
    ui.add_space(sobra);

    egui::Frame::new()
        .fill(tema::paleta().fundo)
        .stroke(Stroke::new(1.0, tema::paleta().borda))
        .corner_radius(6)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("Tema")
                    .size(11.5)
                    .color(tema::paleta().fraco),
            );
            ui.add_space(4.0);
            let mut escolhido = hub.tema;
            ui.horizontal(|ui| {
                tema::segmentos(ui, &mut escolhido, &Tema::OPCOES, tema::paleta().destaque);
            });
            if escolhido != hub.tema {
                hub.tema = escolhido;
                hub.lista.tema = escolhido;
                hub.gravar();
            }
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("Ao abrir um projeto")
                    .size(11.5)
                    .color(tema::paleta().fraco),
            );
            ui.add_space(4.0);
            let mut ao_abrir = hub.lista.ao_abrir;
            let opcoes = [
                (AoAbrir::Minimizar, "Minimizar"),
                (AoAbrir::Fechar, "Fechar"),
            ];
            ui.horizontal(|ui| {
                tema::segmentos(ui, &mut ao_abrir, &opcoes, tema::paleta().destaque);
            });
            if ao_abrir != hub.lista.ao_abrir {
                hub.lista.ao_abrir = ao_abrir;
                hub.gravar();
            }
            if !hub.lista.padrao.is_empty() {
                ui.add_space(8.0);
                tema::linha(ui);
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("Editor padrão: v{}", hub.lista.padrao))
                        .monospace()
                        .size(11.0)
                        .color(tema::paleta().fraco),
                );
            }
        });
}

#[derive(Clone, Copy)]
enum IconeMenu {
    Projetos,
    Editores,
}

fn item_menu(
    ui: &mut egui::Ui,
    texto: &str,
    quantidade: usize,
    ativo: bool,
    icone: IconeMenu,
) -> bool {
    let tamanho = vec2(ui.available_width(), 34.0);
    let (area, resposta) = ui.allocate_exact_size(tamanho, egui::Sense::click());
    let sobre = resposta.hovered() || resposta.has_focus();
    let pintor = ui.painter();
    if ativo {
        pintor.rect_filled(area, 6.0, tema::paleta().selecao);
        let barra =
            egui::Rect::from_min_size(area.min + vec2(0.0, 5.0), vec2(2.5, area.height() - 10.0));
        pintor.rect_filled(barra, 1.5, tema::paleta().destaque);
    } else if sobre {
        pintor.rect_filled(area, 6.0, tema::paleta().cartao);
    }

    let cor_icone = if ativo {
        tema::paleta().destaque
    } else {
        tema::paleta().fraco
    };
    let cor_texto = if ativo {
        tema::paleta().titulo
    } else if sobre {
        tema::paleta().texto
    } else {
        tema::paleta().fraco
    };
    desenhar_icone_menu(
        pintor,
        area.left_center() + vec2(18.0, 0.0),
        icone,
        cor_icone,
    );
    pintor.text(
        area.left_center() + vec2(34.0, 0.0),
        egui::Align2::LEFT_CENTER,
        texto,
        tema::fonte_forte(13.0),
        cor_texto,
    );

    // Contador à direita.
    let num = quantidade.to_string();
    let fonte_num = egui::FontId::monospace(11.0);
    let letras = pintor.layout_no_wrap(num, fonte_num, Color32::PLACEHOLDER);
    let pill_w = (letras.size().x + 12.0).max(22.0);
    let pill = egui::Rect::from_center_size(
        area.right_center() - vec2(pill_w * 0.5 + 8.0, 0.0),
        vec2(pill_w, 18.0),
    );
    let fundo_pill = if ativo {
        tema::paleta().destaque.gamma_multiply(0.22)
    } else {
        tema::paleta().campo
    };
    let cor_num = if ativo {
        tema::paleta().destaque
    } else {
        tema::paleta().fraco
    };
    pintor.rect_filled(pill, 9.0, fundo_pill);
    pintor.galley(
        pos2(
            pill.center().x - letras.size().x / 2.0,
            pill.center().y - letras.size().y / 2.0,
        ),
        letras,
        cor_num,
    );
    resposta.clicked()
}

fn icone_marca(pintor: &egui::Painter, c: egui::Pos2) {
    pintor.circle_stroke(c, 8.5, Stroke::new(1.6, tema::paleta().destaque));
    pintor.line_segment(
        [c, c + vec2(0.0, -4.5)],
        Stroke::new(1.6, tema::paleta().destaque),
    );
    pintor.line_segment(
        [c, c + vec2(4.0, 2.0)],
        Stroke::new(1.5, tema::paleta().texto),
    );
    pintor.circle_filled(c, 1.5, tema::paleta().destaque);
}

fn desenhar_icone_menu(pintor: &egui::Painter, c: egui::Pos2, icone: IconeMenu, cor: Color32) {
    let traco = Stroke::new(1.4, cor);
    match icone {
        IconeMenu::Projetos => {
            for (dx, dy) in [(-4.0, -4.0), (1.5, -4.0), (-4.0, 1.5), (1.5, 1.5)] {
                let r = egui::Rect::from_min_size(c + vec2(dx, dy), vec2(3.5, 3.5));
                pintor.rect_stroke(r, 1.0, traco, egui::StrokeKind::Inside);
            }
        }
        IconeMenu::Editores => {
            let topo = egui::Rect::from_center_size(c + vec2(0.0, -3.5), vec2(11.0, 4.0));
            let base = egui::Rect::from_center_size(c + vec2(0.0, 3.0), vec2(11.0, 4.0));
            pintor.rect_stroke(topo, 1.5, traco, egui::StrokeKind::Inside);
            pintor.rect_stroke(base, 1.5, traco, egui::StrokeKind::Inside);
        }
    }
}

/// Centraliza um bloco de até `LARGURA_MAXIMA` sem usar `ui.horizontal`,
/// preservando a largura e o scroll da área inteira.
fn centralizar(ui: &mut egui::Ui, conteudo: impl FnOnce(&mut egui::Ui)) {
    let disponivel = ui.available_width();
    let largura = (disponivel - 48.0).clamp(320.0, LARGURA_MAXIMA);
    let folga = ((disponivel - largura) * 0.5).max(0.0);
    let topo = ui.cursor().top();
    let base = ui.available_rect_before_wrap().bottom().max(topo);
    let area = egui::Rect::from_min_max(
        pos2(ui.cursor().left() + folga, topo),
        pos2(ui.cursor().left() + folga + largura, base),
    );
    let resp = ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        ui.set_width(largura);
        conteudo(ui);
    });
    let altura = (resp.response.rect.bottom() - topo).max(0.0);
    ui.advance_cursor_after_rect(egui::Rect::from_min_size(
        pos2(ui.cursor().left(), topo),
        vec2(disponivel, altura),
    ));
}

/// Devolve o índice do projeto que se pediu para abrir.
/// Botão vetorial de estrela para fixar/desafixar um projeto no topo.
fn botao_favorito(ui: &mut egui::Ui, favorito: bool) -> egui::Response {
    let (area, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::click());
    let sobre = resp.hovered() || resp.has_focus();
    let t = ui.ctx().animate_bool(resp.id, sobre);
    let p = tema::paleta();
    if t > 0.01 {
        ui.painter()
            .rect_filled(area, 5.0, p.botao_sobre.gamma_multiply(t));
    }
    let cor = if favorito {
        p.destaque
    } else {
        p.fraco.lerp_to_gamma(p.destaque, t)
    };
    let c = area.center();
    let r_ext = 6.2;
    let r_int = 2.8;
    let mut pontos = Vec::with_capacity(10);
    for i in 0..10 {
        let ang = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
        let r = if i % 2 == 0 { r_ext } else { r_int };
        pontos.push(pos2(c.x + r * ang.cos(), c.y + r * ang.sin()));
    }
    let pintor = ui.painter();
    if favorito {
        pintor.add(egui::Shape::convex_polygon(pontos, cor, Stroke::NONE));
    } else {
        pontos.push(pontos[0]);
        pintor.add(egui::Shape::line(pontos, Stroke::new(1.3, cor)));
    }
    let dica = if favorito {
        "Desafixar do topo"
    } else {
        "Fixar no topo"
    };
    resp.on_hover_text(dica)
}

fn projetos(ui: &mut egui::Ui, hub: &mut Hub) -> Option<usize> {
    let total = hub.lista.projetos.len();
    let subtitulo = match total {
        0 => "Crie um projeto ou adicione uma pasta existente".to_string(),
        1 => "1 projeto recente".to_string(),
        n => format!("{n} projetos recentes"),
    };
    ui.add_space(24.0);
    centralizar(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new("Projetos")
                        .font(tema::fonte_forte(20.0))
                        .color(tema::paleta().titulo),
                );
                ui.label(
                    egui::RichText::new(subtitulo)
                        .size(12.0)
                        .color(tema::paleta().fraco),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let tem_editor = !hub.lista.editores.is_empty();
                let novo = tema::botao_destaque(ui, "+ Novo projeto", tem_editor)
                    .on_disabled_hover_text("Adicione um editor primeiro");
                if novo.clicked() {
                    hub.mensagem.clear();
                    hub.janela = Janela::Novo {
                        nome: String::new(),
                        onde: "~/Jogos".into(),
                        versao: hub.lista.padrao.clone(),
                        modo_2d: false,
                        versionamento: Versionamento::Nenhum,
                        modelo: None,
                    };
                }
                let adicionar = egui::Button::new("Adicionar do disco...")
                    .min_size(vec2(0.0, 26.0))
                    .corner_radius(5);
                if ui.add(adicionar).clicked() {
                    hub.mensagem.clear();
                    hub.janela = Janela::AdicionarProjeto(String::new());
                }
            });
        });

        ui.add_space(16.0);
        if !hub.lista.projetos.is_empty() {
            ui.add_sized(
                [ui.available_width(), 28.0],
                egui::TextEdit::singleline(&mut hub.busca)
                    .hint_text("Filtrar projetos por nome ou pasta...")
                    .margin(egui::Margin::symmetric(10, 5)),
            );
            ui.add_space(12.0);
        }
    });

    if hub.lista.projetos.is_empty() {
        centralizar(ui, |ui| {
            estado_vazio(
                ui,
                "Nenhum projeto por aqui ainda",
                "Crie seu primeiro projeto ou adicione uma pasta que já tenha assets/.",
            );
        });
        return None;
    }

    let filtro = hub.busca.trim().to_lowercase();
    // Fixados primeiro, depois os abertos por último.
    let mut ordem: Vec<usize> = (0..hub.lista.projetos.len()).collect();
    ordem.sort_by_key(|&i| {
        (
            !hub.lista.projetos[i].favorito,
            std::cmp::Reverse(hub.lista.projetos[i].aberto),
        )
    });
    let (mut abrir, mut remover, mut escolhida, mut alternar_fav) = (None, None, None, None);
    let mut mostrados = 0usize;

    egui::ScrollArea::vertical()
        .id_salt("lista_projetos")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            centralizar(ui, |ui| {
                for i in ordem {
                    let projeto = &hub.lista.projetos[i];
                    let resumo = hub.lista.resumo(projeto);
                    let caminho_str = projeto.pasta.display().to_string();
                    if !filtro.is_empty()
                        && !resumo.nome.to_lowercase().contains(&filtro)
                        && !caminho_str.to_lowercase().contains(&filtro)
                    {
                        continue;
                    }
                    mostrados += 1;
                    let editor = hub.lista.editor(&resumo.versao);
                    let alerta = if resumo.sumiu {
                        Some((
                            "A pasta do projeto não foi encontrada.".to_string(),
                            tema::paleta().perigo,
                        ))
                    } else if editor.is_none() {
                        let msg = if resumo.versao.is_empty() {
                            "Nenhum editor instalado. Veja a aba Editores.".to_string()
                        } else {
                            format!("O editor {} não está instalado.", resumo.versao)
                        };
                        Some((msg, tema::paleta().destaque))
                    } else {
                        None
                    };

                    let id_hover = ui.id().with(("proj_hover", i));
                    let antes_t: f32 = ui.ctx().data(|d| d.get_temp(id_hover)).unwrap_or(0.0);
                    let cor_borda = tema::paleta()
                        .borda
                        .lerp_to_gamma(tema::paleta().destaque.gamma_multiply(0.7), antes_t);
                    let resp_cartao = tema::cartao()
                        .stroke(Stroke::new(1.0, cor_borda))
                        .inner_margin(egui::Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                // Emblema com a inicial do projeto.
                                let inicial = resumo
                                    .nome
                                    .chars()
                                    .next()
                                    .map(|c| c.to_uppercase().to_string())
                                    .unwrap_or_else(|| "P".into());
                                let cor_emblema = if resumo.sumiu {
                                    tema::paleta().perigo
                                } else {
                                    tema::paleta().destaque
                                };
                                emblema(ui, &inicial, cor_emblema);
                                ui.add_space(6.0);

                                // Informações do projeto à esquerda.
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(&resumo.nome)
                                                .font(tema::fonte_forte(14.5))
                                                .color(tema::paleta().titulo),
                                        );
                                        let modo = if resumo.modo_2d { "2D" } else { "3D" };
                                        tema::selo(
                                            ui,
                                            modo,
                                            tema::paleta().selecao,
                                            tema::paleta().destaque,
                                        );
                                        if let Some(versao) = &resumo.versionamento {
                                            tema::selo(
                                                ui,
                                                versao,
                                                tema::paleta().botao,
                                                tema::paleta().prefab,
                                            );
                                        }
                                        let quando =
                                            dados::ha_quanto_tempo(projeto.aberto, agora());
                                        tema::selo(
                                            ui,
                                            &quando,
                                            tema::paleta().botao,
                                            tema::paleta().fraco,
                                        );
                                    });
                                    ui.add_space(2.0);
                                    ui.label(
                                        egui::RichText::new(&caminho_str)
                                            .monospace()
                                            .size(11.5)
                                            .color(tema::paleta().fraco),
                                    );
                                    if let Some((msg, cor)) = &alerta {
                                        ui.add_space(3.0);
                                        ui.colored_label(*cor, msg);
                                    }
                                });

                                // Ações alinhadas à direita.
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if tema::botao_fechar(ui, 26.0, "Remover da lista")
                                            .clicked()
                                        {
                                            remover = Some(i);
                                        }
                                        if botao_favorito(ui, projeto.favorito).clicked() {
                                            alternar_fav = Some(i);
                                        }
                                        let existe = !resumo.sumiu;
                                        let pasta = egui::Button::new("Pasta")
                                            .min_size(vec2(0.0, 26.0))
                                            .corner_radius(5);
                                        if ui
                                            .add_enabled(existe, pasta)
                                            .on_hover_text("Mostrar na pasta")
                                            .clicked()
                                            && let Err(erro) = mostrar(&projeto.pasta)
                                        {
                                            hub.mensagem = erro;
                                        }
                                        let pode = existe && editor.is_some();
                                        if tema::botao_destaque(ui, "Abrir", pode).clicked() {
                                            abrir = Some(i);
                                        }
                                        let atual =
                                            editor.map_or(resumo.versao.as_str(), |e| &e.versao);
                                        let texto_versao = if atual.is_empty() {
                                            "Sem editor".to_string()
                                        } else {
                                            format!("v{atual}")
                                        };
                                        egui::ComboBox::from_id_salt(("versao", i))
                                            .selected_text(texto_versao)
                                            .width(84.0)
                                            .show_ui(ui, |ui| {
                                                for e in &hub.lista.editores {
                                                    if ui
                                                        .selectable_label(
                                                            e.versao == atual,
                                                            format!("v{}", e.versao),
                                                        )
                                                        .clicked()
                                                        && e.versao != atual
                                                    {
                                                        escolhida = Some((i, e.versao.clone()));
                                                    }
                                                }
                                            });
                                    },
                                );
                            });
                        })
                        .response;
                    let t_hover = ui
                        .ctx()
                        .animate_bool(id_hover.with("anim"), resp_cartao.contains_pointer());
                    ui.ctx().data_mut(|d| d.insert_temp(id_hover, t_hover));
                    ui.add_space(8.0);
                }
                if mostrados == 0 {
                    ui.add_space(8.0);
                    ui.weak("Nenhum projeto corresponde ao filtro.");
                }
                ui.add_space(16.0);
            });
        });

    if let Some(i) = alternar_fav {
        hub.lista.projetos[i].favorito = !hub.lista.projetos[i].favorito;
        hub.gravar();
    }
    if let Some((i, versao)) = escolhida {
        hub.lista.projetos[i].versao = Some(versao);
        hub.gravar();
    }
    if let Some(i) = remover {
        hub.lista.projetos.remove(i);
        hub.gravar();
        // Os índices mudaram.
        return None;
    }
    abrir
}

fn editores(ui: &mut egui::Ui, hub: &mut Hub) {
    let total = hub.lista.editores.len();
    let subtitulo = match total {
        0 => "Nenhuma instalação configurada".to_string(),
        1 => "1 versão instalada".to_string(),
        n => format!("{n} versões instaladas"),
    };
    ui.add_space(24.0);
    centralizar(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new("Editores")
                        .font(tema::fonte_forte(20.0))
                        .color(tema::paleta().titulo),
                );
                ui.label(
                    egui::RichText::new(subtitulo)
                        .size(12.0)
                        .color(tema::paleta().fraco),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if tema::botao_destaque(ui, "+ Adicionar editor", true).clicked() {
                    hub.mensagem.clear();
                    hub.janela = Janela::AdicionarEditor(String::new());
                }
            });
        });
        ui.add_space(16.0);
    });

    let (mut remover, mut padrao) = (None, None);
    egui::ScrollArea::vertical()
        .id_salt("lista_editores")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            centralizar(ui, |ui| {
                if hub.lista.editores.is_empty() {
                    estado_vazio(
                        ui,
                        "Nenhum editor instalado",
                        "Baixe uma versão abaixo ou adicione um executável.",
                    );
                }
                for editor in &hub.lista.editores {
                    let existe = editor.executavel.is_file();
                    let e_padrao = editor.versao == hub.lista.padrao;
                    tema::cartao()
                        .inner_margin(egui::Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let cor = if existe {
                                    tema::paleta().destaque
                                } else {
                                    tema::paleta().perigo
                                };
                                emblema(ui, "C", cor);
                                ui.add_space(6.0);
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Chronos {}",
                                                editor.versao
                                            ))
                                            .font(tema::fonte_forte(14.5))
                                            .color(tema::paleta().titulo),
                                        );
                                        if e_padrao {
                                            tema::selo(
                                                ui,
                                                "Padrão",
                                                tema::paleta().selecao,
                                                tema::paleta().destaque,
                                            );
                                        }
                                    });
                                    ui.add_space(2.0);
                                    ui.label(
                                        egui::RichText::new(
                                            editor.executavel.display().to_string(),
                                        )
                                        .monospace()
                                        .size(11.5)
                                        .color(tema::paleta().fraco),
                                    );
                                    if !existe {
                                        ui.add_space(3.0);
                                        ui.colored_label(
                                            tema::paleta().perigo,
                                            "O executável não foi encontrado.",
                                        );
                                    }
                                });

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if tema::botao_fechar(ui, 26.0, "Remover da lista")
                                            .clicked()
                                        {
                                            remover = Some(editor.versao.clone());
                                        }
                                        if !e_padrao {
                                            let definir = egui::Button::new("Definir como padrão")
                                                .min_size(vec2(0.0, 26.0))
                                                .corner_radius(5);
                                            if ui.add(definir).clicked() {
                                                padrao = Some(editor.versao.clone());
                                            }
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(8.0);
                }
                versoes::desenhar(ui, hub);
                ui.add_space(16.0);
            });
        });

    if let Some(versao) = padrao {
        hub.lista.padrao = versao;
        hub.gravar();
    }
    if let Some(versao) = remover {
        hub.lista.remover_editor(&versao);
        hub.gravar();
    }
}

/// Monograma quadrado à esquerda de cada cartão.
fn emblema(ui: &mut egui::Ui, letra: &str, cor: Color32) {
    let (area, _) = ui.allocate_exact_size(vec2(40.0, 40.0), egui::Sense::hover());
    let pintor = ui.painter();
    pintor.rect_filled(area, 8.0, cor.gamma_multiply(0.14));
    pintor.rect_stroke(
        area,
        8.0,
        Stroke::new(1.0, cor.gamma_multiply(0.45)),
        egui::StrokeKind::Inside,
    );
    pintor.text(
        area.center(),
        egui::Align2::CENTER_CENTER,
        letra,
        tema::fonte_forte(17.0),
        cor,
    );
}

fn estado_vazio(ui: &mut egui::Ui, titulo: &str, descricao: &str) {
    let resp = egui::Frame::new()
        .fill(tema::paleta().fundo)
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(24, 32))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(titulo)
                        .font(tema::fonte_forte(15.0))
                        .color(tema::paleta().texto),
                );
                ui.add_space(4.0);
                ui.label(egui::RichText::new(descricao).color(tema::paleta().fraco));
            });
        })
        .response;
    tema::tracejado(ui.painter(), resp.rect, false);
}

fn janelas(ctx: &egui::Context, hub: &mut Hub) {
    if matches!(hub.janela, Janela::Nenhuma) {
        return;
    }
    let mut janela = std::mem::take(&mut hub.janela);
    let mut modelos = Vec::new();
    if let Janela::Novo {
        versao,
        modo_2d,
        modelo,
        ..
    } = &mut janela
    {
        if let Some(editor) = hub.lista.editor(versao) {
            modelos = hub
                .modelos
                .entry(editor.versao.clone())
                .or_insert_with(|| dados::modelos(editor))
                .clone();
        }
        match modelos.iter().find(|m| Some(&m.chave) == modelo.as_ref()) {
            Some(escolhido) => *modo_2d = escolhido.modo_2d,
            // Outro editor pode ter outros modelos.
            None => *modelo = modelos.first().map(|m| m.chave.clone()),
        }
    }
    let (mut confirmar, mut cancelar) = (false, false);
    let modal = tema::modal("janela").show(ctx, |ui| {
        ui.set_width(tema::largura_modal(ctx, 460.0));
        let (titulo, subtitulo) = match &janela {
            Janela::Novo { .. } => ("Novo projeto", Some("Cria a pasta e configura o editor")),
            Janela::AdicionarProjeto(_) => (
                "Adicionar projeto",
                Some("Pasta do projeto (a que contém assets/)"),
            ),
            Janela::AdicionarEditor(_) => (
                "Adicionar editor",
                Some("Pasta instalada ou executável do editor"),
            ),
            Janela::Nenhuma => ("", None),
        };
        cancelar |= tema::cabecalho_modal(ui, titulo, subtitulo, true);
        let altura = tema::altura_corpo_modal(ctx, 360.0, 210.0);
        let botao = egui::ScrollArea::vertical()
            .id_salt(("hub_modal_scroll", titulo))
            .min_scrolled_height(0.0)
            .auto_shrink([false, true])
            .max_height(altura)
            .show(ui, |ui| match &mut janela {
                Janela::Novo {
                    nome,
                    onde,
                    versao,
                    modo_2d,
                    versionamento,
                    modelo,
                } => {
                    ui.label(egui::RichText::new("Nome").color(tema::paleta().fraco));
                    campo(ui, nome, "Meu Jogo");
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("Criar dentro da pasta").color(tema::paleta().fraco),
                    );
                    campo_de_caminho(ui, onde, "~/Jogos", &[("Escolher...", Alvo::Pasta)]);
                    ui.add_space(6.0);
                    if modelos.is_empty() {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Tipo").color(tema::paleta().fraco));
                            tema::segmentos(
                                ui,
                                modo_2d,
                                &[(false, "3D"), (true, "2D")],
                                tema::paleta().destaque,
                            );
                        });
                    } else {
                        ui.label(egui::RichText::new("Começar de").color(tema::paleta().fraco));
                        for m in &modelos {
                            ui.radio_value(modelo, Some(m.chave.clone()), &m.titulo)
                                .on_hover_text(&m.descricao);
                        }
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Versionamento").color(tema::paleta().fraco));
                        tema::segmentos(
                            ui,
                            versionamento,
                            &[
                                (Versionamento::Nenhum, "Nenhum"),
                                (Versionamento::Git, "Git"),
                                (Versionamento::Plastic, "Plastic SCM"),
                            ],
                            tema::paleta().destaque,
                        );
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Editor").color(tema::paleta().fraco));
                        egui::ComboBox::from_id_salt("versao-nova")
                            .selected_text(format!("v{versao}"))
                            .show_ui(ui, |ui| {
                                for e in &hub.lista.editores {
                                    ui.selectable_value(
                                        versao,
                                        e.versao.clone(),
                                        format!("v{}", e.versao),
                                    );
                                }
                            });
                    });
                    "Criar projeto"
                }
                Janela::AdicionarProjeto(caminho) => {
                    campo_de_caminho(
                        ui,
                        caminho,
                        "~/Jogos/MeuJogo",
                        &[("Escolher...", Alvo::Pasta)],
                    );
                    "Adicionar"
                }
                Janela::AdicionarEditor(caminho) => {
                    campo_de_caminho(
                        ui,
                        caminho,
                        "~/Chronos/0.1.0",
                        &[
                            ("Pasta...", Alvo::Pasta),
                            ("Arquivo...", Alvo::Arquivo(&[])),
                        ],
                    );
                    "Adicionar"
                }
                Janela::Nenhuma => "",
            })
            .inner;
        if !hub.mensagem.is_empty() {
            ui.add_space(6.0);
            ui.colored_label(tema::paleta().perigo, &hub.mensagem);
        }
        tema::rodape_modal(ui, |ui| {
            confirmar = tema::botao_destaque(ui, botao, true).clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Enter));
            cancelar |= tema::botao_secundario(ui, "Cancelar").clicked();
        });
    });
    if cancelar || modal.should_close() {
        hub.mensagem.clear();
        return;
    }
    if confirmar {
        match concluir(&mut hub.lista, &janela) {
            Ok(()) => {
                hub.mensagem.clear();
                hub.gravar();
                return;
            }
            Err(erro) => hub.mensagem = format!("Erro: {erro}"),
        }
    }
    hub.janela = janela;
}

fn campo(ui: &mut egui::Ui, texto: &mut String, dica: &str) {
    ui.add_sized(
        [ui.available_width(), 26.0],
        egui::TextEdit::singleline(texto)
            .hint_text(dica)
            .margin(egui::Margin::symmetric(8, 4)),
    );
}

fn campo_de_caminho(ui: &mut egui::Ui, texto: &mut String, dica: &str, alvos: &[(&str, Alvo)]) {
    seletor::campo(ui, texto, dica, alvos, dados::casa());
}

fn concluir(lista: &mut Lista, janela: &Janela) -> Result<(), String> {
    match janela {
        Janela::Novo {
            nome,
            onde,
            versao,
            modo_2d,
            versionamento,
            modelo,
        } => {
            let editor = lista.editor(versao).ok_or("escolha um editor")?;
            let pasta = dados::criar_projeto(
                editor,
                &dados::expandir(onde),
                nome,
                *modo_2d,
                *versionamento,
                modelo.as_deref(),
            )?;
            lista.adicionar_projeto(&pasta)?;
        }
        Janela::AdicionarProjeto(caminho) => {
            lista.adicionar_projeto(&dados::expandir(caminho))?;
        }
        Janela::AdicionarEditor(caminho) => {
            lista.adicionar_editor(dados::ler_editor(&dados::expandir(caminho))?);
        }
        Janela::Nenhuma => {}
    }
    Ok(())
}

/// Abre a pasta no gerenciador de arquivos do sistema.
fn mostrar(pasta: &Path) -> Result<(), String> {
    let programa = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    Command::new(programa)
        .arg(pasta)
        .spawn()
        .map(|mut filho| {
            std::thread::spawn(move || filho.wait());
        })
        .map_err(|e| format!("Erro ao abrir a pasta: {e}"))
}
