//! Painel Projeto (árvore de arquivos e Console) e o inspetor de arquivos.

use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

use bevy_egui::egui;

use super::{arrastar, tema};
use crate::{
    cena::{ArquivoDaCena, VersaoDosMateriais},
    console::Console,
    projeto::{Item, Material, Projeto},
};

#[derive(Default)]
pub struct Painel {
    selecionado: Option<PathBuf>,
    /// Na grade, a pasta que está aberta; na lista fica vazio.
    pasta_aberta: Option<PathBuf>,
    /// Janela de nome aberta: onde criar, o quê, e o texto digitado.
    criando: Option<(PathBuf, Item, String)>,
    excluindo: Option<PathBuf>,
    /// Script mostrado no inspetor: caminho, data da última mudança e texto.
    previa: Option<(PathBuf, Option<SystemTime>, String)>,
}

impl Painel {
    pub fn selecionado(&self) -> Option<&Path> {
        self.selecionado.as_deref()
    }

    /// Se a janela de criar ou de excluir está aberta.
    pub fn com_janela(&self) -> bool {
        self.criando.is_some() || self.excluindo.is_some()
    }

    pub fn selecionar(&mut self, caminho: PathBuf) {
        self.selecionado = Some(caminho);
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
    /// Abrir o script no editor da engine.
    Editar(PathBuf),
    /// Abrir o arquivo no editor externo.
    Externo(PathBuf),
}

pub fn desenhar(
    ui: &mut egui::Ui,
    painel: &mut Painel,
    projeto: &Projeto,
    arquivo: &ArquivoDaCena,
    editavel: bool,
    grade: &mut bool,
) -> Option<Pedido> {
    // A pasta aberta pode ter sido excluída.
    painel.pasta_aberta = grade.then(|| {
        let aberta = painel.pasta_aberta.take().filter(|p| p.is_dir());
        aberta.unwrap_or_else(|| projeto.raiz.clone())
    });
    ui.horizontal(|ui| {
        ui.add_enabled_ui(editavel, |ui| {
            ui.menu_button("+ Criar", |ui| {
                let pasta = pasta_de_destino(painel, projeto);
                menu_criar(ui, painel, &pasta);
            });
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Da direita para a esquerda: "Lista" aparece primeiro.
            let modos = [(true, "Grade"), (false, "Lista")];
            tema::segmentos(ui, grade, &modos, tema::paleta().destaque);
        });
    });
    if let Some(aberta) = painel.pasta_aberta.clone() {
        caminho_da_pasta(ui, painel, projeto, &aberta);
    }
    tema::linha(ui);

    let mut pedido = None;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            if let Some(aberta) = painel.pasta_aberta.clone() {
                em_grade(ui, painel, projeto, arquivo, &aberta, editavel, &mut pedido);
                return;
            }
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
        });
    pedido
}

pub fn desenhar_console(ui: &mut egui::Ui, console: &mut Console) {
    if ui.button("Limpar").clicked() {
        console.0.clear();
    }
    tema::linha(ui);
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for mensagem in &console.0 {
                ui.label(mensagem);
            }
        });
}

/// Cria dentro da pasta selecionada, ou na pasta do arquivo selecionado.
fn pasta_de_destino(painel: &Painel, projeto: &Projeto) -> PathBuf {
    if let Some(aberta) = &painel.pasta_aberta {
        return aberta.clone();
    }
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
                titulo = titulo.strong().color(tema::paleta().forte);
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
                let botao = egui::Button::selectable(marcado, nome);
                let resposta = ui.add(botao.sense(egui::Sense::click_and_drag()));
                if !atual {
                    return resposta;
                }
                // A etiqueta também vale como parte da linha clicável.
                let etiqueta = egui::RichText::new("aberta")
                    .small()
                    .background_color(tema::paleta().botao);
                resposta.union(ui.add(egui::Label::new(etiqueta).sense(egui::Sense::click())))
            })
            .inner
        };
        interagir(&resposta, &caminho, painel, arquivo, editavel, pedido);
    }
}

