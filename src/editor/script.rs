//! Painel Script: o editor de código dentro da engine, no estilo do Godot.
//! Os textos abertos ficam na memória até salvar (Ctrl+S ou ao dar Play).

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
};

use bevy_egui::egui::{
    self, FontId, Key, Modifiers,
    text::{CCursor, CCursorRange, CharIndex},
};

use super::{ajuda, completar, dobras, tema};
use crate::{
    console::Console,
    projeto::{Item, Projeto},
    scripts::Parada,
};

const RECUO: &str = "    ";

struct Documento {
    caminho: PathBuf,
    texto: String,
    /// O que está no disco, até onde o editor sabe.
    salvo: String,
    /// Texto já compilado e o erro que deu: (linha a partir de 1, mensagem).
    analisado: Option<String>,
    erro: Option<(usize, String)>,
}

impl Documento {
    fn alterado(&self) -> bool {
        self.texto != self.salvo
    }

    fn nome(&self) -> String {
        let nome = self.caminho.file_name().unwrap_or_default();
        nome.to_string_lossy().into_owned()
    }

    /// Outro programa mexeu no arquivo enquanto havia mudanças aqui.
    fn em_conflito(&self) -> bool {
        let disco = std::fs::read_to_string(&self.caminho).ok();
        self.alterado() && disco.as_ref() != Some(&self.salvo)
    }

