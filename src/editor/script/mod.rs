//! Painel Script: o editor de código dentro da engine, no estilo do Godot.
//! Os textos abertos ficam na memória até salvar (Ctrl+S ou ao dar Play).

mod busca;
#[cfg(test)]
mod testes;
mod texto;

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
};

use bevy_egui::egui::{self, FontId, Key, Modifiers};

use super::{ajuda, completar, dobras, tema};
use crate::{console::Console, projeto::Projeto, scripts::Parada};
use busca::{Procura, procurar, substituir_tudo};
use texto::{
    RECUO, apertou_enter, atalhos, byte, cursor_de, cursor_em, cursor_guardado, desdobrar_linha,
    deslocar, editar, filtro, fim_da_linha, funcoes, id_do_texto, inicio_da_linha, linha_e_coluna,
    opcao, selecionar, tem_texto, triangulo,
};

pub(super) struct Documento {
    pub(super) caminho: PathBuf,
    pub(super) texto: String,
    /// O que está no disco, até onde o editor sabe.
    pub(super) salvo: String,
    /// Texto já compilado e o erro que deu: (linha a partir de 1, mensagem).
    analisado: Option<String>,
    pub(super) erro: Option<(usize, String)>,
}

impl Documento {
    pub(super) fn alterado(&self) -> bool {
        self.texto != self.salvo
    }

    pub(super) fn nome(&self) -> String {
        let nome = self.caminho.file_name().unwrap_or_default();
        nome.to_string_lossy().into_owned()
    }

    /// Outro programa mexeu no arquivo enquanto havia mudanças aqui.
    pub(super) fn em_conflito(&self) -> bool {
        let disco = std::fs::read_to_string(&self.caminho).ok();
        self.alterado() && disco.as_ref() != Some(&self.salvo)
    }

    pub(super) fn gravar(&mut self) -> Result<(), String> {
        std::fs::write(&self.caminho, &self.texto).map_err(|e| e.to_string())?;
        crate::vigia::anotar(&self.caminho);
        self.salvo = self.texto.clone();
        Ok(())
    }
}

#[derive(Default)]
pub struct Editor {
    abertos: Vec<Documento>,
    atual: usize,
    filtro_de_scripts: String,
    filtro_de_funcoes: String,
    /// Texto procurado; `Some` mostra a barra de busca.
    busca: Option<String>,
    /// Número digitado em "Ir para linha"; `Some` mostra a barra.
    ir_para: Option<String>,
    /// Campo da barra recém-aberta que deve receber o teclado.
    focar_barra: bool,
    /// Trecho (em caracteres) para selecionar e mostrar no próximo desenho.
    saltar: Option<(usize, usize)>,
    /// Onde o cursor estava no último desenho, para a rolagem o seguir.
    ultimo_cursor: Option<usize>,
    /// O trecho que a busca achou. O campo sem foco perde a seleção, então
    /// ele fica guardado aqui.
    achado: Option<(PathBuf, usize, usize)>,
    motor: rhai::Engine,
    substituir: String,
    mostrar_substituir: bool,
    /// Linhas com ponto de parada, por script.
    pontos: HashMap<PathBuf, BTreeSet<usize>>,
    /// Linhas marcadas, por script, para voltar a elas.
    marcadores: HashMap<PathBuf, BTreeSet<usize>>,
    /// Blocos dobrados, por script: a linha da chave que abre cada um.
    dobras: HashMap<PathBuf, BTreeSet<usize>>,
    /// A linha do cursor no último quadro, para saber de que lado ele veio.
    ultimo_cursor_visivel: Option<usize>,
    /// "Buscar nos arquivos"; `Some` mostra o painel.
    procura: Option<Procura>,
    /// A ajuda aberta com F1: (palavra, texto).
    ajuda: Option<(String, String)>,
    /// O que o depurador gravou e em qual passo se está.
    parada: Option<(Parada, usize)>,
    sugestoes: Option<Sugestoes>,
}

struct Sugestoes {
    caminho: PathBuf,
    /// Onde a palavra começa, em caracteres.
    inicio: usize,
    opcoes: Vec<String>,
    escolhida: usize,
}

/// O que o editor sabe do projeto na hora de desenhar.
#[derive(Default)]
pub struct Contexto<'a> {
    pub acoes: &'a [String],
    /// (script, função) que recebem um evento ligado.
    pub ligadas: HashSet<(PathBuf, String)>,
}

/// O que o painel pede ao resto do editor.
pub enum Pedido {
    Novo,
    Api,
    Externo(PathBuf),
    Salvo,
    /// Sair do ponto de parada e seguir o jogo.
    Continuar,
}

#[derive(Clone, Copy)]
pub(super) enum Acao {
    Salvar,
    Fechar,
    Comentar,
    Indentar,
    Desindentar,
    Buscar,
    Substituir,
    Proximo,
    IrParaLinha,
    Linhas(Operacao),
    Procurar,
    Ajuda,
    Marcar,
    MarcadorProximo,
    MarcadorAnterior,
    Dobrar,
    Desdobrar,
    DobrarTudo,
    DesdobrarTudo,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Operacao {
    Subir,
    Descer,
    Duplicar,
    Apagar,
}

impl Editor {
    pub fn abrir(&mut self, caminho: &Path) -> Result<(), String> {
        if let Some(i) = self.abertos.iter().position(|d| d.caminho == caminho) {
            self.atual = i;
            return Ok(());
        }
        let texto = std::fs::read_to_string(caminho).map_err(|e| e.to_string())?;
        self.abertos.push(Documento {
            caminho: caminho.to_path_buf(),
            salvo: texto.clone(),
            texto,
            analisado: None,
            erro: None,
        });
        self.atual = self.abertos.len() - 1;
        Ok(())
    }

    /// Abre o script na função; com `parametros`, cria se não houver.
    pub fn ir_para_funcao(
        &mut self,
        caminho: &Path,
        nome: &str,
        parametros: Option<&[String]>,
    ) -> Result<(), String> {
        self.abrir(caminho)?;
        let documento = &mut self.abertos[self.atual];
        if !funcoes(&documento.texto).iter().any(|f| f.0 == nome)
            && let Some(parametros) = parametros
        {
            let mut lista = vec!["obj".to_string()];
            lista.extend_from_slice(parametros);
            if !documento.texto.is_empty() && !documento.texto.ends_with('\n') {
                documento.texto.push('\n');
            }
            documento.texto.push_str(&format!(
                "\nfn {nome}({}) {{\n{RECUO}obj\n}}\n",
                lista.join(", ")
            ));
        }
        if let Some(funcao) = funcoes(&documento.texto).iter().find(|f| f.0 == nome) {
            self.saltar = Some((funcao.1, funcao.1));
        }
        Ok(())
    }

