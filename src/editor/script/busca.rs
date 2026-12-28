//! Busca e substituição em todos os arquivos de script do projeto.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use bevy_egui::egui;

use super::{
    Editor, Pedido, tema,
    texto::{apertou_enter, byte, id_do_texto, inicio_da_linha, ponto_de_desfazer},
};
use crate::{
    console::Console,
    projeto::{Item, Projeto},
};

/// Uma ocorrência achada nos arquivos.
pub(super) struct Achado {
    pub(super) caminho: PathBuf,
    /// Como aparece na lista.
    pub(super) nome: String,
    pub(super) linha: usize,
    /// Em caracteres, dentro da linha.
    pub(super) coluna: usize,
    pub(super) tamanho: usize,
    pub(super) trecho: String,
}

#[derive(Default)]
pub(super) struct Procura {
    pub(super) texto: String,
    pub(super) por: String,
    /// `None` antes da primeira busca.
    pub(super) achados: Option<Vec<Achado>>,
    /// (trechos, arquivos) à espera de confirmação para substituir.
    pub(super) confirmar: Option<(usize, usize)>,
    pub(super) focar: bool,
}

impl Editor {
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

    /// Todos os scripts: os do projeto e os abertos de fora dele.
    pub(super) fn scripts(&self, projeto: &Projeto) -> Vec<PathBuf> {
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
    pub(super) fn texto_de(&self, caminho: &Path) -> Option<String> {
        self.abertos
            .iter()
            .find(|d| d.caminho == caminho && d.alterado())
            .map(|d| d.texto.clone())
            .or_else(|| std::fs::read_to_string(caminho).ok())
    }

    pub(super) fn achar(&self, projeto: &Projeto, procurado: &str) -> Vec<Achado> {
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
    pub(super) fn substituir_nos_arquivos(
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

    pub(super) fn painel_da_procura(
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
            let modal = tema::modal("substituir_nos_arquivos").show(ui.ctx(), |ui| {
                ui.set_width(tema::largura_modal(ui.ctx(), 430.0));
                let fechar_cab = tema::cabecalho_modal(ui, "Substituir nos arquivos?", None, true);
                ui.add(
                    egui::Label::new(format!(
                        "\"{}\" vira \"{}\": {trechos} trecho(s) em {arquivos} arquivo(s).",
                        procura.texto, procura.por
                    ))
                    .wrap(),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "Arquivos sem mudanças pendentes são gravados na hora. Nos \
                             fechados não dá para desfazer.",
                        )
                        .size(12.0)
                        .color(tema::paleta().fraco),
                    )
                    .wrap(),
                );
                tema::rodape_modal(ui, |ui| {
                    if tema::botao_perigo(ui, "Substituir", trechos > 0).clicked() {
                        resposta = Some(true);
                    }
                    if tema::botao_secundario(ui, "Cancelar").clicked() || fechar_cab {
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
}

/// A próxima ocorrência a partir de `depois`, dando a volta. Ignora
/// maiúsculas sem acento.
pub(super) fn procurar(texto: &str, procurado: &str, depois: usize) -> Option<(usize, usize)> {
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
pub(super) fn substituir_tudo(texto: &mut String, procurado: &str, novo: &str) -> usize {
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
