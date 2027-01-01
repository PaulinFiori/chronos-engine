//! Diálogos simples dos menus e perguntas de confirmação.

use bevy_egui::egui;

use super::{Resposta, campo_de_texto, criar_cena, expandir, seletor, seletor::Alvo, tema};
use crate::{
    console::Console,
    fisica::GerarColisor,
    modelos_de_projeto::{self, MODELOS},
    projeto::{Item, Projeto},
    versionamento::TipoDeProvedor,
};

/// Os campos da janela Novo projeto.
pub(super) struct NovoProjeto<'a> {
    pub nome: &'a mut String,
    pub onde: &'a mut String,
    pub modelo: &'a mut usize,
    pub versionamento: &'a mut Option<TipoDeProvedor>,
}

pub(super) fn novo_projeto(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    campos: NovoProjeto<'_>,
    console: &mut Console,
) -> bool {
    let NovoProjeto {
        nome,
        onde,
        modelo,
        versionamento,
    } = campos;
    let mut fechar = false;
    fechar |= tema::cabecalho_modal(
        ui,
        "Novo projeto",
        Some("Cria a pasta do projeto e abre um novo editor"),
        true,
    );
    let altura = tema::altura_corpo_modal(ctx, 460.0, 200.0);
    egui::ScrollArea::vertical()
        .id_salt("novo_projeto_scroll")
        .min_scrolled_height(0.0)
        .max_height(altura)
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Nome do projeto").color(tema::paleta().fraco));
            ui.add_sized(
                [ui.available_width(), 26.0],
                egui::TextEdit::singleline(nome)
                    .hint_text("Meu Jogo")
                    .margin(egui::Margin::symmetric(8, 4)),
            );
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Criar dentro da pasta").color(tema::paleta().fraco));
            let alvos = [("Escolher...", Alvo::Pasta)];
            seletor::campo(ui, onde, "~/Jogos", &alvos, crate::config::casa());
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Começar de").color(tema::paleta().fraco));
            for (i, m) in MODELOS.iter().enumerate() {
                ui.radio_value(modelo, i, m.titulo);
                ui.indent(m.chave, |ui| {
                    ui.label(
                        egui::RichText::new(m.descricao)
                            .small()
                            .color(tema::paleta().fraco),
                    );
                });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Versionamento").color(tema::paleta().fraco));
                let opcoes = [
                    (None, "Nenhum"),
                    (Some(TipoDeProvedor::Git), "Git"),
                    (Some(TipoDeProvedor::Plastic), "Plastic SCM"),
                ];
                tema::segmentos(ui, versionamento, &opcoes, tema::paleta().destaque);
            });
        });
    let nome_limpo = nome.trim();
    let valido = !nome_limpo.is_empty()
        && !nome_limpo.starts_with('.')
        && !nome_limpo.contains(['/', '\\'])
        && !onde.trim().is_empty();
    tema::rodape_modal(ui, |ui| {
        if tema::botao_destaque(ui, "Criar", valido).clicked() {
            let pasta = expandir(onde.trim()).join(nome_limpo);
            let escolhido = &MODELOS[(*modelo).min(MODELOS.len() - 1)];
            let tipo = *versionamento;
            match modelos_de_projeto::criar(&pasta, Some(nome_limpo), escolhido.chave, tipo) {
                Ok(()) => {
                    console.escrever(format!(
                        "Projeto {} criado em {}",
                        escolhido.titulo,
                        pasta.display()
                    ));
                    // O `git init` fica fora da interface, antes do novo editor.
                    std::thread::spawn(move || {
                        if tipo == Some(TipoDeProvedor::Git)
                            && let Err(erro) = crate::versionamento::git::Git::new(&pasta).iniciar()
                        {
                            crate::versionamento::avisar(format!("Aviso: {erro}"));
                        }
                        if let Ok(exe) = std::env::current_exe() {
                            let _ = std::process::Command::new(exe)
                                .arg("--projeto")
                                .arg(&pasta)
                                .env_remove("CHRONOS_CENA")
                                .env_remove("CHRONOS_PROJETO")
                                .env_remove("CHRONOS_SCREENSHOT")
                                .spawn();
                        }
                    });
                    fechar = true;
                }
                Err(erro) => console.escrever(format!("Erro: {erro}")),
            }
        }
        fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
    });
    fechar
}

pub(super) fn nova_cena(
    ui: &mut egui::Ui,
    nome: &mut String,
    projeto: &Projeto,
    console: &mut Console,
) -> (bool, Option<Resposta>) {
    let mut fechar = false;
    let mut resposta = None;
    fechar |= tema::cabecalho_modal(ui, "Nova cena", Some("Criada dentro de assets/cenas"), true);
    let (enter, preenchido) = campo_de_texto(ui, nome, "Nome da cena", None);
    let mut criar = enter;
    tema::rodape_modal(ui, |ui| {
        criar |= tema::botao_destaque(ui, "Criar", preenchido).clicked();
        fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
    });
    if criar {
        match criar_cena(projeto, nome) {
            Ok(caminho) => resposta = Some(Resposta::Abrir(caminho)),
            Err(erro) => console.escrever(format!("Erro: {erro}")),
        }
        fechar = true;
    }
    (fechar, resposta)
}

