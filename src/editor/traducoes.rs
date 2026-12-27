//! Painel Traduções: edita os idiomas (`assets/idiomas/*.ron`) e suas chaves
//! sem código, com prévia ao vivo na aba Jogo.

use bevy_egui::egui;

use super::tema;
use crate::{
    config::ConfigDoProjeto,
    console::Console,
    idioma::{Idioma, Traducoes},
    projeto::Projeto,
};

#[derive(Default)]
pub struct Painel {
    busca: String,
    nova_chave: String,
    novo_codigo: String,
    novo_nome: String,
}

impl Painel {
    pub fn desenhar(
        &mut self,
        ui: &mut egui::Ui,
        traducoes: &mut Traducoes,
        config: &mut ConfigDoProjeto,
        projeto: &Projeto,
        console: &mut Console,
    ) {
        let paleta = tema::paleta();
        let codigos = traducoes.codigos();

        ui.horizontal_wrapped(|ui| {
            ui.label(tema::titulo("Idiomas do jogo"));
            ui.add_space(6.0);
            ui.label("Padrão:");
            let texto_padrao = if config.idioma_padrao.is_empty() {
                if traducoes.padrao.is_empty() {
                    "(nenhum)".to_string()
                } else {
                    format!("Automático ({})", traducoes.padrao)
                }
            } else {
                config.idioma_padrao.clone()
            };
            let mut padrao = config.idioma_padrao.clone();
            egui::ComboBox::from_id_salt("idioma_padrao")
                .selected_text(texto_padrao)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut padrao, String::new(), "Automático");
                    for c in &codigos {
                        ui.selectable_value(&mut padrao, c.clone(), c);
                    }
                });
            if padrao != config.idioma_padrao {
                config.idioma_padrao = padrao;
                if let Err(e) = config.gravar(projeto) {
                    console.escrever(format!("Erro ao salvar projeto.ron: {e}"));
                }
            }

