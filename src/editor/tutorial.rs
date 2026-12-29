//! Ajuda > Tutorial: o `docs/tutorial.md`, um capítulo por vez, num painel que
//! fica ao lado enquanto se segue os passos.

use bevy_egui::egui;

use super::{ajuda::desenhar_markdown, tema};

const TEXTO: &str = include_str!("../../docs/tutorial.md");

/// Título e texto de cada capítulo (`## `); o que vem antes é a introdução.
fn capitulos() -> Vec<(&'static str, &'static str)> {
    let mut partes = TEXTO.split("\n## ");
    let abertura = partes.next().unwrap_or_default();
    let abertura = abertura.split_once('\n').map_or("", |p| p.1);
    std::iter::once(("Antes de começar", abertura))
        .chain(partes.map(|parte| {
            let (titulo, corpo) = parte.split_once('\n').unwrap_or((parte, ""));
            (titulo.trim(), corpo)
        }))
        .collect()
}

pub fn desenhar(ui: &mut egui::Ui) {
    let capitulos = capitulos();
    let id = egui::Id::new("capitulo_do_tutorial");
    let guardado: usize = ui.data(|d| d.get_temp(id)).unwrap_or(0);
    let mut atual = guardado.min(capitulos.len() - 1);
    ui.horizontal(|ui| {
        let anterior = ui.add_enabled(atual > 0, egui::Button::new("Anterior"));
        if anterior.clicked() {
            atual -= 1;
        }
        let ha_proximo = atual + 1 < capitulos.len();
        if ui
            .add_enabled(ha_proximo, egui::Button::new("Próximo"))
            .clicked()
        {
            atual += 1;
        }
    });
    egui::ComboBox::from_id_salt("capitulos_do_tutorial")
        .width(ui.available_width())
        .selected_text(capitulos[atual].0)
        .show_ui(ui, |ui| {
            for (i, (titulo, _)) in capitulos.iter().enumerate() {
                ui.selectable_value(&mut atual, i, *titulo);
            }
        });
    ui.data_mut(|d| d.insert_temp(id, atual));
    ui.separator();
    // Cada capítulo tem a própria rolagem, começando do alto.
    egui::ScrollArea::vertical()
        .id_salt(("tutorial", atual))
        .auto_shrink(false)
        .show(ui, |ui| {
            let (titulo, corpo) = capitulos[atual];
            ui.label(tema::titulo(titulo));
            ui.add_space(4.0);
            desenhar_markdown(ui, corpo, "");
        });
}

#[cfg(test)]
mod testes {
    use std::{fs, path::Path};

    use super::*;

    fn fontes(pasta: &Path, texto: &mut String) {
        for item in fs::read_dir(pasta).unwrap().flatten() {
            let caminho = item.path();
            if caminho.is_dir() {
                fontes(&caminho, texto);
            } else if caminho.extension().is_some_and(|e| e == "rs")
                // O próprio tutorial não vale como prova.
                && !caminho.ends_with("tutorial.rs")
            {
                *texto += &fs::read_to_string(caminho).unwrap();
            }
        }
    }

    /// Todo nome em negrito do tutorial tem de existir na interface: se um menu
    /// ou botão mudar de nome, o texto é cobrado aqui.
    #[test]
    fn o_que_esta_em_negrito_existe_no_editor() {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut codigo = String::new();
        for pasta in ["src", "hub/src"] {
            fontes(&raiz.join(pasta), &mut codigo);
        }
        let mut cobrados = 0;
        let corrido = TEXTO.split_whitespace().collect::<Vec<_>>().join(" ");
        for (i, trecho) in corrido.split("**").enumerate() {
            // Os ímpares estão entre um par de asteriscos.
            if i % 2 == 0 || matches!(trecho, "Confira" | "Confira:" | "A" | "B") {
                continue;
            }
            for nome in trecho.split(" » ") {
                cobrados += 1;
                assert!(
                    codigo.contains(&format!("\"{nome}\"")),
                    "o tutorial cita \"{nome}\", que não está na interface"
                );
            }
        }
        assert!(cobrados > 30, "{cobrados}");
        assert!(capitulos().len() > 10);
    }
}