    fn gravar(&mut self) -> Result<(), String> {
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

/// Uma ocorrência achada nos arquivos.
struct Achado {
    caminho: PathBuf,
    /// Como aparece na lista.
    nome: String,
    linha: usize,
    /// Em caracteres, dentro da linha.
    coluna: usize,
    tamanho: usize,
    trecho: String,
}

#[derive(Default)]
struct Procura {
    texto: String,
    por: String,
    /// `None` antes da primeira busca.
    achados: Option<Vec<Achado>>,
    /// (trechos, arquivos) à espera de confirmação para substituir.
    confirmar: Option<(usize, usize)>,
    focar: bool,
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
enum Acao {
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
enum Operacao {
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
        let modal = egui::Modal::new("ajuda_da_funcao".into())
            .frame(tema::cartao().inner_margin(12))
            .show(ctx, |ui| {
                ui.set_width(560.0);
                ui.label(tema::titulo(format!("Ajuda: {palavra}")));
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| ui.monospace(texto));
                ui.horizontal(|ui| {
                    fechar = ui.button("Fechar").clicked();
                    if ui.button("API completa").clicked() {
                        pedido = Some(Pedido::Api);
                    }
                });
            });
        if fechar || pedido.is_some() || modal.should_close() {
            self.ajuda = None;
        }
        pedido
    }

    /// Abre (ou traz o teclado para) o painel "Buscar nos arquivos".
    pub fn procurar_nos_arquivos(&mut self) {
        self.procura.get_or_insert_default().focar = true;
    }

    /// Para as capturas automáticas: busca logo o texto.
    pub fn procurar_por(&mut self, texto: &str, projeto: &Projeto) {
        self.procurar_nos_arquivos();
        let achados = self.achar(projeto, texto);
        if let Some(procura) = &mut self.procura {
            procura.texto = texto.to_string();
            procura.achados = Some(achados);
        }
    }

    pub fn marcar_linha(&mut self, linha: usize) {
        if let Some(documento) = self.abertos.get(self.atual) {
            let caminho = documento.caminho.clone();
            self.marcadores.entry(caminho).or_default().insert(linha);
        }
    }

    /// Todos os scripts: os do projeto e os abertos de fora dele.
    fn scripts(&self, projeto: &Projeto) -> Vec<PathBuf> {
        let mut caminhos: Vec<PathBuf> = projeto
            .todos(Item::Script)
            .iter()
            .map(|a| projeto.raiz.join(a))
            .collect();
        for documento in self.abertos.iter().filter(|d| d.alterado()) {
            if !caminhos.contains(&documento.caminho) {
                caminhos.push(documento.caminho.clone());
            }
        }
        caminhos
    }

    /// O texto que vale: o não salvo, se houver; senão o do disco.
    fn texto_de(&self, caminho: &Path) -> Option<String> {
        self.abertos
            .iter()
            .find(|d| d.caminho == caminho && d.alterado())
            .map(|d| d.texto.clone())
            .or_else(|| std::fs::read_to_string(caminho).ok())
    }

    fn achar(&self, projeto: &Projeto, procurado: &str) -> Vec<Achado> {
        let mut achados = Vec::new();
        if procurado.is_empty() {
            return achados;
        }
        let procurado = procurado.to_ascii_lowercase();
        for caminho in self.scripts(projeto) {
            let Some(texto) = self.texto_de(&caminho) else {
                continue;
            };
            for (i, linha) in texto.split('\n').enumerate() {
                for (byte, _) in linha.to_ascii_lowercase().match_indices(&procurado) {
                    achados.push(Achado {
                        nome: projeto.relativo(&caminho),
                        caminho: caminho.clone(),
                        linha: i + 1,
                        coluna: linha[..byte].chars().count(),
                        tamanho: procurado.chars().count(),
                        trecho: linha.trim().to_string(),
                    });
                }
            }
        }
        achados
    }

    /// Troca em todos os scripts. Arquivo com mudanças não salvas muda só no
    /// editor e continua por salvar; os outros são gravados. Devolve se algum
    /// foi gravado.
    fn substituir_nos_arquivos(
        &mut self,
        ctx: &egui::Context,
        projeto: &Projeto,
        console: &mut Console,
        procurado: &str,
        novo: &str,
    ) -> bool {
        let (mut trechos, mut gravou, mut por_salvar) = (0, false, 0);
        for caminho in self.scripts(projeto) {
            let Some(mut texto) = self.texto_de(&caminho) else {
                continue;
            };
            let total = substituir_tudo(&mut texto, procurado, novo);
            if total == 0 {
                continue;
            }
            let aberto = self.abertos.iter_mut().find(|d| d.caminho == caminho);
            let resultado = match aberto {
                Some(documento) => {
                    let sujo = documento.alterado();
                    if !sujo && let Ok(disco) = std::fs::read_to_string(&caminho) {
                        documento.texto = disco;
                    }
                    ponto_de_desfazer(ctx, id_do_texto(&caminho), &documento.texto);
                    documento.texto = texto;
                    if sujo {
                        por_salvar += 1;
                        Ok(())
                    } else {
                        documento.gravar().map(|()| gravou = true)
                    }
                }
                None => std::fs::write(&caminho, texto)
                    .inspect(|()| crate::vigia::anotar(&caminho))
                    .map(|()| gravou = true)
                    .map_err(|e| e.to_string()),
            };
            match resultado {
                Ok(()) => trechos += total,
                Err(erro) => console.escrever(format!(
                    "Erro ao substituir em {}: {erro}",
                    projeto.relativo(&caminho)
                )),
            }
        }
        let mut mensagem = format!("{trechos} trecho(s) substituído(s) nos arquivos");
        if por_salvar > 0 {
            mensagem += &format!("; {por_salvar} com mudanças suas, ainda por salvar (Ctrl+S)");
        }
        console.escrever(mensagem);
        self.achado = None;
        gravou
    }

    fn painel_da_procura(
        &mut self,
        ui: &mut egui::Ui,
        projeto: &Projeto,
        console: &mut Console,
    ) -> Option<Pedido> {
        let mut procura = self.procura.take()?;
        let (mut buscar, mut fechar, mut substituir) = (false, false, false);
        let mut ir = None;
        egui::Panel::bottom("procura_nos_arquivos")
            .resizable(true)
            .default_size(180.0)
            .size_range(90.0..=420.0)
            .frame(tema::cartao())
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Nos arquivos");
                    let campo = ui.add(
                        egui::TextEdit::singleline(&mut procura.texto)
                            .hint_text("Buscar")
                            .desired_width(170.0),
                    );
                    if std::mem::take(&mut procura.focar) {
                        campo.request_focus();
                    }
                    if campo.changed() {
                        procura.achados = None;
                    }
                    if campo.lost_focus() && apertou_enter(ui) {
                        buscar = true;
                    }
                    let preenchido = !procura.texto.is_empty();
                    buscar |= ui
                        .add_enabled(preenchido, egui::Button::new("Buscar"))
                        .clicked();
                    ui.add(
                        egui::TextEdit::singleline(&mut procura.por)
                            .hint_text("Substituir por")
                            .desired_width(170.0),
                    );
                    substituir = ui
                        .add_enabled(preenchido, egui::Button::new("Substituir em todos…"))
                        .clicked();
                    fechar = ui.button("✖").on_hover_text("Fechar a busca").clicked();
                });
                let Some(achados) = &procura.achados else {
                    ui.weak("Enter busca em todos os scripts, com o texto ainda não salvo.");
                    return;
                };
                ui.weak(format!("{} ocorrência(s)", achados.len()));
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        for achado in achados {
                            let texto = format!(
                                "{}:{}:{}  {}",
                                achado.nome,
                                achado.linha,
                                achado.coluna + 1,
                                achado.trecho
                            );
                            let texto = egui::RichText::new(texto).monospace();
                            let linha = egui::Button::selectable(false, texto).truncate();
                            if ui.add(linha).clicked() {
                                ir = Some((
                                    achado.caminho.clone(),
                                    achado.linha,
                                    achado.coluna,
                                    achado.tamanho,
                                ));
                            }
                        }
                    });
            });
        if buscar {
            procura.achados = Some(self.achar(projeto, &procura.texto));
        }
        if substituir {
            let achados = self.achar(projeto, &procura.texto);
            let arquivos: HashSet<&PathBuf> = achados.iter().map(|a| &a.caminho).collect();
            // Conta como o `substituir_tudo`, sem sobreposições.
            procura.confirmar = Some((achados.len(), arquivos.len()));
            procura.achados = Some(achados);
        }
        let mut pedido = None;
        if let Some((trechos, arquivos)) = procura.confirmar {
            let mut resposta = None;
            let modal = egui::Modal::new("substituir_nos_arquivos".into())
                .frame(tema::cartao().inner_margin(12))
                .show(ui.ctx(), |ui| {
                    ui.set_width(380.0);
                    ui.label(tema::titulo("Substituir nos arquivos?"));
                    ui.label(format!(
                        "\"{}\" vira \"{}\": {trechos} trecho(s) em {arquivos} arquivo(s).",
                        procura.texto, procura.por
                    ));
                    ui.label(
                        "Arquivos sem mudanças pendentes são gravados na hora. Nos \
                         fechados não dá para desfazer.",
                    );
                    ui.horizontal(|ui| {
                        let botao = egui::Button::new("Substituir");
                        if ui.add_enabled(trechos > 0, botao).clicked() {
                            resposta = Some(true);
                        }
                        if ui.button("Cancelar").clicked() {
                            resposta = Some(false);
                        }
                    });
                });
            if resposta == Some(true) {
                let (procurado, por) = (&procura.texto, &procura.por);
                if self.substituir_nos_arquivos(ui.ctx(), projeto, console, procurado, por) {
                    pedido = Some(Pedido::Salvo);
                }
                procura.achados = Some(self.achar(projeto, &procura.texto));
            }
            if resposta.is_some() || modal.should_close() {
                procura.confirmar = None;
            }
        }
        if let Some((caminho, linha, coluna, tamanho)) = ir {
            match self.abrir(&caminho) {
                Ok(()) => {
                    let texto = &self.abertos[self.atual].texto;
                    let inicio = inicio_da_linha(texto, linha) + coluna;
                    self.saltar = Some((inicio, inicio + tamanho));
                }
                Err(erro) => console.escrever(format!("Erro: {erro}")),
            }
        }
        if !fechar {
            self.procura = Some(procura);
        }
        pedido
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