pub(super) fn salvar_como(
    ui: &mut egui::Ui,
    nome: &mut String,
    projeto: &Projeto,
    console: &mut Console,
) -> (bool, Option<Resposta>) {
    let mut fechar = false;
    let mut resposta = None;
    fechar |= tema::cabecalho_modal(
        ui,
        "Salvar cena como",
        Some("Salva uma nova cópia em assets/cenas"),
        true,
    );
    let (enter, preenchido) = campo_de_texto(ui, nome, "Nome da cena", None);
    let mut salvar = enter;
    tema::rodape_modal(ui, |ui| {
        salvar |= tema::botao_destaque(ui, "Salvar", preenchido).clicked();
        fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
    });
    if salvar {
        // Cria primeiro: valida o nome e nunca sobrescreve outra cena.
        match criar_cena(projeto, nome) {
            Ok(caminho) => resposta = Some(Resposta::SalvarComo(caminho)),
            Err(erro) => console.escrever(format!("Erro: {erro}")),
        }
        fechar = true;
    }
    (fechar, resposta)
}

pub(super) fn abrir_cena(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    projeto: &Projeto,
) -> (bool, Option<Resposta>) {
    let mut fechar = false;
    let mut resposta = None;
    fechar |= tema::cabecalho_modal(
        ui,
        "Abrir cena",
        Some("Escolha uma cena em assets/cenas"),
        true,
    );
    let cenas = projeto.todos(Item::Cena);
    let altura = tema::altura_corpo_modal(ctx, 340.0, 200.0);
    egui::ScrollArea::vertical()
        .id_salt("abrir_cena_scroll")
        .min_scrolled_height(0.0)
        .max_height(altura)
        .show(ui, |ui| {
            if cenas.is_empty() {
                ui.weak("Nenhuma cena encontrada no projeto.");
            }
            for cena in cenas {
                let botao =
                    egui::Button::new(&cena).min_size(egui::vec2(ui.available_width(), 28.0));
                if ui.add(botao).clicked() {
                    resposta = Some(Resposta::Abrir(projeto.raiz.join(cena)));
                    fechar = true;
                }
            }
        });
    tema::rodape_modal(ui, |ui| {
        fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
    });
    (fechar, resposta)
}

pub(super) fn importar(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    caminho: &mut String,
    projeto: &Projeto,
    console: &mut Console,
) -> (bool, Option<Resposta>) {
    let mut fechar = false;
    let mut resposta = None;
    fechar |= tema::cabecalho_modal(
        ui,
        "Importar arquivo",
        Some("Copia o arquivo para a pasta correta em assets/"),
        true,
    );
    let id_do_colisor = egui::Id::new("colisor_ao_importar");
    let mut colisor: Option<GerarColisor> = ui
        .ctx()
        .data(|d| d.get_temp(id_do_colisor))
        .unwrap_or_default();
    let minusculo = caminho.trim().to_lowercase();
    let e_modelo =
        minusculo.ends_with(".glb") || minusculo.ends_with(".gltf") || minusculo.ends_with(".obj");
    let mut enter = false;
    let mut preenchido = false;
    let altura = tema::altura_corpo_modal(ctx, 300.0, 200.0);
    egui::ScrollArea::vertical()
                    .id_salt("importar_scroll")
                    .min_scrolled_height(0.0)
                    .max_height(altura)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    "Aceita cena, material, prefab ou idioma (.ron), script (.rhai), \
                                     shader (.wgsl), áudio (.ogg, .wav, .mp3, .flac), imagem (.png, \
                                     .jpg, .webp, .bmp, .tga, .hdr), fonte (.ttf, .otf) ou modelo (.glb, \
                                     .gltf, .obj).",
                                )
                                .size(12.0)
                                .color(tema::paleta().fraco),
                            )
                            .wrap(),
                        );
                        ui.add_space(8.0);
                        let aceitos = Alvo::Arquivo(&[
                            "ron", "rhai", "wgsl", "ogg", "oga", "wav", "mp3", "flac", "png",
                            "jpg", "jpeg", "webp", "bmp", "tga", "hdr", "glb", "gltf", "obj", "ttf",
                            "otf",
                        ]);
                        let res =
                            campo_de_texto(ui, caminho, "/caminho/do/arquivo", Some(aceitos));
                        enter = res.0;
                        preenchido = res.1;
                        if e_modelo {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label("Colisor ao pôr na cena");
                                egui::ComboBox::from_id_salt(id_do_colisor)
                                    .selected_text(colisor.map_or("Nenhum", GerarColisor::nome))
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut colisor, None, "Nenhum");
                                        for c in GerarColisor::TODOS {
                                            ui.selectable_value(&mut colisor, Some(c), c.nome());
                                        }
                                    });
                            });
                            ui.ctx().data_mut(|d| d.insert_temp(id_do_colisor, colisor));
                        }
                    });
    let mut importar = enter;
    tema::rodape_modal(ui, |ui| {
        importar |= tema::botao_destaque(ui, "Importar", preenchido).clicked();
        fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
    });
    if importar {
        match projeto.importar(&expandir(caminho.trim())) {
            Ok(novo) => {
                let arquivo = projeto.relativo(&novo);
                console.escrever(format!("Importado: {arquivo}"));
                if e_modelo {
                    resposta = Some(Resposta::ImportouModelo(arquivo, colisor));
                }
            }
            Err(erro) => console.escrever(format!("Erro: {erro}")),
        }
        fechar = true;
    }
    (fechar, resposta)
}

