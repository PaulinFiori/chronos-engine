//! Janelas abertas pelos menus.

use std::path::PathBuf;

use bevy_egui::egui;

use super::{seletor, seletor::Alvo, tema};
use crate::{
    config::{ConfigDoProjeto, Preferencias},
    console::Console,
    entrada::{Acao, BOTOES, TECLAS},
    exportar,
    mcp::Mcp,
    projeto::{Item, Projeto},
};

#[derive(Default)]
pub enum Janela {
    #[default]
    Nenhuma,
    /// O nome digitado.
    NovaCena(String),
    AbrirCena,
    SalvarComo(String),
    /// O caminho digitado.
    Importar(String),
    ConfirmarSaida,
    Sobre,
    Documentacao,
    ApiDosScripts,
    /// Rascunhos: só valem ao salvar.
    Preferencias(Preferencias),
    Configuracoes(ConfigDoProjeto),
    /// A pasta de saída digitada.
    Build(String),
    /// Acesso para IAs.
    Mcp,
}

impl Janela {
    pub fn aberta(&self) -> bool {
        !matches!(self, Self::Nenhuma)
    }
}

pub enum Resposta {
    Abrir(PathBuf),
    SalvarComo(PathBuf),
    SalvarESair,
    Sair,
    Preferencias(Preferencias),
    Configuracoes(ConfigDoProjeto),
    Build(PathBuf),
}

const DOCUMENTACAO: &str = "Vista da cena
  Botão direito: girar · Meio: deslizar · Rolagem: aproximar · F: focar
  T: setas e anéis · W: mover · E: girar · R: escalar
  Com Ctrl, o arrasto anda em passos (ajuste em Editar > Preferências).
  No canto de cima, à direita, clique num eixo para olhar daquele lado.

Seleção
  Ctrl+clique põe ou tira um objeto; Shift+clique acrescenta (na Hierarquia,
  pega o trecho). Mover, girar, escalar, copiar e excluir valem para todos.

Modelos 3D
  Assets > Importar aceita .glb e .gltf; arraste o modelo para a vista.

Prefabs
  Arraste um objeto da Hierarquia para o Projeto para criar o prefab, e o
  prefab para a vista ou a Hierarquia para criar cópias (nome em azul). Ao
  salvar uma cópia alterada, o editor pergunta se as outras mudam também.

Scripts
  Dois cliques abrem no painel Script. Ctrl+S salva (o Play também) ·
  Ctrl+F busca · F3 próximo · Ctrl+H substitui · Ctrl+L vai à linha ·
  Ctrl+K comenta · Tab e Shift+Tab indentam · Ctrl+W fecha.
  O autocompletar abre ao digitar (ou Ctrl+Espaço); Enter ou Tab aceita.
  Alt+Cima e Alt+Baixo movem linhas · Ctrl+Shift+D duplica · Ctrl+Shift+K apaga.
  Ctrl+Shift+F busca e substitui em todos os scripts · F1 mostra a ajuda da
  função sob o cursor · Ctrl+Shift+[ dobra o bloco e Ctrl+Shift+] o desdobra
  (ou clique na seta da margem) · Ctrl+F2 marca a linha; F2 e Shift+F2 vão aos marcadores.
  O ícone ao lado do objeto, na Hierarquia, abre o script dele.
  Clique à esquerda do número da linha para um ponto de parada: o jogo
  pausa e F9, F10 e F11 percorrem os passos; F12 continua.

Eventos
  Na aba Eventos, dois cliques num evento escolhem o objeto e a função que
  recebem. A função é criada no script do alvo.

Projeto
  Arraste material ou script para um objeto ou para o Inspetor, áudio para a
  Fonte de áudio e uma cena para a vista, que a abre.

Hierarquia
  Arraste um objeto sobre outro para pôr um dentro do outro.
  Arraste até o nome da cena para tirar de dentro.

Edição
  Ctrl+S salva · Ctrl+Z desfaz · Ctrl+Y refaz
  Ctrl+C, Ctrl+X, Ctrl+V: copiar, recortar, colar
  Ctrl+D duplica · Del exclui

Jogo
  Ctrl+P: Play e Parar. O que mudar durante o Play é desfeito ao parar.

