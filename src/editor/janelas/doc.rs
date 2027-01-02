//! Modais de Documentação rápida e API dos scripts.

use bevy_egui::egui;

use super::super::{ajuda, tema};

/// Seções do guia rápido exibidas no modal Documentação.
const SECOES_DOC: &[(&str, &[(&str, &str)])] = &[
    (
        "Vista da cena e câmera",
        &[
            (
                "Navegar",
                "Botão direito gira · Botão do meio desliza · Rolagem aproxima · F foca o selecionado.",
            ),
            (
                "Ferramentas",
                "T setas e anéis · W mover · E girar · R escalar. Com Ctrl, o arrasto anda em passos (ajuste em Editar > Preferências).",
            ),
            (
                "Orientação",
                "Clique em um eixo no gizmo do canto superior direito para olhar exatamente daquele lado.",
            ),
        ],
    ),
    (
        "Seleção e edição",
        &[
            (
                "Múltiplos",
                "Ctrl+clique põe ou tira um objeto · Shift+clique acrescenta (na Hierarquia, pega o trecho). Mover, girar, escalar, copiar e excluir valem para todos.",
            ),
            (
                "Atalhos",
                "Ctrl+S salva · Ctrl+Z desfaz · Ctrl+Y refaz · Ctrl+C/X/V copia, recorta e cola · Ctrl+D duplica · Del exclui.",
            ),
        ],
    ),
    (
        "Jogo (Play)",
        &[(
            "Testar",
            "Ctrl+P inicia e para o Play. Tudo o que mudar durante o Play é desfeito ao parar.",
        )],
    ),
    (
        "Hierarquia e Prefabs",
        &[
            (
                "Parentesco",
                "Arraste um objeto sobre outro para torná-lo filho; arraste até o nome da cena para soltar.",
            ),
            (
                "Prefabs",
                "Arraste da Hierarquia para o Projeto para criar um prefab (suporta aninhamento). Arraste o prefab para a vista ou Hierarquia para instanciar cópias (nome em azul). Ao salvar uma cópia alterada, o editor pergunta se as outras mudam também.",
            ),
        ],
    ),
    (
        "Projeto, Assets e Modelos 3D",
        &[
            (
                "Arrastar",
                "Arraste material ou script para um objeto ou Inspetor, áudio para uma Fonte de áudio e cena para a vista para abri-la.",
            ),
            (
                "Modelos 3D",
                "Assets > Importar aceita .glb, .gltf e .obj (convertido automaticamente para .glb); arraste o modelo para a vista.",
            ),
        ],
    ),
    (
        "Scripts e Depurador",
        &[
            (
                "Abrir e salvar",
                "Dois cliques no Projeto (ou no ícone do objeto na Hierarquia) abrem no painel Script. Ctrl+S salva (o Play também) · Ctrl+W fecha.",
            ),
            (
                "Edição",
                "Ctrl+F busca · F3 próximo · Ctrl+H substitui · Ctrl+Shift+F busca/substitui em todos os scripts · Ctrl+L vai à linha · Ctrl+K comenta · Tab/Shift+Tab indentam.",
            ),
            (
                "Produtividade",
                "Autocompletar ao digitar ou Ctrl+Espaço (Enter/Tab aceita) · Alt+Cima/Baixo move linhas · Ctrl+Shift+D duplica · Ctrl+Shift+K apaga · F1 abre a ajuda da função sob o cursor.",
            ),
            (
                "Dobras e marcas",
                "Ctrl+Shift+[ dobra e Ctrl+Shift+] desdobra o bloco (ou clique na margem) · Ctrl+F2 marca a linha · F2/Shift+F2 navegam pelos marcadores.",
            ),
            (
                "Depuração",
                "Clique à esquerda do número da linha para pôr um ponto de parada. Durante o Play, o jogo pausa e F9/F10/F11 percorrem os passos; F12 continua.",
            ),
        ],
    ),
    (
        "Eventos, Áudio e Animação",
        &[
            (
                "Eventos",
                "Na aba Eventos, dois cliques ligam um evento a uma ação pronta (sem script) ou a uma função criada automaticamente no script do alvo.",
            ),
            (
                "Áudio",
                "Importe .ogg, .wav, .mp3 ou .flac e adicione uma Fonte de áudio (grupo do mixer, volume, tom, entrada/saída e Som 3D). Para um efeito avulso, sem objeto, use tocar_audio() no script. O mixer fica em Editar > Configurações do projeto.",
            ),
            (
                "Animação",
                "O painel Animador (menu Janela) monta estados, misturas, transições e camadas sem script, além dos clipes de quadros-chave no Inspetor.",
            ),
        ],
    ),
    (
        "2D, Cenário e Ferramentas",
        &[
            (
                "Jogos 2D",
                "Sprites em camadas com animação por folha, Mapa de blocos (tilemap) com colisão mesclada e câmera ortográfica.",
            ),
            (
                "Terreno e luz",
                "Pincéis de relevo, camadas e vegetação no cenário, Trechos carregados por distância e cálculo de luz pré-assada.",
            ),
            (
                "Traduções",
                "Painel Traduções edita idiomas em assets/idiomas/*.ron; use @chave nos textos de interface.",
            ),
            (
                "Extensões e MCP",
                "Extensões em assets/extensoes/*.rhai aparecem no menu Extensões. Em Acesso para IAs (MCP), uma IA local lê e edita o projeto com suporte a Ctrl+Z.",
            ),
        ],
    ),
    (
        "Build do jogo",
        &[(
            "Exportação",
            "Arquivo > Build do jogo exporta para este sistema, Windows (.exe), Web (WebAssembly + index.html) e Android (.apk ARM64). A primeira compilação pode levar alguns minutos.",
        )],
    ),
];