fn id_do_texto(caminho: &Path) -> egui::Id {
    egui::Id::new(("codigo", caminho))
}

/// Atalhos que valem com o painel à mostra. O Ctrl+S é do editor todo.
fn atalhos(ui: &mut egui::Ui) -> Option<Acao> {
    let ctrl = Modifiers::COMMAND;
    let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    ui.input_mut(|i| {
        // Os com mais teclas primeiro: o egui aceita um Shift a mais.
        [
            (ctrl_shift, Key::F, Acao::Procurar),
            // Com o Shift, o colchete pode chegar como chave.
            (ctrl_shift, Key::OpenBracket, Acao::Dobrar),
            (ctrl_shift, Key::OpenCurlyBracket, Acao::Dobrar),
            (ctrl_shift, Key::CloseBracket, Acao::Desdobrar),
            (ctrl_shift, Key::CloseCurlyBracket, Acao::Desdobrar),
            (ctrl_shift, Key::H, Acao::Procurar),
            (ctrl_shift, Key::D, Acao::Linhas(Operacao::Duplicar)),
            (ctrl_shift, Key::K, Acao::Linhas(Operacao::Apagar)),
            (Modifiers::ALT, Key::ArrowUp, Acao::Linhas(Operacao::Subir)),
            (
                Modifiers::ALT,
                Key::ArrowDown,
                Acao::Linhas(Operacao::Descer),
            ),
            (ctrl, Key::F2, Acao::Marcar),
            (Modifiers::SHIFT, Key::F2, Acao::MarcadorAnterior),
            (Modifiers::NONE, Key::F2, Acao::MarcadorProximo),
            (Modifiers::NONE, Key::F1, Acao::Ajuda),
            (ctrl, Key::W, Acao::Fechar),
            (ctrl, Key::F, Acao::Buscar),
            (ctrl, Key::H, Acao::Substituir),
            (ctrl, Key::L, Acao::IrParaLinha),
            (ctrl, Key::K, Acao::Comentar),
            (Modifiers::NONE, Key::F3, Acao::Proximo),
        ]
        .into_iter()
        .find_map(|(m, tecla, acao)| i.consume_key(m, tecla).then_some(acao))
    })
}

/// Enter mantém o recuo, Tab indenta e os comandos de Editar. Vem antes do
/// campo de texto, que senão trataria as teclas.
fn editar(
    ui: &mut egui::Ui,
    id: egui::Id,
    texto: &mut String,
    acao: Option<Acao>,
) -> Option<Remapa> {
    let (inicio, fim) = cursor_de(ui.ctx(), id).map(|(a, b)| (a.min(b), a.max(b)))?;
    if let Some(Acao::Linhas(operacao)) = acao {
        ponto_de_desfazer(ui.ctx(), id, texto);
        let (a, b, remapa) = operar_linhas(texto, inicio, fim, operacao)?;
        selecionar(ui.ctx(), id, a, b);
        ui.memory_mut(|m| m.request_focus(id));
        return Some(remapa);
    }
    let focado = ui.memory(|m| m.has_focus(id));
    let tecla = |m, k| focado && ui.input_mut(|i| i.consume_key(m, k));
    let desindentar = tecla(Modifiers::SHIFT, Key::Tab);
    let tab = !desindentar && tecla(Modifiers::NONE, Key::Tab);
    let enter = tecla(Modifiers::NONE, Key::Enter);

    let novo = if enter {
        Some(nova_linha(texto, inicio, fim))
    } else if desindentar || matches!(acao, Some(Acao::Desindentar)) {
        Some(mudar_linhas(texto, inicio, fim, Mudanca::Desindentar))
    } else if matches!(acao, Some(Acao::Indentar)) || tab && inicio != fim {
        Some(mudar_linhas(texto, inicio, fim, Mudanca::Indentar))
    } else if tab {
        texto.insert_str(byte(texto, inicio), RECUO);
        Some((inicio + RECUO.len(), inicio + RECUO.len()))
    } else if matches!(acao, Some(Acao::Comentar)) {
        Some(mudar_linhas(texto, inicio, fim, Mudanca::Comentar))
    } else {
        None
    };
    if let Some((a, b)) = novo {
        selecionar(ui.ctx(), id, a, b);
        ui.memory_mut(|m| m.request_focus(id));
    }
    None
}

/// Guarda o texto de agora no desfazer do campo, antes de mudá-lo por fora.
fn ponto_de_desfazer(ctx: &egui::Context, id: egui::Id, texto: &str) {
    let mut estado = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let faixa = estado.cursor.char_range().unwrap_or_default();
    let mut desfazer = estado.undoer();
    desfazer.add_undo(&(faixa, texto.to_string()));
    estado.set_undoer(desfazer);
    egui::TextEdit::store_state(ctx, id, estado);
}

/// Para onde foi cada linha depois de uma operação. As linhas contam de 1.
struct Remapa {
    operacao: Operacao,
    primeira: usize,
    ultima: usize,
}

impl Remapa {
    /// `None` se a linha foi apagada.
    fn linha(&self, l: usize) -> Option<usize> {
        let (a, b) = (self.primeira, self.ultima);
        let total = b - a + 1;
        let dentro = (a..=b).contains(&l);
        Some(match self.operacao {
            Operacao::Subir if dentro => l - 1,
            Operacao::Subir if l + 1 == a => b,
            Operacao::Descer if dentro => l + 1,
            Operacao::Descer if l == b + 1 => a,
            Operacao::Duplicar if l > b => l + total,
            Operacao::Apagar if dentro => return None,
            Operacao::Apagar if l > b => l - total,
            _ => l,
        })
    }
}