pub(super) fn confirmar_saida(ui: &mut egui::Ui) -> (bool, Option<Resposta>) {
    let mut fechar = false;
    let mut resposta = None;
    fechar |= tema::cabecalho_modal(
        ui,
        "Sair sem salvar?",
        Some("Alterações não salvas serão perdidas"),
        true,
    );
    ui.add(egui::Label::new("A cena aberta tem alterações que ainda não foram gravadas.").wrap());
    tema::rodape_modal(ui, |ui| {
        if tema::botao_destaque(ui, "Salvar e sair", true).clicked() {
            resposta = Some(Resposta::SalvarESair);
            fechar = true;
        }
        if tema::botao_perigo(ui, "Sair sem salvar", true).clicked() {
            resposta = Some(Resposta::Sair);
        }
        fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
    });
    (fechar, resposta)
}

pub(super) fn sobre(ui: &mut egui::Ui) -> bool {
    let mut fechar = false;
    fechar |= tema::cabecalho_modal(ui, "Chronos Engine", None, true);
    ui.horizontal(|ui| {
        tema::selo(
            ui,
            &format!("v{}", env!("CARGO_PKG_VERSION")),
            tema::paleta().selecao,
            tema::paleta().destaque,
        );
        ui.weak("Bevy 0.20 · Avian3D 0.8 · Rhai");
    });
    ui.add_space(8.0);
    ui.add(
        egui::Label::new(
            "Engine de jogos em Rust com editor visual, scripts em Rhai e suporte a \
                         3D, 2D, Web e Android.",
        )
        .wrap(),
    );
    tema::rodape_modal(ui, |ui| {
        fechar |= tema::botao_secundario(ui, "Fechar").clicked();
    });
    fechar
}

/// A cena mudou no disco e há mudanças aqui. `Some(true)` é recarregar.
/// Sem `valida`, o arquivo não abre e só resta manter a da tela.
pub fn cena_mudou_fora(ctx: &egui::Context, arquivo: &str, valida: bool) -> Option<bool> {
    let mut resposta = None;
    tema::modal("cena_de_fora").show(ctx, |ui| {
        ui.set_width(tema::largura_modal(ctx, 440.0));
        tema::cabecalho_modal(ui, "A cena mudou no disco", Some(arquivo), false);
        ui.add(
            egui::Label::new(
                "Outro programa alterou este arquivo, e você tem mudanças que ainda não foram salvas.",
            )
            .wrap(),
        );
        if !valida {
            ui.add_space(6.0);
            ui.colored_label(
                tema::paleta().erro,
                "O arquivo novo está incompleto ou inválido e não pode ser aberto.",
            );
        }
        ui.add_space(4.0);
        ui.weak("Manter a minha: o próximo Ctrl+S grava por cima do arquivo.");
        tema::rodape_modal(ui, |ui| {
            if tema::botao_destaque(ui, "Recarregar do disco", valida).clicked() {
                resposta = Some(true);
            }
            if tema::botao_secundario(ui, "Manter a minha").clicked() {
                resposta = Some(false);
            }
        });
    });
    resposta
}

/// Depois de salvar uma cópia alterada. `Some(true)` é alterar as outras.
pub fn alterar_as_outras(
    ctx: &egui::Context,
    nome: &str,
    arquivo: &str,
    outras_nesta_cena: usize,
) -> Option<bool> {
    let mut resposta = None;
    let modal = tema::modal("prefab").show(ctx, |ui| {
        ui.set_width(tema::largura_modal(ctx, 440.0));
        let fechar = tema::cabecalho_modal(ui, "Alterar as outras cópias?", Some(arquivo), true);
        ui.add(egui::Label::new(format!("\"{nome}\" ficou diferente do prefab.")).wrap());
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(format!(
                "Há {outras_nesta_cena} outra(s) cópia(s) nesta cena. As de outras cenas \
                 também mudam. O que cada uma personalizou é mantido."
            ))
            .wrap(),
        );
        ui.add_space(4.0);
        ui.weak("Ctrl+Z desfaz a cena, mas não o arquivo do prefab.");
        tema::rodape_modal(ui, |ui| {
            if tema::botao_destaque(ui, "Alterar todas", true).clicked() {
                resposta = Some(true);
            }
            if tema::botao_secundario(ui, "Só esta").clicked() || fechar {
                resposta = Some(false);
            }
        });
    });
    resposta.or(modal.should_close().then_some(false))
}