/// A seção dos scripts do guia do projeto, para não haver duas cópias.
pub(crate) fn api_dos_scripts() -> &'static str {
    let guia = include_str!("../../../AGENTS.md");
    let secao = guia.split("## API dos scripts").nth(1).unwrap_or_default();
    secao.split("\n## ").next().unwrap_or_default().trim()
}

fn id_busca_doc() -> egui::Id {
    egui::Id::new("modal_doc_busca")
}

fn id_busca_api() -> egui::Id {
    egui::Id::new("modal_api_busca")
}

fn id_secao_api() -> egui::Id {
    egui::Id::new("modal_api_secao")
}

pub(super) fn limpar_estado_docs(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<String>(id_busca_doc());
        d.remove::<String>(id_busca_api());
        d.remove::<usize>(id_secao_api());
    });
}

/// Barra de busca reutilizável para Documentação e API dos scripts.
fn barra_de_busca(ui: &mut egui::Ui, id: egui::Id, texto: &mut String, dica: &str) {
    ui.horizontal(|ui| {
        let largura = if texto.is_empty() {
            ui.available_width()
        } else {
            (ui.available_width() - 30.0).max(120.0)
        };
        ui.add_sized(
            [largura, 26.0],
            egui::TextEdit::singleline(texto)
                .id(id.with("campo"))
                .hint_text(dica)
                .margin(egui::Margin::symmetric(8, 4)),
        );
        if !texto.is_empty() && tema::botao_fechar(ui, 24.0, "Limpar busca").clicked() {
            texto.clear();
        }
    });
}

fn casa_busca(texto: &str, agulha: &str) -> bool {
    agulha.is_empty() || texto.to_lowercase().contains(agulha)
}