/// Move, duplica ou apaga as linhas tocadas pela seleção. Devolve a nova
/// seleção, ou `None` se não há para onde mover.
fn operar_linhas(
    texto: &mut String,
    inicio: usize,
    fim: usize,
    operacao: Operacao,
) -> Option<(usize, usize, Remapa)> {
    let mut linhas: Vec<String> = texto.split('\n').map(str::to_string).collect();
    let (primeira, coluna) = linha_e_coluna(texto, inicio);
    let (mut ultima, mut coluna_fim) = linha_e_coluna(texto, fim);
    // Uma seleção que termina no começo de uma linha não a inclui.
    if ultima > primeira && coluna_fim == 1 {
        ultima -= 1;
        coluna_fim = linhas[ultima - 1].chars().count() + 1;
    }
    let (a, b) = (primeira - 1, ultima);
    let (mut nova_primeira, total) = (primeira, ultima - primeira + 1);
    match operacao {
        Operacao::Subir => {
            if a == 0 {
                return None;
            }
            linhas[a - 1..b].rotate_left(1);
            nova_primeira -= 1;
        }
        Operacao::Descer => {
            if b == linhas.len() {
                return None;
            }
            linhas[a..=b].rotate_right(1);
            nova_primeira += 1;
        }
        Operacao::Duplicar => {
            let copia = linhas[a..b].to_vec();
            linhas.splice(b..b, copia);
            nova_primeira += total;
        }
        Operacao::Apagar => {
            linhas.drain(a..b);
        }
    }
    *texto = linhas.join("\n");
    let remapa = Remapa {
        operacao,
        primeira,
        ultima,
    };
    let posicao = |texto: &str, linha: usize, coluna: usize| {
        let comeco = inicio_da_linha(texto, linha);
        let tamanho = texto
            .split('\n')
            .nth(linha - 1)
            .map_or(0, |l| l.chars().count());
        comeco + (coluna - 1).min(tamanho)
    };
    if operacao == Operacao::Apagar {
        let linha = primeira.min(texto.split('\n').count());
        let cursor = posicao(texto, linha, coluna);
        return Some((cursor, cursor, remapa));
    }
    let a = posicao(texto, nova_primeira, coluna);
    let b = posicao(texto, nova_primeira + total - 1, coluna_fim);
    Some((a, b, remapa))
}

fn cursor_em(indice: usize) -> CCursor {
    CCursor {
        index: CharIndex(indice),
        prefer_next_row: true,
    }
}

/// (outra ponta, cursor), em caracteres.
fn cursor_de(ctx: &egui::Context, id: egui::Id) -> Option<(usize, usize)> {
    let faixa = egui::TextEdit::load_state(ctx, id)?.cursor.char_range()?;
    Some((faixa.secondary.index.0, faixa.primary.index.0))
}

fn cursor_guardado(ctx: &egui::Context, caminho: &Path) -> Option<(usize, usize)> {
    cursor_de(ctx, id_do_texto(caminho))
}

fn selecionar(ctx: &egui::Context, id: egui::Id, inicio: usize, fim: usize) {
    let mut estado = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let faixa = CCursorRange::two(cursor_em(inicio), cursor_em(fim));
    estado.cursor.set_char_range(Some(faixa));
    egui::TextEdit::store_state(ctx, id, estado);
}

/// Consome o Enter, para ele não virar uma linha nova no código.
fn apertou_enter(ui: &mut egui::Ui) -> bool {
    ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
}

fn tem_texto(entrada: &egui::InputState) -> bool {
    entrada
        .events
        .iter()
        .any(|e| matches!(e, egui::Event::Text(_) | egui::Event::Paste(_)))
}

fn opcao(
    ui: &mut egui::Ui,
    ligado: bool,
    texto: &str,
    tecla: &str,
    nova: Acao,
    acao: &mut Option<Acao>,
) {
    let botao = egui::Button::new(texto).shortcut_text(tecla);
    if ui.add_enabled(ligado, botao).clicked() {
        *acao = Some(nova);
        ui.close();
    }
}

fn filtro(ui: &mut egui::Ui, texto: &mut String, dica: &str) {
    ui.add(
        egui::TextEdit::singleline(texto)
            .hint_text(dica.to_string())
            .desired_width(f32::INFINITY),
    );
}

/// Posição em bytes do caractere de número `indice`.
fn byte(texto: &str, indice: usize) -> usize {
    texto
        .char_indices()
        .nth(indice)
        .map_or(texto.len(), |(b, _)| b)
}

fn linha_e_coluna(texto: &str, indice: usize) -> (usize, usize) {
    let antes = &texto[..byte(texto, indice)];
    let linha = antes.matches('\n').count() + 1;
    let coluna = antes.rsplit('\n').next().unwrap_or_default();
    (linha, coluna.chars().count() + 1)
}

/// Em caracteres; `linha` conta a partir de 1 e para na última.
fn inicio_da_linha(texto: &str, linha: usize) -> usize {
    let mut inicio = 0;
    let mut posicao = 0;
    for (numero, conteudo) in texto.split('\n').enumerate() {
        if numero < linha {
            inicio = posicao;
        }
        posicao += conteudo.chars().count() + 1;
    }
    inicio
}

/// Abre as dobras que escondem a linha, ou a que começa nela.
fn desdobrar_linha(texto: &str, dobradas: &mut BTreeSet<usize>, linha: usize) {
    for (inicio, fim) in dobras::blocos(texto) {
        if inicio < linha && linha < fim || inicio == linha {
            dobradas.remove(&inicio);
        }
    }
}

/// Em caracteres, antes do `\n`.
fn fim_da_linha(texto: &str, linha: usize) -> usize {
    let tamanho = texto
        .split('\n')
        .nth(linha - 1)
        .map_or(0, |l| l.chars().count());
    inicio_da_linha(texto, linha) + tamanho
}

/// Move as linhas guardadas depois de `limite`, quando o texto cresce ou encolhe.
fn deslocar(linhas: &mut BTreeSet<usize>, delta: isize, limite: isize) {
    *linhas = linhas
        .iter()
        .map(|&l| {
            if l as isize > limite {
                (l as isize + delta).max(1) as usize
            } else {
                l
            }
        })
        .collect();
}

