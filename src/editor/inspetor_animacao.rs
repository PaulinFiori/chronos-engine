//! Seção "Animações" do Inspetor: ver e testar as animações, marcar eventos e
//! montar as de quadros-chave. A prévia não altera a cena.

use bevy_egui::egui;

use super::{inspetor::secao, tema};
use crate::animacao::{
    Animacao, Chave, Clipe, DoModelo, FolhaDeQuadros, Marca, Previa, Propria, quadros_de,
};

/// O nome que o painel Animador procura para se abrir.
pub const PEDIU_ANIMADOR: &str = "pediu_animador";

/// Devolve o componente como deve ficar, se algo mudou. `modelo` é `None` nos
/// objetos sem modelo, e `Some(None)` enquanto o modelo carrega.
#[allow(clippy::too_many_arguments)]
pub fn desenhar(
    ui: &mut egui::Ui,
    entidade: bevy::prelude::Entity,
    atual: Option<&Animacao>,
    modelo: Option<Option<&[DoModelo]>>,
    previa: &mut Previa,
    jogando: bool,
    e_sprite: bool,
) -> Option<Animacao> {
    let mut animacao = atual.cloned().unwrap_or_default();
    let antes = animacao.clone();
    secao(ui, "Animações", |ui| {
        let tem_modelo = modelo.is_some();
        let modelo = match modelo {
            Some(Some(modelo)) => modelo,
            Some(None) => {
                ui.weak("Carregando o modelo…");
                return;
            }
            None => &[],
        };
        gerais(ui, &mut animacao, modelo);
        if tem_modelo {
            ui.checkbox(&mut animacao.movimento_da_raiz, "Movimento da raiz")
                .on_hover_text(
                    "O quanto o osso da raiz anda na animação move o objeto, \
                     em vez de só o desenho (root motion). Só o deslocamento.",
                );
        }
        if ui
            .button("Abrir o Animador")
            .on_hover_text("Misturas, camadas por osso e transições")
            .clicked()
        {
            let id = egui::Id::new(PEDIU_ANIMADOR);
            ui.ctx().data_mut(|d| d.insert_temp(id, true));
        }
        ui.add_space(4.0);
        if previa.entidade != Some(entidade) {
            *previa = Previa {
                entidade: Some(entidade),
                // Sem escolha, nada toca: o modelo mostra a inicial.
                ..Default::default()
            };
        }
        let lista = animacao.lista(modelo);
        for clipe in &lista {
            let escolhido = previa.clipe == clipe.nome;
            let marca = if animacao.proprias.contains_key(&clipe.nome) {
                ", do editor"
            } else if animacao.quadros.contains_key(&clipe.nome) {
                ", folha"
            } else {
                ""
            };
            let quadros = quadros_de(clipe.duracao);
            let texto = format!("{}  ({quadros} quadros{marca})", clipe.nome);
            if ui.selectable_label(escolhido, texto).clicked() {
                previa.clipe = if escolhido {
                    String::new()
                } else {
                    clipe.nome.clone()
                };
                previa.quadro = 0.0;
                previa.tocando = false;
            }
        }
        ui.horizontal(|ui| {
            if (e_sprite || !animacao.quadros.is_empty())
                && ui
                    .button("+ Animação de folha")
                    .on_hover_text("Percorre quadros da folha de sprites")
                    .clicked()
            {
                let nome = animacao.nome_livre(modelo, "parado");
                animacao
                    .quadros
                    .insert(nome.clone(), FolhaDeQuadros::default());
                if animacao.inicial.is_none() {
                    animacao.inicial = Some(nome.clone());
                }
                previa.clipe = nome;
            }
            if ui
                .button("+ Animação do editor")
                .on_hover_text("Quadros-chave de posição, giro, escala e cor")
                .clicked()
            {
                let nome = animacao.nome_livre(modelo, "animação");
                let chave = |tempo: f32| Chave {
                    tempo,
                    suave: true,
                    ..Default::default()
                };
                let propria = Propria {
                    duracao: 1.0,
                    chaves: vec![chave(0.0), chave(1.0)],
                };
                animacao.proprias.insert(nome.clone(), propria);
                previa.clipe = nome;
            }
        });
        let Some(clipe) = animacao
            .lista(modelo)
            .into_iter()
            .find(|c| c.nome == previa.clipe)
        else {
            if !lista.is_empty() {
                ui.weak("Clique numa animação para ajustar e marcar eventos.");
            }
            return;
        };
        ui.separator();
        let total = quadros_de(clipe.duracao) as u32;
        let propria = animacao.proprias.contains_key(&clipe.nome);
        let de_folha = animacao.quadros.contains_key(&clipe.nome);
        if !jogando && !propria {
            ui.horizontal(|ui| {
                let botao = if previa.tocando { "Pausar" } else { "Tocar" };
                if ui.button(botao).clicked() {
                    previa.tocando = !previa.tocando;
                }
                let mut quadro = previa.quadro.round() as u32;
                let barra = egui::Slider::new(&mut quadro, 0..=total).text("quadro");
                if ui.add(barra).changed() {
                    previa.quadro = quadro as f32;
                    previa.tocando = false;
                }
            });
        }
        let mut ajustes = animacao
            .clipes
            .get(&clipe.nome)
            .cloned()
            .unwrap_or_default();
        ui.checkbox(&mut ajustes.repetir, "Repetir");
        ui.horizontal(|ui| {
            ui.label("Velocidade");
            let campo = egui::DragValue::new(&mut ajustes.velocidade);
            ui.add(campo.speed(0.01).range(0.0..=10.0));
        });
        eventos(
            ui,
            &mut ajustes.eventos,
            total,
            previa.quadro.round() as u32,
        );
        if ajustes == Clipe::default() {
            animacao.clipes.remove(&clipe.nome);
        } else {
            animacao.clipes.insert(clipe.nome.clone(), ajustes);
        }
        if propria {
            quadros_chave(ui, &mut animacao, modelo, &clipe.nome, previa);
        }
        if de_folha {
            editar_folha(ui, &mut animacao, modelo, &clipe.nome, previa);
        }
    });
    (animacao != antes).then_some(animacao)
}