    pub fn marcar_ponto(&mut self, linha: usize) {
        if let Some(documento) = self.abertos.get(self.atual) {
            let caminho = documento.caminho.clone();
            self.pontos.entry(caminho).or_default().insert(linha);
        }
    }

    /// Os pontos de parada pelo caminho que a cena usa.
    pub fn pontos(&self, projeto: &Projeto) -> HashMap<String, BTreeSet<usize>> {
        self.pontos
            .iter()
            .map(|(caminho, linhas)| (projeto.relativo(caminho), linhas.clone()))
            .collect()
    }

    /// Recebe o que o depurador gravou; abre o script quando é novo.
    pub fn parar(&mut self, parada: Option<Parada>, projeto: &Projeto) -> bool {
        let Some(parada) = parada else {
            self.parada = None;
            return false;
        };
        if self.parada.is_some() {
            return false;
        }
        let _ = self.abrir(&projeto.raiz.join(&parada.arquivo));
        self.parada = Some((parada, 0));
        self.saltar_ao_passo();
        true
    }

    fn saltar_ao_passo(&mut self) {
        let Some((parada, i)) = &self.parada else {
            return;
        };
        let Some(documento) = self.abertos.get(self.atual) else {
            return;
        };
        if let Some(passo) = parada.passos.get(*i) {
            let inicio = inicio_da_linha(&documento.texto, passo.linha);
            self.saltar = Some((inicio, inicio));
        }
    }

    /// `entrar` segue para dentro das funções chamadas; sem ele, passa por cima.
    fn andar(&mut self, frente: bool, entrar: bool) {
        let Some((parada, i)) = &mut self.parada else {
            return;
        };
        let nivel = parada.passos.get(*i).map_or(0, |p| p.nivel);
        let serve = |j: &usize| entrar || parada.passos[*j].nivel <= nivel;
        let novo = if frente {
            (*i + 1..parada.passos.len()).find(serve)
        } else {
            (0..*i).rev().find(serve)
        };
        if let Some(novo) = novo {
            *i = novo;
            self.saltar_ao_passo();
        }
    }

    /// Os documentos com mudanças que ainda não estão no disco.
    pub fn nao_salvos(&self) -> impl Iterator<Item = (&Path, &str)> {
        self.abertos
            .iter()
            .filter(|d| d.alterado())
            .map(|d| (d.caminho.as_path(), d.texto.as_str()))
    }

    pub fn alterado(&self) -> bool {
        self.abertos.iter().any(Documento::alterado)
    }

    /// Grava os alterados. Devolve se algum arquivo mudou. Em conflito não
    /// grava: a pessoa escolhe no painel.
    pub fn salvar_tudo(&mut self, console: &mut Console) -> bool {
        let mut gravou = false;
        for documento in self.abertos.iter_mut().filter(|d| d.alterado()) {
            if documento.em_conflito() {
                console.escrever(format!(
                    "{} mudou fora do editor: escolha no painel Script antes de salvar.",
                    documento.nome()
                ));
                continue;
            }
            match documento.gravar() {
                Ok(()) => gravou = true,
                Err(erro) => console.escrever(format!("Erro ao salvar o script: {erro}")),
            }
        }
        gravou
    }

    /// Relê o que mudou no disco e fecha o que foi excluído, sem perder edições.
    fn sincronizar(&mut self) {
        self.abertos.retain(|d| d.alterado() || d.caminho.is_file());
        self.atual = self.atual.min(self.abertos.len().saturating_sub(1));
        if let Some(documento) = self.abertos.get_mut(self.atual)
            && !documento.alterado()
            && let Ok(disco) = std::fs::read_to_string(&documento.caminho)
            && disco != documento.salvo
        {
            documento.texto = disco.clone();
            documento.salvo = disco;
        }
    }

    fn fechar(&mut self, indice: usize) {
        self.abertos.remove(indice);
        if self.atual > indice || self.atual >= self.abertos.len() {
            self.atual = self.atual.saturating_sub(1);
        }
    }