Áudio
  Ponha o .ogg no projeto (Assets > Importar) e adicione uma Fonte de áudio.
  Nos scripts: obj.tocar_som = true e obj.parar_som = true.

Build
  Arquivo > Build do jogo gera uma pasta com o executável e os assets.
  A primeira compilação demora alguns minutos.";

/// A seção dos scripts do guia do projeto, para não haver duas cópias.
pub(crate) fn api_dos_scripts() -> &'static str {
    let guia = include_str!("../../AGENTS.md");
    let secao = guia.split("## API dos scripts").nth(1).unwrap_or_default();
    secao.split("\n## ").next().unwrap_or_default().trim()
}

/// Campo de texto com Confirmar e Cancelar. Devolve (confirmou, cancelou).
/// Com um `alvo`, o campo é um caminho e ganha o seletor do sistema.
fn pedir_texto(
    ui: &mut egui::Ui,
    texto: &mut String,
    dica: &str,
    botao: &str,
    alvo: Option<Alvo>,
) -> (bool, bool) {
    let campo = match alvo {
        Some(alvo) => {
            let alvos = [("Escolher...", alvo)];
            seletor::campo(ui, texto, dica, &alvos, crate::config::casa()).0
        }
        None => ui.add(
            egui::TextEdit::singleline(texto)
                .hint_text(dica)
                .desired_width(f32::INFINITY),
        ),
    };
    let preenchido = !texto.trim().is_empty();
    let mut confirmar =
        preenchido && campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if !confirmar && !campo.has_focus() && texto.is_empty() {
        campo.request_focus();
    }
    let mut cancelar = false;
    ui.horizontal(|ui| {
        let botao = egui::Button::new(botao);
        confirmar |= ui.add_enabled(preenchido, botao).clicked();
        cancelar = ui.button("Cancelar").clicked();
    });
    (confirmar, cancelar)
}

