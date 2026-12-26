//! A barra de menus do topo, como na Unity. Os itens ainda não fazem nada:
//! o clique só devolve o nome, para o Console avisar.

use bevy_egui::egui;

use super::tema;

enum Entrada {
    /// Nome e atalho (vazio quando não há um que já funcione).
    Item(&'static str, &'static str),
    Submenu(&'static str, &'static [Entrada]),
    Separador,
}

use Entrada::{Item, Separador, Submenu};

const MENUS: &[(&str, &[Entrada])] = &[
    (
        "Arquivo",
        &[
            Item("Nova cena", ""),
            Item("Abrir cena...", ""),
            Separador,
            Item("Salvar", "Ctrl+S"),
            Item("Salvar como...", ""),
            Separador,
            Item("Configurações de build...", ""),
            Item("Sair", ""),
        ],
    ),
    (
        "Editar",
        &[
            Item("Desfazer", "Ctrl+Z"),
            Item("Refazer", "Ctrl+Y"),
            Separador,
            Item("Recortar", ""),
            Item("Copiar", ""),
            Item("Colar", ""),
            Item("Duplicar", "Ctrl+D"),
            Item("Excluir", "Del"),
            Separador,
            Item("Play", "Ctrl+P"),
            Item("Preferências...", ""),
            Item("Configurações do projeto...", ""),
        ],
    ),
    (
        "Assets",
        &[
            Submenu(
                "Criar",
                &[
                    Item("Pasta", ""),
                    Item("Cena", ""),
                    Item("Material", ""),
                    Item("Script", ""),
                ],
            ),
            Item("Importar arquivo...", ""),
            Item("Atualizar", ""),
        ],
    ),
    (
        "Objeto",
        &[
            Item("Criar vazio", ""),
            Submenu(
                "Objeto 3D",
                &[
                    Item("Caixa", ""),
                    Item("Esfera", ""),
                    Item("Capsula", ""),
                    Item("Plano", ""),
                ],
            ),
            Submenu(
                "Luz",
                &[
                    Item("Direcional", ""),
                    Item("Pontual", ""),
                    Item("Holofote", ""),
                ],
            ),
            Item("Camera", ""),
        ],
    ),
    (
        "Componente",
        &[
            Submenu(
                "Física",
                &[
                    Item("Rigidbody", ""),
                    Item("Character Controller", ""),
                    Item("Box Collider", ""),
                    Item("Sphere Collider", ""),
                ],
            ),
            Submenu("Áudio", &[Item("Fonte de áudio", "")]),
            Item("Script", ""),
        ],
    ),
    (
        "Janela",
        &[
            Submenu(
                "Painéis",
                &[
                    Item("Hierarquia", ""),
                    Item("Inspetor", ""),
                    Item("Projeto", ""),
                    Item("Console", ""),
                ],
            ),
            Item("Restaurar layout", ""),
        ],
    ),
    (
        "Ajuda",
        &[
            Item("Documentação", ""),
            Item("API dos scripts", ""),
            Separador,
            Item("Sobre a Chronos Engine", ""),
        ],
    ),
];

pub fn moldura() -> egui::Frame {
    egui::Frame::new()
        .fill(tema::JANELA)
        .inner_margin(egui::Margin::symmetric(8, 2))
}

/// Devolve o nome do item clicado.
pub fn desenhar(ui: &mut egui::Ui) -> Option<&'static str> {
    let mut clicado = None;
    egui::MenuBar::new().ui(ui, |ui| {
        for (nome, entradas) in MENUS {
            ui.menu_button(*nome, |ui| listar(ui, entradas, &mut clicado));
        }
    });
    clicado
}

fn listar(ui: &mut egui::Ui, entradas: &[Entrada], clicado: &mut Option<&'static str>) {
    ui.set_min_width(190.0);
    for entrada in entradas {
        match *entrada {
            Item(nome, atalho) => {
                let botao = egui::Button::new(nome).shortcut_text(atalho);
                if ui.add(botao).clicked() {
                    *clicado = Some(nome);
                    ui.close();
                }
            }
            Submenu(nome, filhos) => {
                ui.menu_button(nome, |ui| listar(ui, filhos, clicado));
            }
            Separador => {
                ui.separator();
            }
        }
    }
}
