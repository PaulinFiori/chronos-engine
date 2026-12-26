//! Painel Projeto (árvore de arquivos e Console) e o inspetor de arquivos.

use std::path::{Path, PathBuf};

use bevy_egui::egui::{self, Color32};

use super::tema;
use crate::{
    cena::{ArquivoDaCena, VersaoDosMateriais},
    console::Console,
    projeto::{Item, Material, Projeto},
};

#[derive(Default)]
pub struct Painel {
    console: bool,
    selecionado: Option<PathBuf>,
    /// Janela de nome aberta: onde criar, o quê, e o texto digitado.
    criando: Option<(PathBuf, Item, String)>,
    excluindo: Option<PathBuf>,
    /// Script aberto no inspetor e o texto ainda não salvo.
    rascunho: Option<(PathBuf, String)>,
}

impl Painel {
    pub fn selecionado(&self) -> Option<&Path> {
        self.selecionado.as_deref()
    }

    pub fn selecionar(&mut self, caminho: PathBuf) {
        self.selecionado = Some(caminho);
    }

    pub fn mostrar_console(&mut self) {
        self.console = true;
    }

    pub fn mostrar_projeto(&mut self) {
        self.console = false;
    }

    /// Abre a janela de nome para um item novo na pasta selecionada.
    pub fn criar(&mut self, item: Item, projeto: &Projeto) {
        let pasta = pasta_de_destino(self, projeto);
        self.criando = Some((pasta, item, String::new()));
    }
}

pub enum Pedido {
    /// Um arquivo foi clicado: o inspetor deve mostrá-lo.
    Selecionar,
    Abrir(PathBuf),
}

pub fn desenhar(
    ui: &mut egui::Ui,
    painel: &mut Painel,
    projeto: &Projeto,
    arquivo: &ArquivoDaCena,
    console: &mut Console,
    editavel: bool,
) -> Option<Pedido> {
    ui.horizontal(|ui| {
        let abas = [(false, "Projeto"), (true, "Console")];
        tema::sublinhadas(ui, &mut painel.console, &abas);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if painel.console {
                if ui.button("Limpar").clicked() {
                    console.0.clear();
                }
            } else {
                ui.add_enabled_ui(editavel, |ui| {
                    ui.menu_button("+ Criar", |ui| {
                        let pasta = pasta_de_destino(painel, projeto);
                        menu_criar(ui, painel, &pasta);
                    });
                });
            }
        });
    });
    tema::linha(ui);

    let mut pedido = None;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .stick_to_bottom(painel.console)
        .show(ui, |ui| {
            if painel.console {
                for mensagem in &console.0 {
                    ui.label(mensagem);
                }
            } else {
                let raiz = egui::CollapsingHeader::new("assets")
                    .default_open(true)
                    .show(ui, |ui| {
                        arvore(
                            ui,
                            painel,
                            projeto,
                            arquivo,
                            &projeto.raiz,
                            editavel,
                            &mut pedido,
                        );
                    });
                if editavel {
                    raiz.header_response.context_menu(|ui| {
                        menu_criar(ui, painel, &projeto.raiz);
                    });
                }
            }
        });
    pedido
}

/// Cria dentro da pasta selecionada, ou na pasta do arquivo selecionado.
fn pasta_de_destino(painel: &Painel, projeto: &Projeto) -> PathBuf {
    match &painel.selecionado {
        Some(p) if p.is_dir() => p.clone(),
        Some(p) => p.parent().unwrap_or(&projeto.raiz).to_path_buf(),
        None => projeto.raiz.clone(),
    }
}

fn menu_criar(ui: &mut egui::Ui, painel: &mut Painel, pasta: &Path) {
    for item in [Item::Pasta, Item::Cena, Item::Material, Item::Script] {
        if ui.button(item.nome()).clicked() {
            painel.criando = Some((pasta.to_path_buf(), item, String::new()));
            ui.close();
        }
    }
}