pub fn desenhar(
    ctx: &egui::Context,
    janela: &mut Janela,
    projeto: &Projeto,
    console: &mut Console,
    mcp: &mut Mcp,
) -> Option<Resposta> {
    if !janela.aberta() {
        return None;
    }
    let mut resposta = None;
    let mut fechar = false;
    let modal = egui::Modal::new("menu".into())
        .frame(tema::cartao().inner_margin(12))
        .show(ctx, |ui| {
            ui.set_width(360.0);
            if matches!(janela, Janela::Configuracoes(_)) {
                ui.set_width(520.0);
            }
            if matches!(janela, Janela::Mcp) {
                ui.set_width(480.0);
            }
            match janela {
                Janela::Nenhuma => {}
                Janela::NovaCena(nome) => {
                    ui.label(tema::titulo("Nova cena"));
                    let (criar, cancelar) = pedir_texto(ui, nome, "Nome", "Criar", None);
                    fechar = cancelar;
                    if criar {
                        match criar_cena(projeto, nome) {
                            Ok(caminho) => resposta = Some(Resposta::Abrir(caminho)),
                            Err(erro) => console.escrever(format!("Erro: {erro}")),
                        }
                        fechar = true;
                    }
                }
                Janela::SalvarComo(nome) => {
                    ui.label(tema::titulo("Salvar cena como"));
                    ui.weak("em assets/cenas");
                    let (salvar, cancelar) = pedir_texto(ui, nome, "Nome", "Salvar", None);
                    fechar = cancelar;
                    if salvar {
                        // Cria primeiro: valida o nome e nunca sobrescreve outra cena.
                        match criar_cena(projeto, nome) {
                            Ok(caminho) => resposta = Some(Resposta::SalvarComo(caminho)),
                            Err(erro) => console.escrever(format!("Erro: {erro}")),
                        }
                        fechar = true;
                    }
                }
                Janela::AbrirCena => {
                    ui.label(tema::titulo("Abrir cena"));
                    egui::ScrollArea::vertical()
                        .max_height(300.0)
                        .show(ui, |ui| {
                            for cena in projeto.todos(Item::Cena) {
                                if ui.button(&cena).clicked() {
                                    resposta = Some(Resposta::Abrir(projeto.raiz.join(cena)));
                                    fechar = true;
                                }
                            }
                        });
                    fechar |= ui.button("Cancelar").clicked();
                }
                Janela::Importar(caminho) => {
                    ui.label(tema::titulo("Importar arquivo"));
                    ui.weak("Cena, material ou prefab (.ron), script (.rhai),");
                    ui.weak("áudio (.ogg), imagem (.png) ou modelo (.glb, .gltf).");
                    let aceitos = Alvo::Arquivo(&["ron", "rhai", "ogg", "png", "glb", "gltf"]);
                    let (importar, cancelar) = pedir_texto(
                        ui,
                        caminho,
                        "/caminho/do/arquivo",
                        "Importar",
                        Some(aceitos),
                    );
                    fechar = cancelar;
                    if importar {
                        match projeto.importar(&expandir(caminho.trim())) {
                            Ok(novo) => {
                                console.escrever(format!("Importado: {}", projeto.relativo(&novo)))
                            }
                            Err(erro) => console.escrever(format!("Erro: {erro}")),
                        }
                        fechar = true;
                    }
                }
                Janela::ConfirmarSaida => {
                    ui.label(tema::titulo("Sair sem salvar?"));
                    ui.label("A cena tem alterações que não foram salvas.");
                    ui.horizontal(|ui| {
                        if ui.button("Salvar e sair").clicked() {
                            resposta = Some(Resposta::SalvarESair);
                            fechar = true;
                        }
                        if ui.button("Sair sem salvar").clicked() {
                            resposta = Some(Resposta::Sair);
                        }
                        fechar |= ui.button("Cancelar").clicked();
                    });
                }
                Janela::Preferencias(p) => {
                    ui.label(tema::titulo("Preferências"));
                    ui.weak("Valem para o editor, neste computador.");
                    ui.horizontal(|ui| {
                        ui.label("Tema");
                        let destaque = tema::paleta().destaque;
                        tema::segmentos(ui, &mut p.tema, &tema::Tema::OPCOES, destaque);
                    });
                    ui.add(egui::Slider::new(&mut p.escala, 0.75..=2.0).text("Escala"));
                    ui.checkbox(&mut p.grade, "Mostrar grade");
                    let faixa = 0.2..=3.0;
                    ui.add(
                        egui::Slider::new(&mut p.sensibilidade, faixa.clone())
                            .text("Giro da câmera"),
                    );
                    ui.add(egui::Slider::new(&mut p.zoom, faixa).text("Zoom da câmera"));
                    ui.add(
                        egui::Slider::new(&mut p.passo_do_giro, 1.0..=90.0)
                            .integer()
                            .text("Passo do giro com Ctrl"),
                    );
                    ui.add(
                        egui::Slider::new(&mut p.passo_do_movimento, 0.05..=5.0)
                            .text("Passo do movimento com Ctrl"),
                    );
                    ui.add(
                        egui::Slider::new(&mut p.passo_da_escala, 0.05..=1.0)
                            .text("Passo da escala com Ctrl"),
                    );
                    ui.label("Editor externo de scripts (opcional)");
                    ui.add(
                        egui::TextEdit::singleline(&mut p.editor_externo)
                            .hint_text("Padrão do sistema (ex.: code -r)")
                            .desired_width(f32::INFINITY),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Salvar").clicked() {
                            resposta = Some(Resposta::Preferencias(p.clone()));
                            fechar = true;
                        }
                        if ui.button("Restaurar padrões").clicked() {
                            *p = Preferencias::default();
                        }
                        fechar |= ui.button("Cancelar").clicked();
                    });
                }
                Janela::Configuracoes(c) => {
                    ui.label(tema::titulo("Configurações do projeto"));
                    egui::Grid::new("config").num_columns(2).show(ui, |ui| {
                        ui.label("Nome do jogo");
                        ui.text_edit_singleline(&mut c.nome);
                        ui.end_row();
                        ui.label("Cena inicial");
                        egui::ComboBox::from_id_salt("cena_inicial")
                            .selected_text(c.cena_inicial.as_str())
                            .show_ui(ui, |ui| {
                                for cena in projeto.todos(Item::Cena) {
                                    ui.selectable_value(&mut c.cena_inicial, cena.clone(), cena);
                                }
                            });
                        ui.end_row();
                        ui.label("Gravidade (m/s²)");
                        ui.add(
                            egui::DragValue::new(&mut c.gravidade)
                                .speed(0.05)
                                .range(0.0..=100.0),
                        );
                        ui.end_row();
                        ui.label("Janela do jogo");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut c.largura).range(320..=7680));
                            ui.label("×");
                            ui.add(egui::DragValue::new(&mut c.altura).range(240..=4320));
                        });
                        ui.end_row();
                        ui.label("Tela cheia");
                        ui.checkbox(&mut c.tela_cheia, "");
                        ui.end_row();
                    });
                    tema::linha(ui);
                    scripts_globais(ui, &mut c.scripts_globais, projeto);
                    tema::linha(ui);
                    mapa_de_entrada(ui, &mut c.acoes);
                    ui.horizontal(|ui| {
                        if ui.button("Salvar").clicked() {
                            resposta = Some(Resposta::Configuracoes(c.clone()));
                            fechar = true;
                        }
                        fechar |= ui.button("Cancelar").clicked();
                    });
                }
                Janela::Build(pasta) => {
                    ui.label(tema::titulo("Build do jogo"));
                    ui.label("Executável e assets, para este sistema operacional.");
                    ui.weak("Pasta de saída (nova, vazia ou de um build anterior)");
                    let (construir, cancelar) =
                        pedir_texto(ui, pasta, "/caminho", "Construir", Some(Alvo::Pasta));
                    fechar = cancelar;
                    if construir {
                        let destino = expandir(pasta.trim());
                        let conferido = if destino.is_absolute() {
                            exportar::conferir_destino(&destino, &projeto.raiz)
                        } else {
                            Err("use um caminho completo".to_string())
                        };
                        match conferido {
                            Ok(()) => resposta = Some(Resposta::Build(destino)),
                            Err(erro) => console.escrever(format!("Erro: {erro}")),
                        }
                        fechar = true;
                    }
                }
                Janela::Mcp => fechar = acesso_para_ias(ui, mcp, projeto, console),
                Janela::Sobre => {
                    ui.label(tema::titulo("Chronos Engine"));
                    ui.label(format!("Versão {}", env!("CARGO_PKG_VERSION")));
                    ui.label("Engine em Rust sobre Bevy, com física Avian.");
                    fechar = ui.button("Fechar").clicked();
                }
                Janela::Documentacao => {
                    ui.label(tema::titulo("Documentação"));
                    ui.label(DOCUMENTACAO);
                    fechar = ui.button("Fechar").clicked();
                }
                Janela::ApiDosScripts => {
                    ui.set_width(600.0);
                    ui.label(tema::titulo("API dos scripts"));
                    egui::ScrollArea::vertical()
                        .max_height(420.0)
                        .show(ui, |ui| ui.monospace(api_dos_scripts()));
                    fechar = ui.button("Fechar").clicked();
                }
            }
        });
    if fechar || modal.should_close() {
        *janela = Janela::Nenhuma;
    }
    resposta
}

