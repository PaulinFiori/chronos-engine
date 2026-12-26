//! Variáveis dos scripts e grupos, no Inspetor.

use bevy::prelude::*;
use bevy_egui::egui;

use super::inspetor::secao;
use crate::{
    logica::{Logica, Valor},
    projeto::{Item, Projeto},
    scripts::{Campo, Declaracao, declaracoes},
};

pub fn desenhar(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    entidade: Entity,
    atual: Option<&Logica>,
    scripts: &[String],
    projeto: &Projeto,
    nomes: &[String],
) {
    let mut logica = atual.cloned().unwrap_or_default();
    let declaradas: Vec<Declaracao> = scripts
        .iter()
        .filter_map(|a| std::fs::read_to_string(projeto.raiz.join(a)).ok())
        .flat_map(|codigo| declaracoes(&codigo))
        .collect();
    if !declaradas.is_empty() {
        secao(ui, "Variáveis", |ui| {
            for declarada in &declaradas {
                variavel(ui, &mut logica, declarada, projeto, nomes);
            }
        });
    }
    secao(ui, "Grupos", |ui| grupos(ui, entidade, &mut logica.grupos));
    if logica != atual.cloned().unwrap_or_default() {
        if logica.vazia() {
            commands.entity(entidade).remove::<Logica>();
        } else {
            commands.entity(entidade).insert(logica);
        }
    }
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
