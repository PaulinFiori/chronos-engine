//! Os painéis encaixáveis: cada um é uma aba que se arrasta para outro lugar.
//! O arranjo é guardado em `layout.ron`, junto das preferências.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy_egui::egui;
use egui_dock::{DockState, NodeIndex, Style, TabStyle, TabViewer};
use serde::{Deserialize, Serialize};

use super::tema;
use crate::config::Preferencias;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Painel {
    Hierarquia,
    Vista,
    Inspetor,
    Projeto,
    Console,
    Script,
    Eventos,
    Controle,
    Animador,
    Traducoes,
    Desempenho,
    Versionamento,
    Rede,
    Tutorial,
    Grafo,
}

impl Painel {
    /// Os que podem ser fechados, na ordem do menu Janela. A vista fica sempre.
    pub const FECHAVEIS: [Self; 14] = [
        Self::Hierarquia,
        Self::Inspetor,
        Self::Projeto,
        Self::Console,
        Self::Script,
        Self::Eventos,
        Self::Controle,
        Self::Animador,
        Self::Traducoes,
        Self::Desempenho,
        Self::Versionamento,
        Self::Rede,
        Self::Tutorial,
        Self::Grafo,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Hierarquia => "Hierarquia",
            Self::Vista => "Cena e jogo",
            Self::Inspetor => "Inspetor",
            Self::Projeto => "Projeto",
            Self::Console => "Console",
            Self::Script => "Script",
            Self::Eventos => "Eventos",
            Self::Controle => "Controle",
            Self::Animador => "Animador",
            Self::Traducoes => "Traduções",
            Self::Desempenho => "Desempenho",
            Self::Versionamento => "Versionamento",
            Self::Rede => "Rede",
            Self::Tutorial => "Tutorial",
            Self::Grafo => "Grafo de shader",
        }
    }
}

#[derive(Resource)]
pub struct Layout {
    pub dock: DockState<Painel>,
    /// O que está no arquivo, para só gravar quando mudar.
    gravado: String,
}

/// Inspetor na coluna da direita, Projeto e Console embaixo do resto.
fn arranjo_inicial() -> DockState<Painel> {
    let mut dock = DockState::new(vec![Painel::Vista, Painel::Script]);
    let arvore = dock.main_surface_mut();
    let [resto, _] = arvore.split_right(
        NodeIndex::root(),
        0.77,
        vec![Painel::Inspetor, Painel::Eventos],
    );
    let [cima, _] = arvore.split_below(resto, 0.66, vec![Painel::Projeto, Painel::Console]);
    arvore.split_left(cima, 0.22, vec![Painel::Hierarquia]);
    dock
}

/// Um arranjo sem a vista (arquivo mexido à mão) não serve.
fn interpretar(texto: &str) -> Option<DockState<Painel>> {
    let dock: DockState<Painel> = ron::from_str(texto).ok()?;
    dock.find_tab(&Painel::Vista).is_some().then_some(dock)
}

fn arquivo() -> Option<PathBuf> {
    Some(Preferencias::caminho()?.with_file_name("layout.ron"))
}

fn traduzir(dock: &mut DockState<Painel>) {
    let menu = &mut dock.translations.tab_context_menu;
    menu.close_button = "Fechar".into();
    menu.eject_button = "Soltar em uma janela".into();
}

impl Layout {
    pub fn carregar() -> Self {
        let gravado = arquivo()
            .and_then(|c| std::fs::read_to_string(c).ok())
            .unwrap_or_default();
        let mut dock = interpretar(&gravado).unwrap_or_else(arranjo_inicial);
        traduzir(&mut dock);
        let mut layout = Self { dock, gravado };
        if !layout.gravado.is_empty() && !layout.aberto(Painel::Eventos) {
            layout.acrescentar_aba(Painel::Eventos, Painel::Inspetor);
        }
        layout
    }

    /// Põe a aba junto de `vizinha` sem tirar a que está na frente.
    fn acrescentar_aba(&mut self, painel: Painel, vizinha: Painel) {
        if let Some(onde) = self.dock.find_tab(&vizinha)
            && let Ok(folha) = self.dock.leaf_mut(onde.node_path())
        {
            folha.append_tab(painel);
            let _ = self.dock.set_active_tab(onde);
        }
    }

    pub fn restaurar(&mut self) {
        self.dock = arranjo_inicial();
        traduzir(&mut self.dock);
    }

