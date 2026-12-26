//! Chronos Hub: a lista de projetos e de editores. Abrir um projeto inicia o
//! editor da versão dele, apontando para a pasta.

mod dados;
// O tema é o do editor; o Hub não usa todas as peças.
#[allow(dead_code)]
#[path = "../../src/editor/tema.rs"]
mod tema;

use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
};

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    winit::WinitSettings,
};
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};

use dados::{AoAbrir, Lista, agora};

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
    },
    AdicionarProjeto(String),
    AdicionarEditor(String),
}

#[derive(Resource, Default)]
struct Hub {
    lista: Lista,
    arquivo: PathBuf,
    aba: Aba,
    janela: Janela,
    /// Erro ou notícia da última ação.
    mensagem: String,
    abertos: Vec<Child>,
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
        Self {
            lista,
            arquivo,
            aba,
            mensagem: aviso.unwrap_or_default(),
            ..default()
        }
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

/// O editor que está na mesma pasta do Hub.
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
            resolution: (900, 600).into(),
            ..default()
        }),
        ..default()
    }))
    .add_plugins(EguiPlugin::default())
    .insert_resource(ClearColor(Color::srgb_u8(20, 22, 26)))
    .insert_resource(Hub::carregar())
    .add_systems(Startup, |mut commands: Commands| {
        commands.spawn(Camera2d);
    })
    .add_systems(Update, vigiar_editores)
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
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if !*preparado {
        tema::aplicar(ctx);
        *preparado = true;
        // As fontes novas só valem no quadro seguinte.
        return Ok(());
    }
    let mut tela = egui::Ui::new(
        ctx.clone(),
        "hub".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    egui::Panel::top("barra")
        .frame(tema::barra())
        .show(&mut tela, |ui| {
            ui.horizontal(|ui| {
                ui.label(tema::titulo("Chronos Hub"));
                ui.add_space(12.0);
                let abas = [(Aba::Projetos, "Projetos"), (Aba::Editores, "Editores")];
                tema::segmentos(ui, &mut hub.aba, &abas, tema::DESTAQUE);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut ao_abrir = hub.lista.ao_abrir;
                    let opcoes = [
                        (AoAbrir::Minimizar, "Minimizar"),
                        (AoAbrir::Fechar, "Fechar"),
                    ];
                    tema::segmentos(ui, &mut ao_abrir, &opcoes, tema::TEXTO);
                    ui.weak("Ao abrir um projeto:");
                    if ao_abrir != hub.lista.ao_abrir {
                        hub.lista.ao_abrir = ao_abrir;
                        hub.gravar();
                    }
                });
            });
        });
    if !hub.mensagem.is_empty() {
        egui::Panel::bottom("mensagem")
            .frame(tema::barra())
            .show(&mut tela, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Fechar").clicked() {
                        hub.mensagem.clear();
                    }
                    ui.colored_label(tema::DESTAQUE, &hub.mensagem);
                });
            });
    }
    let mut abrir = None;
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(tema::JANELA).inner_margin(12))
        .show(&mut tela, |ui| match hub.aba {
            Aba::Projetos => abrir = projetos(ui, &mut hub),
            Aba::Editores => editores(ui, &mut hub),
        });
    janelas(ctx, &mut hub);
    if abrir.is_some_and(|indice| hub.abrir(indice)) {
        match hub.lista.ao_abrir {
            AoAbrir::Minimizar => janela.set_minimized(true),
            AoAbrir::Fechar => {
                sair.write(AppExit::Success);
            }
        }
    }
    Ok(())
}

