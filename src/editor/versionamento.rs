//! Painel Versionamento: arquivos alterados, diff, commit, ramos, histórico e
//! travas. Os comandos rodam fora daqui, no `versionamento::tarefas::Gerente`.

use std::{collections::BTreeSet, path::Path};

use bevy_egui::egui;

use super::tema;
use crate::{
    console::Console,
    versionamento::{
        self, ArquivoAlterado, StatusArquivo, TipoDeProvedor,
        tarefas::{Concluida, Gerente, Operacao},
    },
};

/// Menu com campo de texto: o `menu_button` do egui fecha a qualquer clique,
/// inclusive no campo. Este só fecha num clique fora ou com `ui.close()`.
fn menu_com_campo(
    ui: &mut egui::Ui,
    rotulo: &str,
    conteudo: impl FnOnce(&mut egui::Ui),
) -> (egui::Response, Option<egui::InnerResponse<()>>) {
    egui::containers::menu::MenuButton::new(rotulo)
        .config(
            egui::containers::menu::MenuConfig::new()
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
        )
        .ui(ui, conteudo)
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Aba {
    #[default]
    Alteracoes,
    Historico,
    Travas,
}

enum Confirmacao {
    Reverter(ArquivoAlterado),
    /// Commit com binários grandes.
    Grandes {
        mensagem: String,
        arquivos: Vec<String>,
        grandes: Vec<(String, u64)>,
    },
}

/// O que o editor sabe e o painel precisa.
#[derive(Clone, Copy)]
pub struct Contexto {
    /// Por que não se pode mexer nos arquivos agora.
    pub bloqueio: Option<&'static str>,
    pub cena_alterada: bool,
    pub scripts_alterados: bool,
}

/// O que, mudando, pede uma nova leitura do repositório.
#[derive(Default, Clone, Copy, PartialEq)]
pub struct Sinais {
    pub nao_salvo: bool,
    pub versao: u32,
    pub com_foco: bool,
    pub mudou_fora: bool,
}

#[derive(Default)]
pub struct Painel {
    pub gerente: Gerente,
    aba: Aba,
    /// Os que ficam de fora do commit; o resto vai.
    desmarcados: BTreeSet<String>,
    mensagem: String,
    novo_ramo: String,
    url: String,
    repositorio: String,
    criar_repositorio: bool,
    diff: Option<(String, String)>,
    confirmacao: Option<Confirmacao>,
    sinais: Sinais,
    /// Desenhado neste quadro e no anterior.
    desenhado: bool,
    estava_aberto: bool,
}

impl Painel {
    /// A cada quadro: acompanha o projeto e recolhe o que terminou.
    pub fn atualizar(
        &mut self,
        pasta: &Path,
        sinais: Sinais,
        console: &mut Console,
    ) -> Option<Concluida> {
        self.gerente.abrir(pasta);
        for aviso in versionamento::avisos() {
            console.escrever(aviso);
        }
        let antes = std::mem::replace(&mut self.sinais, sinais);
        let salvou = antes.nao_salvo && !sinais.nao_salvo;
        let voltou = !antes.com_foco && sinais.com_foco;
        let abriu = self.desenhado && !self.estava_aberto;
        self.estava_aberto = std::mem::take(&mut self.desenhado);
        if abriu {
            self.gerente.pedir(Operacao::Atualizar);
        } else if salvou || voltou || sinais.mudou_fora || antes.versao != sinais.versao {
            self.gerente.pedir(Operacao::Status);
        }
        let concluida = self.gerente.receber()?;
        let resultado = &concluida.resultado;
        match &concluida.operacao {
            Operacao::Diff(_) if resultado.sucesso => self.diff = concluida.diff.clone(),
            operacao => {
                let texto = resultado.mensagem.trim();
                if !resultado.sucesso {
                    console.escrever(format!("Erro: {texto}"));
                } else if !texto.is_empty() {
                    console.escrever(format!("Versionamento: {texto}"));
                }
                if resultado.sucesso && matches!(operacao, Operacao::Commit { .. }) {
                    self.mensagem.clear();
                    self.desmarcados.clear();
                }
                // O que mudou no disco precisa do histórico e dos ramos novos.
                self.gerente.pedir(Operacao::Atualizar);
            }
        }
        Some(concluida)
    }

    pub fn com_janela(&self) -> bool {
        self.diff.is_some() || self.confirmacao.is_some() || self.gerente.mexendo_no_disco()
    }

    pub fn plastic(&self) -> bool {
        self.gerente.retrato.tipo == Some(TipoDeProvedor::Plastic)
    }

    /// `main · 3`, para a barra de status.
    pub fn selo(&self) -> Option<String> {
        let estado = self.gerente.retrato.estado.as_ref()?;
        let conflitos = estado.conflitos().count();
        let alerta = if conflitos > 0 { " · conflito" } else { "" };
        Some(format!(
            "{} · {}{alerta}",
            estado.ramo,
            estado.arquivos.len()
        ))
    }

    /// Travar ou destravar pelo painel Projeto. `arquivo` é o caminho inteiro.
    pub fn travar(&mut self, arquivo: &Path, travar: bool, console: &mut Console) {
        let Ok(relativo) = arquivo.strip_prefix(self.gerente.pasta()) else {
            return;
        };
        let relativo = relativo.to_string_lossy().replace('\\', "/");
        let operacao = if travar {
            Operacao::Travar(relativo)
        } else {
            Operacao::Destravar(relativo)
        };
        if !self.gerente.pedir(operacao) {
            console.escrever("Espere o versionamento terminar a operação atual.");
        }
    }

    /// Devolve se a pessoa pediu para salvar.
    pub fn desenhar(&mut self, ui: &mut egui::Ui, contexto: Contexto) -> bool {
        self.desenhado = true;
        let cores = tema::paleta();
        let Some(tipo) = self.gerente.retrato.tipo else {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| self.sem_versionamento(ui));
            return false;
        };
        self.cabecalho(ui, tipo, contexto);
        tema::linha(ui);
        if let Some(erro) = &self.gerente.retrato.erro {
            ui.add(egui::Label::new(egui::RichText::new(erro).color(cores.erro)).wrap());
        }
        let conflitos = self
            .gerente
            .retrato
            .estado
            .as_ref()
            .map_or(0, |e| e.conflitos().count());
        if conflitos > 0 {
            let aviso = format!(
                "{conflitos} arquivo(s) em conflito de merge. Resolva num editor externo antes \
                 de salvar ou fazer commit; a cena aberta não é trocada por um arquivo inválido."
            );
            ui.add(egui::Label::new(egui::RichText::new(aviso).color(cores.erro)).wrap());
        }
        let mut abas = vec![
            (Aba::Alteracoes, "Alterações"),
            (Aba::Historico, "Histórico"),
        ];
        if tipo == TipoDeProvedor::Plastic {
            abas.push((Aba::Travas, "Travas"));
        } else if self.aba == Aba::Travas {
            self.aba = Aba::Alteracoes;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            tema::segmentos(ui, &mut self.aba, &abas, cores.destaque);
        });
        ui.add_space(4.0);
        let mut salvar = false;
        egui::ScrollArea::vertical()
            .id_salt("versionamento")
            .auto_shrink(false)
            .show(ui, |ui| match self.aba {
                Aba::Alteracoes => salvar = self.alteracoes(ui, tipo, contexto),
                Aba::Historico => self.historico(ui),
                Aba::Travas => self.travas(ui),
            });
        salvar
    }

    fn sem_versionamento(&mut self, ui: &mut egui::Ui) {
        tema::estado_vazio(
            ui,
            "Projeto sem controle de versão",
            "Guarde o histórico do projeto com Git ou com Plastic SCM (Unity Version Control).",
        );
        let ocupado = self.gerente.ocupado().is_some();
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            ui.set_max_width(420.0);
            if ocupado {
                ui.spinner();
            }
            tema::secao_modal(ui, "Git", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.url)
                        .hint_text("Remoto (opcional): git@servidor:pessoa/jogo.git")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(6.0);
                if tema::botao_destaque(ui, "Iniciar com Git", !ocupado).clicked() {
                    let remoto = self.url.clone();
                    self.gerente.pedir(Operacao::IniciarGit { remoto });
                }
            });
            ui.add_space(8.0);
            tema::secao_modal(ui, "Plastic SCM (Unity Version Control)", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.repositorio)
                        .hint_text("Repositório: MeuJogo@organizacao@cloud")
                        .desired_width(f32::INFINITY),
                );
                ui.checkbox(
                    &mut self.criar_repositorio,
                    "Criar este repositório no servidor",
                );
                ui.add_space(6.0);
                let pode = !ocupado && !self.repositorio.trim().is_empty();
                if tema::botao_destaque(ui, "Iniciar com Plastic SCM", pode).clicked() {
                    self.gerente.pedir(Operacao::IniciarPlastic {
                        repositorio: self.repositorio.clone(),
                        criar: self.criar_repositorio,
                    });
                }
            });
        });
    }

    fn cabecalho(&mut self, ui: &mut egui::Ui, tipo: TipoDeProvedor, contexto: Contexto) {
        let cores = tema::paleta();
        let ocupado = self.gerente.ocupado().map(Operacao::descricao);
        let livre = ocupado.is_none();
        let bloqueio = contexto.bloqueio;
        let retrato = &self.gerente.retrato;
        let estado = retrato.estado.clone().unwrap_or_default();
        let ramos = retrato.ramos.clone();
        let remoto = retrato.remoto.clone();
        let mut pedido = None;
        ui.horizontal_wrapped(|ui| {
            tema::selo(ui, tipo.nome(), cores.selecao, cores.destaque);
            ui.add_enabled_ui(livre && bloqueio.is_none(), |ui| {
                let combo = egui::ComboBox::from_id_salt("ramo")
                    .selected_text(&estado.ramo)
                    .show_ui(ui, |ui| {
                        for ramo in &ramos {
                            if ui.selectable_label(ramo.atual, &ramo.nome).clicked() && !ramo.atual
                            {
                                pedido = Some(Operacao::TrocarRamo(ramo.nome.clone()));
                            }
                        }
                    });
                if let Some(motivo) = bloqueio {
                    combo.response.on_disabled_hover_text(motivo);
                }
                menu_com_campo(ui, "+ Ramo", |ui| {
                    ui.set_min_width(220.0);
                    ui.add(egui::TextEdit::singleline(&mut self.novo_ramo).hint_text("Nome"));
                    let nome = self.novo_ramo.trim();
                    if ui
                        .add_enabled(!nome.is_empty(), egui::Button::new("Criar e trocar"))
                        .clicked()
                    {
                        pedido = Some(Operacao::CriarRamo(nome.to_string()));
                        self.novo_ramo.clear();
                        ui.close();
                    }
                });
            });
            ui.add_enabled_ui(livre, |ui| {
                if ui.button("Atualizar").clicked() {
                    pedido = Some(Operacao::Atualizar);
                }
                let contagem = |rotulo: &str, n: Option<u32>| match n {
                    Some(n) if n > 0 => format!("{rotulo} ({n})"),
                    _ => rotulo.to_string(),
                };
                let baixar = if tipo == TipoDeProvedor::Git {
                    contagem("Pull", estado.atras)
                } else {
                    "Update".into()
                };
                let tem_remoto = tipo == TipoDeProvedor::Plastic || remoto.is_some();
                let mut botao =
                    ui.add_enabled(tem_remoto && bloqueio.is_none(), egui::Button::new(baixar));
                if let Some(motivo) = bloqueio {
                    botao = botao.on_disabled_hover_text(motivo);
                } else if !tem_remoto {
                    botao = botao.on_disabled_hover_text("Configure o remoto primeiro");
                }
                if botao.clicked() {
                    pedido = Some(Operacao::Baixar);
                }
                if tipo == TipoDeProvedor::Plastic {
                    return;
                }
                let enviar = egui::Button::new(contagem("Push", estado.a_frente));
                if ui.add_enabled(remoto.is_some(), enviar).clicked() {
                    pedido = Some(Operacao::Enviar);
                }
                if ui
                    .add_enabled(remoto.is_some(), egui::Button::new("Fetch"))
                    .clicked()
                {
                    pedido = Some(Operacao::Buscar);
                }
                let (menu, _) = menu_com_campo(ui, "Remoto", |ui| {
                    ui.set_min_width(340.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.url)
                            .hint_text("Endereço do origin (vazio remove)")
                            .desired_width(f32::INFINITY),
                    );
                    if ui.button("Salvar").clicked() {
                        pedido = Some(Operacao::DefinirRemoto(self.url.clone()));
                        ui.close();
                    }
                });
                // Ao abrir, o campo mostra o que está configurado.
                if menu.clicked() {
                    self.url = remoto.clone().unwrap_or_default();
                }
            });
            if let Some(texto) = ocupado {
                ui.spinner();
                ui.weak(texto);
            }
        });
        ui.add_space(4.0);
        if let Some(operacao) = pedido {
            self.gerente.pedir(operacao);
        }
    }

    fn alteracoes(&mut self, ui: &mut egui::Ui, tipo: TipoDeProvedor, contexto: Contexto) -> bool {
        let cores = tema::paleta();
        let arquivos = self
            .gerente
            .retrato
            .estado
            .as_ref()
            .map_or_else(Vec::new, |e| e.arquivos.clone());
        let livre = self.gerente.ocupado().is_none();
        let mut salvar = false;
        if contexto.cena_alterada || contexto.scripts_alterados {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    cores.destaque,
                    "Há mudanças não salvas: elas não entram no commit.",
                );
                salvar = ui.button("Salvar agora").clicked();
            });
        }
        let acao = if tipo == TipoDeProvedor::Git {
            "Commit"
        } else {
            "Check-in"
        };
        ui.add(
            egui::TextEdit::multiline(&mut self.mensagem)
                .hint_text(format!("Mensagem do {}", acao.to_lowercase()))
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        );
        let marcados: Vec<String> = arquivos
            .iter()
            .filter(|a| !self.desmarcados.contains(&a.caminho))
            .map(|a| a.caminho.clone())
            .collect();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let pode = livre && !marcados.is_empty() && !self.mensagem.trim().is_empty();
            if tema::botao_destaque(ui, acao, pode).clicked() {
                self.gravar(tipo, marcados.clone());
            }
            ui.weak(format!("{} de {}", marcados.len(), arquivos.len()));
        });
        ui.add_space(6.0);
        tema::linha(ui);
        if arquivos.is_empty() {
            ui.add_space(8.0);
            ui.weak("Nenhuma alteração pendente.");
            return salvar;
        }
        let mut todos = marcados.len() == arquivos.len();
        if ui.checkbox(&mut todos, "Todos").changed() {
            self.desmarcados = if todos {
                BTreeSet::new()
            } else {
                arquivos.iter().map(|a| a.caminho.clone()).collect()
            };
        }
        let mut pedido = None;
        for arquivo in &arquivos {
            ui.horizontal(|ui| {
                let mut marcado = !self.desmarcados.contains(&arquivo.caminho);
                if ui.checkbox(&mut marcado, "").changed() {
                    if marcado {
                        self.desmarcados.remove(&arquivo.caminho);
                    } else {
                        self.desmarcados.insert(arquivo.caminho.clone());
                    }
                }
                ui.label(
                    egui::RichText::new(arquivo.status.letra())
                        .monospace()
                        .strong()
                        .color(cor_do_status(arquivo.status)),
                )
                .on_hover_text(arquivo.status.nome());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let reverter = ui.add_enabled(
                        livre && contexto.bloqueio.is_none(),
                        egui::Button::new("Reverter").small(),
                    );
                    let reverter = match contexto.bloqueio {
                        Some(motivo) => reverter.on_disabled_hover_text(motivo),
                        None => reverter,
                    };
                    if reverter.clicked() {
                        self.confirmacao = Some(Confirmacao::Reverter(arquivo.clone()));
                    }
                    if ui
                        .add_enabled(livre, egui::Button::new("Diff").small())
                        .clicked()
                    {
                        pedido = Some(Operacao::Diff(arquivo.clone()));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let nome = match &arquivo.antigo {
                            Some(antigo) => format!("{antigo} » {}", arquivo.caminho),
                            None => arquivo.caminho.clone(),
                        };
                        ui.add(egui::Label::new(&nome).truncate())
                            .on_hover_text(nome.as_str());
                    });
                });
            });
        }
        if let Some(operacao) = pedido {
            self.gerente.pedir(operacao);
        }
        salvar
    }

    /// Commit, depois de avisar dos binários grandes.
    fn gravar(&mut self, tipo: TipoDeProvedor, arquivos: Vec<String>) {
        let mensagem = self.mensagem.trim().to_string();
        let grandes = if tipo == TipoDeProvedor::Git {
            versionamento::binarios_grandes(self.gerente.pasta(), &arquivos)
        } else {
            Vec::new()
        };
        if grandes.is_empty() {
            self.gerente.pedir(Operacao::Commit { mensagem, arquivos });
        } else {
            self.confirmacao = Some(Confirmacao::Grandes {
                mensagem,
                arquivos,
                grandes,
            });
        }
    }

    fn historico(&self, ui: &mut egui::Ui) {
        let cores = tema::paleta();
        let historico = &self.gerente.retrato.historico;
        if historico.is_empty() {
            ui.weak("Ainda não há commits.");
        }
        for commit in historico {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(&commit.id)
                        .monospace()
                        .color(cores.destaque),
                );
                ui.weak(&commit.data);
                ui.weak(&commit.autor);
            });
            ui.add(egui::Label::new(&commit.mensagem).wrap());
            ui.add_space(4.0);
            tema::linha(ui);
        }
    }

    fn travas(&mut self, ui: &mut egui::Ui) {
        ui.add(
            egui::Label::new(
                egui::RichText::new(
                    "Para travar um arquivo, clique nele com o botão direito no painel Projeto.",
                )
                .color(tema::paleta().fraco),
            )
            .wrap(),
        );
        ui.add_space(4.0);
        let travas = self.gerente.retrato.travas.clone();
        if travas.is_empty() {
            ui.weak("Nenhum arquivo travado.");
        }
        let livre = self.gerente.ocupado().is_none();
        for trava in travas {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let botao = egui::Button::new("Destravar").small();
                    if ui.add_enabled(livre, botao).clicked() {
                        self.gerente
                            .pedir(Operacao::Destravar(trava.caminho.clone()));
                    }
                    ui.weak(format!("{} ({})", trava.dono, trava.workspace));
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(&trava.caminho).truncate())
                            .on_hover_text(&trava.caminho);
                    });
                });
            });
        }
    }

    /// Os modais do painel, que valem mesmo com ele fechado.
    pub fn janelas(&mut self, ctx: &egui::Context, contexto: Contexto) {
        if self.gerente.mexendo_no_disco() {
            let texto = self.gerente.ocupado().map(Operacao::descricao);
            tema::modal("versionando").show(ctx, |ui| {
                ui.set_width(tema::largura_modal(ctx, 320.0));
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("{}...", texto.unwrap_or_default()));
                });
            });
            return;
        }
        if let Some((arquivo, texto)) = &self.diff
            && janela_de_diff(ctx, arquivo, texto)
        {
            self.diff = None;
        }
        let Some(confirmacao) = self.confirmacao.take() else {
            return;
        };
        let mut confirmar = false;
        let mut fechar = false;
        let modal = tema::modal("confirmar_versao").show(ctx, |ui| {
            ui.set_width(tema::largura_modal(ctx, 440.0));
            match &confirmacao {
                Confirmacao::Reverter(arquivo) => {
                    fechar |= tema::cabecalho_modal(
                        ui,
                        "Reverter arquivo?",
                        Some(&arquivo.caminho),
                        true,
                    );
                    let texto = if arquivo.status == StatusArquivo::Novo {
                        "O arquivo é novo: ele sai do projeto e vai para a .lixeira."
                    } else {
                        "As mudanças desde o último commit são desfeitas. Uma cópia da versão \
                         atual fica na .lixeira."
                    };
                    ui.add(egui::Label::new(texto).wrap());
                    if let Some(motivo) = contexto.bloqueio {
                        ui.colored_label(tema::paleta().erro, motivo);
                    }
                    tema::rodape_modal(ui, |ui| {
                        confirmar = tema::botao_perigo(ui, "Reverter", contexto.bloqueio.is_none())
                            .clicked();
                        fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
                    });
                }
                Confirmacao::Grandes { grandes, .. } => {
                    fechar |= tema::cabecalho_modal(ui, "Binários grandes", None, true);
                    for (arquivo, tamanho) in grandes {
                        ui.label(format!("{arquivo} ({} MB)", tamanho / (1024 * 1024)));
                    }
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            "O Git guarda cada versão inteira no histórico. Considere o Git LFS: \
                             `git lfs install` e `git lfs track \"*.glb\"` (ou a extensão do \
                             arquivo) antes do commit.",
                        )
                        .wrap(),
                    );
                    tema::rodape_modal(ui, |ui| {
                        confirmar =
                            tema::botao_destaque(ui, "Fazer o commit assim", true).clicked();
                        fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
                    });
                }
            }
        });
        if confirmar {
            let operacao = match confirmacao {
                Confirmacao::Reverter(arquivo) => Operacao::Reverter(arquivo),
                Confirmacao::Grandes {
                    mensagem, arquivos, ..
                } => Operacao::Commit { mensagem, arquivos },
            };
            // Ocupado com outra leitura: a pergunta continua na tela.
            if !self.gerente.pedir(operacao.clone()) {
                self.confirmacao = match operacao {
                    Operacao::Reverter(arquivo) => Some(Confirmacao::Reverter(arquivo)),
                    _ => None,
                };
            }
        } else if !fechar && !modal.should_close() {
            self.confirmacao = Some(confirmacao);
        }
    }
}