/// Liga e desliga o servidor MCP e mostra como conectar. Devolve se fecha.
fn acesso_para_ias(
    ui: &mut egui::Ui,
    mcp: &mut Mcp,
    projeto: &Projeto,
    console: &mut Console,
) -> bool {
    ui.label(tema::titulo("Acesso para IAs (MCP)"));
    ui.label("Uma IA deste computador lê a cena, os arquivos, o Console e a vista.");
    tema::linha(ui);
    let cores = tema::paleta();
    ui.horizontal(|ui| {
        if mcp.ativo() {
            ui.colored_label(cores.sucesso, format!("Ativo em {}", mcp.endereco()));
        } else {
            ui.label("Desligado. Porta:");
            ui.add(egui::DragValue::new(&mut mcp.acesso.porta).range(1024..=65535));
        }
    });
    let botao = if mcp.ativo() { "Desligar" } else { "Ligar" };
    if tema::botao_destaque(ui, botao, true).clicked() {
        if mcp.ativo() {
            mcp.desligar();
            console.escrever("MCP desligado");
        } else {
            mcp.ligar(projeto);
            if mcp.ativo() {
                console.escrever(format!("MCP ativo em {}", mcp.endereco()));
            }
        }
    }
    if let Some(erro) = &mcp.erro {
        ui.colored_label(cores.erro, erro);
    }
    if mcp.ativo() {
        let antes = mcp.permitir_alteracoes;
        ui.checkbox(&mut mcp.permitir_alteracoes, "Permitir alterações");
        ui.weak(
            "A IA pode criar, mudar e excluir objetos e arquivos de assets/ (o Ctrl+Z \
             desfaz) e controlar o Play. Volta a ficar desligado quando o editor fecha.",
        );
        if antes != mcp.permitir_alteracoes {
            console.escrever(if antes {
                "MCP: só leitura"
            } else {
                "MCP: alterações permitidas"
            });
        }
    }
    if mcp.ativo() {
        tema::linha(ui);
        ui.label("Para conectar o Claude Code, rode na pasta em que você o usa:");
        egui::Frame::new()
            .fill(cores.campo)
            .corner_radius(4)
            .inner_margin(8)
            .show(ui, |ui| {
                let comando = egui::RichText::new(mcp.comando()).monospace();
                ui.add(egui::Label::new(comando).wrap());
            });
        ui.horizontal(|ui| {
            if ui.button("Copiar comando").clicked() {
                ui.ctx().copy_text(mcp.comando());
            }
            if ui
                .button("Copiar .mcp.json")
                .on_hover_text("Para quem não tem o comando claude no terminal")
                .clicked()
            {
                ui.ctx().copy_text(mcp.configuracao_json());
            }
        });
        ui.weak("O comando leva uma senha: não o publique nem o ponha no Git.");
    } else if !mcp.acesso.token.is_empty()
        && ui
            .button("Gerar nova senha")
            .on_hover_text("Os comandos antigos deixam de funcionar")
            .clicked()
    {
        mcp.trocar_token();
    }
    tema::linha(ui);
    ui.button("Fechar").clicked()
}

