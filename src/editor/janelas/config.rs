//! Modais de Preferências do editor e Configurações do projeto.

use bevy_egui::egui;

use super::{Resposta, tema};
use crate::rede::comp::{ConfigDaRede, JOGADORES_MAXIMOS};
use crate::{
    audio::{Grupo, Volumes},
    config::{ConfigDoProjeto, Preferencias},
    entrada::{Acao, BOTOES, CONTROLE, Entradas, Marca, TECLAS, completar_com_controle},
    navegacao::ConfigDaNavegacao,
    projeto::{Item, Projeto},
    ui::carregamento::Carregamento,
};

pub(super) fn limpar_captura(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Captura>(egui::Id::new("captura_de_entrada")));
}

pub(super) fn preferencias(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    p: &mut Preferencias,
) -> (bool, Option<Resposta>) {
    let mut fechar = false;
    let mut resposta = None;
    fechar |= tema::cabecalho_modal(
        ui,
        "Preferências",
        Some("Valem para o editor, neste computador"),
        true,
    );
    let altura = tema::altura_corpo_modal(ctx, 440.0, 210.0);
    egui::ScrollArea::vertical()
        .id_salt("preferencias_scroll")
        .max_height(altura)
        .show(ui, |ui| {
            tema::secao_modal(ui, "Aparência", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Tema");
                    let destaque = tema::paleta().destaque;
                    tema::segmentos(ui, &mut p.tema, &tema::Tema::OPCOES, destaque);
                });
                ui.add(egui::Slider::new(&mut p.escala, 0.75..=2.0).text("Escala"));
                ui.checkbox(&mut p.grade, "Mostrar grade");
            });
            ui.add_space(8.0);
            tema::secao_modal(ui, "Câmera e encaixe", |ui| {
                let faixa = 0.2..=3.0;
                ui.add(
                    egui::Slider::new(&mut p.sensibilidade, faixa.clone()).text("Giro da câmera"),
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
            });
            ui.add_space(8.0);
            tema::secao_modal(ui, "Editor externo de scripts (opcional)", |ui| {
                ui.add_sized(
                    [ui.available_width(), 26.0],
                    egui::TextEdit::singleline(&mut p.editor_externo)
                        .hint_text("Padrão do sistema (ex.: code -r)")
                        .margin(egui::Margin::symmetric(8, 4)),
                );
            });
        });
    let mut restaurar = false;
    let mut salvar = false;
    tema::rodape_modal_dividido(
        ui,
        |ui| {
            restaurar = tema::botao_secundario(ui, "Restaurar padrões").clicked();
        },
        |ui| {
            salvar = tema::botao_destaque(ui, "Salvar", true).clicked();
            fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
        },
    );
    if restaurar {
        *p = Preferencias::default();
    }
    if salvar {
        resposta = Some(Resposta::Preferencias(p.clone()));
        fechar = true;
    }
    (fechar, resposta)
}