    pub fn desenhar(
        &mut self,
        ui: &mut egui::Ui,
        projeto: &Projeto,
        console: &mut Console,
        contexto: &Contexto,
    ) -> Option<Pedido> {
        self.sincronizar();
        let mut pedido = None;
        let mut acao = atalhos(ui);
        self.menus(ui, projeto, console, &mut acao, &mut pedido);
        tema::linha(ui);
        if matches!(acao, Some(Acao::Procurar)) {
            self.procurar_nos_arquivos();
        }
        // Vale mesmo sem nenhum script aberto.
        if let Some(novo) = self.painel_da_procura(ui, projeto, console) {
            pedido = Some(novo);
        }
        if self.abertos.is_empty() {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                ui.weak("Nenhum script aberto.");
                ui.weak("Dê dois cliques num script no Projeto, ou use Arquivo > Abrir.");
            });
            return pedido;
        }
        egui::Panel::left("lista_de_scripts")
            .default_size(170.0)
            .size_range(120.0..=320.0)
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(4, 4)))
            .show(ui, |ui| self.listas(ui));
        if self.abertos.is_empty() {
            return pedido;
        }
        if let Some(acao) = acao {
            match acao {
                Acao::Salvar => {
                    if self.salvar_tudo(console) {
                        pedido = Some(Pedido::Salvo);
                    }
                }
                Acao::Fechar => {
                    let documento = &mut self.abertos[self.atual];
                    if documento.alterado() {
                        console.escrever("Salve o script antes de fechar (Ctrl+S).");
                    } else {
                        self.fechar(self.atual);
                    }
                }
                Acao::Buscar => {
                    self.busca.get_or_insert_default();
                    self.focar_barra = true;
                }
                Acao::Substituir => {
                    self.busca.get_or_insert_default();
                    self.mostrar_substituir = true;
                    self.focar_barra = true;
                }
                Acao::IrParaLinha => {
                    self.ir_para = Some(String::new());
                    self.focar_barra = true;
                }
                Acao::Ajuda => self.abrir_ajuda(ui.ctx()),
                Acao::Marcar => self.marcar(ui.ctx()),
                Acao::MarcadorProximo => self.ir_ao_marcador(ui.ctx(), true),
                Acao::MarcadorAnterior => self.ir_ao_marcador(ui.ctx(), false),
                Acao::Proximo
                | Acao::Comentar
                | Acao::Indentar
                | Acao::Desindentar
                | Acao::Linhas(_)
                | Acao::Procurar
                | Acao::Dobrar
                | Acao::Desdobrar
                | Acao::DobrarTudo
                | Acao::DesdobrarTudo => {}
            }
        }
        if self.abertos.is_empty() {
            return pedido;
        }
        if self.parada.is_some()
            && let Some(novo) = self.barra_do_depurador(ui)
        {
            pedido = Some(novo);
        }
        egui::Panel::bottom("estado_do_script")
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(4, 3)))
            .show(ui, |ui| self.rodape(ui, acao, console));
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| {
                self.conflito(ui);
                if !self.abertos.is_empty() {
                    self.codigo(ui, acao, contexto);
                }
            });
        if let Some(novo) = self.janela_de_ajuda(ui.ctx()) {
            pedido = Some(novo);
        }
        pedido
    }

    fn barra_do_depurador(&mut self, ui: &mut egui::Ui) -> Option<Pedido> {
        let (parada, i) = self.parada.as_ref()?;
        let passo = parada.passos.get(*i)?;
        let titulo = format!(
            "Parado em {} · {} linha {} · passo {} de {}",
            parada.objeto,
            parada.arquivo,
            passo.linha,
            i + 1,
            parada.passos.len()
        );
        let variaveis = passo.variaveis.clone();
        let mut andar = ui.input_mut(|i| {
            [
                (Key::F9, (false, false)),
                (Key::F10, (true, false)),
                (Key::F11, (true, true)),
            ]
            .into_iter()
            .find_map(|(k, a)| i.consume_key(Modifiers::NONE, k).then_some(a))
        });
        let mut continuar = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F12));
        egui::Panel::right("depurador")
            .default_size(230.0)
            .size_range(160.0..=420.0)
            .frame(tema::cartao())
            .show(ui, |ui| {
                ui.colored_label(tema::paleta().parado, titulo);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Voltar (F9)").clicked() {
                        andar = Some((false, false));
                    }
                    if ui.button("Próximo (F10)").clicked() {
                        andar = Some((true, false));
                    }
                    if ui.button("Entrar (F11)").clicked() {
                        andar = Some((true, true));
                    }
                    continuar |= ui.button("Continuar (F12)").clicked();
                });
                ui.weak("Valores antes de a linha rodar, só para ver.");
                tema::linha(ui);
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        egui::Grid::new("variaveis_paradas")
                            .striped(true)
                            .show(ui, |ui| {
                                for (nome, valor) in &variaveis {
                                    ui.monospace(nome);
                                    ui.monospace(valor);
                                    ui.end_row();
                                }
                            });
                    });
            });
        if let Some((frente, entrar)) = andar {
            self.andar(frente, entrar);
        }
        if continuar {
            self.parada = None;
            return Some(Pedido::Continuar);
        }
        None
    }

    fn menus(
        &mut self,
        ui: &mut egui::Ui,
        projeto: &Projeto,
        console: &mut Console,
        acao: &mut Option<Acao>,
        pedido: &mut Option<Pedido>,
    ) {
        let aberto = !self.abertos.is_empty();
        ui.horizontal(|ui| {
            ui.menu_button("Arquivo", |ui| {
                if ui.button("Novo script…").clicked() {
                    *pedido = Some(Pedido::Novo);
                }
                ui.menu_button("Abrir", |ui| {
                    for arquivo in projeto.todos(crate::projeto::Item::Script) {
                        if ui.button(&arquivo).clicked()
                            && let Err(erro) = self.abrir(&projeto.raiz.join(&arquivo))
                        {
                            console.escrever(format!("Erro: {erro}"));
                        }
                    }
                });
                ui.separator();
                opcao(ui, aberto, "Salvar", "Ctrl+S", Acao::Salvar, acao);
                opcao(ui, aberto, "Fechar", "Ctrl+W", Acao::Fechar, acao);
                let botao = egui::Button::new("Abrir no editor externo");
                if ui.add_enabled(aberto, botao).clicked()
                    && let Some(documento) = self.abertos.get(self.atual)
                {
                    *pedido = Some(Pedido::Externo(documento.caminho.clone()));
                }
            });
            ui.menu_button("Editar", |ui| {
                opcao(
                    ui,
                    aberto,
                    "Comentar linhas",
                    "Ctrl+K",
                    Acao::Comentar,
                    acao,
                );
                opcao(ui, aberto, "Indentar", "Tab", Acao::Indentar, acao);
                let tecla = "Shift+Tab";
                opcao(ui, aberto, "Desindentar", tecla, Acao::Desindentar, acao);
                ui.separator();
                for (texto, tecla, operacao) in [
                    ("Mover linha para cima", "Alt+Cima", Operacao::Subir),
                    ("Mover linha para baixo", "Alt+Baixo", Operacao::Descer),
                    ("Duplicar linha", "Ctrl+Shift+D", Operacao::Duplicar),
                    ("Apagar linha", "Ctrl+Shift+K", Operacao::Apagar),
                ] {
                    opcao(ui, aberto, texto, tecla, Acao::Linhas(operacao), acao);
                }
                ui.separator();
                for (texto, tecla, dobra) in [
                    ("Dobrar bloco", "Ctrl+Shift+[", Acao::Dobrar),
                    ("Desdobrar bloco", "Ctrl+Shift+]", Acao::Desdobrar),
                    ("Dobrar tudo", "", Acao::DobrarTudo),
                    ("Desdobrar tudo", "", Acao::DesdobrarTudo),
                ] {
                    opcao(ui, aberto, texto, tecla, dobra, acao);
                }
            });
            ui.menu_button("Pesquisar", |ui| {
                opcao(ui, aberto, "Buscar", "Ctrl+F", Acao::Buscar, acao);
                opcao(ui, aberto, "Próximo", "F3", Acao::Proximo, acao);
                opcao(ui, aberto, "Substituir", "Ctrl+H", Acao::Substituir, acao);
                ui.separator();
                let nos_arquivos = "Buscar nos arquivos…";
                opcao(ui, true, nos_arquivos, "Ctrl+Shift+F", Acao::Procurar, acao);
                opcao(ui, aberto, "Ajuda da função", "F1", Acao::Ajuda, acao);
            });
            ui.menu_button("Ir para", |ui| {
                opcao(ui, aberto, "Linha…", "Ctrl+L", Acao::IrParaLinha, acao);
                ui.separator();
                opcao(ui, aberto, "Marcar a linha", "Ctrl+F2", Acao::Marcar, acao);
                let (proximo, anterior) = (Acao::MarcadorProximo, Acao::MarcadorAnterior);
                opcao(ui, aberto, "Próximo marcador", "F2", proximo, acao);
                opcao(ui, aberto, "Marcador anterior", "Shift+F2", anterior, acao);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("API dos scripts").clicked() {
                    *pedido = Some(Pedido::Api);
                }
            });
        });
    }

    /// Scripts abertos em cima, funções do atual embaixo.
    fn listas(&mut self, ui: &mut egui::Ui) {
        filtro(ui, &mut self.filtro_de_scripts, "Filtrar script");
        let procurado = self.filtro_de_scripts.to_lowercase();
        let mut fechar = None;
        egui::ScrollArea::vertical()
            .id_salt("abertos")
            .max_height((ui.available_height() * 0.45).max(60.0))
            .auto_shrink(false)
            .show(ui, |ui| {
                for (i, documento) in self.abertos.iter().enumerate() {
                    let nome = documento.nome();
                    if !nome.to_lowercase().contains(&procurado) {
                        continue;
                    }
                    let marca = if documento.alterado() { " (*)" } else { "" };
                    let resposta = ui.selectable_label(i == self.atual, format!("{nome}{marca}"));
                    if resposta.clicked() {
                        self.atual = i;
                    }
                    if resposta.middle_clicked() && !documento.alterado() {
                        fechar = Some(i);
                    }
                    resposta.context_menu(|ui| {
                        let botao = egui::Button::new(if documento.alterado() {
                            "Descartar mudanças e fechar"
                        } else {
                            "Fechar"
                        });
                        if ui.add(botao).clicked() {
                            fechar = Some(i);
                            ui.close();
                        }
                    });
                }
            });
        if let Some(i) = fechar {
            self.fechar(i);
        }
        tema::linha(ui);
        let Some(documento) = self.abertos.get(self.atual) else {
            return;
        };
        filtro(ui, &mut self.filtro_de_funcoes, "Filtrar funções");
        let procurado = self.filtro_de_funcoes.to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("funcoes")
            .auto_shrink(false)
            .show(ui, |ui| {
                for (nome, inicio) in funcoes(&documento.texto) {
                    if nome.to_lowercase().contains(&procurado)
                        && ui.selectable_label(false, &nome).clicked()
                    {
                        self.saltar = Some((inicio, inicio));
                    }
                }
            });
    }

    fn conflito(&mut self, ui: &mut egui::Ui) {
        let documento = &mut self.abertos[self.atual];
        if !documento.em_conflito() {
            return;
        }
        let existe = documento.caminho.is_file();
        let (mut descartar, mut manter) = (false, false);
        ui.horizontal_wrapped(|ui| {
            let aviso = if existe {
                "O arquivo mudou fora do editor."
            } else {
                "O arquivo foi excluído."
            };
            ui.colored_label(tema::paleta().destaque, aviso);
            let texto = if existe { "Usar o do disco" } else { "Fechar" };
            descartar = ui.button(texto).clicked();
            manter = ui.button("Gravar o meu").clicked();
        });
        if manter {
            // Se falhar, o documento continua marcado como alterado.
            let _ = documento.gravar();
        } else if descartar {
            match std::fs::read_to_string(&documento.caminho) {
                Ok(disco) => {
                    documento.texto = disco.clone();
                    documento.salvo = disco;
                }
                Err(_) => self.fechar(self.atual),
            }
        }
    }

    /// Erro de compilação, barras de busca e de linha, e a posição do cursor.
    fn rodape(&mut self, ui: &mut egui::Ui, acao: Option<Acao>, console: &mut Console) {
        let focar = std::mem::take(&mut self.focar_barra);
        if let Some(procurado) = &mut self.busca {
            let mut proximo = matches!(acao, Some(Acao::Proximo));
            let mut fechar = false;
            ui.horizontal(|ui| {
                ui.label("Buscar");
                let campo = ui.text_edit_singleline(procurado);
                if focar {
                    campo.request_focus();
                }
                if campo.lost_focus() && apertou_enter(ui) {
                    proximo = true;
                    campo.request_focus();
                }
                proximo |= ui.button("Próximo").clicked() || campo.changed();
                ui.toggle_value(&mut self.mostrar_substituir, "Substituir");
                fechar = ui.button("✖").clicked() || ui.input(|i| i.key_pressed(Key::Escape));
            });
            let (mut trocar, mut todos) = (false, false);
            if self.mostrar_substituir {
                ui.horizontal(|ui| {
                    ui.label("Por");
                    ui.text_edit_singleline(&mut self.substituir);
                    trocar = ui.button("Trocar").clicked();
                    todos = ui.button("Todos").clicked();
                });
            }
            // O empréstimo de cima acaba aqui: a troca altera o texto.
            let documento = &mut self.abertos[self.atual];
            if todos {
                let total = substituir_tudo(&mut documento.texto, procurado, &self.substituir);
                console.escrever(format!("{total} trecho(s) substituído(s)"));
                self.achado = None;
            }
            // Troca o trecho achado e vai ao próximo.
            if trocar
                && let Some((_, a, b)) = self.achado.take().filter(|a| a.0 == documento.caminho)
            {
                let (ba, bb) = (byte(&documento.texto, a), byte(&documento.texto, b));
                documento.texto.replace_range(ba..bb, &self.substituir);
                let depois = a + self.substituir.chars().count();
                self.saltar = procurar(&documento.texto, procurado, depois);
                self.achado = self.saltar.map(|(a, b)| (documento.caminho.clone(), a, b));
            }
            // O achado vale só para o script em que foi feito.
            let achado = self
                .achado
                .as_ref()
                .filter(|a| a.0 == documento.caminho)
                .map(|a| (a.1, a.2));
            if proximo {
                // Digitando, continua no mesmo trecho; "Próximo" passa dele.
                let digitando = !matches!(acao, Some(Acao::Proximo)) && ui.input(tem_texto);
                let depois = match achado {
                    Some((inicio, _)) if digitando => inicio,
                    Some((_, fim)) => fim,
                    None => cursor_guardado(ui.ctx(), &documento.caminho).map_or(0, |c| c.1),
                };
                self.saltar = procurar(&documento.texto, procurado, depois);
                self.achado = self.saltar.map(|(a, b)| (documento.caminho.clone(), a, b));
            }
            if fechar {
                // Fechando, o que foi achado fica selecionado no código.
                self.saltar = self.saltar.or(achado);
                self.busca = None;
                self.achado = None;
                self.mostrar_substituir = false;
            }
        }
        let documento = &self.abertos[self.atual];
        if let Some(numero) = &mut self.ir_para {
            let mut fechar = false;
            ui.horizontal(|ui| {
                ui.label("Ir para a linha");
                let campo = ui.add(egui::TextEdit::singleline(numero).desired_width(60.0));
                if focar {
                    campo.request_focus();
                }
                if campo.lost_focus() {
                    if apertou_enter(ui)
                        && let Ok(linha) = numero.trim().parse::<usize>()
                    {
                        let inicio = inicio_da_linha(&documento.texto, linha);
                        self.saltar = Some((inicio, inicio));
                    }
                    fechar = true;
                }
            });
            if fechar {
                self.ir_para = None;
            }
        }
        ui.horizontal(|ui| {
            let (linha, coluna) = cursor_guardado(ui.ctx(), &documento.caminho)
                .map_or((1, 1), |c| linha_e_coluna(&documento.texto, c.1));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.monospace(format!("{linha} : {coluna}"));
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if let Some((linha, erro)) = &documento.erro {
                        let texto = format!("Linha {linha}: {erro}");
                        let texto = egui::RichText::new(texto).color(tema::paleta().erro);
                        ui.add(egui::Label::new(texto).truncate());
                    }
                });
            });
        });
    }

    fn linha_do_cursor(&self, ctx: &egui::Context) -> Option<(PathBuf, usize)> {
        let documento = self.abertos.get(self.atual)?;
        let (_, cursor) = cursor_guardado(ctx, &documento.caminho)?;
        let linha = linha_e_coluna(&documento.texto, cursor).0;
        Some((documento.caminho.clone(), linha))
    }

    /// Dobrar e desdobrar pelo menu ou pelo teclado.
    fn acao_de_dobra(&mut self, ctx: &egui::Context, id: egui::Id, acao: Option<Acao>) {
        let Some(documento) = self.abertos.get(self.atual) else {
            return;
        };
        let texto = &documento.texto;
        let cursor = cursor_de(ctx, id).map_or(0, |c| c.1);
        let linha = linha_e_coluna(texto, cursor).0;
        let dobradas = self.dobras.entry(documento.caminho.clone()).or_default();
        match acao {
            Some(Acao::Dobrar) => {
                // O bloco mais de dentro que ainda está aberto.
                let bloco = dobras::blocos(texto)
                    .into_iter()
                    .rfind(|b| (b.0..=b.1).contains(&linha) && !dobradas.contains(&b.0));
                if let Some((inicio, _)) = bloco {
                    dobradas.insert(inicio);
                    if linha > inicio {
                        let fim = fim_da_linha(texto, inicio);
                        selecionar(ctx, id, fim, fim);
                    }
                }
            }
            Some(Acao::Desdobrar) => desdobrar_linha(texto, dobradas, linha),
            Some(Acao::DobrarTudo) => {
                dobradas.extend(dobras::blocos(texto).into_iter().map(|b| b.0));
                let dentro = dobras::escondidas(texto, dobradas)
                    .into_iter()
                    .find(|f| f.contains(&linha));
                if let Some(faixa) = dentro {
                    let fim = fim_da_linha(texto, faixa.start - 1);
                    selecionar(ctx, id, fim, fim);
                }
            }
            Some(Acao::DesdobrarTudo) => dobradas.clear(),
            // A linha de uma dobra não anda sem o que está dentro dela.
            Some(Acao::Linhas(_)) => {
                dobradas.remove(&linha);
            }
            _ => {}
        }
    }

    /// Depois do quadro: trata o cursor que caiu numa linha dobrada e esquece
    /// as dobras cuja linha não abre mais um bloco.
    fn guardar_dobras(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        caminho: &Path,
        mut dobradas: BTreeSet<usize>,
        navegando: bool,
    ) {
        let texto = &self.abertos[self.atual].texto;
        let blocos = dobras::blocos(texto);
        dobradas.retain(|l| blocos.iter().any(|b| b.0 == *l));
        if let Some((outra, cursor)) = cursor_de(ctx, id) {
            let (linha, coluna) = linha_e_coluna(texto, cursor);
            let faixa = dobras::escondidas(texto, &dobradas)
                .into_iter()
                .find(|f| f.contains(&linha));
            if let Some(faixa) = faixa {
                if navegando {
                    // Descendo, vai para a chave que fecha; subindo, para a
                    // linha que abre.
                    let descendo = self.ultimo_cursor_visivel.is_some_and(|l| l < faixa.start);
                    let novo = if descendo {
                        let inicio = inicio_da_linha(texto, faixa.end);
                        (inicio + coluna - 1).min(fim_da_linha(texto, faixa.end))
                    } else {
                        fim_da_linha(texto, faixa.start - 1)
                    };
                    let outra = if outra == cursor { novo } else { outra };
                    selecionar(ctx, id, outra, novo);
                    ctx.request_repaint();
                } else {
                    desdobrar_linha(texto, &mut dobradas, linha);
                    ctx.request_repaint();
                }
            }
        }
        if let Some((_, cursor)) = cursor_de(ctx, id) {
            self.ultimo_cursor_visivel = Some(linha_e_coluna(texto, cursor).0);
        }
        self.dobras.insert(caminho.to_path_buf(), dobradas);
    }

    pub fn dobrar_linha(&mut self, linha: usize) {
        if let Some(documento) = self.abertos.get(self.atual) {
            let caminho = documento.caminho.clone();
            self.dobras.entry(caminho).or_default().insert(linha);
        }
    }

    fn marcar(&mut self, ctx: &egui::Context) {
        let Some((caminho, linha)) = self.linha_do_cursor(ctx) else {
            return;
        };
        let linhas = self.marcadores.entry(caminho).or_default();
        if !linhas.remove(&linha) {
            linhas.insert(linha);
        }
    }

    /// Vai ao marcador seguinte (ou ao anterior) do script, dando a volta.
    fn ir_ao_marcador(&mut self, ctx: &egui::Context, proximo: bool) {
        let Some((caminho, atual)) = self.linha_do_cursor(ctx) else {
            return;
        };
        let Some(linhas) = self.marcadores.get(&caminho) else {
            return;
        };
        let destino = if proximo {
            linhas.range(atual + 1..).next().or_else(|| linhas.first())
        } else {
            linhas.range(..atual).next_back().or_else(|| linhas.last())
        };
        if let Some(&linha) = destino {
            let inicio = inicio_da_linha(&self.abertos[self.atual].texto, linha);
            self.saltar = Some((inicio, inicio));
        }
    }

    fn abrir_ajuda(&mut self, ctx: &egui::Context) {
        let Some(documento) = self.abertos.get(self.atual) else {
            return;
        };
        let cursor = cursor_guardado(ctx, &documento.caminho).map_or(0, |c| c.1);
        if let Some(palavra) = ajuda::palavra(&documento.texto, cursor) {
            self.mostrar_ajuda(palavra);
        }
    }

    pub fn mostrar_ajuda(&mut self, palavra: String) {
        let texto = ajuda::sobre(&palavra)
            .unwrap_or_else(|| "A API dos scripts não fala disso.".to_string());
        self.ajuda = Some((palavra, texto));
    }

    fn janela_de_ajuda(&mut self, ctx: &egui::Context) -> Option<Pedido> {
        let (palavra, texto) = self.ajuda.as_ref()?;
        let mut pedido = None;
        let mut fechar = false;
        let modal = tema::modal("ajuda_da_funcao").show(ctx, |ui| {
            ui.set_width(tema::largura_modal(ctx, 600.0));
            fechar |= tema::cabecalho_modal(
                ui,
                &format!("Ajuda: {palavra}"),
                Some("Referência rápida da API dos scripts"),
                true,
            );
            let altura = tema::altura_corpo_modal(ctx, 380.0, 190.0);
            egui::ScrollArea::vertical()
                .id_salt("ajuda_f1_scroll")
                .min_scrolled_height(0.0)
                .max_height(altura)
                .show(ui, |ui| {
                    ajuda::desenhar_markdown(ui, texto, "");
                });
            tema::rodape_modal_dividido(
                ui,
                |ui| {
                    if tema::botao_secundario(ui, "API completa").clicked() {
                        pedido = Some(Pedido::Api);
                    }
                },
                |ui| {
                    fechar |= tema::botao_secundario(ui, "Fechar").clicked();
                },
            );
        });
        if fechar || pedido.is_some() || modal.should_close() {
            self.ajuda = None;
        }
        pedido
    }

    pub fn marcar_linha(&mut self, linha: usize) {
        if let Some(documento) = self.abertos.get(self.atual) {
            let caminho = documento.caminho.clone();
            self.marcadores.entry(caminho).or_default().insert(linha);
        }
    }

    /// Teclas da lista de sugestões, antes de o campo de texto recebê-las.
    fn teclas_das_sugestoes(&mut self, ui: &mut egui::Ui, id: egui::Id) {
        let documento = &mut self.abertos[self.atual];
        let Some(s) = &mut self.sugestoes else {
            return;
        };
        if s.caminho != documento.caminho || !ui.memory(|m| m.has_focus(id)) {
            self.sugestoes = None;
            return;
        }
        let tecla = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let total = s.opcoes.len();
        if tecla(Key::ArrowDown) {
            s.escolhida = (s.escolhida + 1) % total;
        } else if tecla(Key::ArrowUp) {
            s.escolhida = (s.escolhida + total - 1) % total;
        } else if tecla(Key::Escape) {
            self.sugestoes = None;
        } else if tecla(Key::Enter) || tecla(Key::Tab) {
            self.aceitar(ui.ctx(), id);
        }
    }

    fn aceitar(&mut self, ctx: &egui::Context, id: egui::Id) {
        let Some(s) = self.sugestoes.take() else {
            return;
        };
        let documento = &mut self.abertos[self.atual];
        let Some((_, cursor)) = cursor_de(ctx, id) else {
            return;
        };
        let opcao = &s.opcoes[s.escolhida];
        let (a, b) = (
            byte(&documento.texto, s.inicio),
            byte(&documento.texto, cursor),
        );
        documento.texto.replace_range(a..b.max(a), opcao);
        let fim = s.inicio + opcao.chars().count();
        selecionar(ctx, id, fim, fim);
        ctx.memory_mut(|m| m.request_focus(id));
    }

    fn codigo(&mut self, ui: &mut egui::Ui, acao: Option<Acao>, contexto: &Contexto) {
        let id = id_do_texto(&self.abertos[self.atual].caminho);
        let pediu_sugestoes = ui.memory(|m| m.has_focus(id))
            && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Space));
        self.teclas_das_sugestoes(ui, id);
        self.acao_de_dobra(ui.ctx(), id, acao);
        // Setas e cliques pulam o que está dobrado; o resto desdobra.
        let navegando = ui.input(|i| {
            i.pointer.any_down()
                || i.pointer.any_released()
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key {
                            key: Key::ArrowUp
                                | Key::ArrowDown
                                | Key::ArrowLeft
                                | Key::ArrowRight
                                | Key::Home
                                | Key::End
                                | Key::PageUp
                                | Key::PageDown,
                            pressed: true,
                            modifiers: Modifiers { alt: false, .. },
                            ..
                        }
                    )
                })
        });
        let documento = &mut self.abertos[self.atual];
        let mut linhas_antes = documento.texto.matches('\n').count();
        if let Some(remapa) = editar(ui, id, &mut documento.texto, acao) {
            // Os pontos e marcadores vão junto com as linhas deles.
            linhas_antes = documento.texto.matches('\n').count();
            for mapa in [&mut self.pontos, &mut self.marcadores, &mut self.dobras] {
                if let Some(linhas) = mapa.get_mut(&documento.caminho) {
                    *linhas = linhas.iter().filter_map(|&l| remapa.linha(l)).collect();
                }
            }
            self.achado = None;
            self.sugestoes = None;
        }

        if documento.analisado.as_ref() != Some(&documento.texto) {
            documento.erro = self
                .motor
                .compile(&documento.texto)
                .err()
                .map(|e| (e.1.line().unwrap_or(1), e.0.to_string()));
            documento.analisado = Some(documento.texto.clone());
        }
        let saltar = self.saltar.take();
        if let Some((inicio, fim)) = saltar {
            selecionar(ui.ctx(), id, inicio, fim);
            // Buscando, o teclado continua no campo da busca.
            if self.busca.is_none() {
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
        let achado = self
            .achado
            .as_ref()
            .filter(|a| a.0 == documento.caminho)
            .map(|a| (a.1, a.2));

        let fonte = FontId::monospace(13.0);
        let linhas = documento.texto.split('\n').count();
        let digitos = linhas.to_string().len().max(3);
        let largura = ui.fonts_mut(|f| f.glyph_width(&fonte, '0')) * digitos as f32 + 37.0;
        let pontos = self
            .pontos
            .get(&documento.caminho)
            .cloned()
            .unwrap_or_default();
        let marcadores = self
            .marcadores
            .get(&documento.caminho)
            .cloned()
            .unwrap_or_default();
        let mut dobradas = self
            .dobras
            .get(&documento.caminho)
            .cloned()
            .unwrap_or_default();
        let ligadas: HashSet<usize> = funcoes(&documento.texto)
            .into_iter()
            .filter(|f| {
                contexto
                    .ligadas
                    .contains(&(documento.caminho.clone(), f.0.clone()))
            })
            .map(|f| linha_e_coluna(&documento.texto, f.1).0)
            .collect();
        let linha_parada = self.parada.as_ref().and_then(|(parada, i)| {
            let aqui = documento.caminho.ends_with(&parada.arquivo);
            parada.passos.get(*i).filter(|_| aqui).map(|p| p.linha)
        });
        // Quem salta para dentro de um bloco dobrado, ou para nele, o abre.
        let mut alvos = Vec::new();
        if let Some((inicio, fim)) = saltar {
            alvos.extend([inicio, fim].map(|i| linha_e_coluna(&documento.texto, i).0));
        }
        alvos.extend(linha_parada);
        for linha in alvos {
            desdobrar_linha(&documento.texto, &mut dobradas, linha);
        }
        let comecos_de_bloco: HashMap<usize, usize> =
            dobras::blocos(&documento.texto).into_iter().collect();
        let escondidas = dobras::escondidas(&documento.texto, &dobradas);
        let mut dobra_clicada = None;
        let mut clicada = None;
        let mut mudou = false;
        let mut popup = None;
        egui::ScrollArea::vertical()
            .id_salt(("vertical", &documento.caminho))
            .auto_shrink(false)
            .show(ui, |ui| {
                #[cfg(test)]
                {
                    let rolado = ui.clip_rect().top() - ui.min_rect().top();
                    ui.data_mut(|d| d.insert_temp(egui::Id::new("rolagem_do_codigo"), rolado));
                }
                let mut seguir = None;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let altura = ui.available_height();
                    let (margem, margem_clicada) =
                        ui.allocate_exact_size(egui::vec2(largura, altura), egui::Sense::click());
                    egui::ScrollArea::horizontal()
                        .id_salt(("horizontal", &documento.caminho))
                        .show(ui, |ui| {
                            let fonte = fonte.clone();
                            let mut realcar = |ui: &egui::Ui, texto: &dyn egui::TextBuffer, _| {
                                let trabalho = dobras::trabalho(texto.as_str(), &fonte, &dobradas);
                                ui.fonts_mut(|f| f.layout_job(trabalho))
                            };
                            let linhas_visiveis = (altura / 16.0).floor() as usize;
                            let saida = egui::TextEdit::multiline(&mut documento.texto)
                                .id(id)
                                .code_editor()
                                .frame(egui::Frame::NONE)
                                .desired_width(f32::INFINITY)
                                .desired_rows(linhas_visiveis)
                                .event_filter(egui::EventFilter {
                                    tab: true,
                                    horizontal_arrows: true,
                                    vertical_arrows: true,
                                    // Com a lista aberta, o Esc só a fecha.
                                    escape: self.sugestoes.is_some(),
                                })
                                .layouter(&mut realcar)
                                .show(ui);

                            if saida.response.changed() {
                                self.achado = None;
                                mudou = true;
                            }

                            let cursor = saida.cursor_range.map(|c| c.primary);
                            let linha_do_cursor =
                                cursor.map(|c| linha_e_coluna(&documento.texto, c.index.0).0);
                            // A rolagem horizontal engole o pedido vertical,
                            // então ele é feito do lado de fora, abaixo.
                            let indice = cursor.map(|c| c.index.0);
                            if let Some((inicio, _)) = saltar {
                                let onde = saida.galley.pos_from_cursor(cursor_em(inicio));
                                let onde = onde.translate(saida.galley_pos.to_vec2());
                                seguir = Some((onde, Some(egui::Align::Center)));
                            } else if indice.is_some() && indice != self.ultimo_cursor {
                                let onde = cursor.map(|c| saida.galley.pos_from_cursor(c));
                                seguir =
                                    onde.map(|o| (o.translate(saida.galley_pos.to_vec2()), None));
                            }
                            self.ultimo_cursor = indice.or(self.ultimo_cursor);
                            popup = indice.zip(cursor).map(|(i, c)| {
                                let onde = saida.galley.pos_from_cursor(c);
                                (i, onde.left_bottom() + saida.galley_pos.to_vec2())
                            });
                            if let Some((a, b)) = achado {
                                let de = saida.galley.pos_from_cursor(cursor_em(a));
                                let ate = saida.galley.pos_from_cursor(cursor_em(b));
                                let area = de.union(ate).translate(saida.galley_pos.to_vec2());
                                let cor = tema::paleta().destaque.gamma_multiply(0.3);
                                ui.painter().rect_filled(area, 2.0, cor);
                            }
                            // Números e faixas vão fora do recorte horizontal.
                            let mut recorte = ui.clip_rect();
                            recorte.min.x = margem.min.x;
                            let pintor = ui.ctx().layer_painter(ui.layer_id());
                            let pintor = pintor.with_clip_rect(recorte);
                            for (i, linha) in saida.galley.rows.iter().enumerate() {
                                let numero = i + 1;
                                if escondidas.iter().any(|f| f.contains(&numero)) {
                                    continue;
                                }
                                let area = linha.rect().translate(saida.galley_pos.to_vec2());
                                let faixa = egui::Rect::from_x_y_ranges(
                                    margem.min.x..=recorte.max.x,
                                    area.y_range(),
                                );
                                let com_erro =
                                    documento.erro.as_ref().is_some_and(|e| e.0 == numero);
                                if linha_parada == Some(numero) {
                                    pintor.rect_filled(
                                        faixa,
                                        0.0,
                                        tema::paleta().parado.gamma_multiply(0.22),
                                    );
                                } else if com_erro {
                                    pintor.rect_filled(
                                        faixa,
                                        0.0,
                                        tema::paleta().erro.gamma_multiply(0.18),
                                    );
                                } else if linha_do_cursor == Some(numero) {
                                    let cor = tema::paleta().linha_do_cursor;
                                    pintor.rect_filled(faixa, 0.0, cor);
                                }
                                if marcadores.contains(&numero) {
                                    let faixa = egui::Rect::from_x_y_ranges(
                                        margem.min.x..=margem.min.x + 3.0,
                                        area.y_range(),
                                    );
                                    pintor.rect_filled(faixa, 0.0, tema::paleta().prefab);
                                }
                                if pontos.contains(&numero) {
                                    let centro = egui::pos2(margem.min.x + 7.0, area.center().y);
                                    pintor.circle_filled(centro, 4.5, tema::paleta().erro);
                                }
                                if ligadas.contains(&numero) {
                                    pintor.text(
                                        egui::pos2(margem.min.x + 17.0, area.center().y),
                                        egui::Align2::CENTER_CENTER,
                                        "»",
                                        fonte.clone(),
                                        tema::paleta().sucesso,
                                    );
                                }
                                let dobrada = dobradas.contains(&numero);
                                if comecos_de_bloco.contains_key(&numero) {
                                    let centro = egui::pos2(margem.max.x - 7.0, area.center().y);
                                    triangulo(&pintor, centro, dobrada);
                                    if dobrada {
                                        // O sinal de que há linhas dentro.
                                        pintor.text(
                                            egui::pos2(area.max.x + 8.0, area.center().y),
                                            egui::Align2::LEFT_CENTER,
                                            "...",
                                            fonte.clone(),
                                            tema::paleta().destaque,
                                        );
                                    }
                                }
                                if margem_clicada.clicked()
                                    && let Some(p) = margem_clicada.interact_pointer_pos()
                                    && area.y_range().contains(p.y)
                                {
                                    if p.x >= margem.max.x - 13.0
                                        && comecos_de_bloco.contains_key(&numero)
                                    {
                                        dobra_clicada = Some(numero);
                                    } else {
                                        clicada = Some(numero);
                                    }
                                }
                                pintor.text(
                                    egui::pos2(margem.max.x - 15.0, area.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    numero,
                                    fonte.clone(),
                                    if com_erro {
                                        tema::paleta().erro
                                    } else {
                                        tema::paleta().fraco
                                    },
                                );
                            }
                        });
                });
                if let Some((onde, alinhar)) = seguir {
                    ui.scroll_to_rect(onde, alinhar);
                }
            });

        let caminho = documento.caminho.clone();
        if let Some(linha) = clicada {
            let linhas = self.pontos.entry(caminho.clone()).or_default();
            if !linhas.remove(&linha) {
                linhas.insert(linha);
            }
        }
        if mudou || documento.texto.matches('\n').count() != linhas_antes {
            // Os pontos abaixo do que mudou acompanham as linhas.
            let delta = documento.texto.matches('\n').count() as isize - linhas_antes as isize;
            let cursor = popup.map_or(1, |(i, _)| linha_e_coluna(&documento.texto, i).0);
            let limite = cursor as isize - delta.max(0);
            if delta != 0 {
                deslocar(&mut dobradas, delta, limite);
            }
            for mapa in [&mut self.pontos, &mut self.marcadores] {
                if delta != 0
                    && let Some(linhas) = mapa.get_mut(&caminho)
                {
                    deslocar(linhas, delta, limite);
                }
            }
        }
        if let Some(linha) = dobra_clicada
            && !dobradas.remove(&linha)
        {
            dobradas.insert(linha);
            ui.ctx().request_repaint();
        }
        self.guardar_dobras(ui.ctx(), id, &caminho, dobradas, navegando);
        self.sugerir(
            ui.ctx(),
            id,
            caminho,
            popup,
            mudou,
            pediu_sugestoes,
            contexto,
        );
    }

    /// Abre, atualiza ou fecha a lista de sugestões e a desenha no cursor.
    #[allow(clippy::too_many_arguments)]
    fn sugerir(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        caminho: PathBuf,
        popup: Option<(usize, egui::Pos2)>,
        mudou: bool,
        pedido: bool,
        contexto: &Contexto,
    ) {
        let Some((cursor, onde)) = popup else {
            return;
        };
        if mudou || pedido {
            let texto = &self.abertos[self.atual].texto;
            // Depois de um espaço ou de Enter, só o Ctrl+Espaço abre.
            let antes = texto.chars().nth(cursor.wrapping_sub(1));
            let digitando = antes.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.');
            self.sugestoes = (pedido || digitando)
                .then(|| completar::sugerir(texto, cursor, contexto.acoes, pedido))
                .flatten()
                .map(|(inicio, opcoes)| Sugestoes {
                    caminho,
                    inicio,
                    opcoes,
                    escolhida: 0,
                });
        }
        let Some(s) = &self.sugestoes else {
            return;
        };
        // O cursor saiu da palavra.
        if cursor < s.inicio {
            self.sugestoes = None;
            return;
        }
        let mut clicada = None;
        egui::Area::new(egui::Id::new("sugestoes"))
            .order(egui::Order::Foreground)
            .fixed_pos(onde + egui::vec2(0.0, 2.0))
            .constrain(true)
            .show(ctx, |ui| {
                tema::cartao().inner_margin(4).show(ui, |ui| {
                    ui.set_min_width(180.0);
                    egui::ScrollArea::vertical()
                        .max_height(160.0)
                        .show(ui, |ui| {
                            for (i, opcao) in s.opcoes.iter().enumerate() {
                                let escolhida = i == s.escolhida;
                                let linha = ui.selectable_label(
                                    escolhida,
                                    egui::RichText::new(opcao).monospace(),
                                );
                                if escolhida {
                                    linha.scroll_to_me(None);
                                }
                                if linha.clicked() {
                                    clicada = Some(i);
                                }
                            }
                        });
                });
            });
        if let Some(i) = clicada {
            if let Some(s) = &mut self.sugestoes {
                s.escolhida = i;
            }
            self.aceitar(ctx, id);
        }
    }
}