/// Scripts sem objeto, na ordem em que rodam.
fn scripts_globais(ui: &mut egui::Ui, globais: &mut Vec<String>, projeto: &Projeto) {
    ui.label(tema::titulo("Scripts globais"));
    ui.weak("Valem em todas as cenas. Os valores deles: jogo.global.nome.");
    let mut remover = None;
    let mut subir = None;
    egui::ScrollArea::vertical()
        .id_salt("scripts_globais")
        .max_height(110.0)
        .show(ui, |ui| {
            for (i, arquivo) in globais.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.small_button("✖").on_hover_text("Tirar").clicked() {
                        remover = Some(i);
                    }
                    let subindo = egui::Button::new("⏶").small();
                    if ui
                        .add_enabled(i > 0, subindo)
                        .on_hover_text("Rodar antes")
                        .clicked()
                    {
                        subir = Some(i);
                    }
                    ui.label(arquivo);
                });
            }
        });
    if let Some(i) = subir {
        globais.swap(i - 1, i);
    }
    if let Some(i) = remover {
        globais.remove(i);
    }
    ui.menu_button("+ Script global", |ui| {
        let livres: Vec<String> = projeto
            .todos(Item::Script)
            .into_iter()
            .filter(|s| !globais.contains(s))
            .collect();
        if livres.is_empty() {
            ui.weak("Crie um script em Assets > Criar.");
        }
        for arquivo in livres {
            if ui.button(&arquivo).clicked() {
                globais.push(arquivo);
                ui.close();
            }
        }
    });
}