/// Nome, faixa de quadros e ritmo de uma animação de folha de sprites.
fn editar_folha(
    ui: &mut egui::Ui,
    animacao: &mut Animacao,
    modelo: &[DoModelo],
    nome: &str,
    previa: &mut Previa,
) {
    ui.add_space(4.0);
    ui.label(tema::titulo("Folha de sprites"));
    let Some(mut folha) = animacao.quadros.get(nome).cloned() else {
        return;
    };
    let mut novo_nome = nome.to_string();
    let mut apagar = false;
    ui.horizontal(|ui| {
        ui.label("Nome");
        ui.add(egui::TextEdit::singleline(&mut novo_nome).desired_width(110.0));
        apagar = ui
            .small_button("✖")
            .on_hover_text("Remover a animação")
            .clicked();
    });
    ui.horizontal(|ui| {
        ui.label("Do quadro");
        ui.add(egui::DragValue::new(&mut folha.inicio).range(0..=1024));
        ui.label("ao");
        ui.add(egui::DragValue::new(&mut folha.fim).range(0..=1024));
    });
    ui.horizontal(|ui| {
        ui.label("Quadros/s");
        ui.add(
            egui::DragValue::new(&mut folha.fps)
                .speed(0.2)
                .range(0.5..=120.0),
        );
    });
    if apagar {
        animacao.quadros.remove(nome);
        animacao.clipes.remove(nome);
        previa.clipe.clear();
        return;
    }
    animacao.quadros.insert(nome.to_string(), folha);
    let novo_nome = novo_nome.trim();
    if novo_nome != nome
        && !novo_nome.is_empty()
        && !animacao.estados(modelo).iter().any(|n| n == novo_nome)
    {
        animacao.renomear(nome, novo_nome);
        previa.clipe = novo_nome.to_string();
    }
}