/// Devolve o índice do projeto que se pediu para abrir.
fn projetos(ui: &mut egui::Ui, hub: &mut Hub) -> Option<usize> {
    ui.horizontal(|ui| {
        let tem_editor = !hub.lista.editores.is_empty();
        let novo = ui
            .add_enabled(tem_editor, egui::Button::new("Novo projeto..."))
            .on_disabled_hover_text("Adicione um editor primeiro");
        if novo.clicked() {
            hub.mensagem.clear();
            hub.janela = Janela::Novo {
                nome: String::new(),
                onde: "~/Jogos".into(),
                versao: hub.lista.padrao.clone(),
            };
        }
        if ui.button("Adicionar do disco...").clicked() {
            hub.mensagem.clear();
            hub.janela = Janela::AdicionarProjeto(String::new());
        }
    });
    ui.add_space(8.0);
    if hub.lista.projetos.is_empty() {
        ui.weak("Nenhum projeto ainda. Crie um ou adicione uma pasta que já exista.");
        return None;
    }
    // Os abertos por último vêm primeiro.
    let mut ordem: Vec<usize> = (0..hub.lista.projetos.len()).collect();
    ordem.sort_by_key(|&i| std::cmp::Reverse(hub.lista.projetos[i].aberto));
    let (mut abrir, mut remover, mut escolhida) = (None, None, None);
    egui::ScrollArea::vertical().show(ui, |ui| {
        for i in ordem {
            let projeto = &hub.lista.projetos[i];
            let resumo = hub.lista.resumo(projeto);
            let editor = hub.lista.editor(&resumo.versao);
            tema::cartao().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(tema::titulo(&resumo.nome));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Remover da lista").clicked() {
                            remover = Some(i);
                        }
                        let existe = !resumo.sumiu;
                        let pasta = egui::Button::new("Mostrar na pasta");
                        if ui.add_enabled(existe, pasta).clicked()
                            && let Err(erro) = mostrar(&projeto.pasta)
                        {
                            hub.mensagem = erro;
                        }
                        let pode = existe && editor.is_some();
                        if ui.add_enabled(pode, egui::Button::new("Abrir")).clicked() {
                            abrir = Some(i);
                        }
                        let atual = editor.map_or(resumo.versao.as_str(), |e| &e.versao);
                        egui::ComboBox::from_id_salt(("versao", i))
                            .selected_text(atual)
                            .width(90.0)
                            .show_ui(ui, |ui| {
                                for e in &hub.lista.editores {
                                    if ui.selectable_label(e.versao == atual, &e.versao).clicked()
                                        && e.versao != atual
                                    {
                                        escolhida = Some((i, e.versao.clone()));
                                    }
                                }
                            });
                        ui.weak("Editor:");
                    });
                });
                ui.weak(projeto.pasta.display().to_string());
                let quando = dados::ha_quanto_tempo(projeto.aberto, agora());
                ui.weak(format!("Última abertura: {quando}"));
                if resumo.sumiu {
                    ui.colored_label(tema::DESTAQUE, "A pasta do projeto não foi encontrada.");
                } else if editor.is_none() {
                    let aviso = if resumo.versao.is_empty() {
                        "Nenhum editor instalado. Veja a aba Editores.".to_string()
                    } else {
                        format!("O editor {} não está instalado.", resumo.versao)
                    };
                    ui.colored_label(tema::DESTAQUE, aviso);
                }
            });
            ui.add_space(6.0);
        }
    });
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
    if ui.button("Adicionar editor...").clicked() {
        hub.mensagem.clear();
        hub.janela = Janela::AdicionarEditor(String::new());
    }
    ui.add_space(8.0);
    if hub.lista.editores.is_empty() {
        ui.weak("Nenhum editor. Instale um com: chronos_engine --instalar <pasta>");
        return;
    }
    let (mut remover, mut padrao) = (None, None);
    egui::ScrollArea::vertical().show(ui, |ui| {
        for editor in &hub.lista.editores {
            tema::cartao().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(tema::titulo(format!("Chronos {}", editor.versao)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Remover da lista").clicked() {
                            remover = Some(editor.versao.clone());
                        }
                        let e_padrao = editor.versao == hub.lista.padrao;
                        if ui.radio(e_padrao, "Padrão dos projetos novos").clicked() {
                            padrao = Some(editor.versao.clone());
                        }
                    });
                });
                ui.weak(editor.executavel.display().to_string());
                if !editor.executavel.is_file() {
                    ui.colored_label(tema::DESTAQUE, "O executável não foi encontrado.");
                }
            });
            ui.add_space(6.0);
        }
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

fn janelas(ctx: &egui::Context, hub: &mut Hub) {
    if matches!(hub.janela, Janela::Nenhuma) {
        return;
    }
    let mut janela = std::mem::take(&mut hub.janela);
    let (mut confirmar, mut cancelar) = (false, false);
    let modal = egui::Modal::new("janela".into())
        .frame(tema::cartao().inner_margin(12))
        .show(ctx, |ui| {
            ui.set_width(440.0);
            let botao = match &mut janela {
                Janela::Novo { nome, onde, versao } => {
                    ui.label(tema::titulo("Novo projeto"));
                    ui.label("Nome");
                    campo(ui, nome, "Meu Jogo");
                    ui.label("Criar dentro da pasta");
                    campo(ui, onde, "~/Jogos");
                    ui.horizontal(|ui| {
                        ui.label("Editor");
                        egui::ComboBox::from_id_salt("versao-nova")
                            .selected_text(versao.as_str())
                            .show_ui(ui, |ui| {
                                for e in &hub.lista.editores {
                                    ui.selectable_value(versao, e.versao.clone(), &e.versao);
                                }
                            });
                    });
                    "Criar"
                }
                Janela::AdicionarProjeto(caminho) => {
                    ui.label(tema::titulo("Adicionar projeto"));
                    ui.label("Pasta do projeto (a que tem assets/)");
                    campo(ui, caminho, "~/Jogos/MeuJogo");
                    "Adicionar"
                }
                Janela::AdicionarEditor(caminho) => {
                    ui.label(tema::titulo("Adicionar editor"));
                    ui.label("Pasta instalada ou executável do editor");
                    campo(ui, caminho, "~/Chronos/0.1.0");
                    "Adicionar"
                }
                Janela::Nenhuma => "",
            };
            if !hub.mensagem.is_empty() {
                ui.colored_label(tema::DESTAQUE, &hub.mensagem);
            }
            ui.horizontal(|ui| {
                confirmar =
                    ui.button(botao).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
                cancelar = ui.button("Cancelar").clicked();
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
    ui.add(
        egui::TextEdit::singleline(texto)
            .hint_text(dica)
            .desired_width(f32::INFINITY),
    );
}

fn concluir(lista: &mut Lista, janela: &Janela) -> Result<(), String> {
    match janela {
        Janela::Novo { nome, onde, versao } => {
            let editor = lista.editor(versao).ok_or("escolha um editor")?;
            let pasta = dados::criar_projeto(editor, &dados::expandir(onde), nome)?;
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