/// As ações que os scripts consultam em `jogo.acao.nome`.
fn mapa_de_entrada(ui: &mut egui::Ui, acoes: &mut Vec<Acao>) {
    ui.label(tema::titulo("Mapa de entrada"));
    ui.weak("No script: jogo.acao.pular, jogo.apertou_acao.pular.");
    let mut remover = None;
    egui::ScrollArea::vertical()
        .max_height(220.0)
        .show(ui, |ui| {
            for (i, acao) in acoes.iter_mut().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .small_button("✖")
                        .on_hover_text("Excluir a ação")
                        .clicked()
                    {
                        remover = Some(i);
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut acao.nome)
                            .hint_text("nome")
                            .desired_width(110.0),
                    );
                    let mut tirar = None;
                    for (n, entrada) in acao.entradas.iter().enumerate() {
                        if ui
                            .button(format!("{entrada} ×"))
                            .on_hover_text("Tirar")
                            .clicked()
                        {
                            tirar = Some(n);
                        }
                    }
                    if let Some(n) = tirar {
                        acao.entradas.remove(n);
                    }
                    ui.menu_button("+", |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(240.0)
                            .show(ui, |ui| {
                                let botoes = BOTOES.iter().map(|b| b.0);
                                for nome in botoes.chain(TECLAS.iter().map(|t| t.0)) {
                                    if ui.button(nome).clicked() {
                                        if !acao.entradas.iter().any(|e| e == nome) {
                                            acao.entradas.push(nome.to_string());
                                        }
                                        ui.close();
                                    }
                                }
                            });
                    });
                });
            }
        });
    if let Some(i) = remover {
        acoes.remove(i);
    }
    if ui.button("+ Ação").clicked() {
        acoes.push(Acao::default());
    }
}

/// A cena mudou no disco e há mudanças aqui. `Some(true)` é recarregar.
/// Sem `valida`, o arquivo não abre e só resta manter a da tela.
pub fn cena_mudou_fora(ctx: &egui::Context, arquivo: &str, valida: bool) -> Option<bool> {
    let mut resposta = None;
    egui::Modal::new("cena_de_fora".into())
        .frame(tema::cartao().inner_margin(12))
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(tema::titulo("A cena mudou no disco"));
            ui.label(format!(
                "Outro programa alterou {arquivo}, e você tem mudanças que não foram salvas."
            ));
            if !valida {
                ui.label("O arquivo novo está incompleto ou inválido e não pode ser aberto.");
            }
            ui.weak("Manter a minha: o próximo Ctrl+S grava por cima do arquivo.");
            ui.horizontal(|ui| {
                let recarregar = egui::Button::new("Recarregar do disco");
                if ui.add_enabled(valida, recarregar).clicked() {
                    resposta = Some(true);
                }
                if ui.button("Manter a minha").clicked() {
                    resposta = Some(false);
                }
            });
        });
    resposta
}

/// Depois de salvar uma cópia alterada. `Some(true)` é alterar as outras.
pub fn alterar_as_outras(
    ctx: &egui::Context,
    nome: &str,
    arquivo: &str,
    outras_nesta_cena: usize,
) -> Option<bool> {
    let mut resposta = None;
    let modal = egui::Modal::new("prefab".into())
        .frame(tema::cartao().inner_margin(12))
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(tema::titulo("Alterar as outras cópias?"));
            ui.label(format!("\"{nome}\" ficou diferente do prefab {arquivo}."));
            ui.label(format!(
                "Há {outras_nesta_cena} outra(s) cópia(s) nesta cena. As de outras cenas \
                 também mudam. O que cada uma personalizou é mantido."
            ));
            ui.weak("Ctrl+Z desfaz a cena, mas não o arquivo do prefab.");
            ui.horizontal(|ui| {
                if ui.button("Alterar todas").clicked() {
                    resposta = Some(true);
                }
                if ui.button("Só esta").clicked() {
                    resposta = Some(false);
                }
            });
        });
    resposta.or(modal.should_close().then_some(false))
}

fn criar_cena(projeto: &Projeto, nome: &str) -> Result<PathBuf, String> {
    let pasta = projeto.raiz.join("cenas");
    std::fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
    projeto.criar(&pasta, Item::Cena, nome)
}

/// `~/` vale como a pasta do usuário.
fn expandir(caminho: &str) -> PathBuf {
    match (caminho.strip_prefix("~/"), crate::config::casa()) {
        (Some(resto), Some(casa)) => casa.join(resto),
        _ => PathBuf::from(caminho),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_api_vem_do_guia() {
        let api = api_dos_scripts();
        assert!(api.contains("fn atualizar"));
        assert!(!api.contains("## Armadilhas"));
    }
}
