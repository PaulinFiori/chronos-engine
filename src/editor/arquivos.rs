//! Painel Projeto (árvore de arquivos e Console) e o inspetor de arquivos.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

use bevy_egui::egui;

use super::inspetor::escolher;
use super::inspetor_visual::{barra, cor};
use super::{arrastar, previa_material, realce_wgsl, tema};
use crate::{
    cena::{ArquivoDaCena, VersaoDosMateriais},
    console::Console,
    projeto::{CanalUv, FacesVisiveis, Item, Material, ModoDeTransparencia, Projeto},
    visual::{
        shader,
        shader_params::{DefinicaoDeParametro, TipoDeParametro, ValorDeParametro},
    },
};

#[derive(Default)]
pub struct Painel {
    selecionado: Option<PathBuf>,
    /// Na grade, a pasta que está aberta; na lista fica vazio.
    pasta_aberta: Option<PathBuf>,
    /// Janela de nome aberta: onde criar, o quê, e o texto digitado.
    criando: Option<(PathBuf, Item, String)>,
    excluindo: Option<PathBuf>,
    /// Pedido pendente de criar instância de material a partir do menu de contexto.
    criar_instancia_de: Option<PathBuf>,
    /// O projeto usa Plastic SCM: os arquivos podem ser travados.
    pub travas: bool,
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
    /// Travar (ou destravar) no Plastic SCM.
    Travar(PathBuf, bool),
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
    for item in [
        Item::Pasta,
        Item::Cena,
        Item::Material,
        Item::Script,
        Item::Shader,
        Item::Grafo,
    ] {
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
        if item == Some(Item::Grafo) || (item == Some(Item::Cena) && caminho != arquivo.caminho) {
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
        if matches!(item, Some(Item::Cena | Item::Grafo)) && ui.button("Abrir").clicked() {
            *pedido = Some(Pedido::Abrir(caminho.to_path_buf()));
            ui.close();
        }
        if item == Some(Item::Material) && ui.button("Criar instância de material").clicked() {
            painel.criar_instancia_de = Some(caminho.to_path_buf());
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
        if painel.travas && item != Some(Item::Pasta) {
            for (rotulo, travar) in [("Travar (Plastic)", true), ("Destravar (Plastic)", false)] {
                if ui.button(rotulo).clicked() {
                    *pedido = Some(Pedido::Travar(caminho.to_path_buf(), travar));
                    ui.close();
                }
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
        Some(Item::Shader) => tema::paleta().modelo,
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
        let janela = tema::modal("criar").show(ctx, |ui| {
            ui.set_width(tema::largura_modal(ctx, 380.0));
            let subtitulo = format!("em assets/{}", projeto.relativo(&pasta));
            fechar |= tema::cabecalho_modal(
                ui,
                &format!("Novo: {}", item.nome()),
                Some(&subtitulo),
                true,
            );
            let campo = ui.add_sized(
                [ui.available_width(), 26.0],
                egui::TextEdit::singleline(&mut nome)
                    .hint_text("Nome")
                    .margin(egui::Margin::symmetric(8, 4)),
            );
            let preenchido = !nome.trim().is_empty();
            if preenchido && campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                criar = true;
            } else if !campo.has_focus() && nome.is_empty() {
                campo.request_focus();
            }
            tema::rodape_modal(ui, |ui| {
                criar |= tema::botao_destaque(ui, "Criar", preenchido).clicked();
                fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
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

    if let Some(mestre) = painel.criar_instancia_de.take() {
        let rel = projeto.relativo(&mestre);
        match Material::criar_instancia(&projeto.raiz, &rel) {
            Ok(novo) => {
                console.escrever(format!(
                    "Instância de material criada: {}",
                    projeto.relativo(&novo)
                ));
                painel.selecionado = Some(novo.clone());
                criado = Some(novo);
                versao.0 += 1;
            }
            Err(erro) => {
                console.escrever(format!("Erro: {erro}"));
                mostrar_console = true;
            }
        }
    }

    if let Some(caminho) = painel.excluindo.take() {
        // A cena aberta (ou a pasta onde ela está) não pode sumir.
        let em_uso = arquivo.caminho.starts_with(&caminho);
        let mut confirmar = false;
        let mut fechar = false;
        let janela = tema::modal("excluir").show(ctx, |ui| {
            ui.set_width(tema::largura_modal(ctx, 400.0));
            let relativo = projeto.relativo(&caminho);
            fechar |= tema::cabecalho_modal(ui, "Excluir arquivo?", Some(&relativo), true);
            if em_uso {
                ui.colored_label(
                    tema::paleta().perigo,
                    "A cena aberta está aqui. Abra outra cena antes de excluir.",
                );
            } else {
                ui.add(
                    egui::Label::new("O item será movido para a pasta .lixeira do projeto.").wrap(),
                );
            }
            tema::rodape_modal(ui, |ui| {
                confirmar = tema::botao_perigo(ui, "Excluir", !em_uso).clicked();
                fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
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

/// Escolhe uma imagem do projeto para um mapa do material.
fn mapa(ui: &mut egui::Ui, rotulo: &str, valor: &mut String, imagens: &[String]) {
    ui.horizontal(|ui| {
        ui.label(rotulo);
        let atual = (!valor.is_empty()).then(|| valor.clone());
        if let Some(novo) = escolher(ui, rotulo, atual, imagens.to_vec(), false) {
            *valor = novo.unwrap_or_default();
        }
    });
}

/// Gera automaticamente controles do Inspetor para parâmetros `//@param` de um shader.
pub fn editar_parametros_shader(
    ui: &mut egui::Ui,
    id: &str,
    shader_arquivo: &str,
    valores: &mut BTreeMap<String, ValorDeParametro>,
    base_material: Option<&BTreeMap<String, ValorDeParametro>>,
    projeto: &Projeto,
) {
    if shader_arquivo.is_empty() {
        return;
    }
    let Ok(codigo) = crate::arquivos::ler_texto(&projeto.raiz.join(shader_arquivo)) else {
        return;
    };
    let Ok(analise) = shader::analisar(&codigo) else {
        return;
    };
    let ordenados = analise.layout.ordenados_para_inspetor();
    if ordenados.is_empty() {
        return;
    }
    let imagens = projeto.todos(Item::Imagem);
    let mut categoria_atual = "";
    for def in ordenados {
        if !def.categoria.is_empty() && def.categoria != categoria_atual {
            categoria_atual = def.categoria.as_str();
            ui.add_space(4.0);
            ui.weak(categoria_atual);
        }
        editar_um_parametro(ui, id, def, valores, base_material, &imagens);
    }
}

fn editar_um_parametro(
    ui: &mut egui::Ui,
    id: &str,
    def: &DefinicaoDeParametro,
    valores: &mut BTreeMap<String, ValorDeParametro>,
    base_material: Option<&BTreeMap<String, ValorDeParametro>>,
    imagens: &[String],
) {
    let padrao_efetivo = base_material
        .and_then(|b| b.get(&def.nome))
        .unwrap_or(&def.padrao);
    let mut atual = valores
        .get(&def.nome)
        .cloned()
        .unwrap_or_else(|| padrao_efetivo.clone());
    let antes = atual.clone();
    let passo = def.passo.unwrap_or(0.02);

    ui.horizontal(|ui| {
        let lbl = ui.label(&def.rotulo);
        if !def.descricao.is_empty() {
            lbl.on_hover_text(&def.descricao);
        }
        match (&def.tipo, &mut atual) {
            (TipoDeParametro::Float, ValorDeParametro::Float(v)) => {
                if let (Some(min), Some(max)) = (def.minimo, def.maximo) {
                    ui.add(egui::Slider::new(v, min..=max).step_by(f64::from(passo)));
                } else {
                    ui.add(egui::DragValue::new(v).speed(passo));
                }
            }
            (TipoDeParametro::Inteiro, ValorDeParametro::Inteiro(v)) => {
                if let (Some(min), Some(max)) = (def.minimo, def.maximo) {
                    ui.add(egui::Slider::new(v, (min as i32)..=(max as i32)));
                } else {
                    ui.add(egui::DragValue::new(v));
                }
            }
            (TipoDeParametro::Booleano, ValorDeParametro::Booleano(v)) => {
                ui.checkbox(v, "");
            }
            (TipoDeParametro::Vec2, ValorDeParametro::Vec2(x, y)) => {
                ui.add(egui::DragValue::new(x).speed(passo));
                ui.add(egui::DragValue::new(y).speed(passo));
            }
            (TipoDeParametro::Vec3, ValorDeParametro::Vec3(x, y, z)) => {
                ui.add(egui::DragValue::new(x).speed(passo));
                ui.add(egui::DragValue::new(y).speed(passo));
                ui.add(egui::DragValue::new(z).speed(passo));
            }
            (TipoDeParametro::Vec4, ValorDeParametro::Vec4(x, y, z, w)) => {
                ui.add(egui::DragValue::new(x).speed(passo));
                ui.add(egui::DragValue::new(y).speed(passo));
                ui.add(egui::DragValue::new(z).speed(passo));
                ui.add(egui::DragValue::new(w).speed(passo));
            }
            (TipoDeParametro::CorRgb, ValorDeParametro::Cor(r, g, b)) => {
                let mut rgb = [*r, *g, *b];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    (*r, *g, *b) = (rgb[0], rgb[1], rgb[2]);
                }
            }
            (TipoDeParametro::CorRgba, ValorDeParametro::CorRgba(r, g, b, a)) => {
                let mut rgba = [*r, *g, *b, *a];
                if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
                    (*r, *g, *b, *a) = (rgba[0], rgba[1], rgba[2], rgba[3]);
                }
            }
            (TipoDeParametro::Textura, ValorDeParametro::Textura(arq)) => {
                let opt = (!arq.is_empty()).then(|| arq.clone());
                if let Some(novo) = escolher(
                    ui,
                    &format!("{id}_{}", def.nome),
                    opt,
                    imagens.to_vec(),
                    false,
                ) {
                    *arq = novo.unwrap_or_default();
                }
            }
            (TipoDeParametro::Enum(opcoes), ValorDeParametro::Enum(idx)) => {
                let texto = opcoes.get(*idx as usize).map_or("", String::as_str);
                egui::ComboBox::from_id_salt((id, &def.nome))
                    .selected_text(texto)
                    .show_ui(ui, |ui| {
                        for (i, nome) in opcoes.iter().enumerate() {
                            ui.selectable_value(idx, i as u32, nome);
                        }
                    });
            }
            _ => {}
        }
        if valores.contains_key(&def.nome)
            && ui
                .small_button("↺")
                .on_hover_text("Voltar ao padrão")
                .clicked()
        {
            valores.remove(&def.nome);
            return;
        }
    });
    if atual != antes {
        if &atual == padrao_efetivo {
            valores.remove(&def.nome);
        } else {
            valores.insert(def.nome.clone(), atual);
        }
    }
}

fn editar_material(
    ui: &mut egui::Ui,
    m: &mut Material,
    mestre: Option<&Material>,
    campos_sobrescritos: &mut std::collections::BTreeSet<String>,
    params_sobrescritos: &mut std::collections::BTreeSet<String>,
    projeto: &Projeto,
) {
    let eh_instancia = mestre.is_some();
    let mostrar_campo =
        |ui: &mut egui::Ui,
         campo: &str,
         m: &mut Material,
         campos: &mut std::collections::BTreeSet<String>,
         corpo: &mut dyn FnMut(&mut egui::Ui, &mut Material)| {
            if !eh_instancia {
                corpo(ui, m);
                return;
            }
            let sobrescrito = campos.contains(campo);
            ui.horizontal(|ui| {
                let cor_ind = if sobrescrito {
                    tema::paleta().destaque
                } else {
                    tema::paleta().fraco
                };
                ui.colored_label(cor_ind, if sobrescrito { "●" } else { "○" })
                    .on_hover_text(if sobrescrito {
                        "Sobrescrito nesta instância"
                    } else {
                        "Herdado do material mestre"
                    });
                ui.vertical(|ui| {
                    corpo(ui, m);
                });
                if sobrescrito
                    && let Some(ms) = mestre
                    && ui
                        .small_button("↺")
                        .on_hover_text("Restaurar do mestre")
                        .clicked()
                {
                    crate::projeto::restaurar_campo_do_mestre(m, ms, campo, campos);
                }
            });
        };

    let imagens = projeto.todos(Item::Imagem);
    mostrar_campo(ui, "cor", m, campos_sobrescritos, &mut |ui, m| {
        cor(ui, "Cor", &mut m.cor);
    });
    mostrar_campo(ui, "textura", m, campos_sobrescritos, &mut |ui, m| {
        mapa(ui, "Textura", &mut m.textura, &imagens);
    });
    mostrar_campo(ui, "metalico", m, campos_sobrescritos, &mut |ui, m| {
        barra(ui, "Metálico", &mut m.metalico, 0.0..=1.0);
    });
    mostrar_campo(ui, "rugosidade", m, campos_sobrescritos, &mut |ui, m| {
        barra(ui, "Rugosidade", &mut m.rugosidade, 0.05..=1.0);
    });
    mostrar_campo(ui, "refletancia", m, campos_sobrescritos, &mut |ui, m| {
        barra(ui, "Refletância", &mut m.refletancia, 0.0..=1.0);
    });
    mostrar_campo(ui, "cor_especular", m, campos_sobrescritos, &mut |ui, m| {
        cor(ui, "Cor especular", &mut m.cor_especular);
    });
    ui.collapsing("Relevo e outros mapas", |ui| {
        mostrar_campo(ui, "normal", m, campos_sobrescritos, &mut |ui, m| {
            mapa(ui, "Normal", &mut m.normal, &imagens);
        });
        if !m.normal.is_empty() {
            mostrar_campo(
                ui,
                "intensidade_normal",
                m,
                campos_sobrescritos,
                &mut |ui, m| {
                    barra(
                        ui,
                        "Intensidade normal",
                        &mut m.intensidade_normal,
                        0.0..=4.0,
                    );
                },
            );
            mostrar_campo(
                ui,
                "inverter_normal_y",
                m,
                campos_sobrescritos,
                &mut |ui, m| {
                    ui.checkbox(&mut m.inverter_normal_y, "Inverter Y do normal (DirectX)");
                },
            );
        }
        mostrar_campo(
            ui,
            "textura_de_metal",
            m,
            campos_sobrescritos,
            &mut |ui, m| {
                mapa(ui, "Metal/rugosidade", &mut m.textura_de_metal, &imagens);
            },
        );
        mostrar_campo(ui, "oclusao", m, campos_sobrescritos, &mut |ui, m| {
            mapa(ui, "Oclusão", &mut m.oclusao, &imagens);
        });
        if !m.oclusao.is_empty() {
            mostrar_campo(
                ui,
                "intensidade_oclusao",
                m,
                campos_sobrescritos,
                &mut |ui, m| {
                    barra(
                        ui,
                        "Força da oclusão",
                        &mut m.intensidade_oclusao,
                        0.0..=2.0,
                    );
                },
            );
        }
        ui.weak("Com o mapa de metal/rugosidade, os números acima o multiplicam.");
    });
    ui.collapsing("Luz própria (Emissão HDR)", |ui| {
        mostrar_campo(
            ui,
            "cor_emissiva_hdr",
            m,
            campos_sobrescritos,
            &mut |ui, m| {
                let mut hdr = m.cor_emissiva_hdr.is_some();
                if ui.checkbox(&mut hdr, "Cor HDR direta (linear)").changed() {
                    m.cor_emissiva_hdr = hdr.then(|| {
                        let c = bevy::prelude::Color::srgb_u8(
                            m.cor_emissiva.0,
                            m.cor_emissiva.1,
                            m.cor_emissiva.2,
                        )
                        .to_linear();
                        (c.red * m.brilho, c.green * m.brilho, c.blue * m.brilho)
                    });
                }
                if let Some((r, g, b)) = &mut m.cor_emissiva_hdr {
                    ui.horizontal(|ui| {
                        ui.label("RGB HDR");
                        ui.add(egui::DragValue::new(r).speed(0.1).range(0.0..=200.0));
                        ui.add(egui::DragValue::new(g).speed(0.1).range(0.0..=200.0));
                        ui.add(egui::DragValue::new(b).speed(0.1).range(0.0..=200.0));
                    });
                }
            },
        );
        if m.cor_emissiva_hdr.is_none() {
            mostrar_campo(ui, "cor_emissiva", m, campos_sobrescritos, &mut |ui, m| {
                cor(ui, "Cor", &mut m.cor_emissiva);
            });
            mostrar_campo(ui, "brilho", m, campos_sobrescritos, &mut |ui, m| {
                barra(ui, "Brilho", &mut m.brilho, 0.0..=20.0);
            });
        }
        mostrar_campo(
            ui,
            "peso_exposicao_emissiva",
            m,
            campos_sobrescritos,
            &mut |ui, m| {
                barra(
                    ui,
                    "Peso da exposição",
                    &mut m.peso_exposicao_emissiva,
                    0.0..=1.0,
                );
            },
        );
        mostrar_campo(
            ui,
            "textura_emissiva",
            m,
            campos_sobrescritos,
            &mut |ui, m| {
                mapa(ui, "Textura", &mut m.textura_emissiva, &imagens);
            },
        );
    });
    ui.collapsing("UV, faces e transparência", |ui| {
        mostrar_campo(ui, "repeticao", m, campos_sobrescritos, &mut |ui, m| {
            ui.horizontal(|ui| {
                ui.label("Repetir");
                ui.add(egui::DragValue::new(&mut m.repeticao.0).speed(0.05));
                ui.add(egui::DragValue::new(&mut m.repeticao.1).speed(0.05));
            });
        });
        mostrar_campo(ui, "deslocamento", m, campos_sobrescritos, &mut |ui, m| {
            ui.horizontal(|ui| {
                ui.label("Deslocar");
                ui.add(egui::DragValue::new(&mut m.deslocamento.0).speed(0.05));
                ui.add(egui::DragValue::new(&mut m.deslocamento.1).speed(0.05));
            });
        });
        mostrar_campo(ui, "rotacao_uv", m, campos_sobrescritos, &mut |ui, m| {
            barra(ui, "Rotação UV (°)", &mut m.rotacao_uv, -360.0..=360.0);
        });
        mostrar_campo(ui, "canal_uv", m, campos_sobrescritos, &mut |ui, m| {
            ui.horizontal(|ui| {
                ui.label("Canal UV");
                egui::ComboBox::from_id_salt("mat_canal_uv")
                    .selected_text(m.canal_uv.nome())
                    .show_ui(ui, |ui| {
                        for c in CanalUv::TODOS {
                            ui.selectable_value(&mut m.canal_uv, c, c.nome());
                        }
                    });
            });
        });
        mostrar_campo(
            ui,
            "intensidade_affine",
            m,
            campos_sobrescritos,
            &mut |ui, m| {
                barra(ui, "Affine (PSX)", &mut m.intensidade_affine, 0.0..=1.0);
            },
        );
        mostrar_campo(
            ui,
            "modo_transparencia",
            m,
            campos_sobrescritos,
            &mut |ui, m| {
                ui.horizontal(|ui| {
                    ui.label("Transparência");
                    egui::ComboBox::from_id_salt("mat_transp")
                        .selected_text(m.modo_transparencia.nome())
                        .show_ui(ui, |ui| {
                            for t in ModoDeTransparencia::TODOS {
                                ui.selectable_value(&mut m.modo_transparencia, t, t.nome());
                            }
                        });
                });
            },
        );
        mostrar_campo(ui, "opacidade", m, campos_sobrescritos, &mut |ui, m| {
            barra(ui, "Opacidade", &mut m.opacidade, 0.0..=1.0);
        });
        mostrar_campo(ui, "recorte", m, campos_sobrescritos, &mut |ui, m| {
            barra(ui, "Recorte (Alpha clip)", &mut m.recorte, 0.0..=1.0);
        });
        mostrar_campo(ui, "faces", m, campos_sobrescritos, &mut |ui, m| {
            ui.horizontal(|ui| {
                ui.label("Faces visíveis");
                let mut faces = if m.faces != FacesVisiveis::Frente {
                    m.faces
                } else if m.dupla_face {
                    FacesVisiveis::Ambas
                } else {
                    FacesVisiveis::Frente
                };
                let antes = faces;
                egui::ComboBox::from_id_salt("mat_faces")
                    .selected_text(faces.nome())
                    .show_ui(ui, |ui| {
                        for f in FacesVisiveis::TODAS {
                            ui.selectable_value(&mut faces, f, f.nome());
                        }
                    });
                if faces != antes {
                    m.faces = faces;
                    m.dupla_face = faces == FacesVisiveis::Ambas;
                }
            });
        });
        mostrar_campo(
            ui,
            "vies_profundidade",
            m,
            campos_sobrescritos,
            &mut |ui, m| {
                ui.horizontal(|ui| {
                    ui.label("Depth bias");
                    ui.add(egui::DragValue::new(&mut m.vies_profundidade).speed(0.01));
                });
            },
        );
        mostrar_campo(ui, "sem_luz", m, campos_sobrescritos, &mut |ui, m| {
            ui.checkbox(&mut m.sem_luz, "Sem luz (cor pura)");
        });
        mostrar_campo(
            ui,
            "receber_neblina",
            m,
            campos_sobrescritos,
            &mut |ui, m| {
                ui.checkbox(&mut m.receber_neblina, "Receber neblina");
            },
        );
        mostrar_campo(
            ui,
            "projetar_sombras",
            m,
            campos_sobrescritos,
            &mut |ui, m| {
                ui.checkbox(&mut m.projetar_sombras, "Projetar sombras");
            },
        );
        mostrar_campo(
            ui,
            "receber_sombras",
            m,
            campos_sobrescritos,
            &mut |ui, m| {
                ui.checkbox(&mut m.receber_sombras, "Receber sombras");
            },
        );
        mostrar_campo(
            ui,
            "bloom_explicito",
            m,
            campos_sobrescritos,
            &mut |ui, m| {
                ui.checkbox(&mut m.bloom_explicito, "Bloom explícito");
            },
        );
        mostrar_campo(
            ui,
            "expansao_culling",
            m,
            campos_sobrescritos,
            &mut |ui, m| {
                barra(
                    ui,
                    "Margem culling (m)",
                    &mut m.expansao_culling,
                    0.0..=20.0,
                );
            },
        );
    });
    ui.collapsing("Filtragem e amostragem", |ui| {
        mostrar_campo(ui, "amostragem", m, campos_sobrescritos, &mut |ui, m| {
            super::inspetor_visual::editar_amostragem(ui, "mat_amostragem", &mut m.amostragem);
        });
        ui.collapsing("Sobrescrever por textura", |ui| {
            for (chave, rotulo) in [
                ("textura", "Textura base"),
                ("normal", "Normal"),
                ("textura_de_metal", "Metal/rugosidade"),
                ("oclusao", "Oclusão"),
                ("textura_emissiva", "Emissiva"),
            ] {
                let mut ativo = m.amostragem_por_mapa.contains_key(chave);
                if ui.checkbox(&mut ativo, rotulo).changed() {
                    if ativo {
                        m.amostragem_por_mapa
                            .insert(chave.into(), m.amostragem.clone());
                    } else {
                        m.amostragem_por_mapa.remove(chave);
                    }
                }
                if let Some(a) = m.amostragem_por_mapa.get_mut(chave) {
                    ui.indent(chave, |ui| {
                        super::inspetor_visual::editar_amostragem(ui, chave, a);
                    });
                }
            }
        });
    });
    mostrar_campo(ui, "shader", m, campos_sobrescritos, &mut |ui, m| {
        ui.horizontal(|ui| {
            ui.label("Shader");
            let atual = (!m.shader.is_empty()).then(|| m.shader.clone());
            let opcoes = projeto.todos(Item::Shader);
            if let Some(novo) = escolher(ui, "shader", atual, opcoes, false) {
                m.shader = novo.unwrap_or_default();
            }
        });
    });
    if !m.shader.is_empty() {
        if let Some(ms) = mestre {
            // Para instâncias, edita apenas o mapa de sobrescritas de parâmetros sobre a base do mestre.
            let mut mapa_overrides: BTreeMap<String, ValorDeParametro> = params_sobrescritos
                .iter()
                .filter_map(|k| m.parametros_nomeados.get(k).map(|v| (k.clone(), v.clone())))
                .collect();
            let antes_ov = mapa_overrides.clone();
            editar_parametros_shader(
                ui,
                "mat_param",
                &m.shader,
                &mut mapa_overrides,
                Some(&ms.parametros_nomeados),
                projeto,
            );
            if mapa_overrides != antes_ov {
                *params_sobrescritos = mapa_overrides.keys().cloned().collect();
                let mut combinado = ms.parametros_nomeados.clone();
                combinado.extend(mapa_overrides);
                m.parametros_nomeados = combinado;
                if params_sobrescritos.is_empty() {
                    campos_sobrescritos.remove("parametros_nomeados");
                } else {
                    campos_sobrescritos.insert("parametros_nomeados".into());
                }
            }
        } else {
            editar_parametros_shader(
                ui,
                "mat_param",
                &m.shader,
                &mut m.parametros_nomeados,
                None,
                projeto,
            );
        }
        ui.collapsing("Parâmetros legados (1 a 4)", |ui| {
            mostrar_campo(ui, "parametros", m, campos_sobrescritos, &mut |ui, m| {
                ui.horizontal(|ui| {
                    let (a, b, c, d) = &mut m.parametros;
                    for v in [a, b, c, d] {
                        ui.add(egui::DragValue::new(v).speed(0.02));
                    }
                });
            });
        });
    }
}

/// Mostra o arquivo selecionado no Projeto. Scripts são só prévia: edita-se
/// no painel Script.
pub fn inspecionar(
    ui: &mut egui::Ui,
    painel: &mut Painel,
    projeto: &Projeto,
    console: &mut Console,
    versao: &mut VersaoDosMateriais,
    previa_mat: &mut previa_material::PreviaDeMaterial,
) -> Option<Pedido> {
    let caminho = painel.selecionado.clone()?;
    let mut pedido = None;
    ui.strong(projeto.relativo(&caminho));
    match Item::de(&caminho) {
        Some(Item::Material) => {
            let relativo = projeto.relativo(&caminho);
            let mut inst = Material::ler_instancia(&projeto.raiz, &relativo).ok()?;
            let antes_mat = inst.efetivo.clone();
            let antes_campos = inst.campos_sobrescritos.clone();
            let antes_params = inst.parametros_sobrescritos.clone();
            let mut criou_instancia = None;
            ui.horizontal(|ui| {
                ui.weak(if inst.efetivo.pai.is_some() {
                    "Instância de material"
                } else {
                    "Material"
                });
                if ui
                    .small_button("+ Criar instância")
                    .on_hover_text("Cria um novo material herdando deste arquivo")
                    .clicked()
                {
                    match Material::criar_instancia(&projeto.raiz, &relativo) {
                        Ok(novo) => {
                            versao.0 += 1;
                            console
                                .escrever(format!("Instância criada: {}", projeto.relativo(&novo)));
                            criou_instancia = Some(novo);
                        }
                        Err(erro) => console.escrever(format!("Erro: {erro}")),
                    }
                }
            });
            if let Some(novo) = criou_instancia {
                painel.selecionado = Some(novo);
                return pedido;
            }
            previa_material::widget(ui, previa_mat, inst.efetivo.clone());
            ui.separator();
            // Seleção de material mestre (herança).
            let mut trocou_pai = false;
            ui.horizontal(|ui| {
                ui.label("Mestre");
                let opcoes: Vec<String> = projeto
                    .todos(Item::Material)
                    .into_iter()
                    .filter(|m| m != &relativo)
                    .collect();
                if let Some(novo_pai) =
                    escolher(ui, "mat_pai", inst.efetivo.pai.clone(), opcoes, false)
                {
                    inst.efetivo.pai = novo_pai;
                    trocou_pai = true;
                }
            });
            if let Some(ref erro) = inst.erro_heranca {
                ui.colored_label(tema::paleta().perigo, format!("Herança: {erro}"));
            } else if let Some(ref mestre) = inst.mestre {
                ui.horizontal(|ui| {
                    let qtd = inst.campos_sobrescritos.len();
                    ui.weak(format!(
                        "{qtd} campo(s) sobrescrito(s) · ○ herdado · ● sobrescrito"
                    ));
                    if qtd > 0 && ui.small_button("Restaurar tudo").clicked() {
                        let pai = inst.efetivo.pai.clone();
                        inst.efetivo = mestre.clone();
                        inst.efetivo.pai = pai;
                        inst.campos_sobrescritos.clear();
                        inst.parametros_sobrescritos.clear();
                    }
                });
            }
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                editar_material(
                    ui,
                    &mut inst.efetivo,
                    inst.mestre.as_ref(),
                    &mut inst.campos_sobrescritos,
                    &mut inst.parametros_sobrescritos,
                    projeto,
                );
                ui.weak("Salvo na hora. Escolha este material no inspetor de um objeto.");
            });
            let mudou = trocou_pai
                || inst.efetivo != antes_mat
                || inst.campos_sobrescritos != antes_campos
                || inst.parametros_sobrescritos != antes_params;
            if mudou {
                if inst.efetivo.pai.is_some() && !trocou_pai {
                    crate::projeto::registrar_campos_alterados(
                        &antes_mat,
                        &inst.efetivo,
                        &mut inst.campos_sobrescritos,
                        &mut inst.parametros_sobrescritos,
                    );
                }
                let salvar = if inst.efetivo.pai.is_some() {
                    inst.efetivo.gravar_instancia(
                        &caminho,
                        &inst.campos_sobrescritos,
                        &inst.parametros_sobrescritos,
                    )
                } else {
                    inst.efetivo.gravar(&caminho)
                };
                match salvar {
                    Ok(()) => versao.0 += 1,
                    Err(erro) => console.escrever(format!("Erro: {erro}")),
                }
            }
        }
        Some(Item::Terreno) => {
            ui.weak("Relevo de um Terreno. Esculpa-o pelo objeto, na vista da cena.");
        }
        Some(Item::Vegetacao) => {
            ui.weak("Mudas de uma Vegetação. Pinte-as pelo objeto, na vista da cena.");
        }
        Some(Item::Mapa) => {
            ui.weak("Mapa de blocos 2D. Pinte os blocos pelo objeto, na vista da cena.");
        }
        Some(Item::Idioma) => {
            ui.weak("Arquivo de tradução do jogo. Edite na janela Janela > Traduções.");
        }
        Some(Item::Shader) => {
            let mudado = std::fs::metadata(&caminho).and_then(|m| m.modified()).ok();
            let atual = painel
                .previa
                .as_ref()
                .is_some_and(|(c, m, _)| *c == caminho && *m == mudado);
            if !atual {
                let texto = std::fs::read_to_string(&caminho).unwrap_or_default();
                painel.previa = Some((caminho.clone(), mudado, texto));
            }
            let (_, ultima_data, texto) = painel.previa.as_mut()?;
            let relativo = projeto.relativo(&caminho);
            let analise = shader::analisar(texto);
            let conferencia = shader::conferir(texto);
            let linha_erro = conferencia
                .as_ref()
                .err()
                .and_then(|e| realce_wgsl::linha_do_erro(e));

            if analise.as_ref().is_ok_and(|a| {
                !a.eh_pos_processamento
                    || a.tem_superficie
                    || a.tem_vertice
                    || a.tem_apos_iluminacao
            }) {
                let mat_previa = Material {
                    cor: (220, 220, 220),
                    shader: relativo.clone(),
                    ..Default::default()
                };
                previa_material::widget(ui, previa_mat, mat_previa);
            }
            ui.weak("Shader WGSL (recompila ao salvar; erros preservam a última versão válida).");
            match &conferencia {
                Ok(()) => ui.colored_label(tema::paleta().sucesso, "Sem erros (Naga OK)"),
                Err(erro) => ui.colored_label(tema::paleta().perigo, erro),
            };
            let mut salvar_agora = false;
            ui.horizontal_wrapped(|ui| {
                if ui.button("Salvar").clicked() {
                    salvar_agora = true;
                }
                ui.menu_button(format!("Exemplos ({})", shader::EXEMPLOS.len()), |ui| {
                    for (nome, codigo) in shader::EXEMPLOS {
                        if ui.button(nome).clicked() {
                            *texto = codigo.to_string();
                            salvar_agora = true;
                            ui.close();
                        }
                    }
                });
                ui.menu_button("+ Inserir", |ui| {
                    for &(nome, desc, trecho) in realce_wgsl::SUGESTOES {
                        if ui.button(nome).on_hover_text(desc).clicked() {
                            if !texto.ends_with('\n') && !texto.is_empty() {
                                texto.push('\n');
                            }
                            texto.push_str(trecho);
                            ui.close();
                        }
                    }
                });
            });
            if let Ok(info) = &analise
                && !info.layout.itens.is_empty()
            {
                ui.collapsing(
                    format!("Parâmetros detectados ({})", info.layout.itens.len()),
                    |ui| {
                        for def in info.layout.ordenados_para_inspetor() {
                            ui.horizontal(|ui| {
                                ui.strong(&def.nome);
                                ui.weak(format!("{:?}", def.tipo));
                                if !def.descricao.is_empty() {
                                    ui.weak(&def.descricao);
                                }
                            });
                        }
                    },
                );
            }
            ui.collapsing("Variáveis e funções da Chronos", |ui| {
                for &(titulo, desc) in realce_wgsl::REFERENCIA {
                    ui.strong(titulo);
                    ui.weak(desc);
                }
            });
            let mut alterou = false;
            egui::ScrollArea::vertical().show(ui, |ui| {
                let total_linhas = texto.lines().count().max(1);
                ui.horizontal_top(|ui| {
                    let numeros: String = (1..=total_linhas)
                        .map(|n| {
                            if linha_erro == Some(n) {
                                format!("!{n:>3}\n")
                            } else {
                                format!(" {n:>3}\n")
                            }
                        })
                        .collect();
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(numeros)
                                .monospace()
                                .size(12.5)
                                .color(tema::paleta().fraco),
                        )
                        .selectable(false),
                    );
                    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
                        let job = realce_wgsl::diagramar(ui, buf.as_str(), wrap, linha_erro);
                        ui.fonts_mut(|f| f.layout_job(job))
                    };
                    let resp = ui.add(
                        egui::TextEdit::multiline(texto)
                            .code_editor()
                            .layouter(&mut layouter)
                            .desired_rows(22)
                            .desired_width(f32::INFINITY),
                    );
                    if resp.changed() {
                        alterou = true;
                    }
                });
            });
            // Recompilação automática quando válido e modificado, ou ao clicar em Salvar.
            if salvar_agora || (alterou && conferencia.is_ok()) {
                match std::fs::write(&caminho, texto.as_str()) {
                    Ok(()) => {
                        crate::vigia::anotar(&caminho);
                        *ultima_data = std::fs::metadata(&caminho).and_then(|m| m.modified()).ok();
                        versao.0 += 1;
                    }
                    Err(erro) => console.escrever(format!("Erro: {erro}")),
                }
            }
        }
        Some(Item::Grafo) => {
            ui.weak("Grafo de shader. Os materiais usam o .wgsl de mesmo nome.");
            if ui.button("Abrir o grafo").clicked() {
                pedido = Some(Pedido::Abrir(caminho.clone()));
            }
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
        Some(Item::Fonte) => match crate::fontes::info(&caminho) {
            Ok(info) => {
                ui.weak(format!(
                    "Fonte {} · {} · peso {}",
                    info.familia, info.variante, info.peso
                ));
                for tamanho in [14.0, 20.0, 32.0] {
                    ui.add_space(4.0);
                    super::tipografia::previa(ui, projeto, &projeto.relativo(&caminho), tamanho);
                }
                ui.add_space(6.0);
                ui.weak(
                    "Escolha-a num Texto, Botão, Lista ou Caixa de marcar, ou como padrão \
                     em Configurações do projeto.",
                );
            }
            Err(erro) => {
                ui.colored_label(tema::paleta().erro, format!("Fonte inválida: {erro}"));
            }
        },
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
