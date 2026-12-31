//! A barra de menus do topo, como na Unity. Aqui só se desenha; quem executa
//! o `Pedido` é o editor. O que ainda não existe na engine fica desativado.

use bevy_egui::egui;

use super::{
    hierarquia, inspetor_fisica, inspetor_particulas,
    paineis::{Layout, Painel},
    tema::{self, Tema},
};
use crate::{
    cena::Tipo,
    fisica::Fisica,
    particulas::Particulas,
    projeto::{Item, Projeto},
};

pub enum Pedido {
    NovoProjeto,
    NovaCena,
    AbrirCena,
    Salvar,
    SalvarComo,
    Sair,
    MinimizarJanela,
    AlternarTelaCheia,
    ArrastarJanela,
    Desfazer,
    Refazer,
    Recortar,
    Copiar,
    Colar,
    Duplicar,
    Excluir,
    Jogar,
    Criar(Item),
    Importar,
    Atualizar,
    NovoObjeto(&'static str, Tipo),
    Fisica(Fisica),
    Script(String),
    MostrarProjeto,
    MostrarConsole,
    RestaurarLayout,
    Tutorial,
    Documentacao,
    ApiDosScripts,
    Sobre,
    Mcp,
    Preferencias,
    Tema(Tema),
    Configuracoes,
    Build,
    FonteDeAudio,
    Particulas(Particulas),
    ColisoresNoPlay(bool),
    AreaNavegavel(bool),
    ExecutarExtensao(String, String),
    NovaExtensao,
    RecarregarExtensoes,
}

/// O que decide quais itens estão ligados.
pub struct Contexto<'a> {
    pub editando: bool,
    pub pode_salvar: bool,
    pub desfazer: bool,
    pub refazer: bool,
    pub colar: bool,
    pub colisores_no_play: bool,
    pub area_navegavel: bool,
    /// Há um build compilando.
    pub construindo: bool,
    /// Há objetos selecionados.
    pub selecionado: bool,
    /// Há algum que se copia e exclui (a câmera não).
    pub objeto: bool,
    /// Todos já têm Fonte de áudio.
    pub tem_audio: bool,
    /// Todos já têm partículas.
    pub tem_particulas: bool,
    /// Tipo e física, quando a seleção inteira tem os mesmos.
    pub fisica: Option<(Tipo, Fisica)>,
    pub projeto: &'a Projeto,
    /// O servidor MCP está ligado.
    pub mcp_ativo: bool,
    /// E pode alterar o projeto.
    pub mcp_altera: bool,
    /// Projeto configurado em modo 2D.
    pub modo_2d: bool,
    /// Janela está em tela cheia.
    pub tela_cheia: bool,
    /// Extensões carregadas de `assets/extensoes/*.rhai`.
    pub extensoes: &'a [super::extensoes::Extensao],
}

pub fn moldura() -> egui::Frame {
    egui::Frame::new()
        .fill(tema::paleta().janela)
        .inner_margin(egui::Margin::symmetric(8, 2))
}

fn item(
    ui: &mut egui::Ui,
    ligado: bool,
    nome: &str,
    atalho: &str,
    pedido: Pedido,
    saida: &mut Option<Pedido>,
) {
    let botao = egui::Button::new(nome).shortcut_text(atalho);
    if ui.add_enabled(ligado, botao).clicked() {
        *saida = Some(pedido);
        ui.close();
    }
}

fn indisponivel(ui: &mut egui::Ui, nome: &str, motivo: &str) {
    ui.add_enabled(false, egui::Button::new(nome))
        .on_disabled_hover_text(motivo);
}