/// A seta da margem: para baixo aberta, para o lado dobrada.
fn triangulo(pintor: &egui::Painter, centro: egui::Pos2, dobrada: bool) {
    let pontos = if dobrada {
        [(-2.0, -4.0), (3.0, 0.0), (-2.0, 4.0)]
    } else {
        [(-4.0, -2.0), (4.0, -2.0), (0.0, 3.0)]
    };
    let pontos = pontos.map(|(x, y)| centro + egui::vec2(x, y)).to_vec();
    let cor = tema::paleta().fraco;
    pintor.add(egui::Shape::convex_polygon(pontos, cor, egui::Stroke::NONE));
}

/// Nome de cada `fn` e onde a linha dela começa.
fn funcoes(texto: &str) -> Vec<(String, usize)> {
    let mut inicio = 0;
    let mut achadas = Vec::new();
    for linha in texto.split('\n') {
        let limpa = linha.trim_start();
        let limpa = limpa.strip_prefix("private ").unwrap_or(limpa);
        if let Some(resto) = limpa.strip_prefix("fn ") {
            let nome = resto.split('(').next().unwrap_or_default().trim();
            achadas.push((nome.to_string(), inicio));
        }
        inicio += linha.chars().count() + 1;
    }
    achadas
}

/// A próxima ocorrência a partir de `depois`, dando a volta. Ignora
/// maiúsculas sem acento.
fn procurar(texto: &str, procurado: &str, depois: usize) -> Option<(usize, usize)> {
    if procurado.is_empty() {
        return None;
    }
    let texto_baixo = texto.to_ascii_lowercase();
    let procurado = procurado.to_ascii_lowercase();
    let de = byte(texto, depois);
    let achado = texto_baixo[de..]
        .find(&procurado)
        .map(|p| de + p)
        .or_else(|| texto_baixo.find(&procurado))?;
    let inicio = texto[..achado].chars().count();
    Some((inicio, inicio + procurado.chars().count()))
}

/// Troca todas as ocorrências, sem ligar para maiúsculas. Devolve quantas.
fn substituir_tudo(texto: &mut String, procurado: &str, novo: &str) -> usize {
    if procurado.is_empty() {
        return 0;
    }
    let baixo = texto.to_ascii_lowercase();
    let achados: Vec<usize> = baixo
        .match_indices(&procurado.to_ascii_lowercase())
        .map(|m| m.0)
        .collect();
    for &inicio in achados.iter().rev() {
        texto.replace_range(inicio..inicio + procurado.len(), novo);
    }
    achados.len()
}

/// Quebra a linha no cursor, repetindo o recuo (e mais um depois de `{`).
fn nova_linha(texto: &mut String, inicio: usize, fim: usize) -> (usize, usize) {
    let (a, b) = (byte(texto, inicio), byte(texto, fim));
    let antes = texto[..a].rsplit('\n').next().unwrap_or_default();
    let mut recuo: String = antes
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    if antes.trim_end().ends_with(['{', '[', '(']) {
        recuo.push_str(RECUO);
    }
    let novo = format!("\n{recuo}");
    texto.replace_range(a..b, &novo);
    let cursor = inicio + novo.chars().count();
    (cursor, cursor)
}

#[derive(Clone, Copy)]
enum Mudanca {
    Indentar,
    Desindentar,
    Comentar,
}