            ui.add_space(6.0);
            ui.label("Prévia:");
            let previa_texto = traducoes
                .previa
                .clone()
                .unwrap_or_else(|| format!("Padrão ({})", traducoes.padrao));
            egui::ComboBox::from_id_salt("idioma_previa")
                .selected_text(previa_texto)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut traducoes.previa, None, "Padrão");
                    for c in &codigos {
                        ui.selectable_value(&mut traducoes.previa, Some(c.clone()), c);
                    }
                });
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Novo idioma:");
            ui.add(
                egui::TextEdit::singleline(&mut self.novo_codigo)
                    .hint_text("pt-BR")
                    .desired_width(68.0),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.novo_nome)
                    .hint_text("Português")
                    .desired_width(110.0),
            );
            let pode = !self.novo_codigo.trim().is_empty();
            if ui
                .add_enabled(pode, egui::Button::new("+ Idioma"))
                .clicked()
            {
                let codigo = self.novo_codigo.trim().to_string();
                let nome = if self.novo_nome.trim().is_empty() {
                    codigo.clone()
                } else {
                    self.novo_nome.trim().to_string()
                };
                let mut textos = std::collections::BTreeMap::new();
                for chave in traducoes.chaves() {
                    textos.insert(chave, String::new());
                }
                match traducoes.gravar(&projeto.raiz, &codigo, Idioma { nome, textos }) {
                    Ok(()) => {
                        self.novo_codigo.clear();
                        self.novo_nome.clear();
                    }
                    Err(e) => console.escrever(format!("Erro ao criar idioma: {e}")),
                }
            }
            ui.separator();
            ui.add(
                egui::TextEdit::singleline(&mut self.nova_chave)
                    .hint_text("menu.jogar")
                    .desired_width(130.0),
            );
            let pode_chave = !self.nova_chave.trim().is_empty() && !codigos.is_empty();
            if ui
                .add_enabled(pode_chave, egui::Button::new("+ Chave"))
                .clicked()
            {
                let chave = self.nova_chave.trim().trim_start_matches('@').to_string();
                if !chave.is_empty() {
                    for codigo in &codigos {
                        if let Some(mut idioma) = traducoes.idiomas.get(codigo).cloned() {
                            idioma.textos.entry(chave.clone()).or_default();
                            if let Err(e) = traducoes.gravar(&projeto.raiz, codigo, idioma) {
                                console.escrever(format!("Erro em idiomas/{codigo}.ron: {e}"));
                            }
                        }
                    }
                    self.nova_chave.clear();
                }
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.busca)
                    .hint_text("Filtrar…")
                    .desired_width(110.0),
            );
        });

        ui.weak(
            "Na interface (Texto, Botão, Caixa de marcar), escreva @chave para traduzir \
             automaticamente. Use Lista de opções » Idioma para o jogador trocar.",
        );
        ui.separator();

        if codigos.is_empty() {
            ui.weak("Nenhum idioma ainda. Crie um acima (por exemplo, pt-BR e en).");
            return;
        }

        let filtro = self.busca.trim().to_lowercase();
        let chaves: Vec<String> = traducoes
            .chaves()
            .into_iter()
            .filter(|k| filtro.is_empty() || k.to_lowercase().contains(&filtro))
            .collect();

        let mut salvar_idiomas: Vec<String> = Vec::new();
        let mut remover_chave: Option<String> = None;

        egui::ScrollArea::both()
            .id_salt("tabela_traducoes")
            .auto_shrink(false)
            .show(ui, |ui| {
                egui::Grid::new("grade_traducoes")
                    .striped(true)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("Chave");
                        for codigo in &codigos {
                            let nome = traducoes
                                .idiomas
                                .get(codigo)
                                .map(|i| i.nome.as_str())
                                .unwrap_or("");
                            ui.strong(format!("{codigo} ({nome})"));
                        }
                        ui.label("");
                        ui.end_row();

                        // Linha editável para o nome legível de cada idioma.
                        ui.weak("Nome no menu");
                        for codigo in &codigos {
                            if let Some(idioma) = traducoes.idiomas.get_mut(codigo) {
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut idioma.nome)
                                        .desired_width(170.0),
                                );
                                if resp.changed() && !salvar_idiomas.contains(codigo) {
                                    salvar_idiomas.push(codigo.clone());
                                }
                            }
                        }
                        ui.label("");
                        ui.end_row();

                        for chave in &chaves {
                            ui.monospace(format!("@{chave}"));
                            for codigo in &codigos {
                                if let Some(idioma) = traducoes.idiomas.get_mut(codigo) {
                                    let valor = idioma.textos.entry(chave.clone()).or_default();
                                    let vazio = valor.is_empty();
                                    let mut campo =
                                        egui::TextEdit::singleline(valor).desired_width(170.0);
                                    if vazio {
                                        campo = campo.hint_text("(sem tradução)");
                                    }
                                    let resp = ui.add(campo);
                                    if vazio {
                                        ui.painter().rect_stroke(
                                            resp.rect,
                                            3.0,
                                            egui::Stroke::new(
                                                1.0,
                                                paleta.parado.gamma_multiply(0.5),
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    if resp.changed() && !salvar_idiomas.contains(codigo) {
                                        salvar_idiomas.push(codigo.clone());
                                    }
                                }
                            }
                            if ui
                                .small_button("✖")
                                .on_hover_text("Remover esta chave de todos os idiomas")
                                .clicked()
                            {
                                remover_chave = Some(chave.clone());
                            }
                            ui.end_row();
                        }
                    });
            });

        if let Some(chave) = remover_chave {
            for codigo in &codigos {
                if let Some(idioma) = traducoes.idiomas.get_mut(codigo)
                    && idioma.textos.remove(&chave).is_some()
                    && !salvar_idiomas.contains(codigo)
                {
                    salvar_idiomas.push(codigo.clone());
                }
            }
        }

        for codigo in salvar_idiomas {
            if let Some(idioma) = traducoes.idiomas.get(&codigo).cloned()
                && let Err(e) = traducoes.gravar(&projeto.raiz, &codigo, idioma)
            {
                console.escrever(format!("Erro em idiomas/{codigo}.ron: {e}"));
            }
        }
    }
}