/// Clique, duplo clique e menu de um item, na lista ou na grade.
fn interagir(
    resposta: &egui::Response,
    caminho: &Path,
    painel: &mut Painel,
    arquivo: &ArquivoDaCena,
    editavel: bool,
    pedido: &mut Option<Pedido>,
) {
    let item = Item::de(caminho);
    if resposta.clicked() || resposta.secondary_clicked() {
        painel.selecionado = Some(caminho.to_path_buf());
        *pedido = Some(Pedido::Selecionar);
    }
    if resposta.double_clicked() {
        if item == Some(Item::Cena) && caminho != arquivo.caminho {
            *pedido = Some(Pedido::Abrir(caminho.to_path_buf()));
        }
        if item == Some(Item::Script) {
            *pedido = Some(Pedido::Editar(caminho.to_path_buf()));
        }
        if item == Some(Item::Pasta) && painel.pasta_aberta.is_some() {
            painel.pasta_aberta = Some(caminho.to_path_buf());
        }
    }
    if !editavel {
        return;
    }
    arrastar::iniciar(resposta, caminho);
    resposta.context_menu(|ui| {
        if item == Some(Item::Pasta) {
            ui.menu_button("Criar", |ui| menu_criar(ui, painel, caminho));
        }
        if item == Some(Item::Cena) && ui.button("Abrir").clicked() {
            *pedido = Some(Pedido::Abrir(caminho.to_path_buf()));
            ui.close();
        }
        if item == Some(Item::Script) {
            if ui.button("Editar").clicked() {
                *pedido = Some(Pedido::Editar(caminho.to_path_buf()));
                ui.close();
            }
            if ui.button("Abrir no editor externo").clicked() {
                *pedido = Some(Pedido::Externo(caminho.to_path_buf()));
                ui.close();
            }
        }
        if ui.button("Excluir").clicked() {
            painel.excluindo = Some(caminho.to_path_buf());
            ui.close();
        }
    });
}

/// `assets › cenas`, para voltar a qualquer pasta acima.
fn caminho_da_pasta(ui: &mut egui::Ui, painel: &mut Painel, projeto: &Projeto, aberta: &Path) {
    let mut pastas: Vec<&Path> = aberta
        .ancestors()
        .take_while(|p| p.starts_with(&projeto.raiz))
        .collect();
    pastas.reverse();
    ui.horizontal(|ui| {
        for (i, pasta) in pastas.into_iter().enumerate() {
            if i > 0 {
                ui.weak("›");
            }
            let nome = pasta.file_name().unwrap_or_default().to_string_lossy();
            if ui.selectable_label(pasta == aberta, nome).clicked() {
                painel.pasta_aberta = Some(pasta.to_path_buf());
            }
        }
    });
}

/// O conteúdo de uma pasta em ícones grandes.
fn em_grade(
    ui: &mut egui::Ui,
    painel: &mut Painel,
    projeto: &Projeto,
    arquivo: &ArquivoDaCena,
    pasta: &Path,
    editavel: bool,
    pedido: &mut Option<Pedido>,
) {
    ui.horizontal_wrapped(|ui| {
        for caminho in projeto.listar(pasta) {
            let nome = caminho
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let (area, _) = ui.allocate_exact_size(egui::vec2(88.0, 82.0), egui::Sense::hover());
            let id = ui.id().with(&caminho);
            let resposta = ui
                .interact(area, id, egui::Sense::click_and_drag())
                .on_hover_text(&nome);
            resposta.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &nome)
            });
            let marcado = painel.selecionado.as_ref() == Some(&caminho);
            if marcado || resposta.hovered() || resposta.has_focus() {
                let fundo = if marcado {
                    tema::paleta().selecao
                } else {
                    tema::paleta().botao
                };
                ui.painter().rect_filled(area, 6.0, fundo);
            }
            let centro = area.center_top() + egui::vec2(0.0, 30.0);
            pintar_icone(ui.painter(), centro, Item::de(&caminho), 3.0);
            // A cena aberta fica com o nome na cor de destaque.
            let cor = if caminho == arquivo.caminho {
                tema::paleta().destaque
            } else {
                tema::paleta().texto
            };
            let mut texto = egui::text::LayoutJob::simple_singleline(
                nome.clone(),
                egui::FontId::proportional(12.0),
                cor,
            );
            texto.wrap = egui::text::TextWrapping::truncate_at_width(area.width() - 8.0);
            let letras = ui.painter().layout_job(texto);
            let onde = egui::pos2(area.center().x - letras.size().x / 2.0, area.max.y - 22.0);
            ui.painter().galley(onde, letras, cor);
            interagir(&resposta, &caminho, painel, arquivo, editavel, pedido);
        }
    });
    let sobra = ui.allocate_response(ui.available_size(), egui::Sense::click());
    if editavel {
        sobra.context_menu(|ui| menu_criar(ui, painel, pasta));
    }
}

fn icone(ui: &mut egui::Ui, item: Option<Item>) {
    let (area, _) = ui.allocate_exact_size(egui::vec2(12.0, 14.0), egui::Sense::hover());
    pintar_icone(ui.painter(), area.center(), item, 1.0);
}