/// Modal da Documentação estruturado em cartões com busca e rolagem.
/// Devolve `(fechar, abrir_api)`.
pub(super) fn modal_documentacao(ui: &mut egui::Ui, ctx: &egui::Context) -> (bool, bool) {
    let mut fechar = tema::cabecalho_modal(
        ui,
        "Documentação",
        Some("Guia rápido e atalhos do editor"),
        true,
    );
    let mut abrir_api = false;

    let id_busca = id_busca_doc();
    let mut busca: String = ctx.data(|d| d.get_temp(id_busca)).unwrap_or_default();
    barra_de_busca(ui, id_busca, &mut busca, "Filtrar tópicos e atalhos...");
    let agulha = busca.trim().to_lowercase();
    ctx.data_mut(|d| d.insert_temp(id_busca, busca));

    ui.add_space(10.0);
    let altura = tema::altura_corpo_modal(ctx, 520.0, 230.0);
    let cores = tema::paleta();
    let mut encontrou = false;

    egui::ScrollArea::vertical()
        .id_salt("doc_scroll")
        .max_height(altura)
        .show(ui, |ui| {
            for (titulo, itens) in SECOES_DOC {
                let titulo_casa = casa_busca(titulo, &agulha);
                let visiveis: Vec<&(&str, &str)> = itens
                    .iter()
                    .filter(|(rotulo, desc)| {
                        titulo_casa || casa_busca(rotulo, &agulha) || casa_busca(desc, &agulha)
                    })
                    .collect();
                if visiveis.is_empty() {
                    continue;
                }
                encontrou = true;
                tema::secao_modal(ui, titulo, |ui| {
                    for (i, (rotulo, desc)) in visiveis.iter().enumerate() {
                        if i > 0 {
                            ui.add_space(6.0);
                        }
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            ui.allocate_ui_with_layout(
                                egui::vec2(126.0, 0.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    tema::selo(ui, rotulo, cores.selecao, cores.destaque);
                                },
                            );
                            ui.add(egui::Label::new(*desc).wrap());
                        });
                    }
                });
                ui.add_space(8.0);
            }
            if !encontrou {
                ui.add_space(16.0);
                ui.vertical_centered(|ui| {
                    ui.weak("Nenhum tópico encontrado para essa busca.");
                });
            }
        });

    tema::rodape_modal_dividido(
        ui,
        |ui| {
            if tema::botao_secundario(ui, "API dos scripts").clicked() {
                abrir_api = true;
            }
        },
        |ui| {
            fechar |= tema::botao_secundario(ui, "Fechar").clicked();
        },
    );
    (fechar, abrir_api)
}

/// Modal da API dos scripts com índice lateral, busca e renderização Markdown/Rhai.
pub(super) fn modal_api_dos_scripts(ui: &mut egui::Ui, ctx: &egui::Context) -> bool {
    let mut fechar = tema::cabecalho_modal(
        ui,
        "API dos scripts",
        Some("Referência completa de funções, eventos e propriedades em Rhai"),
        true,
    );

    let todas = ajuda::secoes(api_dos_scripts());
    let id_busca = id_busca_api();
    let id_secao = id_secao_api();
    let mut busca: String = ctx.data(|d| d.get_temp(id_busca)).unwrap_or_default();
    let mut selecionada: usize = ctx.data(|d| d.get_temp(id_secao)).unwrap_or(0); // 0 = todas

    barra_de_busca(
        ui,
        id_busca,
        &mut busca,
        "Buscar função, propriedade ou tema (ex.: raio, animar, jogo.tecla)...",
    );
    let agulha = busca.trim().to_lowercase();

    let filtradas: Vec<(usize, &ajuda::Secao)> = todas
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            agulha.is_empty() || casa_busca(&s.titulo, &agulha) || casa_busca(&s.corpo, &agulha)
        })
        .collect();

    if selecionada > 0 && !filtradas.iter().any(|(i, _)| i + 1 == selecionada) {
        selecionada = 0;
    }

    ui.add_space(4.0);
    if !agulha.is_empty() {
        ui.label(
            egui::RichText::new(format!("{} seção(ões) encontrada(s)", filtradas.len()))
                .size(11.5)
                .color(tema::paleta().fraco),
        );
    }
    ui.add_space(6.0);

    let altura = tema::altura_corpo_modal(ctx, 540.0, 240.0);
    let cores = tema::paleta();
    let total = ui.available_width();
    let duas_colunas = total >= 620.0;

    if duas_colunas {
        let larg_indice = 210.0;
        let larg_conteudo = (total - larg_indice - 25.0).max(200.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            // Índice lateral de seções.
            ui.allocate_ui_with_layout(
                egui::vec2(larg_indice, altura),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_max_width(larg_indice);
                    egui::ScrollArea::vertical()
                        .id_salt("api_indice")
                        .max_width(larg_indice)
                        .max_height(altura)
                        .show(ui, |ui| {
                            let todas_ativas = selecionada == 0;
                            if botao_indice(ui, "Todas as seções", todas_ativas) {
                                selecionada = 0;
                            }
                            ui.add_space(4.0);
                            tema::linha(ui);
                            ui.add_space(4.0);
                            for (idx, secao) in &filtradas {
                                let ativa = selecionada == idx + 1;
                                if botao_indice(ui, &secao.titulo, ativa) {
                                    selecionada = idx + 1;
                                }
                            }
                        });
                },
            );

            // Separador vertical fino.
            let (linha_rect, _) =
                ui.allocate_exact_size(egui::vec2(1.0, altura), egui::Sense::hover());
            ui.painter().rect_filled(linha_rect, 0.0, cores.borda);

            // Conteúdo da direita.
            ui.allocate_ui_with_layout(
                egui::vec2(larg_conteudo, altura),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    desenhar_conteudo_api(
                        ui,
                        &filtradas,
                        selecionada,
                        &busca,
                        larg_conteudo,
                        altura,
                    );
                },
            );
        });
    } else {
        let atual_label = if selecionada == 0 {
            "Todas as seções".to_string()
        } else {
            todas
                .get(selecionada - 1)
                .map_or("Todas as seções".to_string(), |s| s.titulo.clone())
        };
        egui::ComboBox::from_id_salt("api_secao_combo")
            .width(ui.available_width())
            .selected_text(atual_label)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut selecionada, 0, "Todas as seções");
                for (idx, secao) in &filtradas {
                    ui.selectable_value(&mut selecionada, idx + 1, &secao.titulo);
                }
            });
        ui.add_space(6.0);
        desenhar_conteudo_api(
            ui,
            &filtradas,
            selecionada,
            &busca,
            total,
            (altura - 30.0).max(120.0),
        );
    }

    ctx.data_mut(|d| {
        d.insert_temp(id_busca, busca);
        d.insert_temp(id_secao, selecionada);
    });

    tema::rodape_modal_dividido(
        ui,
        |ui| {
            ui.weak("Dica: no painel Script, aperte F1 sobre uma função para ajuda rápida.");
        },
        |ui| {
            fechar |= tema::botao_secundario(ui, "Fechar").clicked();
        },
    );
    fechar
}

