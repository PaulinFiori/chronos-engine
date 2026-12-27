//! Janelas abertas pelos menus.

use std::path::PathBuf;

use bevy_egui::egui;

use super::{seletor, seletor::Alvo, tema};
use crate::{
    audio::{Grupo, Volumes},
    config::{ConfigDoProjeto, Preferencias},
    console::Console,
    entrada::{Acao, BOTOES, CONTROLE, Entradas, Marca, TECLAS, completar_com_controle},
    exportar,
    fisica::GerarColisor,
    mcp::Mcp,
    navegacao::ConfigDaNavegacao,
    projeto::{Item, Projeto},
    ui::carregamento::Carregamento,
};

#[derive(Default)]
pub enum Janela {
    #[default]
    Nenhuma,
    /// Nome, pasta mãe e se é 2D.
    NovoProjeto {
        nome: String,
        onde: String,
        modo_2d: bool,
    },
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
    /// Pasta de saída, plataforma alvo, nome do projeto e modelo Windows opcional.
    Build {
        pasta: String,
        plataforma: exportar::Plataforma,
        nome: String,
        modelo: String,
    },
    /// Acesso para IAs.
    Mcp,
}

impl Janela {
    pub fn aberta(&self) -> bool {
        !matches!(self, Self::Nenhuma)
    }
}

