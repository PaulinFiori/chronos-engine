//! Variáveis dos scripts e grupos, no Inspetor.

use bevy::prelude::*;
use bevy_egui::egui;
use rhai::{Array, Dynamic};

use super::inspetor::secao;
use crate::{
    logica::{Logica, MouseNaInterface, Valor},
    projeto::{Item, Projeto},
    scripts::{Campo, Declaracao, DoObjeto, declaracoes, para_dynamic},
};

pub struct Contexto<'a> {
    pub entidade: Entity,
    pub atual: Option<&'a Logica>,
    pub scripts: &'a [String],
    pub nomes: &'a [String],
    pub jogando: bool,
    /// É um elemento da interface.
    pub elemento: bool,
}

pub fn desenhar(ui: &mut egui::Ui, commands: &mut Commands, projeto: &Projeto, ctx: Contexto<'_>) {
    let Contexto {
        entidade,
        atual,
        scripts,
        nomes,
        jogando,
        elemento,
    } = ctx;
    let mut logica = atual.cloned().unwrap_or_default();
    let declaradas = declaradas(scripts, projeto);
    // No Play, os scripts já não leem daqui: valem as variáveis de `do_play`.
    if !declaradas.is_empty() && !jogando {
        secao(ui, "Variáveis", |ui| {
            for declarada in &declaradas {
                variavel(ui, &mut logica, declarada, projeto, nomes);
            }
        });
    }
    if !scripts.is_empty() || logica.jogador > 0 || !logica.eventos.is_empty() {
        secao(ui, "Jogador", |ui| {
            let nome = |j: u8| match j {
                0 => "Qualquer um".to_string(),
                j => format!("Jogador {j}"),
            };
            ui.horizontal(|ui| {
                ui.label("Controle");
                egui::ComboBox::from_id_salt(("jogador", entidade))
                    .selected_text(nome(logica.jogador))
                    .show_ui(ui, |ui| {
                        for j in 0..=4 {
                            ui.selectable_value(&mut logica.jogador, j, nome(j));
                        }
                    })
                    .response
                    .on_hover_text(
                        "De quem o jogo.acao e o jogo.controle deste objeto ouvem. \
                         O jogador 1 tem também o teclado e o mouse.",
                    );
            });
        });
    }
    secao(ui, "No jogo", |ui| {
        ui.checkbox(&mut logica.oculto, "Começa escondido")
            .on_hover_text("Aparece com a ação Mostrar ou com obj.visivel = true");
        ui.checkbox(&mut logica.na_pausa, "Continua na pausa")
            .on_hover_text("A interface já continua; marque nos outros que precisam");
        if elemento {
            ui.horizontal(|ui| {
                ui.label("Mouse");
                egui::ComboBox::from_id_salt(("mouse", entidade))
                    .selected_text(logica.mouse.nome())
                    .show_ui(ui, |ui| {
                        for modo in MouseNaInterface::TODOS {
                            ui.selectable_value(&mut logica.mouse, modo, modo.nome());
                        }
                    })
                    .response
                    .on_hover_text(
                        "Bloqueia: o clique para aqui e não vira ação do jogo. Deixa passar: \
                         vai ao que está atrás. No padrão, Texto deixa passar, Grupo bloqueia \
                         quando tem fundo e o resto bloqueia.",
                    );
            });
        }
        ui.label("Vai para o jogo salvo:");
        ui.horizontal(|ui| {
            ui.checkbox(&mut logica.salva.posicao, "Posição");
            ui.checkbox(&mut logica.salva.variaveis, "Variáveis");
            ui.checkbox(&mut logica.salva.visivel, "Visível");
        });
    });
    secao(ui, "Grupos", |ui| grupos(ui, entidade, &mut logica.grupos));
    if logica != atual.cloned().unwrap_or_default() {
        if logica.vazia() {
            commands.entity(entidade).remove::<Logica>();
        } else {
            commands.entity(entidade).insert(logica);
        }
    }
}