/// Aplica a mudança nas linhas tocadas pela seleção e devolve a nova seleção.
fn mudar_linhas(texto: &mut String, inicio: usize, fim: usize, mudanca: Mudanca) -> (usize, usize) {
    let a = byte(texto, inicio);
    let mut b = byte(texto, fim);
    // Uma seleção que termina no começo de uma linha não a inclui.
    if b > a && texto[..b].ends_with('\n') {
        b -= 1;
    }
    let de = texto[..a].rfind('\n').map_or(0, |p| p + 1);
    let ate = texto[b..].find('\n').map_or(texto.len(), |p| b + p);
    let trecho = &texto[de..ate];
    let ja_comentado = trecho
        .lines()
        .filter(|l| !l.trim().is_empty())
        .all(|l| l.trim_start().starts_with("//"));
    let novas: Vec<String> = trecho
        .split('\n')
        .map(|linha| match mudanca {
            Mudanca::Indentar => format!("{RECUO}{linha}"),
            Mudanca::Desindentar => {
                let espacos = linha.len() - linha.trim_start_matches(' ').len();
                match linha.strip_prefix('\t') {
                    Some(resto) => resto.to_string(),
                    None => linha[espacos.min(RECUO.len())..].to_string(),
                }
            }
            Mudanca::Comentar if linha.trim().is_empty() => linha.to_string(),
            Mudanca::Comentar => {
                let corpo = linha.trim_start();
                let recuo = &linha[..linha.len() - corpo.len()];
                if ja_comentado {
                    let corpo = &corpo[2..];
                    format!("{recuo}{}", corpo.strip_prefix(' ').unwrap_or(corpo))
                } else {
                    format!("{recuo}// {corpo}")
                }
            }
        })
        .collect();
    let novo = novas.join("\n");
    let comeco = texto[..de].chars().count();
    let tamanho = novo.chars().count();
    texto.replace_range(de..ate, &novo);
    if inicio == fim {
        let cursor = comeco + tamanho;
        (cursor, cursor)
    } else {
        (comeco, comeco + tamanho)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn enter_mantem_o_recuo_e_aumenta_depois_da_chave() {
        let mut texto = "fn a() {".to_string();
        assert_eq!(nova_linha(&mut texto, 8, 8), (13, 13));
        assert_eq!(texto, "fn a() {\n    ");
        assert_eq!(nova_linha(&mut texto, 13, 13), (18, 18));
        assert_eq!(texto, "fn a() {\n    \n    ");
    }

    #[test]
    fn comentar_indentar_e_desfazer_as_duas() {
        let original = "    é = 1;\n\n    b;\nfim";
        let mut texto = original.to_string();
        let (a, b) = mudar_linhas(&mut texto, 0, 19, Mudanca::Comentar);
        assert_eq!(texto, "    // é = 1;\n\n    // b;\nfim");
        mudar_linhas(&mut texto, a, b, Mudanca::Comentar);
        assert_eq!(texto, original);
        let (a, b) = mudar_linhas(&mut texto, 0, 19, Mudanca::Indentar);
        mudar_linhas(&mut texto, a, b, Mudanca::Desindentar);
        assert_eq!(texto, original);
    }

    #[test]
    fn posicoes_contam_caracteres_e_nao_bytes() {
        let texto = "// ação\nfn atualizar(obj, dt) {\n}\nfn ao_colidir(obj, o) {}";
        assert_eq!(linha_e_coluna(texto, 10), (2, 3));
        assert_eq!(inicio_da_linha(texto, 2), 8);
        assert_eq!(inicio_da_linha(texto, 99), 34);
        let nomes: Vec<_> = funcoes(texto);
        assert_eq!(nomes[0], ("atualizar".to_string(), 8));
        assert_eq!(nomes[1].0, "ao_colidir");
        assert_eq!(procurar(texto, "OBJ", 0), Some((21, 24)));
        assert_eq!(procurar(texto, "obj", 60), Some((21, 24)));
        assert_eq!(procurar(texto, "nada", 0), None);
    }

    #[test]
    fn salvar_grava_e_nao_passa_por_cima_de_mudanca_de_fora() {
        let pasta = std::env::temp_dir();
        let caminho = pasta.join(format!("chronos-editor-{}.rhai", std::process::id()));
        std::fs::write(&caminho, "a").unwrap();
        let mut editor = Editor::default();
        let mut console = Console::default();
        editor.abrir(&caminho).unwrap();
        editor.abertos[0].texto = "b".into();
        assert!(editor.salvar_tudo(&mut console));
        assert_eq!(std::fs::read_to_string(&caminho).unwrap(), "b");

        editor.abertos[0].texto = "meu".into();
        std::fs::write(&caminho, "de fora").unwrap();
        assert!(!editor.salvar_tudo(&mut console));
        assert_eq!(std::fs::read_to_string(&caminho).unwrap(), "de fora");
        assert!(editor.alterado());

        // Sem edições aqui, a versão de fora é relida.
        editor.abertos[0].texto = "b".into();
        editor.sincronizar();
        assert_eq!(editor.abertos[0].texto, "de fora");
        std::fs::remove_file(&caminho).unwrap();
        editor.sincronizar();
        assert!(editor.abertos.is_empty());
    }

    fn tecla(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// O painel inteiro, sem janela, recebendo teclas como no editor.
    #[test]
    fn digitar_enter_tab_e_ir_para_linha_no_painel() {
        let pasta = std::env::temp_dir().join(format!("chronos-painel-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join("a.rhai");
        let linhas: String = (1..=200).map(|n| format!("// {n}\n")).collect();
        std::fs::write(&caminho, &linhas).unwrap();
        let projeto = Projeto {
            raiz: pasta.clone(),
        };
        let mut console = Console::default();
        let mut editor = Editor::default();
        editor.abrir(&caminho).unwrap();
        let ctx = egui::Context::default();
        let mut quadro = |editor: &mut Editor, mut eventos: Vec<egui::Event>| {
            let modifiers = eventos.iter().find_map(|e| match e {
                egui::Event::Key { modifiers, .. } => Some(*modifiers),
                _ => None,
            });
            let modifiers = modifiers.unwrap_or_default();
            eventos.insert(0, egui::Event::ModifiersChanged(modifiers));
            let entrada = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 500.0),
                )),
                events: eventos,
                ..Default::default()
            };
            let mut saida = ctx.run_ui(entrada, |ui| {
                editor.desenhar(ui, &projeto, &mut console, &Contexto::default());
            });
            saida.textures_delta.clear();
        };
        let texto = |t: &str| vec![egui::Event::Text(t.into())];
        let sem = Modifiers::NONE;

        // Põe o cursor no começo e digita um bloco.
        editor.saltar = Some((0, 0));
        quadro(&mut editor, vec![]);
        quadro(&mut editor, texto("fn a() {"));
        quadro(&mut editor, vec![tecla(Key::Enter, sem)]);
        quadro(&mut editor, texto("x"));
        quadro(&mut editor, vec![tecla(Key::Enter, sem)]);
        quadro(&mut editor, vec![tecla(Key::Tab, sem)]);
        quadro(&mut editor, texto("y"));
        let inicio = "fn a() {\n    x\n        y";
        assert!(
            editor.abertos[0].texto.starts_with(inicio),
            "{:?}",
            &editor.abertos[0].texto[..40]
        );
        quadro(&mut editor, vec![tecla(Key::Tab, Modifiers::SHIFT)]);
        quadro(&mut editor, vec![tecla(Key::K, Modifiers::COMMAND)]);
        assert!(
            editor.abertos[0]
                .texto
                .starts_with("fn a() {\n    x\n    // y")
        );
        assert!(editor.alterado());

        // Ir para a linha 150 move o cursor e rola até lá.
        quadro(&mut editor, vec![tecla(Key::L, Modifiers::COMMAND)]);
        quadro(&mut editor, vec![]);
        quadro(&mut editor, texto("150"));
        quadro(&mut editor, vec![tecla(Key::Enter, sem)]);
        // A rolagem é animada.
        for _ in 0..60 {
            quadro(&mut editor, vec![]);
        }
        let documento = &editor.abertos[0];
        assert_eq!(documento.texto.matches('\n').count(), 202);
        let (_, cursor) = cursor_guardado(&ctx, &documento.caminho).unwrap();
        assert_eq!(linha_e_coluna(&documento.texto, cursor), (150, 1));
        let rolagem = ctx.data_mut(|d| d.get_temp::<f32>(egui::Id::new("rolagem_do_codigo")));
        assert!(rolagem.unwrap() > 1000.0, "{rolagem:?}");

        // Digitando no fim da tela, a rolagem acompanha.
        let fundo = rolagem.unwrap();
        editor.saltar = Some((0, 0));
        for _ in 0..60 {
            quadro(&mut editor, vec![]);
        }
        for _ in 0..40 {
            quadro(&mut editor, vec![tecla(Key::Enter, sem)]);
        }
        for _ in 0..60 {
            quadro(&mut editor, vec![]);
        }
        let desceu = ctx.data_mut(|d| d.get_temp::<f32>(egui::Id::new("rolagem_do_codigo")));
        assert!(
            desceu.unwrap() > 100.0 && desceu.unwrap() < fundo,
            "{desceu:?}"
        );
        editor.abertos[0].texto = "fn a".into();

        // Buscar seleciona o trecho.
        quadro(&mut editor, vec![tecla(Key::F, Modifiers::COMMAND)]);
        quadro(&mut editor, vec![]);
        let antes = editor.abertos[0].texto.clone();
        for letra in ["f", "n", " ", "a"] {
            quadro(&mut editor, texto(letra));
        }
        quadro(&mut editor, vec![tecla(Key::Enter, sem)]);
        quadro(&mut editor, vec![]);
        assert_eq!(editor.busca.as_deref(), Some("fn a"));
        assert_eq!(editor.abertos[0].texto, antes);
        assert_eq!(editor.achado, Some((caminho.clone(), 0, 4)));
        quadro(&mut editor, vec![tecla(Key::Escape, sem)]);
        quadro(&mut editor, vec![]);
        assert_eq!(editor.busca, None);
        std::fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn substituir_tudo_criar_funcao_e_passos_do_depurador() {
        let mut texto = "Vida = vida + VIDA".to_string();
        assert_eq!(substituir_tudo(&mut texto, "vida", "hp"), 3);
        assert_eq!(texto, "hp = hp + hp");

        let caminho = std::env::temp_dir().join(format!("chronos-ir-{}.rhai", std::process::id()));
        std::fs::write(&caminho, "fn a(obj) { obj }").unwrap();
        let mut editor = Editor::default();
        let parametros = ["outro".to_string()];
        editor
            .ir_para_funcao(&caminho, "b", Some(&parametros))
            .unwrap();
        editor
            .ir_para_funcao(&caminho, "b", Some(&parametros))
            .unwrap();
        assert_eq!(
            editor.abertos[0].texto,
            "fn a(obj) { obj }\n\nfn b(obj, outro) {\n    obj\n}\n"
        );

        let passo = |linha, nivel| crate::scripts::Instrucao {
            linha,
            nivel,
            variaveis: Vec::new(),
        };
        editor.parada = Some((
            Parada {
                arquivo: "x.rhai".into(),
                objeto: "A".into(),
                passos: vec![passo(1, 0), passo(5, 1), passo(2, 0)],
            },
            0,
        ));
        let em = |e: &Editor| e.parada.as_ref().unwrap().1;
        editor.andar(true, false);
        assert_eq!(em(&editor), 2);
        editor.andar(false, true);
        assert_eq!(em(&editor), 1);
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn autocompletar_aceita_com_enter_no_painel() {
        let pasta = std::env::temp_dir().join(format!("chronos-comp-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join("a.rhai");
        std::fs::write(&caminho, "").unwrap();
        let projeto = Projeto {
            raiz: pasta.clone(),
        };
        let mut console = Console::default();
        let mut editor = Editor::default();
        editor.abrir(&caminho).unwrap();
        let ctx = egui::Context::default();
        let mut quadro = |editor: &mut Editor, eventos: Vec<egui::Event>| {
            let entrada = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 500.0),
                )),
                events: eventos,
                ..Default::default()
            };
            let mut saida = ctx.run_ui(entrada, |ui| {
                editor.desenhar(ui, &projeto, &mut console, &Contexto::default());
            });
            saida.textures_delta.clear();
        };
        editor.saltar = Some((0, 0));
        quadro(&mut editor, vec![]);
        for letra in ["o", "b", "j", ".", "r", "o"] {
            quadro(&mut editor, vec![egui::Event::Text(letra.into())]);
        }
        assert!(editor.sugestoes.is_some());
        quadro(&mut editor, vec![tecla(Key::ArrowDown, Modifiers::NONE)]);
        quadro(&mut editor, vec![tecla(Key::Enter, Modifiers::NONE)]);
        quadro(&mut editor, vec![]);
        assert_eq!(editor.abertos[0].texto, "obj.rot_y");
        assert!(editor.sugestoes.is_none());
        std::fs::remove_dir_all(pasta).unwrap();
    }
}