    pub fn aberto(&self, painel: Painel) -> bool {
        self.dock.find_tab(&painel).is_some()
    }

    /// Traz o painel para a frente, reabrindo se estava fechado.
    pub fn mostrar(&mut self, painel: Painel) {
        if let Some(onde) = self.dock.find_tab(&painel) {
            // O caminho acabou de ser achado, então ativar não falha.
            let _ = self.dock.set_active_tab(onde);
            return;
        }
        // Projeto e Console voltam para perto um do outro; o Script, da vista.
        let par = match painel {
            Painel::Script | Painel::Animador | Painel::Traducoes | Painel::Grafo => {
                Some(Painel::Vista)
            }
            Painel::Eventos | Painel::Controle | Painel::Rede => Some(Painel::Inspetor),
            Painel::Projeto => Some(Painel::Console),
            Painel::Console | Painel::Desempenho | Painel::Versionamento => Some(Painel::Projeto),
            _ => None,
        };
        if let Some(onde) = par.and_then(|p| self.dock.find_tab(&p))
            && let Ok(folha) = self.dock.leaf_mut(onde.node_path())
        {
            folha.append_tab(painel);
            return;
        }
        let arvore = self.dock.main_surface_mut();
        match painel {
            Painel::Hierarquia => arvore.split_left(NodeIndex::root(), 0.18, vec![painel]),
            Painel::Inspetor => arvore.split_right(NodeIndex::root(), 0.77, vec![painel]),
            // Uma coluna própria: lê-se o passo enquanto se usa o resto.
            Painel::Tutorial => arvore.split_right(NodeIndex::root(), 0.74, vec![painel]),
            _ => arvore.split_below(NodeIndex::root(), 0.7, vec![painel]),
        };
    }

    pub fn fechar(&mut self, painel: Painel) {
        if let Some(onde) = self.dock.find_tab(&painel) {
            self.dock.remove_tab(onde);
        }
    }

    pub fn gravar_se_mudou(&mut self) -> Result<(), String> {
        let formato = ron::ser::PrettyConfig::default();
        let texto = ron::ser::to_string_pretty(&self.dock, formato).map_err(|e| e.to_string())?;
        if texto == self.gravado {
            return Ok(());
        }
        // Guarda antes: se a gravação falhar, não repete o erro a cada quadro.
        self.gravado = texto;
        let Some(caminho) = arquivo() else {
            return Ok(());
        };
        gravar(&caminho, &self.gravado)
    }
}

fn gravar(caminho: &Path, texto: &str) -> Result<(), String> {
    if let Some(pasta) = caminho.parent() {
        std::fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
    }
    std::fs::write(caminho, texto).map_err(|e| e.to_string())
}

pub fn estilo(ui: &egui::Ui) -> Style {
    let mut estilo = Style::from_egui(ui.style());
    estilo.separator.width = 6.0;
    estilo.separator.extra_interact_width = 2.0;
    estilo.separator.color_idle = tema::paleta().janela;
    estilo.separator.color_hovered = tema::paleta().borda;
    estilo.separator.color_dragged = tema::paleta().destaque;
    let p = tema::paleta();
    estilo.tab_bar.bg_fill = p.barra;
    estilo.tab_bar.height = 30.0;
    estilo.tab_bar.hline_color = p.borda;
    estilo.tab.spacing = 4.0;
    estilo.tab.tab_body.bg_fill = p.fundo;
    estilo.tab.tab_body.inner_margin = egui::Margin::same(8);
    estilo.tab.tab_body.stroke = egui::Stroke::new(1.0, p.borda);
    let canto_aba = egui::CornerRadius {
        nw: 6,
        ne: 6,
        sw: 0,
        se: 0,
    };
    for aba in [&mut estilo.tab.active, &mut estilo.tab.active_with_kb_focus] {
        aba.bg_fill = p.fundo;
        aba.outline_color = p.borda;
        aba.text_color = p.titulo;
        aba.corner_radius = canto_aba;
    }
    for aba in [
        &mut estilo.tab.focused,
        &mut estilo.tab.focused_with_kb_focus,
    ] {
        aba.bg_fill = p.fundo;
        aba.outline_color = p.destaque.gamma_multiply(0.75);
        aba.text_color = p.destaque;
        aba.corner_radius = canto_aba;
    }
    for aba in [
        &mut estilo.tab.inactive,
        &mut estilo.tab.inactive_with_kb_focus,
    ] {
        aba.bg_fill = p.barra;
        aba.outline_color = egui::Color32::TRANSPARENT;
        aba.text_color = p.fraco;
        aba.corner_radius = canto_aba;
    }
    estilo.tab.hovered.bg_fill = p.botao;
    estilo.tab.hovered.outline_color = p.borda;
    estilo.tab.hovered.text_color = p.titulo;
    estilo.tab.hovered.corner_radius = canto_aba;
    estilo.overlay.selection_color = p.destaque.gamma_multiply(0.35);
    estilo
}