fn botao_indice(ui: &mut egui::Ui, texto: &str, ativa: bool) -> bool {
    let cores = tema::paleta();
    let cor_texto = if ativa { cores.destaque } else { cores.texto };
    let mut botao = egui::Button::new(egui::RichText::new(texto).size(12.5).color(cor_texto))
        .wrap_mode(egui::TextWrapMode::Truncate)
        .min_size(egui::vec2(ui.available_width(), 24.0))
        .corner_radius(5)
        .stroke(egui::Stroke::NONE);
    if ativa {
        botao = botao.fill(cores.selecao);
    } else {
        botao = botao.fill(egui::Color32::TRANSPARENT);
    }
    let resp = ui.add(botao).on_hover_text(texto);
    if resp.hovered() && !ativa {
        ui.painter()
            .rect_filled(resp.rect, 5.0, cores.botao.gamma_multiply(0.7));
    }
    resp.clicked()
}

fn desenhar_conteudo_api(
    ui: &mut egui::Ui,
    filtradas: &[(usize, &ajuda::Secao)],
    selecionada: usize,
    filtro: &str,
    largura: f32,
    altura: f32,
) {
    let agulha = filtro.trim();
    ui.set_max_width(largura);
    egui::ScrollArea::vertical()
        .id_salt(("api_conteudo", selecionada, agulha))
        .max_width(largura)
        .max_height(altura)
        .show(ui, |ui| {
            let exibir: Vec<&ajuda::Secao> = if selecionada == 0 {
                filtradas.iter().map(|(_, s)| *s).collect()
            } else {
                filtradas
                    .iter()
                    .filter(|(i, _)| i + 1 == selecionada)
                    .map(|(_, s)| *s)
                    .collect()
            };
            if exibir.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.weak("Nenhum trecho da API combina com a busca.");
                });
                return;
            }
            for secao in exibir {
                tema::secao_modal(ui, &secao.titulo, |ui| {
                    ajuda::desenhar_markdown(ui, &secao.corpo, agulha);
                });
                ui.add_space(8.0);
            }
        });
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
