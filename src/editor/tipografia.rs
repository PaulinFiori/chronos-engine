//! Escolha de fonte (família e variante) com prévia, no Inspetor, nas
//! Configurações do projeto e no painel Projeto. As fontes mostradas entram no
//! egui com um nome próprio: a do editor não muda.

use bevy_egui::egui;

use crate::{
    fontes::{self, EMBUTIDA, Info},
    projeto::{Item, Projeto},
};

const AMOSTRA: &str = "Ação, coração e pião: ÁÉÍÓÚ çãõ 0123456789";
const DA_ENGINE: &str = "Noto Sans (da engine)";

struct Arquivo {
    referencia: String,
    info: Result<Info, String>,
}

fn arquivos(projeto: &Projeto) -> Vec<Arquivo> {
    projeto
        .todos(Item::Fonte)
        .into_iter()
        .map(|referencia| Arquivo {
            info: fontes::info(&projeto.raiz.join(&referencia)),
            referencia,
        })
        .collect()
}

/// A variante com cara de texto comum: em pé e com peso perto de 400.
fn a_comum<'a>(familia: &str, todos: &'a [Arquivo]) -> Option<&'a str> {
    todos
        .iter()
        .filter_map(|a| Some((a, a.info.as_ref().ok()?)))
        .filter(|(_, i)| i.familia == familia)
        .min_by_key(|(_, i)| (i.italico, i.peso.abs_diff(400)))
        .map(|(a, _)| a.referencia.as_str())
}

/// Mostra os seletores e a prévia; devolve se `atual` mudou. `vazia` é o nome
/// da escolha de não ter fonte própria.
pub fn escolher(
    ui: &mut egui::Ui,
    id: &str,
    projeto: &Projeto,
    atual: &mut String,
    vazia: &str,
) -> bool {
    let antes = atual.clone();
    let todos = arquivos(projeto);
    let escolhida = todos.iter().find(|a| a.referencia == *atual);
    let info = escolhida.and_then(|a| a.info.as_ref().ok());
    let texto = match (atual.as_str(), info) {
        ("", _) => vazia.to_string(),
        (EMBUTIDA, _) => DA_ENGINE.to_string(),
        (_, Some(i)) => i.familia.clone(),
        (referencia, None) => referencia.to_string(),
    };
    let mut familias: Vec<&str> = todos
        .iter()
        .filter_map(|a| Some(a.info.as_ref().ok()?.familia.as_str()))
        .collect();
    familias.sort_unstable();
    familias.dedup();
    ui.horizontal(|ui| {
        ui.label("Fonte");
        egui::ComboBox::from_id_salt(id)
            .width(ui.available_width() - 8.0)
            .selected_text(texto)
            .show_ui(ui, |ui| {
                for (nome, valor) in [(vazia, ""), (DA_ENGINE, EMBUTIDA)] {
                    // Sem fonte no projeto, as duas são a mesma coisa.
                    if nome != DA_ENGINE || vazia != DA_ENGINE {
                        ui.selectable_value(atual, valor.to_string(), nome);
                    }
                }
                for familia in &familias {
                    let marcada = info.is_some_and(|i| i.familia == *familia);
                    if ui.selectable_label(marcada, *familia).clicked()
                        && !marcada
                        && let Some(referencia) = a_comum(familia, &todos)
                    {
                        *atual = referencia.to_string();
                    }
                }
            });
    });
    if let Some(info) = info {
        let mut variantes: Vec<(&Arquivo, &Info)> = todos
            .iter()
            .filter_map(|a| Some((a, a.info.as_ref().ok()?)))
            .filter(|(_, i)| i.familia == info.familia)
            .collect();
        if variantes.len() > 1 {
            variantes.sort_by_key(|(a, i)| (i.peso, i.italico, a.referencia.clone()));
            ui.horizontal(|ui| {
                ui.label("Variante");
                egui::ComboBox::from_id_salt((id, "variante"))
                    .width(ui.available_width() - 8.0)
                    .selected_text(&info.variante)
                    .show_ui(ui, |ui| {
                        for (arquivo, i) in variantes {
                            ui.selectable_value(atual, arquivo.referencia.clone(), &i.variante)
                                .on_hover_text(&arquivo.referencia);
                        }
                    });
            });
        }
    }
    if !atual.is_empty() && atual != EMBUTIDA {
        if let Err(erro) = fontes::conferir_referencia(&projeto.raiz, atual) {
            ui.colored_label(
                super::tema::paleta().erro,
                format!("{erro}. O jogo usa a fonte reserva."),
            );
        }
        previa(ui, projeto, atual, 18.0);
    }
    *atual != antes
}

/// Uma amostra escrita com o arquivo de fonte.
pub fn previa(ui: &mut egui::Ui, projeto: &Projeto, referencia: &str, tamanho: f32) {
    let Ok(caminho) = fontes::caminho_de(&projeto.raiz, referencia) else {
        return;
    };
    // Só entra no egui o que passou na conferência: um arquivo ruim o derruba.
    if fontes::info(&caminho).is_err() {
        return;
    }
    let mudado = std::fs::metadata(&caminho).and_then(|m| m.modified()).ok();
    let nome = format!("previa:{}:{mudado:?}", caminho.display());
    let familia = egui::FontFamily::Name(nome.as_str().into());
    if ui
        .ctx()
        .fonts(|f| f.definitions().families.contains_key(&familia))
    {
        // Quebra no que se vê: num painel estreito o conteúdo passa da borda.
        let visivel = ui.clip_rect().right() - ui.cursor().left() - 10.0;
        let largura = visivel.min(ui.available_width()).max(80.0);
        ui.allocate_ui(egui::vec2(largura, 0.0), |ui| {
            ui.set_max_width(largura);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(AMOSTRA).font(egui::FontId::new(tamanho, familia)),
                )
                .wrap(),
            );
        });
        return;
    }
    let Ok(bytes) = std::fs::read(&caminho) else {
        return;
    };
    if fontes::examinar(&bytes).is_err() {
        return;
    }
    for (nome_da_fonte, dados, prioridade) in [
        (
            nome.clone(),
            egui::FontData::from_owned(bytes),
            egui::epaint::text::FontPriority::Highest,
        ),
        (
            format!("{nome}:reserva"),
            egui::FontData::from_static(fontes::BYTES_EMBUTIDA),
            egui::epaint::text::FontPriority::Lowest,
        ),
    ] {
        ui.ctx().add_font(egui::epaint::text::FontInsert::new(
            &nome_da_fonte,
            dados,
            vec![egui::epaint::text::InsertFontFamily {
                family: familia.clone(),
                priority: prioridade,
            }],
        ));
    }
    // A fonte nova só vale no quadro seguinte.
    ui.ctx().request_repaint();
}