/// `escala` 1 é o tamanho da lista.
fn pintar_icone(pintor: &egui::Painter, c: egui::Pos2, item: Option<Item>, escala: f32) {
    let p = |x: f32, y: f32| c + egui::vec2(x, y) * escala;
    if item == Some(Item::Material) {
        pintor.circle_filled(c, 5.5 * escala, tema::paleta().material);
        return;
    }
    if item == Some(Item::Pasta) {
        let aba = egui::Rect::from_min_max(p(-6.0, -5.0), p(-1.0, -2.0));
        let corpo = egui::Rect::from_min_max(p(-6.0, -3.5), p(6.0, 5.0));
        pintor.rect_filled(aba, escala, tema::paleta().fraco);
        pintor.rect_filled(corpo, escala, tema::paleta().fraco);
        return;
    }
    // Uma folha com o canto dobrado; a cor diz se é cena ou script.
    let cor = match item {
        Some(Item::Cena) => tema::paleta().destaque,
        Some(Item::Script) => tema::paleta().sucesso,
        Some(Item::Prefab) => tema::paleta().prefab,
        Some(Item::Modelo) => tema::paleta().modelo,
        _ => tema::paleta().fraco,
    };
    let traco = egui::Stroke::new(1.2 * escala.sqrt(), cor);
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

/// Janelas de "nome do novo item" e de confirmação de exclusão. Devolve se
/// deve mostrar o Console e o que acabou de ser criado.
pub fn janelas(
    ctx: &egui::Context,
    painel: &mut Painel,
    projeto: &Projeto,
    arquivo: &ArquivoDaCena,
    console: &mut Console,
    versao: &mut VersaoDosMateriais,
) -> (bool, Option<PathBuf>) {
    let mut mostrar_console = false;
    let mut criado = None;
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
                    criado = Some(caminho.clone());
                    painel.selecionado = Some(caminho);
                }
                Err(erro) => {
                    console.escrever(format!("Erro: {erro}"));
                    mostrar_console = true;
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
                    painel.previa = None;
                    versao.0 += 1;
                }
                Err(erro) => console.escrever(format!("Erro: {erro}")),
            }
        } else if !fechar {
            painel.excluindo = Some(caminho);
        }
    }
    (mostrar_console, criado)
}

/// Mostra o arquivo selecionado no Projeto. Scripts são só prévia: edita-se
/// no painel Script.
pub fn inspecionar(
    ui: &mut egui::Ui,
    painel: &mut Painel,
    projeto: &Projeto,
    console: &mut Console,
    versao: &mut VersaoDosMateriais,
) -> Option<Pedido> {
    let caminho = painel.selecionado.clone()?;
    let mut pedido = None;
    ui.strong(projeto.relativo(&caminho));
    match Item::de(&caminho) {
        Some(Item::Material) => {
            let mut material = Material::ler(&caminho).ok()?;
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
            // Relê quando o arquivo muda, por exemplo ao salvar no editor externo.
            let mudado = std::fs::metadata(&caminho).and_then(|m| m.modified()).ok();
            let atual = painel
                .previa
                .as_ref()
                .is_some_and(|(c, m, _)| *c == caminho && *m == mudado);
            if !atual {
                let texto = std::fs::read_to_string(&caminho).unwrap_or_default();
                painel.previa = Some((caminho.clone(), mudado, texto));
            }
            let (_, _, texto) = painel.previa.as_ref()?;
            ui.weak("Script Rhai · prévia, somente leitura");
            if ui.button("Editar script").clicked() {
                pedido = Some(Pedido::Editar(caminho.clone()));
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                // Um `&str` deixa selecionar e copiar, mas não alterar.
                ui.add(
                    egui::TextEdit::multiline(&mut texto.as_str())
                        .code_editor()
                        .desired_rows(20)
                        .desired_width(f32::INFINITY),
                );
            });
        }
        Some(Item::Cena) => {
            ui.weak("Cena: dê dois cliques para abrir.");
        }
        Some(Item::Imagem) => {
            ui.weak("Imagem: escolha-a numa Imagem da interface, no Inspetor.");
        }
        Some(Item::Pasta) => {
            ui.weak("Pasta");
        }
        Some(Item::Audio) => {
            ui.weak("Áudio. Arraste até uma Fonte de áudio, ou escolha nela.");
        }
        Some(Item::Modelo) => {
            ui.weak("Modelo 3D. Arraste para a vista ou para a Hierarquia.");
        }
        Some(Item::Prefab) => {
            ui.weak("Prefab. Arraste para a vista ou para a Hierarquia para criar uma cópia.");
        }
        None => {
            ui.weak("Este arquivo não é usado pela engine.");
        }
    }
    pedido
}