pub(super) fn configuracoes(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    c: &mut ConfigDoProjeto,
    projeto: &Projeto,
    entradas: &Entradas,
) -> (bool, Option<Resposta>, bool) {
    let mut fechar = false;
    let mut resposta = None;
    let mut capturando = false;
    fechar |= tema::cabecalho_modal(
        ui,
        "Configurações do projeto",
        Some("Gravadas em assets/projeto.ron"),
        true,
    );
    let altura = tema::altura_corpo_modal(ctx, 560.0, 200.0);
    egui::ScrollArea::vertical()
                    .id_salt("config_scroll")
                    .max_height(altura)
                    .show(ui, |ui| {
                        tema::secao_modal(ui, "Geral", |ui| {
                            egui::Grid::new("config")
                                .num_columns(2)
                                .spacing([12.0, 6.0])
                                .show(ui, |ui| {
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
                                        ui.add(
                                            egui::DragValue::new(&mut c.largura).range(320..=7680),
                                        );
                                        ui.label("×");
                                        ui.add(
                                            egui::DragValue::new(&mut c.altura).range(240..=4320),
                                        );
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
                                                ui.selectable_value(
                                                    &mut c.icone,
                                                    img.clone(),
                                                    img,
                                                );
                                            }
                                        });
                                    ui.end_row();
                                    ui.label("Orientação (Android)");
                                    tema::segmentos(
                                        ui,
                                        &mut c.orientacao_android,
                                        &[
                                            (
                                                crate::config::OrientacaoAndroid::Horizontal,
                                                "Horizontal",
                                            ),
                                            (
                                                crate::config::OrientacaoAndroid::Vertical,
                                                "Vertical",
                                            ),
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
                                        .on_hover_text(
                                            "0 desliga. O que brilha é o que passa do branco, como partículas com Brilho alto",
                                        );
                                    ui.end_row();
                                    ui.label("Comprimir texturas");
                                    ui.checkbox(&mut c.comprimir_texturas, "BC1/BC3")
                                        .on_hover_text(
                                            "Gasta 4 a 8 vezes menos memória de vídeo, com perdas. Não vale para arte pixelada nem onde a placa não aceita",
                                        );
                                    ui.end_row();
                                    ui.label("Envio à placa por quadro");
                                    ui.add(
                                        egui::DragValue::new(&mut c.envio_por_quadro_mb)
                                            .suffix(" MB")
                                            .range(0..=1024),
                                    )
                                    .on_hover_text("0 não limita. Um limite evita engasgos ao carregar trechos");
                                    ui.end_row();
                                    ui.label("Limite de operações (scripts)");
                                    ui.add(
                                        egui::DragValue::new(&mut c.limite_de_operacoes)
                                            .speed(5_000)
                                            .range(
                                                crate::config::LIMITE_DE_OPERACOES_MIN
                                                    ..=crate::config::LIMITE_DE_OPERACOES_MAX,
                                            ),
                                    )
                                    .on_hover_text(
                                        "Máximo de operações Rhai por chamada de script (protege contra laço infinito; padrão 100000)",
                                    );
                                    ui.end_row();
                                });
                        });
                        ui.add_space(8.0);
                        tema::secao_modal(ui, "Mixer de áudio", |ui| mixer(ui, &mut c.mixer));
                        ui.add_space(8.0);
                        tema::secao_modal(ui, "Fonte da interface do jogo", |ui| {
                            super::super::tipografia::escolher(
                                ui,
                                "tipografia_padrao",
                                projeto,
                                &mut c.tipografia_padrao,
                                "Noto Sans (da engine)",
                            );
                            ui.weak("Vale para os textos sem fonte própria.");
                        });
                        tema::secao_modal(ui, "Tela de carregamento", |ui| {
                            carregamento(ui, &mut c.carregamento, projeto);
                        });
                        ui.add_space(8.0);
                        tema::secao_modal(ui, "Área navegável", |ui| {
                            navegacao(ui, &mut c.navegacao);
                        });
                        ui.add_space(8.0);
                        tema::secao_modal(ui, "Multiplayer", |ui| multiplayer(ui, &mut c.rede));
                        ui.add_space(8.0);
                        tema::secao_modal(ui, "Scripts globais", |ui| {
                            scripts_globais(ui, &mut c.scripts_globais, projeto);
                        });
                        ui.add_space(8.0);
                        tema::secao_modal(ui, "Eventos do projeto", |ui| {
                            eventos_do_projeto(ui, &mut c.eventos);
                        });
                        ui.add_space(8.0);
                        tema::secao_modal(ui, "Mapa de entrada", |ui| {
                            capturando = mapa_de_entrada(ui, &mut c.acoes, entradas);
                        });
                    });
    tema::rodape_modal(ui, |ui| {
        if tema::botao_destaque(ui, "Salvar", true).clicked() {
            resposta = Some(Resposta::Configuracoes(Box::new(c.clone())));
            fechar = true;
        }
        fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
    });
    (fechar, resposta, capturando)
}