pub fn declaradas(scripts: &[String], projeto: &Projeto) -> Vec<Declaracao> {
    scripts
        .iter()
        .filter_map(|a| std::fs::read_to_string(projeto.raiz.join(a)).ok())
        .flat_map(|codigo| declaracoes(&codigo))
        .collect()
}

/// As variáveis como estão agora no Play (o que os scripts puseram no `obj`).
pub fn do_play(
    ui: &mut egui::Ui,
    estado: &mut DoObjeto,
    scripts: &[String],
    projeto: &Projeto,
    nomes: &[String],
) {
    if estado.variaveis.is_empty() {
        return;
    }
    let declaradas = declaradas(scripts, projeto);
    secao(ui, "Variáveis no Play", |ui| {
        for (nome, atual) in estado.variaveis.iter_mut() {
            let declarada = declaradas.iter().find(|d| d.nome == nome.as_str());
            ui.horizontal(|ui| {
                ui.label(nome.as_str());
                let Some((mut valor, declarada)) = editavel(nome, atual, declarada) else {
                    ui.monospace(format!("{atual:?}"));
                    return;
                };
                let antes = valor.clone();
                campo(ui, &mut valor, &declarada, projeto, nomes);
                if valor != antes {
                    *atual = para_dynamic(&valor);
                }
            });
        }
    });
}

/// O valor de uma variável como o Inspetor edita. `None` só dá para ver.
fn editavel(
    nome: &str,
    atual: &Dynamic,
    declarada: Option<&Declaracao>,
) -> Option<(Valor, Declaracao)> {
    let cor = || {
        let lista = atual.read_lock::<Array>()?;
        let canal = |i: usize| u8::try_from(lista.get(i)?.as_int().ok()?).ok();
        (lista.len() == 3).then_some(())?;
        Some(Valor::Cor(canal(0)?, canal(1)?, canal(2)?))
    };
    let valor = if let Ok(b) = atual.as_bool() {
        Valor::Logico(b)
    } else if let Ok(n) = atual.as_int() {
        Valor::Inteiro(n)
    } else if let Ok(n) = atual.as_float() {
        Valor::Numero(n)
    } else if let Ok(texto) = atual.clone().into_string() {
        Valor::Texto(texto)
    } else if declarada.is_some_and(|d| matches!(d.padrao, Valor::Cor(..))) {
        cor()?
    } else {
        return None;
    };
    // O tipo pode ter mudado no meio do Play: aí o campo especial não serve.
    let declarada = declarada
        .filter(|d| std::mem::discriminant(&d.padrao) == std::mem::discriminant(&valor))
        .cloned()
        .unwrap_or_else(|| Declaracao {
            nome: nome.to_string(),
            padrao: valor.clone(),
            campo: Campo::Simples,
        });
    Some((valor, declarada))
}

fn variavel(
    ui: &mut egui::Ui,
    logica: &mut Logica,
    declarada: &Declaracao,
    projeto: &Projeto,
    nomes: &[String],
) {
    let nome = &declarada.nome;
    // Um valor de outro tipo (o script mudou) não serve mais.
    let guardado = logica
        .variaveis
        .get(nome)
        .filter(|v| std::mem::discriminant(*v) == std::mem::discriminant(&declarada.padrao));
    let mudado = guardado.is_some();
    let mut valor = guardado.unwrap_or(&declarada.padrao).clone();
    let antes = valor.clone();
    let mut voltar = false;
    ui.horizontal(|ui| {
        ui.label(nome);
        campo(ui, &mut valor, declarada, projeto, nomes);
        if mudado {
            voltar = ui
                .small_button("Padrão")
                .on_hover_text("Voltar ao valor do script")
                .clicked();
        }
    });
    if voltar {
        logica.variaveis.remove(nome);
    } else if valor != antes {
        logica.variaveis.insert(nome.clone(), valor);
    }
}