fn cor_do_status(status: StatusArquivo) -> egui::Color32 {
    let cores = tema::paleta();
    match status {
        StatusArquivo::Novo => cores.sucesso,
        StatusArquivo::Modificado => cores.destaque,
        StatusArquivo::Excluido => cores.perigo,
        StatusArquivo::Renomeado => cores.prefab,
        StatusArquivo::Conflito => cores.erro,
    }
}

/// Devolve se é para fechar.
fn janela_de_diff(ctx: &egui::Context, arquivo: &str, texto: &str) -> bool {
    let mut fechar = false;
    let modal = tema::modal("diff").show(ctx, |ui| {
        ui.set_width(tema::largura_modal(ctx, 860.0));
        fechar |= tema::cabecalho_modal(ui, "Diferenças", Some(arquivo), true);
        let cores = tema::paleta();
        let linhas: Vec<&str> = texto.lines().collect();
        let fonte = egui::FontId::monospace(12.0);
        let altura = ui.fonts_mut(|f| f.row_height(&fonte));
        egui::ScrollArea::both()
            .max_height(tema::altura_corpo_modal(ctx, 520.0, 190.0))
            .auto_shrink([false, false])
            .show_rows(ui, altura, linhas.len(), |ui, visiveis| {
                for linha in &linhas[visiveis] {
                    let cor = match linha.chars().next() {
                        Some('+') => cores.sucesso,
                        Some('-') => cores.erro,
                        Some('@') => cores.prefab,
                        _ => cores.texto,
                    };
                    let texto = egui::RichText::new(*linha).font(fonte.clone()).color(cor);
                    ui.add(egui::Label::new(texto).extend());
                }
            });
        tema::rodape_modal(ui, |ui| {
            fechar |= tema::botao_secundario(ui, "Fechar").clicked();
        });
    });
    fechar || modal.should_close()
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Um quadro com o menu; devolve o botão e o campo, se o menu estiver aberto.
    fn quadro(
        ctx: &egui::Context,
        eventos: Vec<egui::Event>,
        texto: &mut String,
    ) -> (egui::Rect, Option<egui::Rect>) {
        let entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events: eventos,
            ..Default::default()
        };
        let mut achado = None;
        let mut saida = ctx.run_ui(entrada, |ui| {
            let mut campo = None;
            let (botao, _) = menu_com_campo(ui, "Remoto", |ui| {
                campo = Some(ui.text_edit_singleline(texto).rect);
            });
            achado = Some((botao.rect, campo));
        });
        // Sem janela, as texturas são descartadas de propósito.
        saida.textures_delta.clear();
        achado.unwrap()
    }

    fn clicar(ctx: &egui::Context, onde: egui::Pos2, texto: &mut String) {
        let botao = |pressed| egui::Event::PointerButton {
            pos: onde,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        quadro(ctx, vec![egui::Event::PointerMoved(onde)], texto);
        quadro(ctx, vec![botao(true)], texto);
        quadro(ctx, vec![botao(false)], texto);
    }

    #[test]
    fn o_menu_com_campo_continua_aberto_ao_clicar_e_digitar() {
        let ctx = egui::Context::default();
        let mut texto = String::new();
        let (botao, _) = quadro(&ctx, Vec::new(), &mut texto);
        clicar(&ctx, botao.center(), &mut texto);
        let (_, campo) = quadro(&ctx, Vec::new(), &mut texto);
        clicar(&ctx, campo.expect("o menu abre").center(), &mut texto);
        quadro(&ctx, vec![egui::Event::Text("git@x".into())], &mut texto);
        let (_, campo) = quadro(&ctx, Vec::new(), &mut texto);
        assert!(campo.is_some(), "o menu fechou");
        assert_eq!(texto, "git@x");
        // Clicar fora ainda fecha.
        clicar(&ctx, egui::pos2(700.0, 500.0), &mut texto);
        assert!(quadro(&ctx, Vec::new(), &mut texto).1.is_none());
    }
}