fn arvore(
    ui: &mut egui::Ui,
    painel: &mut Painel,
    projeto: &Projeto,
    arquivo: &ArquivoDaCena,
    pasta: &Path,
    editavel: bool,
    pedido: &mut Option<Pedido>,
) {
    for caminho in projeto.listar(pasta) {
        let nome = caminho
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let item = Item::de(&caminho);
        let marcado = painel.selecionado.as_ref() == Some(&caminho);
        let resposta = if item == Some(Item::Pasta) {
            let mut titulo = egui::RichText::new(&nome);
            if marcado {
                titulo = titulo.strong().color(Color32::WHITE);
            }
            egui::CollapsingHeader::new(titulo)
                .id_salt(&caminho)
                .default_open(true)
                .show(ui, |ui| {
                    arvore(ui, painel, projeto, arquivo, &caminho, editavel, pedido);
                })
                .header_response
        } else {
            let atual = caminho == arquivo.caminho;
            ui.horizontal(|ui| {
                icone(ui, item);
                let resposta = ui.selectable_label(marcado, nome);
                if !atual {
                    return resposta;
                }
                // A etiqueta também vale como parte da linha clicável.
                let etiqueta = egui::RichText::new("aberta")
                    .small()
                    .background_color(tema::BOTAO);
                resposta.union(ui.add(egui::Label::new(etiqueta).sense(egui::Sense::click())))
            })
            .inner
        };
        if resposta.clicked() || resposta.secondary_clicked() {
            painel.selecionado = Some(caminho.clone());
            *pedido = Some(Pedido::Selecionar);
        }
        if item == Some(Item::Cena) && resposta.double_clicked() && caminho != arquivo.caminho {
            *pedido = Some(Pedido::Abrir(caminho.clone()));
        }
        if !editavel {
            continue;
        }
        resposta.context_menu(|ui| {
            if item == Some(Item::Pasta) {
                ui.menu_button("Criar", |ui| menu_criar(ui, painel, &caminho));
            }
            if item == Some(Item::Cena) && ui.button("Abrir").clicked() {
                *pedido = Some(Pedido::Abrir(caminho.clone()));
                ui.close();
            }
            if ui.button("Excluir").clicked() {
                painel.excluindo = Some(caminho.clone());
                ui.close();
            }
        });
    }
}

fn icone(ui: &mut egui::Ui, item: Option<Item>) {
    let (area, _) = ui.allocate_exact_size(egui::vec2(12.0, 14.0), egui::Sense::hover());
    let pintor = ui.painter();
    if item == Some(Item::Material) {
        pintor.circle_filled(area.center(), 5.5, Color32::from_rgb(178, 108, 214));
        return;
    }
    // Uma folha com o canto dobrado; a cor diz se é cena ou script.
    let cor = match item {
        Some(Item::Cena) => tema::DESTAQUE,
        Some(Item::Script) => Color32::from_rgb(120, 196, 110),
        _ => tema::FRACO,
    };
    let c = area.center();
    let p = |x: f32, y: f32| c + egui::vec2(x, y);
    let traco = egui::Stroke::new(1.2, cor);
    let folha = vec![
        p(-4.5, -6.0),
        p(1.5, -6.0),
        p(4.5, -3.0),
        p(4.5, 6.0),
        p(-4.5, 6.0),
    ];
    pintor.add(egui::Shape::closed_line(folha, traco));
    let dobra = vec![p(1.5, -6.0), p(1.5, -3.0), p(4.5, -3.0)];
    pintor.add(egui::Shape::line(dobra, traco));
}