fn campo(
    ui: &mut egui::Ui,
    valor: &mut Valor,
    declarada: &Declaracao,
    projeto: &Projeto,
    nomes: &[String],
) {
    match (valor, &declarada.campo) {
        (Valor::Numero(n), Campo::Faixa(min, max)) => {
            ui.add(egui::Slider::new(n, *min..=*max));
        }
        (Valor::Inteiro(n), Campo::Faixa(min, max)) => {
            ui.add(egui::Slider::new(n, *min as i64..=*max as i64));
        }
        (Valor::Numero(n), _) => {
            ui.add(egui::DragValue::new(n).speed(0.05));
        }
        (Valor::Inteiro(n), _) => {
            ui.add(egui::DragValue::new(n));
        }
        (Valor::Logico(b), _) => {
            ui.checkbox(b, "");
        }
        (Valor::Cor(r, g, b), _) => {
            let mut rgb = [*r, *g, *b];
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                [*r, *g, *b] = rgb;
            }
        }
        (Valor::Texto(texto), Campo::Opcoes(opcoes)) => {
            lista(ui, &declarada.nome, texto, opcoes);
        }
        (Valor::Texto(texto), Campo::Objeto) => lista(ui, &declarada.nome, texto, nomes),
        (Valor::Texto(texto), Campo::Arquivo) => {
            let arquivos: Vec<String> = [Item::Prefab, Item::Cena, Item::Audio, Item::Material]
                .into_iter()
                .flat_map(|item| projeto.todos(item))
                .collect();
            lista(ui, &declarada.nome, texto, &arquivos);
        }
        (Valor::Texto(texto), _) => {
            ui.add(egui::TextEdit::singleline(texto).desired_width(f32::INFINITY));
        }
    }
}

fn lista(ui: &mut egui::Ui, id: &str, atual: &mut String, opcoes: &[String]) {
    let mostrado = if atual.is_empty() {
        "Nenhum"
    } else {
        atual.as_str()
    };
    egui::ComboBox::from_id_salt(("variavel", id))
        .selected_text(mostrado.to_string())
        .show_ui(ui, |ui| {
            ui.selectable_value(atual, String::new(), "Nenhum");
            for opcao in opcoes {
                ui.selectable_value(atual, opcao.clone(), opcao);
            }
        });
}

fn grupos(ui: &mut egui::Ui, entidade: Entity, grupos: &mut Vec<String>) {
    let mut remover = None;
    for (i, grupo) in grupos.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.small_button("✖").on_hover_text("Remover").clicked() {
                remover = Some(i);
            }
            ui.label(grupo);
        });
    }
    if let Some(i) = remover {
        grupos.remove(i);
    }
    let id = ui.id().with(("grupo_novo", entidade));
    let mut novo: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    let campo = ui.add(
        egui::TextEdit::singleline(&mut novo)
            .hint_text("Novo grupo e Enter")
            .desired_width(f32::INFINITY),
    );
    if campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        let nome = novo.trim().to_string();
        if !nome.is_empty() && !grupos.contains(&nome) {
            grupos.push(nome);
        }
        novo.clear();
    }
    ui.data_mut(|d| d.insert_temp(id, novo));
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn as_variaveis_do_play_viram_campos_do_tipo_certo() {
        let de = |v: Dynamic, d: Option<&Declaracao>| editavel("a", &v, d).map(|v| v.0);
        assert_eq!(de(2_i64.into(), None), Some(Valor::Inteiro(2)));
        assert_eq!(de(true.into(), None), Some(Valor::Logico(true)));
        assert_eq!(de("oi".into(), None), Some(Valor::Texto("oi".into())));
        let cor = para_dynamic(&Valor::Cor(1, 2, 3));
        assert_eq!(de(cor.clone(), None), None);
        let declarada = Declaracao {
            nome: "a".into(),
            padrao: Valor::Cor(0, 0, 0),
            campo: Campo::Simples,
        };
        assert_eq!(de(cor, Some(&declarada)), Some(Valor::Cor(1, 2, 3)));
        assert_eq!(de(Dynamic::UNIT, None), None);
    }
}