/// Nome, duração e chaves de uma animação do editor.
fn quadros_chave(
    ui: &mut egui::Ui,
    animacao: &mut Animacao,
    modelo: &[DoModelo],
    nome: &str,
    previa: &mut Previa,
) {
    ui.add_space(4.0);
    ui.label(tema::titulo("Quadros-chave"));
    ui.weak("Valores em relação a como o objeto começa. Dê Play para ver.");
    let Some(mut propria) = animacao.proprias.get(nome).cloned() else {
        return;
    };
    let mut novo_nome = nome.to_string();
    let mut apagar = false;
    ui.horizontal(|ui| {
        ui.label("Nome");
        ui.add(egui::TextEdit::singleline(&mut novo_nome).desired_width(110.0));
        apagar = ui
            .small_button("✖")
            .on_hover_text("Remover a animação")
            .clicked();
    });
    ui.horizontal(|ui| {
        ui.label("Duração (s)");
        let campo = egui::DragValue::new(&mut propria.duracao);
        ui.add(campo.speed(0.02).range(0.05..=600.0));
    });
    let mut remover = None;
    let duracao = propria.duracao;
    for (i, chave) in propria.chaves.iter_mut().enumerate() {
        ui.push_id(("chave", i), |ui| {
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Em (s)");
                let campo = egui::DragValue::new(&mut chave.tempo);
                ui.add(campo.speed(0.01).range(0.0..=duracao));
                ui.checkbox(&mut chave.suave, "Suave")
                    .on_hover_text("Acelera e freia até a próxima");
                if ui
                    .small_button("✖")
                    .on_hover_text("Remover a chave")
                    .clicked()
                {
                    remover = Some(i);
                }
            });
            trio(ui, "Posição", &mut chave.posicao, 0.05);
            trio(ui, "Giro", &mut chave.giro, 1.0);
            trio(ui, "Escala", &mut chave.escala, 0.02);
            ui.horizontal(|ui| {
                let mut tem = chave.cor.is_some();
                if ui.checkbox(&mut tem, "Cor").changed() {
                    chave.cor = tem.then_some((255, 255, 255));
                }
                if let Some(cor) = &mut chave.cor {
                    let mut rgb = [cor.0, cor.1, cor.2];
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        *cor = (rgb[0], rgb[1], rgb[2]);
                    }
                }
            });
        });
    }
    if let Some(i) = remover {
        propria.chaves.remove(i);
    }
    if ui.button("+ Chave").clicked() {
        let mut chave = propria.chaves.last().copied().unwrap_or_default();
        chave.tempo = (chave.tempo + 0.5).min(propria.duracao);
        propria.chaves.push(chave);
    }
    if apagar {
        animacao.proprias.remove(nome);
        animacao.clipes.remove(nome);
        previa.clipe.clear();
        return;
    }
    animacao.proprias.insert(nome.to_string(), propria);
    let novo_nome = novo_nome.trim();
    if novo_nome != nome
        && !novo_nome.is_empty()
        && !animacao.estados(modelo).iter().any(|n| n == novo_nome)
    {
        animacao.renomear(nome, novo_nome);
        previa.clipe = novo_nome.to_string();
    }
}

fn trio(ui: &mut egui::Ui, rotulo: &str, v: &mut (f32, f32, f32), passo: f64) {
    ui.horizontal(|ui| {
        ui.add_sized([52.0, 18.0], egui::Label::new(rotulo));
        for valor in [&mut v.0, &mut v.1, &mut v.2] {
            ui.add(egui::DragValue::new(valor).speed(passo));
        }
    });
}

/// O que vale para o objeto todo; também usado com vários selecionados.
pub fn gerais(ui: &mut egui::Ui, animacao: &mut Animacao, modelo: &[DoModelo]) {
    let estados = animacao.estados(modelo);
    ui.horizontal(|ui| {
        ui.label("Inicial");
        egui::ComboBox::from_id_salt("animacao_inicial")
            .selected_text(animacao.inicial.as_deref().unwrap_or("Nenhuma"))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut animacao.inicial, None, "Nenhuma");
                for nome in &estados {
                    let valor = Some(nome.clone());
                    ui.selectable_value(&mut animacao.inicial, valor, nome);
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label("Transição (s)");
        let campo = egui::DragValue::new(&mut animacao.transicao);
        ui.add(campo.speed(0.01).range(0.0..=5.0));
    });
    ui.checkbox(&mut animacao.tempo_real, "Seguir o tempo real")
        .on_hover_text("A câmera lenta não desacelera este objeto");
}

fn eventos(ui: &mut egui::Ui, marcas: &mut Vec<Marca>, total: u32, quadro_atual: u32) {
    ui.add_space(4.0);
    ui.label(tema::titulo("Eventos"));
    let mut remover = None;
    for (i, marca) in marcas.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut marca.nome).desired_width(100.0));
                let campo = egui::DragValue::new(&mut marca.quadro);
                ui.add(campo.range(0..=total)).on_hover_text("Quadro");
                let mut janela = marca.ate.is_some();
                if ui
                    .checkbox(&mut janela, "até")
                    .on_hover_text("Uma janela: avisa ao abrir e ao fechar (nome:fim)")
                    .changed()
                {
                    marca.ate = janela.then(|| (marca.quadro + 8).min(total));
                }
                if let Some(ate) = &mut marca.ate {
                    ui.add(egui::DragValue::new(ate).range(marca.quadro + 1..=total.max(1)));
                }
                if ui.small_button("✖").on_hover_text("Remover").clicked() {
                    remover = Some(i);
                }
            });
        });
    }
    if let Some(i) = remover {
        marcas.remove(i);
    }
    if ui
        .button(format!("+ Evento no quadro {quadro_atual}"))
        .clicked()
    {
        marcas.push(Marca {
            nome: "evento".into(),
            quadro: quadro_atual.min(total),
            ate: None,
        });
    }
}