/// Janelas de "nome do novo item" e de confirmação de exclusão.
pub fn janelas(
    ctx: &egui::Context,
    painel: &mut Painel,
    projeto: &Projeto,
    arquivo: &ArquivoDaCena,
    console: &mut Console,
    versao: &mut VersaoDosMateriais,
) {
    if let Some((pasta, item, mut nome)) = painel.criando.take() {
        let mut criar = false;
        let mut fechar = false;
        let janela = egui::Modal::new("criar".into())
            .frame(tema::cartao().inner_margin(12))
            .show(ctx, |ui| {
                ui.set_width(260.0);
                ui.strong(format!("Novo: {}", item.nome()));
                ui.weak(format!("em assets/{}", projeto.relativo(&pasta)));
                let campo = ui.add(
                    egui::TextEdit::singleline(&mut nome)
                        .hint_text("Nome")
                        .desired_width(f32::INFINITY),
                );
                let preenchido = !nome.trim().is_empty();
                if preenchido && campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                {
                    criar = true;
                } else if !campo.has_focus() && nome.is_empty() {
                    campo.request_focus();
                }
                ui.horizontal(|ui| {
                    let botao = egui::Button::new("Criar");
                    criar |= ui.add_enabled(preenchido, botao).clicked();
                    fechar = ui.button("Cancelar").clicked();
                });
            });
        fechar |= janela.should_close();
        if criar {
            match projeto.criar(&pasta, item, &nome) {
                Ok(caminho) => {
                    console.escrever(format!("Criado: {}", projeto.relativo(&caminho)));
                    painel.selecionado = Some(caminho);
                }
                Err(erro) => {
                    console.escrever(format!("Erro: {erro}"));
                    painel.console = true;
                }
            }
        } else if !fechar {
            painel.criando = Some((pasta, item, nome));
        }
    }

    if let Some(caminho) = painel.excluindo.take() {
        // A cena aberta (ou a pasta onde ela está) não pode sumir.
        let em_uso = arquivo.caminho.starts_with(&caminho);
        let mut confirmar = false;
        let mut fechar = false;
        let janela = egui::Modal::new("excluir".into())
            .frame(tema::cartao().inner_margin(12))
            .show(ctx, |ui| {
                ui.set_width(280.0);
                ui.strong(format!("Excluir {}?", projeto.relativo(&caminho)));
                if em_uso {
                    ui.label("A cena aberta está aqui. Abra outra antes.");
                } else {
                    ui.label("Vai para a pasta .lixeira do projeto.");
                }
                ui.horizontal(|ui| {
                    let botao = egui::Button::new("Excluir");
                    confirmar = ui.add_enabled(!em_uso, botao).clicked();
                    fechar = ui.button("Cancelar").clicked();
                });
            });
        fechar |= janela.should_close();
        if confirmar {
            match projeto.excluir(&caminho) {
                Ok(_) => {
                    console.escrever(format!("Excluído: {}", projeto.relativo(&caminho)));
                    painel.selecionado = None;
                    painel.rascunho = None;
                    versao.0 += 1;
                }
                Err(erro) => console.escrever(format!("Erro: {erro}")),
            }
        } else if !fechar {
            painel.excluindo = Some(caminho);
        }
    }
}

/// Mostra e edita o arquivo selecionado no Projeto.
pub fn inspecionar(
    ui: &mut egui::Ui,
    painel: &mut Painel,
    projeto: &Projeto,
    console: &mut Console,
    versao: &mut VersaoDosMateriais,
) {
    let Some(caminho) = painel.selecionado.clone() else {
        return;
    };
    ui.strong(projeto.relativo(&caminho));
    match Item::de(&caminho) {
        Some(Item::Material) => {
            let Ok(mut material) = Material::ler(&caminho) else {
                return;
            };
            let antes = material.clone();
            ui.weak("Material");
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Cor");
                let mut rgb = [material.cor.0, material.cor.1, material.cor.2];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    material.cor = (rgb[0], rgb[1], rgb[2]);
                }
            });
            ui.add(egui::Slider::new(&mut material.metalico, 0.0..=1.0).text("Metálico"));
            ui.add(egui::Slider::new(&mut material.rugosidade, 0.05..=1.0).text("Rugosidade"));
            if material != antes {
                match material.gravar(&caminho) {
                    Ok(()) => versao.0 += 1,
                    Err(erro) => console.escrever(format!("Erro: {erro}")),
                }
            }
            ui.weak("Salvo na hora. Escolha este material no inspetor de um objeto.");
        }
        Some(Item::Script) => {
            if painel.rascunho.as_ref().map(|r| &r.0) != Some(&caminho) {
                let texto = std::fs::read_to_string(&caminho).unwrap_or_default();
                painel.rascunho = Some((caminho.clone(), texto));
            }
            let Some((_, texto)) = &mut painel.rascunho else {
                return;
            };
            ui.weak("Script Rhai");
            if ui.button("Salvar script").clicked() {
                match std::fs::write(&caminho, texto.as_str()) {
                    Ok(()) => console.escrever("Script salvo"),
                    Err(erro) => console.escrever(format!("Erro: {erro}")),
                }
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(texto)
                        .code_editor()
                        .desired_rows(20)
                        .desired_width(f32::INFINITY),
                );
            });
        }
        Some(Item::Cena) => {
            ui.weak("Cena: dê dois cliques para abrir.");
        }
        Some(Item::Pasta) => {
            ui.weak("Pasta");
        }
        Some(Item::Audio) => {
            ui.weak("Áudio. Escolha em uma Fonte de áudio de um objeto.");
        }
        None => {
            ui.weak("Este arquivo não é usado pela engine.");
        }
    }
}