/// O equilíbrio entre os grupos de som; o jogador tem o volume dele por cima.
fn mixer(ui: &mut egui::Ui, volumes: &mut Volumes) {
    ui.weak("Volume de cada grupo no jogo. A Fonte de áudio escolhe o grupo.");
    ui.add_space(4.0);
    for grupo in Grupo::TODOS {
        let volume = volumes.de_mut(grupo);
        ui.add(egui::Slider::new(volume, 0.0..=1.0).text(grupo.nome()));
    }
}

/// A tela mostrada enquanto a cena nova carrega.
fn carregamento(ui: &mut egui::Ui, c: &mut Carregamento, projeto: &Projeto) {
    ui.checkbox(&mut c.ligada, "Mostrar na troca de cena");
    if !c.ligada {
        return;
    }
    ui.add_space(4.0);
    egui::Grid::new("carregamento")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label("Texto");
            ui.text_edit_singleline(&mut c.texto);
            ui.end_row();
            ui.label("Cor");
            super::super::inspetor::editar_cor(ui, &mut c.cor);
            ui.end_row();
            ui.label("Imagem");
            let atual = (!c.imagem.is_empty()).then(|| c.imagem.clone());
            let imagens = projeto.todos(Item::Imagem);
            if let Some(nova) =
                super::super::inspetor::escolher(ui, "carregamento", atual, imagens, false)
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
    ui.weak("Valem em todas as cenas. Os valores deles: jogo.global.nome.");
    ui.add_space(4.0);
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

/// Os eventos que aparecem nas listas da aba Eventos.
fn eventos_do_projeto(ui: &mut egui::Ui, eventos: &mut Vec<String>) {
    let mut tirar = None;
    ui.horizontal_wrapped(|ui| {
        for (i, evento) in eventos.iter_mut().enumerate() {
            ui.add(egui::TextEdit::singleline(evento).desired_width(110.0));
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

/// O tamanho do inimigo que a área navegável considera.
fn multiplayer(ui: &mut egui::Ui, r: &mut ConfigDaRede) {
    egui::Grid::new("multiplayer")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Porta");
            ui.add(egui::DragValue::new(&mut r.porta).range(1024..=65535));
            ui.end_row();
            ui.label("Máximo de jogadores");
            ui.add(egui::DragValue::new(&mut r.max_jogadores).range(1..=JOGADORES_MAXIMOS));
            ui.end_row();
            ui.label("Envios por segundo");
            ui.add(egui::DragValue::new(&mut r.taxa).range(5..=60))
                .on_hover_text("Quantas vezes por segundo o anfitrião manda o que mudou");
            ui.end_row();
            ui.label("Atraso da interpolação");
            ui.add(
                egui::DragValue::new(&mut r.atraso_ms)
                    .range(0..=500)
                    .suffix(" ms"),
            );
            ui.end_row();
            ui.label("Guardar a vaga de quem cai");
            ui.add(
                egui::DragValue::new(&mut r.reconexao)
                    .range(0..=600)
                    .suffix(" s"),
            );
            ui.end_row();
            ui.label("Entrar no meio da partida");
            ui.checkbox(&mut r.entrar_no_meio, "");
            ui.end_row();
            ui.label("Servidor começa quando todos prontos");
            ui.checkbox(&mut r.iniciar_quando_prontos, "");
            ui.end_row();
            ui.label("Servidor de encontro");
            ui.add(
                egui::TextEdit::singleline(&mut r.encontro).hint_text("encontro.exemplo.com:41800"),
            )
            .on_hover_text("Dá códigos de sala. Vazio: só rede local e endereço direto.");
            ui.end_row();
        });
}

fn navegacao(ui: &mut egui::Ui, n: &mut ConfigDaNavegacao) {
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
    ui.weak("No script: jogo.acao.pular, jogo.apertou_acao.pular, jogo.valor.frente.");
    ui.add_space(4.0);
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
        .id_salt("mapa_de_entrada_scroll")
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
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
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
    });
    ui.data_mut(|d| d.insert_temp(id, captura));
    captura.is_some()
}