#[cfg(test)]
mod testes_das_linhas {
    use super::*;

    #[test]
    fn mover_duplicar_e_apagar_linhas() {
        let original = "um\ndois\ntrês\nfim";
        let mut texto = original.to_string();
        // Cursor no meio de "dois".
        let (a, b, remapa) = operar_linhas(&mut texto, 4, 4, Operacao::Subir).unwrap();
        assert_eq!((texto.as_str(), a, b), ("dois\num\ntrês\nfim", 1, 1));
        assert_eq!((remapa.linha(2), remapa.linha(1)), (Some(1), Some(2)));
        assert!(operar_linhas(&mut texto, a, b, Operacao::Subir).is_none());
        operar_linhas(&mut texto, a, b, Operacao::Descer).unwrap();
        assert_eq!(texto, original);

        // Duas linhas selecionadas, até o começo da terceira.
        let (a, b, remapa) = operar_linhas(&mut texto, 0, 8, Operacao::Duplicar).unwrap();
        assert_eq!(texto, "um\ndois\num\ndois\ntrês\nfim");
        assert_eq!((a, b, remapa.linha(3)), (8, 15, Some(5)));
        let (cursor, _, remapa) = operar_linhas(&mut texto, a, b, Operacao::Apagar).unwrap();
        assert_eq!((texto.as_str(), cursor), ("um\ndois\ntrês\nfim", 8));
        assert_eq!((remapa.linha(3), remapa.linha(5)), (None, Some(3)));
        operar_linhas(&mut texto, 13, 13, Operacao::Apagar).unwrap();
        assert_eq!(texto, "um\ndois\ntrês");
    }