/// O fundo da janela em volta da vista, que precisa continuar transparente.
pub fn em_volta(tudo: egui::Rect, vista: Option<egui::Rect>) -> egui::Shape {
    let cor = tema::paleta().janela;
    let pintar = |area| egui::Shape::rect_filled(area, 0.0, cor);
    let Some(vista) = vista else {
        return pintar(tudo);
    };
    let (mut cima, mut baixo) = (tudo, tudo);
    cima.max.y = vista.min.y;
    baixo.min.y = vista.max.y;
    let meio = egui::Rect::from_x_y_ranges(tudo.x_range(), vista.y_range());
    let (mut esquerda, mut direita) = (meio, meio);
    esquerda.max.x = vista.min.x;
    direita.min.x = vista.max.x;
    egui::Shape::Vec([cima, baixo, esquerda, direita].map(pintar).to_vec())
}

/// Liga o `egui_dock` à função que desenha o conteúdo de cada painel.
pub struct Visor<'a> {
    pub desenhar: &'a mut dyn FnMut(&mut egui::Ui, Painel),
}

impl TabViewer for Visor<'_> {
    type Tab = Painel;

    fn id(&mut self, painel: &mut Painel) -> egui::Id {
        egui::Id::new(("painel", painel.nome()))
    }

    fn title(&mut self, painel: &mut Painel) -> egui::WidgetText {
        egui::RichText::new(painel.nome())
            .font(tema::fonte_forte(12.5))
            .into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, painel: &mut Painel) {
        (self.desenhar)(ui, *painel);
    }

    fn is_closeable(&self, painel: &Painel) -> bool {
        *painel != Painel::Vista
    }

    // A vista é transparente para a câmera 3D: sem fundo, margem, rolagem
    // nem janela solta (a janela pintaria por cima).
    fn clear_background(&self, painel: &Painel) -> bool {
        *painel != Painel::Vista
    }

    fn allowed_in_windows(&self, painel: &mut Painel) -> bool {
        *painel != Painel::Vista
    }

    fn scroll_bars(&self, painel: &Painel) -> [bool; 2] {
        // Os outros cuidam da própria rolagem.
        match painel {
            Painel::Vista | Painel::Projeto | Painel::Console | Painel::Script => [false, false],
            Painel::Hierarquia => [false, true],
            // Estreito demais, o inspetor rola de lado em vez de cortar.
            Painel::Inspetor => [true, true],
            Painel::Eventos
            | Painel::Controle
            | Painel::Animador
            | Painel::Traducoes
            | Painel::Desempenho
            | Painel::Versionamento
            | Painel::Rede
            | Painel::Tutorial
            | Painel::Grafo => [false, false],
        }
    }

    fn tab_style_override(&self, painel: &Painel, geral: &TabStyle) -> Option<TabStyle> {
        (*painel == Painel::Vista).then(|| {
            let mut estilo = geral.clone();
            estilo.tab_body.inner_margin = egui::Margin::ZERO;
            estilo
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn layout() -> Layout {
        Layout {
            dock: arranjo_inicial(),
            gravado: String::new(),
        }
    }

    #[test]
    fn o_arranjo_volta_do_arquivo() {
        let mut layout = layout();
        layout.fechar(Painel::Hierarquia);
        let texto = ron::to_string(&layout.dock).unwrap();
        let lido = interpretar(&texto).unwrap();
        assert!(lido.find_tab(&Painel::Hierarquia).is_none());
        assert!(lido.find_tab(&Painel::Console).is_some());
        assert!(interpretar("lixo").is_none());
    }

    #[test]
    fn painel_fechado_reabre() {
        let mut layout = layout();
        for painel in Painel::FECHAVEIS {
            layout.fechar(painel);
            assert!(!layout.aberto(painel));
        }
        for painel in Painel::FECHAVEIS {
            layout.mostrar(painel);
            assert!(layout.aberto(painel));
        }
        assert!(layout.aberto(Painel::Vista));
    }
}
