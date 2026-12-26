//! Aba Eventos: liga o que acontece num objeto a uma função de outro, como os
//! sinais do Godot.

use bevy::prelude::*;
use bevy_egui::egui;

use super::{Objetos, tema};
use crate::{
    entrada::Acao,
    logica::{Ligacao, Logica, Valor},
};

/// Os que a engine emite sozinha.
const DA_ENGINE: [(&str, &str); 8] = [
    ("ao_iniciar", "Ao iniciar"),
    ("ao_colidir", "Colidiu"),
    ("ao_continuar_colisao", "Continua colidindo"),
    ("ao_sair_colisao", "Parou de colidir"),
    ("ao_entrar_gatilho", "Entrou no gatilho"),
    ("ao_ficar_gatilho", "Dentro do gatilho"),
    ("ao_sair_gatilho", "Saiu do gatilho"),
    ("ao_destruir", "Ao ser destruído"),
];

/// A janela "Ligar evento".
struct Rascunho {
    entidade: Entity,
    evento: String,
    /// `true` deixa digitar o nome do evento.
    proprio: bool,
    alvo: String,
    funcao: String,
    args: String,
}

#[derive(Default)]
pub struct Painel {
    rascunho: Option<Rascunho>,
}

pub enum Pedido {
    /// Garante que a função existe no alvo e abre o editor nela.
    Funcao {
        alvo: String,
        funcao: String,
        /// Parâmetros depois do `obj`; `None` só abre.
        parametros: Option<Vec<String>>,
    },
}

/// `emitir("morreu")` num script faz o evento aparecer na lista.
pub fn emitidos(codigo: &str) -> Vec<String> {
    codigo
        .split("emitir(\"")
        .skip(1)
        .filter_map(|resto| resto.split_once('"'))
        .map(|(nome, _)| nome.to_string())
        .collect()
}

/// `ao_porta_entrou_gatilho`, um nome que não repete entre ligações.
fn nome_de_funcao(objeto: &str, evento: &str) -> String {
    let limpo = |texto: &str| {
        texto
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect::<String>()
    };
    let evento = evento.strip_prefix("ao_").unwrap_or(evento);
    format!("ao_{}_{}", limpo(objeto), limpo(evento))
}