    #[test]
    fn buscar_nos_arquivos_respeita_o_que_nao_foi_salvo() {
        let raiz = std::env::temp_dir().join(format!("chronos-procura-{}", std::process::id()));
        std::fs::create_dir_all(raiz.join("scripts")).unwrap();
        let [a, b, c] = ["a", "b", "c"].map(|n| raiz.join(format!("scripts/{n}.rhai")));
        std::fs::write(&a, "vida").unwrap();
        std::fs::write(&b, "x\n  é Vida; vida").unwrap();
        std::fs::write(&c, "vida").unwrap();
        let projeto = Projeto { raiz: raiz.clone() };
        let mut console = Console::default();
        let mut editor = Editor::default();
        editor.abrir(&c).unwrap();
        editor.abrir(&a).unwrap();
        editor.abertos[1].texto = "vida nova vida".into();

        // É o que o MCP recebe: só o que ainda não está no disco.
        let mudados: Vec<_> = editor.nao_salvos().collect();
        assert_eq!(mudados, [(a.as_path(), "vida nova vida")]);

        let achados = editor.achar(&projeto, "vida");
        let onde: Vec<_> = achados
            .iter()
            .map(|a| (a.nome.as_str(), a.linha, a.coluna))
            .collect();
        assert_eq!(
            onde,
            [
                ("scripts/a.rhai", 1, 0),
                ("scripts/a.rhai", 1, 10),
                ("scripts/b.rhai", 2, 4),
                ("scripts/b.rhai", 2, 10),
                ("scripts/c.rhai", 1, 0),
            ]
        );

        let ctx = egui::Context::default();
        assert!(editor.substituir_nos_arquivos(&ctx, &projeto, &mut console, "vida", "hp"));
        let ler = |p: &Path| std::fs::read_to_string(p).unwrap();
        // O que tinha mudanças só muda no editor.
        assert_eq!(ler(&a), "vida");
        assert_eq!(editor.abertos[1].texto, "hp nova hp");
        assert!(editor.abertos[1].alterado());
        assert_eq!(ler(&b), "x\n  é hp; hp");
        assert_eq!(ler(&c), "hp");
        assert!(!editor.abertos[0].alterado());
        std::fs::remove_dir_all(raiz).unwrap();
    }

    /// Alt+setas e Ctrl+Shift+D no painel inteiro, e o Ctrl+Z que os desfaz.
    #[test]
    fn os_atalhos_de_linha_entram_no_desfazer() {
        let pasta = std::env::temp_dir().join(format!("chronos-linhas-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join("a.rhai");
        std::fs::write(&caminho, "um\ndois").unwrap();
        let projeto = Projeto {
            raiz: pasta.clone(),
        };
        let mut console = Console::default();
        let mut editor = Editor::default();
        editor.abrir(&caminho).unwrap();
        let ctx = egui::Context::default();
        let mut tempo = 0.0;
        let mut quadro = |editor: &mut Editor, tecla: Option<(Key, Modifiers)>| {
            tempo += 0.1;
            let modifiers = tecla.map_or(Modifiers::NONE, |t| t.1);
            let mut events = vec![egui::Event::ModifiersChanged(modifiers)];
            events.extend(tecla.map(|(key, modifiers)| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }));
            let entrada = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 500.0),
                )),
                time: Some(tempo),
                events,
                ..Default::default()
            };
            let mut saida = ctx.run_ui(entrada, |ui| {
                editor.desenhar(ui, &projeto, &mut console, &Contexto::default());
            });
            saida.textures_delta.clear();
        };
        editor.saltar = Some((0, 0));
        quadro(&mut editor, None);
        quadro(&mut editor, None);
        editor.marcar_linha(1);
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        quadro(&mut editor, Some((Key::D, ctrl_shift)));
        assert_eq!(editor.abertos[0].texto, "um\num\ndois");
        quadro(&mut editor, Some((Key::ArrowDown, Modifiers::ALT)));
        assert_eq!(editor.abertos[0].texto, "um\ndois\num");
        quadro(&mut editor, Some((Key::Z, Modifiers::COMMAND)));
        assert_eq!(editor.abertos[0].texto, "um\num\ndois");
        quadro(&mut editor, Some((Key::Z, Modifiers::COMMAND)));
        assert_eq!(editor.abertos[0].texto, "um\ndois");
        quadro(&mut editor, Some((Key::K, ctrl_shift)));
        assert_eq!(editor.abertos[0].texto, "dois");
        assert!(editor.marcadores[&caminho].is_empty());

        // Dobrar: as setas pulam o bloco, e saltar para dentro o abre.
        editor.abertos[0].texto = "fn a() {\n    um\n    dois\n}\nfim".into();
        editor.saltar = Some((0, 0));
        quadro(&mut editor, None);
        quadro(&mut editor, Some((Key::OpenBracket, ctrl_shift)));
        assert!(editor.dobras[&caminho].contains(&1));
        let linha = |editor: &Editor| {
            let cursor = cursor_guardado(&ctx, &caminho).unwrap().1;
            linha_e_coluna(&editor.abertos[0].texto, cursor).0
        };
        quadro(&mut editor, Some((Key::ArrowDown, Modifiers::NONE)));
        assert_eq!(linha(&editor), 4);
        quadro(&mut editor, Some((Key::ArrowUp, Modifiers::NONE)));
        assert_eq!(linha(&editor), 1);
        assert!(editor.dobras[&caminho].contains(&1));
        let dois = inicio_da_linha(&editor.abertos[0].texto, 3);
        editor.saltar = Some((dois, dois));
        quadro(&mut editor, None);
        assert_eq!(linha(&editor), 3);
        assert!(editor.dobras[&caminho].is_empty());
        std::fs::remove_dir_all(pasta).unwrap();
    }
}