pub enum Resposta {
    /// O modelo que entrou e o colisor que ele deve ganhar na cena.
    ImportouModelo(String, Option<GerarColisor>),
    Abrir(PathBuf),
    SalvarComo(PathBuf),
    SalvarESair,
    Sair,
    Preferencias(Preferencias),
    Configuracoes(ConfigDoProjeto),
    Build {
        destino: PathBuf,
        plataforma: exportar::Plataforma,
        modelo: Option<PathBuf>,
    },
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
  Assets > Importar aceita .glb, .gltf e .obj (convertido para .glb); arraste o modelo para a vista.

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
  Ponha o áudio (.ogg, .wav, .mp3 ou .flac) no projeto (Assets > Importar) e adicione uma Fonte de áudio.
  Na Fonte de áudio: grupo do mixer, volume, tom, entrada, saída e Som 3D.
  O mixer fica em Arquivo > Configurações do projeto.
  Nos scripts: obj.tocar_som, obj.parar_som, volume_do_som, tom_do_som e
  volume_do_grupo. Sem script, use as ações da aba Eventos.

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
    entradas: &Entradas,
) -> Option<Resposta> {
    if !janela.aberta() {
        return None;
    }
    let mut resposta = None;
    let mut fechar = false;
    // Esperando uma tecla: o Esc vai para ela, não fecha a janela.
    let mut capturando = false;
    let modal = egui::Modal::new("menu".into())
        .frame(tema::cartao().inner_margin(12))
        .show(ctx, |ui| {
            ui.set_width(360.0);
            if matches!(janela, Janela::Configuracoes(_)) {
                ui.set_width(520.0);
            }
            if matches!(janela, Janela::Mcp | Janela::Build { .. }) {
                ui.set_width(480.0);
            }
            match janela {
                Janela::Nenhuma => {}
                Janela::NovoProjeto {
                    nome,
                    onde,
                    modo_2d,
                } => {
                    ui.label(tema::titulo("Novo projeto"));
                    ui.weak("Nome do projeto");
                    ui.add(
                        egui::TextEdit::singleline(nome)
                            .hint_text("Meu Jogo")
                            .desired_width(f32::INFINITY),
                    );
                    ui.weak("Criar dentro da pasta");
                    let alvos = [("Escolher...", Alvo::Pasta)];
                    seletor::campo(ui, onde, "~/Jogos", &alvos, crate::config::casa());
                    ui.horizontal(|ui| {
                        ui.label("Tipo");
                        tema::segmentos(
                            ui,
                            modo_2d,
                            &[(false, "3D"), (true, "2D")],
                            tema::paleta().destaque,
                        );
                    });
                    let nome_limpo = nome.trim();
                    let valido = !nome_limpo.is_empty()
                        && !nome_limpo.starts_with('.')
                        && !nome_limpo.contains(['/', '\\'])
                        && !onde.trim().is_empty();
                    ui.horizontal(|ui| {
                        let criar = ui.add_enabled(valido, egui::Button::new("Criar")).clicked();
                        if criar {
                            let pasta = expandir(onde.trim()).join(nome_limpo);
                            match crate::projeto::criar_projeto(&pasta, Some(nome_limpo), *modo_2d)
                            {
                                Ok(()) => {
                                    console.escrever(format!(
                                        "Projeto {} criado em {}",
                                        if *modo_2d { "2D" } else { "3D" },
                                        pasta.display()
                                    ));
                                    if let Ok(exe) = std::env::current_exe() {
                                        let _ = std::process::Command::new(exe)
                                            .arg("--projeto")
                                            .arg(&pasta)
                                            .env_remove("CHRONOS_CENA")
                                            .env_remove("CHRONOS_PROJETO")
                                            .env_remove("CHRONOS_SCREENSHOT")
                                            .spawn();
                                    }
                                    fechar = true;
                                }
                                Err(erro) => console.escrever(format!("Erro: {erro}")),
                            }
                        }
                        fechar |= ui.button("Cancelar").clicked();
                    });
                }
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
                    ui.weak("Cena, material, prefab ou idioma (.ron), script (.rhai), shader (.wgsl),");
                    ui.weak("áudio (.ogg, .wav, .mp3, .flac), imagem (.png, .jpg, .webp, .bmp, .tga, .hdr)");
                    ui.weak("ou modelo (.glb, .gltf, .obj).");
                    let id_do_colisor = egui::Id::new("colisor_ao_importar");
                    let mut colisor: Option<GerarColisor> = ui
                        .ctx()
                        .data(|d| d.get_temp(id_do_colisor))
                        .unwrap_or_default();
                    let minusculo = caminho.trim().to_lowercase();
                    let e_modelo = minusculo.ends_with(".glb")
                        || minusculo.ends_with(".gltf")
                        || minusculo.ends_with(".obj");
                    if e_modelo {
                        ui.horizontal(|ui| {
                            ui.label("Colisor ao pôr na cena");
                            egui::ComboBox::from_id_salt(id_do_colisor)
                                .selected_text(colisor.map_or("Nenhum", GerarColisor::nome))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut colisor, None, "Nenhum");
                                    for c in GerarColisor::TODOS {
                                        ui.selectable_value(&mut colisor, Some(c), c.nome());
                                    }
                                });
                        });
                        ui.ctx().data_mut(|d| d.insert_temp(id_do_colisor, colisor));
                    }
                    let aceitos = Alvo::Arquivo(&[
                        "ron", "rhai", "wgsl", "ogg", "oga", "wav", "mp3", "flac", "png", "jpg",
                        "jpeg", "webp", "bmp", "tga", "hdr", "glb", "gltf", "obj",
                    ]);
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
                                let arquivo = projeto.relativo(&novo);
                                console.escrever(format!("Importado: {arquivo}"));
                                if e_modelo {
                                    resposta = Some(Resposta::ImportouModelo(arquivo, colisor));
                                }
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
                    let altura = (ui.ctx().content_rect().height() - 160.0).max(200.0);
                    let area = egui::ScrollArea::vertical().max_height(altura);
                    area.show(ui, |ui| {
                        egui::Grid::new("config").num_columns(2).show(ui, |ui| {
                            ui.label("Nome do jogo");
                            ui.text_edit_singleline(&mut c.nome);
                            ui.end_row();
                            ui.label("Modo do projeto");
                            tema::segmentos(
                                ui,
                                &mut c.modo_2d,
                                &[(false, "3D"), (true, "2D")],
                                tema::paleta().destaque,
                            );
                            ui.end_row();
                            ui.label("Cena inicial");
                            egui::ComboBox::from_id_salt("cena_inicial")
                                .selected_text(c.cena_inicial.as_str())
                                .show_ui(ui, |ui| {
                                    for cena in projeto.todos(Item::Cena) {
                                        ui.selectable_value(
                                            &mut c.cena_inicial,
                                            cena.clone(),
                                            cena,
                                        );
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
                            ui.label("Ícone do jogo");
                            let rotulo_icone = if c.icone.is_empty() {
                                "(padrão)"
                            } else {
                                c.icone.as_str()
                            };
                            egui::ComboBox::from_id_salt("icone_do_jogo")
                                .selected_text(rotulo_icone)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut c.icone,
                                        String::new(),
                                        "(padrão)",
                                    );
                                    for img in projeto.todos(Item::Imagem) {
                                        ui.selectable_value(&mut c.icone, img.clone(), img);
                                    }
                                });
                            ui.end_row();
                            ui.label("Orientação (Android)");
                            tema::segmentos(
                                ui,
                                &mut c.orientacao_android,
                                &[
                                    (crate::config::OrientacaoAndroid::Horizontal, "Horizontal"),
                                    (crate::config::OrientacaoAndroid::Vertical, "Vertical"),
                                    (crate::config::OrientacaoAndroid::Livre, "Livre"),
                                ],
                                tema::paleta().destaque,
                            );
                            ui.end_row();
                            ui.label("Zona morta do controle");
                            ui.add(
                                egui::DragValue::new(&mut c.zona_morta)
                                    .speed(0.01)
                                    .range(0.0..=0.9),
                            );
                            ui.end_row();
                            ui.label("Brilho ao redor (bloom)");
                            ui.add(egui::Slider::new(&mut c.brilho_ao_redor, 0.0..=1.0))
                                .on_hover_text("0 desliga. O que brilha é o que passa do branco, como partículas com Brilho alto");
                            ui.end_row();
                        });
                        tema::linha(ui);
                        mixer(ui, &mut c.mixer);
                        tema::linha(ui);
                        carregamento(ui, &mut c.carregamento, projeto);
                        tema::linha(ui);
                        navegacao(ui, &mut c.navegacao);
                        tema::linha(ui);
                        scripts_globais(ui, &mut c.scripts_globais, projeto);
                        tema::linha(ui);
                        eventos_do_projeto(ui, &mut c.eventos);
                        tema::linha(ui);
                        capturando = mapa_de_entrada(ui, &mut c.acoes, entradas);
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Salvar").clicked() {
                            resposta = Some(Resposta::Configuracoes(c.clone()));
                            fechar = true;
                        }
                        fechar |= ui.button("Cancelar").clicked();
                    });
                }
                Janela::Build {
                    pasta,
                    plataforma,
                    nome,
                    modelo,
                } => {
                    ui.label(tema::titulo("Build do jogo"));
                    let antes = *plataforma;
                    ui.horizontal(|ui| {
                        ui.label("Plataforma");
                        tema::segmentos(
                            ui,
                            plataforma,
                            &[
                                (exportar::Plataforma::EsteSistema, "Este sistema"),
                                (exportar::Plataforma::Windows, "Windows"),
                                (exportar::Plataforma::Web, "Web"),
                                (exportar::Plataforma::Android, "Android"),
                            ],
                            tema::paleta().destaque,
                        );
                    });
                    if *plataforma != antes {
                        let padrao_antes =
                            exportar::pasta_sugerida(&projeto.raiz, nome, antes)
                                .to_string_lossy()
                                .into_owned();
                        if pasta.trim() == padrao_antes {
                            *pasta = exportar::pasta_sugerida(&projeto.raiz, nome, *plataforma)
                                .to_string_lossy()
                                .into_owned();
                        }
                    }
                    if plataforma.e_web() {
                        ui.label("Gera index.html, WebAssembly (.wasm) e assets para navegador.");
                    } else if plataforma.e_android() {
                        ui.label("Gera um .apk ARM64 assinado (debug) para celulares Android.");
                    } else if plataforma.e_windows_cruzado() {
                        ui.label("Gera o jogo com executável .exe e assets para Windows.");
                    } else {
                        ui.label("Executável e assets, para este sistema operacional.");
                    }
                    ui.weak("Pasta de saída (nova, vazia ou de um build anterior)");
                    let alvos_pasta = [("Escolher...", Alvo::Pasta)];
                    let campo = seletor::campo(
                        ui,
                        pasta,
                        "/caminho",
                        &alvos_pasta,
                        crate::config::casa(),
                    )
                    .0;
                    if plataforma.e_web() {
                        ui.add_space(4.0);
                        ui.weak("Modelo Web (opcional: pasta com editor.ron, chronos_jogo.js e .wasm)");
                        let alvos_modelo = [("Pasta...", Alvo::Pasta)];
                        seletor::campo(
                            ui,
                            modelo,
                            "Em branco usa o modelo padrão ou compila wasm32",
                            &alvos_modelo,
                            crate::config::casa(),
                        );
                        let dica = if exportar::modelo_web_padrao_valido(None) {
                            format!(
                                "Modelo Web padrão da versão {} encontrado.",
                                crate::inicio::VERSAO
                            )
                        } else if exportar::rodando_do_codigo() {
                            format!(
                                "Em branco: compila {} + wasm-bindgen (ou usa ~/.config/chronos-engine/modelos/{}/web).",
                                exportar::ALVO_WEB,
                                crate::inicio::VERSAO
                            )
                        } else {
                            format!(
                                "Sem código-fonte: coloque o modelo Web da versão {} na pasta padrão ou escolha acima.",
                                crate::inicio::VERSAO
                            )
                        };
                        ui.weak(dica);
                    } else if plataforma.e_android() {
                        ui.add_space(4.0);
                        ui.weak("Modelo Android (opcional: pasta com editor.ron e libchronos_engine.so ARM64)");
                        let alvos_modelo = [
                            ("Pasta...", Alvo::Pasta),
                            ("Arquivo...", Alvo::Arquivo(&["so"])),
                        ];
                        seletor::campo(
                            ui,
                            modelo,
                            "Em branco usa o modelo padrão ou compila com cargo-ndk",
                            &alvos_modelo,
                            crate::config::casa(),
                        );
                        let dica = if exportar::modelo_android_padrao_valido(None) {
                            format!(
                                "Modelo Android padrão da versão {} encontrado (empacota com o Android SDK).",
                                crate::inicio::VERSAO
                            )
                        } else if exportar::rodando_do_codigo() {
                            format!(
                                "Em branco: compila ARM64 com cargo-ndk + Android SDK em ~/Android/Sdk (ou usa ~/.config/chronos-engine/modelos/{}/android).",
                                crate::inicio::VERSAO
                            )
                        } else {
                            format!(
                                "Sem código-fonte: coloque o modelo Android da versão {} na pasta padrão ou escolha acima (requer Android SDK).",
                                crate::inicio::VERSAO
                            )
                        };
                        ui.weak(dica);
                    } else if plataforma.e_windows_cruzado() {
                        ui.add_space(4.0);
                        ui.weak("Modelo Windows (opcional: pasta com editor.ron ou chronos_engine.exe)");
                        let alvos_modelo = [
                            ("Pasta...", Alvo::Pasta),
                            ("Arquivo...", Alvo::Arquivo(&["exe"])),
                        ];
                        seletor::campo(
                            ui,
                            modelo,
                            "Em branco usa o modelo padrão ou cargo-xwin",
                            &alvos_modelo,
                            crate::config::casa(),
                        );
                        let dica = if exportar::modelo_windows_padrao_valido(None) {
                            format!(
                                "Modelo padrão da versão {} encontrado.",
                                crate::inicio::VERSAO
                            )
                        } else if exportar::rodando_do_codigo() {
                            format!(
                                "Em branco: compila com cargo-xwin ({}) ou usa ~/.config/chronos-engine/modelos/{}/windows-x86_64.",
                                exportar::ALVO_WINDOWS,
                                crate::inicio::VERSAO
                            )
                        } else {
                            format!(
                                "Sem código-fonte: baixe chronos-editor-{}-windows-x86_64.tar.gz nos Releases e extraia na pasta padrão ou escolha acima.",
                                crate::inicio::VERSAO
                            )
                        };
                        ui.weak(dica);
                    }
                    let preenchido = !pasta.trim().is_empty();
                    let mut construir = preenchido
                        && campo.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        construir |= ui
                            .add_enabled(preenchido, egui::Button::new("Construir"))
                            .clicked();
                        fechar = ui.button("Cancelar").clicked();
                    });
                    if construir {
                        let destino = expandir(pasta.trim());
                        let modelo_escolhido = (!modelo.trim().is_empty())
                            .then(|| expandir(modelo.trim()));
                        let conferido = if !destino.is_absolute() {
                            Err("use um caminho completo".to_string())
                        } else {
                            exportar::conferir_destino(&destino, &projeto.raiz).and_then(|()| {
                                if let Some(ref caminho) = modelo_escolhido {
                                    if plataforma.e_web() {
                                        exportar::conferir_modelo_web(caminho).map(|_| ())
                                    } else if plataforma.e_android() {
                                        exportar::conferir_modelo_android(caminho).map(|_| ())
                                    } else if plataforma.e_windows_cruzado() {
                                        exportar::conferir_modelo_windows(caminho).map(|_| ())
                                    } else {
                                        Ok(())
                                    }
                                } else {
                                    Ok(())
                                }
                            })
                        };
                        match conferido {
                            Ok(()) => {
                                resposta = Some(Resposta::Build {
                                    destino,
                                    plataforma: *plataforma,
                                    modelo: modelo_escolhido,
                                });
                            }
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
    if fechar || !capturando && modal.should_close() {
        *janela = Janela::Nenhuma;
        ctx.data_mut(|d| d.remove::<Captura>(egui::Id::new("captura_de_entrada")));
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

/// A tela mostrada enquanto a cena nova carrega.
/// O equilíbrio entre os grupos de som; o jogador tem o volume dele por cima.
fn mixer(ui: &mut egui::Ui, volumes: &mut Volumes) {
    ui.label(tema::titulo("Mixer de áudio"));
    ui.weak("Volume de cada grupo no jogo. A Fonte de áudio escolhe o grupo.");
    for grupo in Grupo::TODOS {
        let volume = volumes.de_mut(grupo);
        ui.add(egui::Slider::new(volume, 0.0..=1.0).text(grupo.nome()));
    }
}

fn carregamento(ui: &mut egui::Ui, c: &mut Carregamento, projeto: &Projeto) {
    ui.label(tema::titulo("Tela de carregamento"));
    ui.checkbox(&mut c.ligada, "Mostrar na troca de cena");
    if !c.ligada {
        return;
    }
    egui::Grid::new("carregamento")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Texto");
            ui.text_edit_singleline(&mut c.texto);
            ui.end_row();
            ui.label("Cor");
            super::inspetor::editar_cor(ui, &mut c.cor);
            ui.end_row();
            ui.label("Imagem");
            let atual = (!c.imagem.is_empty()).then(|| c.imagem.clone());
            let imagens = projeto.todos(Item::Imagem);
            if let Some(nova) = super::inspetor::escolher(ui, "carregamento", atual, imagens, false)
            {
                c.imagem = nova.unwrap_or_default();
            }
            ui.end_row();
            ui.label("Tempo mínimo (s)");
            ui.add(
                egui::DragValue::new(&mut c.minimo)
                    .speed(0.05)
                    .range(0.0..=10.0),
            );
            ui.end_row();
        });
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

/// O tamanho do inimigo que a área navegável considera.
/// Os eventos que aparecem nas listas da aba Eventos.
fn eventos_do_projeto(ui: &mut egui::Ui, eventos: &mut Vec<String>) {
    ui.label(tema::titulo("Eventos do projeto"));
    let mut tirar = None;
    ui.horizontal_wrapped(|ui| {
        for (i, evento) in eventos.iter_mut().enumerate() {
            ui.add(egui::TextEdit::singleline(evento).desired_width(100.0));
            if ui.small_button("✖").on_hover_text("Tirar").clicked() {
                tirar = Some(i);
            }
        }
        if ui.button("+ Evento").clicked() {
            eventos.push(String::new());
        }
    });
    if let Some(i) = tirar {
        eventos.remove(i);
    }
}

fn navegacao(ui: &mut egui::Ui, n: &mut ConfigDaNavegacao) {
    ui.label(egui::RichText::new("Área navegável").strong());
    ui.horizontal_wrapped(|ui| {
        for (nome, valor, faixa) in [
            ("Célula", &mut n.celula, 0.1..=1.0),
            ("Raio", &mut n.raio, 0.1..=3.0),
            ("Altura", &mut n.altura, 0.5..=6.0),
            ("Degrau", &mut n.degrau, 0.0..=1.0),
            ("Inclinação", &mut n.inclinacao, 0.0..=80.0),
        ] {
            ui.label(nome);
            ui.add(egui::DragValue::new(valor).speed(0.01).range(faixa));
        }
    });
}

/// Como uma entrada aparece na tela, com o nome que o controle ligado usa.
fn rotulo(entrada: &str, marca: Marca) -> String {
    if TECLAS.iter().any(|t| t.0 == entrada) || BOTOES.iter().any(|b| b.0 == entrada) {
        entrada.to_string()
    } else {
        format!("Controle: {}", marca.rotulo(entrada))
    }
}

/// A ação que espera uma entrada: (número dela, quadro em que começou).
type Captura = Option<(usize, u64)>;

/// As ações que os scripts consultam em `jogo.acao.nome`. Devolve se está
/// esperando a pessoa apertar algo.
fn mapa_de_entrada(ui: &mut egui::Ui, acoes: &mut Vec<Acao>, entradas: &Entradas) -> bool {
    ui.label(tema::titulo("Mapa de entrada"));
    ui.weak("No script: jogo.acao.pular, jogo.apertou_acao.pular, jogo.valor.frente.");
    let marca = entradas.marca;
    let id = egui::Id::new("captura_de_entrada");
    let mut captura: Captura = ui.data(|d| d.get_temp(id)).flatten();
    if let Some((acao, inicio)) = captura {
        ui.ctx().request_repaint();
        let mut cancelou = false;
        let mouse_no_botao = ui
            .horizontal(|ui| {
                ui.colored_label(
                    tema::paleta().destaque,
                    "Aperte uma tecla, botão do mouse ou do controle…",
                );
                let botao = ui.button("Cancelar captura");
                cancelou = botao.clicked();
                botao.contains_pointer()
            })
            .inner;
        // O que abriu a captura ainda pode estar apertado neste quadro.
        let novo = ui.ctx().cumulative_frame_nr() > inicio + 1;
        if cancelou {
            captura = None;
        } else if novo && let Some(entrada) = entradas.apertada_agora(mouse_no_botao) {
            if let Some(acao) = acoes.get_mut(acao)
                && !acao.entradas.contains(&entrada)
            {
                acao.entradas.push(entrada);
            }
            captura = None;
        }
    }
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
                            .button(format!("{} ×", rotulo(entrada, marca)))
                            .on_hover_text("Tirar")
                            .clicked()
                        {
                            tirar = Some(n);
                        }
                    }
                    if let Some(n) = tirar {
                        acao.entradas.remove(n);
                    }
                    if ui
                        .small_button("Capturar")
                        .on_hover_text("Aperte a tecla ou o botão para acrescentar")
                        .clicked()
                    {
                        captura = Some((i, ui.ctx().cumulative_frame_nr()));
                    }
                    ui.menu_button("+", |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(240.0)
                            .show(ui, |ui| {
                                let botoes = BOTOES.iter().map(|b| b.0);
                                let teclas = TECLAS.iter().map(|t| t.0);
                                let controle = CONTROLE.iter().map(|c| c.0);
                                for nome in botoes.chain(controle).chain(teclas) {
                                    if ui.button(rotulo(nome, marca)).clicked() {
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
    if ui
        .button("Acrescentar o controle às ações padrão")
        .on_hover_text("frente, tras, esquerda, direita, pular e atirar")
        .clicked()
    {
        completar_com_controle(acoes);
    }
    ui.data_mut(|d| d.insert_temp(id, captura));
    captura.is_some()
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