pub fn desenhar(ui: &mut egui::Ui, c: &Contexto, layout: &mut Layout) -> Option<Pedido> {
    let mut saida = None;
    let s = &mut saida;
    let editando = c.editando;
    let objeto = editando && c.objeto;
    let menu = |ui: &mut egui::Ui, nome: &str, conteudo: &mut dyn FnMut(&mut egui::Ui)| {
        ui.menu_button(nome, |ui| {
            ui.set_min_width(210.0);
            conteudo(ui);
        });
    };
    egui::MenuBar::new().ui(ui, |ui| {
        menu(ui, "Arquivo", &mut |ui| {
            item(ui, editando, "Novo projeto...", "", Pedido::NovoProjeto, s);
            ui.separator();
            item(ui, editando, "Nova cena...", "", Pedido::NovaCena, s);
            item(ui, editando, "Abrir cena...", "", Pedido::AbrirCena, s);
            ui.separator();
            let salvar = editando && c.pode_salvar;
            item(ui, salvar, "Salvar", "Ctrl+S", Pedido::Salvar, s);
            item(ui, editando, "Salvar como...", "", Pedido::SalvarComo, s);
            ui.separator();
            let build = editando && !c.construindo;
            item(ui, build, "Build do jogo...", "", Pedido::Build, s);
            item(ui, editando, "Sair", "", Pedido::Sair, s);
        });
        menu(ui, "Editar", &mut |ui| {
            item(ui, c.desfazer, "Desfazer", "Ctrl+Z", Pedido::Desfazer, s);
            item(ui, c.refazer, "Refazer", "Ctrl+Y", Pedido::Refazer, s);
            ui.separator();
            item(ui, objeto, "Recortar", "Ctrl+X", Pedido::Recortar, s);
            item(ui, objeto, "Copiar", "Ctrl+C", Pedido::Copiar, s);
            let colar = editando && c.colar;
            item(ui, colar, "Colar", "Ctrl+V", Pedido::Colar, s);
            item(ui, objeto, "Duplicar", "Ctrl+D", Pedido::Duplicar, s);
            item(ui, objeto, "Excluir", "Del", Pedido::Excluir, s);
            ui.separator();
            let play = if editando { "Play" } else { "Parar" };
            item(ui, true, play, "Ctrl+P", Pedido::Jogar, s);
            item(ui, editando, "Preferências...", "", Pedido::Preferencias, s);
            let configurar = "Configurações do projeto...";
            item(ui, editando, configurar, "", Pedido::Configuracoes, s);
            item(ui, true, "Acesso para IAs (MCP)...", "", Pedido::Mcp, s);
        });
        menu(ui, "Assets", &mut |ui| {
            ui.add_enabled_ui(editando, |ui| {
                ui.menu_button("Criar", |ui| {
                    for tipo in [
                        Item::Pasta,
                        Item::Cena,
                        Item::Material,
                        Item::Script,
                        Item::Shader,
                        Item::Grafo,
                    ] {
                        item(ui, true, tipo.nome(), "", Pedido::Criar(tipo), s);
                    }
                });
            });
            item(ui, editando, "Importar arquivo...", "", Pedido::Importar, s);
            item(ui, editando, "Atualizar", "", Pedido::Atualizar, s);
        });
        menu(ui, "Objeto", &mut |ui| {
            ui.add_enabled_ui(editando, |ui| {
                if let Some((nome, tipo)) = hierarquia::menu_criar(ui, c.modo_2d) {
                    *s = Some(Pedido::NovoObjeto(nome, tipo));
                }
                ui.separator();
                indisponivel(ui, "Câmera", "A cena tem exatamente uma câmera");
            });
        });
        menu(ui, "Componente", &mut |ui| {
            if !editando || !c.selecionado {
                ui.weak("Selecione um objeto.");
                return;
            }
            match &c.fisica {
                Some((tipo, fisica)) => {
                    ui.menu_button("Física", |ui| {
                        let mut nova = fisica.clone();
                        inspetor_fisica::menu(ui, &mut nova, tipo, c.modo_2d);
                        if nova != *fisica {
                            *s = Some(Pedido::Fisica(nova));
                        }
                    });
                }
                None => indisponivel(ui, "Física", "Os selecionados têm físicas diferentes"),
            }
            ui.menu_button("Script", |ui| {
                let scripts = c.projeto.todos(Item::Script);
                if scripts.is_empty() {
                    ui.weak("Crie um script em Assets > Criar.");
                }
                for arquivo in scripts {
                    let pedido = Pedido::Script(arquivo.clone());
                    item(ui, true, &arquivo, "", pedido, s);
                }
            });
            ui.menu_button("Áudio", |ui| {
                let livre = !c.tem_audio;
                item(ui, livre, "Fonte de áudio", "", Pedido::FonteDeAudio, s);
            });
            if let Some(nova) = inspetor_particulas::menu(ui, !c.tem_particulas) {
                *s = Some(Pedido::Particulas(nova));
            }
        });
        menu(ui, "Janela", &mut |ui| {
            for painel in Painel::FECHAVEIS {
                let mut aberto = layout.aberto(painel);
                if ui.checkbox(&mut aberto, painel.nome()).changed() {
                    if aberto {
                        layout.mostrar(painel);
                    } else {
                        layout.fechar(painel);
                    }
                }
            }
            ui.separator();
            let mut area = c.area_navegavel;
            if ui.checkbox(&mut area, "Área navegável").changed() {
                *s = Some(Pedido::AreaNavegavel(area));
            }
            let mut colisores = c.colisores_no_play;
            if ui.checkbox(&mut colisores, "Colisores no Play").changed() {
                *s = Some(Pedido::ColisoresNoPlay(colisores));
            }
            item(ui, true, "Ir para Projeto", "", Pedido::MostrarProjeto, s);
            item(ui, true, "Ir para Console", "", Pedido::MostrarConsole, s);
            item(ui, true, "Restaurar layout", "", Pedido::RestaurarLayout, s);
            ui.separator();
            for (valor, nome) in Tema::OPCOES {
                if ui
                    .radio(
                        tema::atual() == valor,
                        format!("Tema {}", nome.to_lowercase()),
                    )
                    .clicked()
                {
                    *s = Some(Pedido::Tema(valor));
                    ui.close();
                }
            }
        });
        menu(ui, "Extensões", &mut |ui| {
            if c.extensoes.is_empty() {
                ui.weak("Nenhuma extensão em assets/extensoes/.");
            }
            for ext in c.extensoes {
                if let Some(erro) = &ext.erro {
                    indisponivel(ui, &format!("{} (erro)", ext.nome), erro);
                    continue;
                }
                if ext.acoes.is_empty() {
                    indisponivel(ui, &ext.nome, "Sem ações em extensao()");
                    continue;
                }
                ui.menu_button(&ext.nome, |ui| {
                    if !ext.descricao.is_empty() {
                        ui.weak(&ext.descricao);
                        ui.separator();
                    }
                    for acao in &ext.acoes {
                        item(
                            ui,
                            editando,
                            &acao.titulo,
                            "",
                            Pedido::ExecutarExtensao(ext.arquivo.clone(), acao.id.clone()),
                            s,
                        );
                    }
                });
            }
            ui.separator();
            item(
                ui,
                editando,
                "+ Nova extensão (exemplo)",
                "",
                Pedido::NovaExtensao,
                s,
            );
            item(
                ui,
                true,
                "Recarregar extensões",
                "",
                Pedido::RecarregarExtensoes,
                s,
            );
        });
        menu(ui, "Ajuda", &mut |ui| {
            item(ui, true, "Tutorial", "", Pedido::Tutorial, s);
            item(ui, true, "Documentação", "", Pedido::Documentacao, s);
            item(ui, true, "API dos scripts", "", Pedido::ApiDosScripts, s);
            ui.separator();
            item(ui, true, "Sobre a Chronos Engine", "", Pedido::Sobre, s);
        });
        // Controles da janela, selo MCP e área de arrasto ocupando o restante da barra.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(acao) = tema::controles_da_janela(ui, c.tela_cheia) {
                *s = Some(match acao {
                    tema::AcaoDaJanela::Minimizar => Pedido::MinimizarJanela,
                    tema::AcaoDaJanela::AlternarTelaCheia => Pedido::AlternarTelaCheia,
                    tema::AcaoDaJanela::Fechar => Pedido::Sair,
                    tema::AcaoDaJanela::Arrastar => Pedido::ArrastarJanela,
                });
            }
            if c.mcp_ativo {
                ui.add_space(6.0);
                let cores = tema::paleta();
                let (nome, fundo, dica) = if c.mcp_altera {
                    let dica = "Uma IA pode ler e alterar o projeto. Clique para ver.";
                    ("MCP: edição", cores.erro, dica)
                } else {
                    let dica = "Uma IA pode ler o projeto. Clique para ver.";
                    ("MCP: leitura", cores.destaque, dica)
                };
                let texto = egui::RichText::new(nome)
                    .strong()
                    .color(cores.texto_no_destaque);
                let aviso = egui::Button::new(texto).fill(fundo).corner_radius(10);
                if ui.add(aviso).on_hover_text(dica).clicked() {
                    *s = Some(Pedido::Mcp);
                }
            }
            let largura_livre = ui.available_width();
            if let Some(acao) = tema::area_de_arrasto_da_janela(ui, largura_livre, 22.0) {
                *s = Some(match acao {
                    tema::AcaoDaJanela::AlternarTelaCheia => Pedido::AlternarTelaCheia,
                    tema::AcaoDaJanela::Arrastar => Pedido::ArrastarJanela,
                    tema::AcaoDaJanela::Minimizar => Pedido::MinimizarJanela,
                    tema::AcaoDaJanela::Fechar => Pedido::Sair,
                });
            }
        });
    });
    saida
}
