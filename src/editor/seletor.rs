//! Campo de caminho com o seletor de arquivos do sistema. Usado pelo editor e
//! pelo Hub.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use bevy_egui::egui;

/// O que um botão do campo escolhe.
#[derive(Clone, Copy)]
pub enum Alvo {
    Pasta,
    /// Um arquivo; sem extensões, qualquer um.
    Arquivo(&'static [&'static str]),
}

/// O seletor aberto de um campo. Fica na memória do egui.
#[derive(Clone)]
struct Pedido {
    escolha: Arc<OnceLock<Option<PathBuf>>>,
    /// Último quadro em que o campo foi desenhado.
    visto: u64,
}

/// Campo de texto seguido de um botão por alvo. `casa` expande o `~/` para o
/// seletor começar onde o texto aponta. `marcado` é verdadeiro no quadro em que
/// a pessoa escolhe pelo seletor.
pub fn campo(
    ui: &mut egui::Ui,
    texto: &mut String,
    dica: &str,
    alvos: &[(&str, Alvo)],
    casa: Option<PathBuf>,
) -> (egui::Response, bool) {
    ui.horizontal(|ui| {
        let id = ui.id().with(("seletor", dica));
        let quadro = ui.ctx().cumulative_pass_nr();
        let mut pedido = ui.data(|d| d.get_temp::<Pedido>(id));
        // Janela fechada com o seletor aberto: a escolha não vale mais.
        if pedido.as_ref().is_some_and(|p| quadro > p.visto + 1) {
            pedido = None;
        }
        let mut escolhido = false;
        if let Some(escolha) = pedido.as_ref().and_then(|p| p.escolha.get()) {
            if let Some(caminho) = escolha {
                *texto = caminho.to_string_lossy().into_owned();
                escolhido = true;
            }
            pedido = None;
        }

        // Os botões vêm primeiro, da direita, e o campo ocupa o que sobrar.
        let campo = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (rotulo, alvo) in alvos.iter().rev() {
                let botao = egui::Button::new(*rotulo)
                    .min_size(egui::vec2(0.0, 26.0))
                    .corner_radius(5);
                if ui.add_enabled(pedido.is_none(), botao).clicked() {
                    pedido = Some(Pedido {
                        escolha: abrir(*alvo, inicio(texto, casa.as_deref())),
                        visto: quadro,
                    });
                }
            }
            ui.add_sized(
                [ui.available_width(), 26.0],
                egui::TextEdit::singleline(texto)
                    .hint_text(dica)
                    .margin(egui::Margin::symmetric(8, 4)),
            )
        });

        match pedido {
            Some(mut p) => {
                p.visto = quadro;
                ui.data_mut(|d| d.insert_temp(id, p));
                // Continua desenhando até a resposta chegar.
                ui.ctx().request_repaint();
            }
            None => ui.data_mut(|d| d.remove::<Pedido>(id)),
        }
        (campo.inner, escolhido)
    })
    .inner
}

/// A pasta do texto, ou a mais próxima acima dela que exista.
fn inicio(texto: &str, casa: Option<&Path>) -> Option<PathBuf> {
    let texto = texto.trim();
    let caminho = match (texto.strip_prefix('~'), casa) {
        (Some(resto), Some(casa)) => casa.join(resto.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(texto),
    };
    caminho
        .ancestors()
        .find(|p| p.is_absolute() && p.is_dir())
        .map(Path::to_path_buf)
        .or_else(|| casa.map(Path::to_path_buf))
}

/// Abre o seletor sem travar a janela.
fn abrir(alvo: Alvo, inicio: Option<PathBuf>) -> Arc<OnceLock<Option<PathBuf>>> {
    let mut seletor = rfd::AsyncFileDialog::new();
    if let Some(pasta) = inicio {
        seletor = seletor.set_directory(pasta);
    }
    // Criado aqui, na thread principal, e esperado em outra.
    let futuro: std::pin::Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>> = match alvo
    {
        Alvo::Pasta => Box::pin(seletor.pick_folder()),
        Alvo::Arquivo(extensoes) => {
            if !extensoes.is_empty() {
                seletor = seletor.add_filter("Arquivos aceitos", extensoes);
            }
            Box::pin(seletor.pick_file())
        }
    };
    let escolha = Arc::new(OnceLock::new());
    let resposta = escolha.clone();
    std::thread::spawn(move || {
        let caminho = bevy::tasks::block_on(futuro).map(|a| a.path().to_path_buf());
        let _ = resposta.set(caminho);
    });
    escolha
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn comeca_na_pasta_existente_mais_proxima() {
        let casa = std::env::temp_dir();
        assert_eq!(inicio("~/nao/existe", Some(&casa)), Some(casa.clone()));
        assert_eq!(inicio("", Some(&casa)), Some(casa.clone()));
        assert_eq!(inicio("", None), None);
    }
}