impl Painel {
    pub fn desenhar(
        &mut self,
        ui: &mut egui::Ui,
        commands: &mut Commands,
        objetos: &Objetos,
        selecionados: &[Entity],
        raiz: &std::path::Path,
        acoes: &[Acao],
    ) -> Option<Pedido> {
        let mut pedido = None;
        let [entidade] = selecionados else {
            ui.weak("Selecione um objeto para ver os eventos dele.");
            return None;
        };
        let Ok(objeto) = objetos.get(*entidade) else {
            return None;
        };
        let nome = objeto.2.to_string();
        let atual = objeto.11.cloned().unwrap_or_default();
        let mut logica = atual.clone();

        let mut eventos: Vec<(String, String)> = Vec::new();
        for script in objeto.6.iter().flat_map(|s| &s.0) {
            let codigo = std::fs::read_to_string(raiz.join(script)).unwrap_or_default();
            for evento in emitidos(&codigo) {
                eventos.push((evento.clone(), evento));
            }
        }
        eventos.extend(DA_ENGINE.map(|(e, n)| (e.to_string(), n.to_string())));
        if objeto.9.is_some() {
            eventos.push(("ao_terminar_som".into(), "Som terminou".into()));
        }
        for acao in acoes {
            eventos.push((
                format!("ao_apertar:{}", acao.nome),
                format!("Apertou {}", acao.nome),
            ));
        }
        // Os ligados por nome, que nenhum script do objeto emite.
        for ligacao in &logica.eventos {
            eventos.push((ligacao.evento.clone(), ligacao.evento.clone()));
        }
        let mut vistos = std::collections::HashSet::new();
        eventos.retain(|e| vistos.insert(e.0.clone()));

        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.label(tema::titulo(format!("Eventos de {nome}")));
                ui.weak("Dois cliques num evento para ligar.");
                ui.add_space(4.0);
                let mut remover = None;
                for (evento, titulo) in &eventos {
                    let linha = ui
                        .add(egui::Button::selectable(false, titulo))
                        .on_hover_text(evento);
                    if linha.double_clicked() {
                        self.abrir(*entidade, &nome, evento, false);
                    }
                    linha.context_menu(|ui| {
                        if ui.button("Ligar…").clicked() {
                            self.abrir(*entidade, &nome, evento, false);
                            ui.close();
                        }
                    });
                    for (i, ligacao) in logica.eventos.iter().enumerate() {
                        if ligacao.evento != *evento {
                            continue;
                        }
                        let alvo = if ligacao.alvo.is_empty() {
                            &nome
                        } else {
                            &ligacao.alvo
                        };
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            if ui.small_button("✖").on_hover_text("Desligar").clicked() {
                                remover = Some(i);
                            }
                            let args: Vec<String> =
                                ligacao.args.iter().map(Valor::como_texto).collect();
                            let texto = format!("» {alvo}.{}({})", ligacao.funcao, args.join(", "));
                            if ui.link(texto).clicked() {
                                pedido = Some(Pedido::Funcao {
                                    alvo: alvo.clone(),
                                    funcao: ligacao.funcao.clone(),
                                    parametros: None,
                                });
                            }
                        });
                    }
                }
                if let Some(i) = remover {
                    logica.eventos.remove(i);
                }
                ui.add_space(6.0);
                if ui.button("+ Evento próprio…").clicked() {
                    self.abrir(*entidade, &nome, "", true);
                }
            });

        let nomes: Vec<String> = objetos.iter().map(|o| o.2.to_string()).collect();
        if let Some(novo) = self.janela(ui.ctx(), *entidade, &nome, nomes) {
            let alvo = if novo.alvo.is_empty() {
                nome.clone()
            } else {
                novo.alvo.clone()
            };
            let mut parametros = vec!["outro".to_string()];
            parametros.extend((1..=novo.args.len()).map(|n| format!("arg{n}")));
            pedido = Some(Pedido::Funcao {
                alvo,
                funcao: novo.funcao.clone(),
                parametros: Some(parametros),
            });
            if !logica.eventos.contains(&novo) {
                logica.eventos.push(novo);
            }
        }
        if logica != atual {
            if logica.vazia() {
                commands.entity(*entidade).remove::<Logica>();
            } else {
                commands.entity(*entidade).insert(logica);
            }
        }
        pedido
    }

    fn abrir(&mut self, entidade: Entity, nome: &str, evento: &str, proprio: bool) {
        self.rascunho = Some(Rascunho {
            entidade,
            evento: evento.to_string(),
            proprio,
            alvo: String::new(),
            funcao: nome_de_funcao(nome, evento),
            args: String::new(),
        });
    }

    /// Devolve a ligação quando a pessoa confirma.
    fn janela(
        &mut self,
        ctx: &egui::Context,
        entidade: Entity,
        nome: &str,
        mut nomes: Vec<String>,
    ) -> Option<Ligacao> {
        // Trocar de objeto descarta a janela.
        let mut r = self.rascunho.take().filter(|r| r.entidade == entidade)?;
        nomes.sort();
        let (mut ligar, mut fechar) = (false, false);
        let modal = egui::Modal::new("ligar_evento".into())
            .frame(tema::cartao().inner_margin(12))
            .show(ctx, |ui| {
                ui.set_width(320.0);
                ui.label(tema::titulo("Ligar evento"));
                egui::Grid::new("ligacao").num_columns(2).show(ui, |ui| {
                    ui.label("Evento");
                    if r.proprio {
                        if ui.text_edit_singleline(&mut r.evento).changed() {
                            r.funcao = nome_de_funcao(nome, &r.evento);
                        }
                    } else {
                        ui.monospace(&r.evento);
                    }
                    ui.end_row();
                    ui.label("Quem recebe");
                    let mostrado = if r.alvo.is_empty() {
                        format!("{nome} (o próprio)")
                    } else {
                        r.alvo.clone()
                    };
                    egui::ComboBox::from_id_salt("alvo_do_evento")
                        .selected_text(mostrado)
                        .show_ui(ui, |ui| {
                            for outro in &nomes {
                                let valor = if outro == nome {
                                    String::new()
                                } else {
                                    outro.clone()
                                };
                                ui.selectable_value(&mut r.alvo, valor, outro);
                            }
                        });
                    ui.end_row();
                    ui.label("Função");
                    ui.text_edit_singleline(&mut r.funcao);
                    ui.end_row();
                    ui.label("Argumentos");
                    ui.add(egui::TextEdit::singleline(&mut r.args).hint_text("10, abrir"));
                    ui.end_row();
                });
                let valida = r
                    .funcao
                    .starts_with(|c: char| c.is_alphabetic() || c == '_')
                    && r.funcao.chars().all(|c| c.is_alphanumeric() || c == '_')
                    && !r.evento.trim().is_empty();
                ui.horizontal(|ui| {
                    ligar = ui.add_enabled(valida, egui::Button::new("Ligar")).clicked();
                    fechar = ui.button("Cancelar").clicked();
                });
            });
        if ligar {
            let args = r
                .args
                .split(',')
                .filter(|a| !a.trim().is_empty())
                .map(Valor::de_texto)
                .collect();
            return Some(Ligacao {
                evento: r.evento.trim().to_string(),
                alvo: r.alvo,
                funcao: r.funcao,
                args,
            });
        }
        if !fechar && !modal.should_close() {
            self.rascunho = Some(r);
        }
        None
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_os_eventos_emitidos_e_monta_o_nome_da_funcao() {
        let codigo = "emitir(\"morreu\"); x; emitir(\"dano\", 3)";
        assert_eq!(emitidos(codigo), ["morreu", "dano"]);
        assert_eq!(
            nome_de_funcao("Porta 2", "ao_entrar_gatilho"),
            "ao_porta_2_entrar_gatilho"
        );
    }
}
