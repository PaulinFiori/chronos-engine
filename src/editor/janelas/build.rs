//! Modal de exportação (Build do jogo).

use bevy_egui::egui;

use super::{Resposta, expandir, seletor, seletor::Alvo, tema};
use crate::{console::Console, exportar, projeto::Projeto};

pub(super) struct Estado<'a> {
    pub pasta: &'a mut String,
    pub plataforma: &'a mut exportar::Plataforma,
    pub nome: &'a str,
    pub modelo: &'a mut String,
    pub servidor: &'a mut bool,
}

fn formatar_mb(bytes: u64) -> String {
    if bytes < 1024 * 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

struct SecaoModelo<'a> {
    plataforma: exportar::Plataforma,
    rotulo_curto: &'a str,
    titulo: &'a str,
    dica_campo: &'a str,
    dica_ausente: String,
    alvos: &'a [(&'a str, Alvo)],
    instalado: bool,
}

fn secao_modelo(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    modelo: &mut String,
    build: &mut exportar::EstadoDoBuild,
    console: &mut Console,
    info: SecaoModelo<'_>,
) {
    let cores = tema::paleta();
    ui.add_space(8.0);
    tema::secao_modal(ui, info.titulo, |ui| {
        let ativo = build.download_em_andamento();
        if info.instalado {
            ui.horizontal(|ui| {
                tema::selo(
                    ui,
                    &format!("Modelo instalado (v{})", crate::inicio::VERSAO),
                    cores.selecao,
                    cores.sucesso,
                );
            });
        } else if let Some((plat, baixado, total)) = ativo
            && plat == info.plataforma
        {
            ctx.request_repaint();
            let fracao = if total > 0 {
                (baixado as f32 / total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let texto = if total > 0 && baixado >= total {
                "Instalando...".to_string()
            } else if total > 0 {
                format!("{} de {}", formatar_mb(baixado), formatar_mb(total))
            } else {
                "Conectando...".to_string()
            };
            ui.horizontal(|ui| {
                ui.add(
                    egui::ProgressBar::new(fracao)
                        .desired_width((ui.available_width() - 96.0).max(120.0))
                        .text(texto),
                );
                if tema::botao_secundario(ui, "Cancelar").clicked() {
                    build.cancelar_download_modelo();
                }
            });
        } else {
            ui.horizontal(|ui| {
                let livre = ativo.is_none();
                let rotulo = format!(
                    "Baixar modelo {} (v{})",
                    info.rotulo_curto,
                    crate::inicio::VERSAO
                );
                if tema::botao_destaque(ui, &rotulo, livre).clicked()
                    && let Err(erro) = build.baixar_modelo(info.plataforma)
                {
                    console.escrever(format!("Erro ao baixar modelo: {erro}"));
                }
            });
            if let Some(erro) = build.erro_download_modelo(info.plataforma) {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(egui::RichText::new(erro).size(12.0).color(cores.erro)).wrap(),
                );
            }
        }
        ui.add_space(6.0);
        ui.weak("Ou escolha um modelo local manualmente:");
        seletor::campo(
            ui,
            modelo,
            info.dica_campo,
            info.alvos,
            crate::config::casa(),
        );
        ui.add(
            egui::Label::new(
                egui::RichText::new(info.dica_ausente)
                    .size(11.5)
                    .color(cores.fraco),
            )
            .wrap(),
        );
    });
}

pub(super) fn desenhar(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    estado: &mut Estado<'_>,
    projeto: &Projeto,
    console: &mut Console,
    build: &mut exportar::EstadoDoBuild,
) -> (bool, Option<Resposta>) {
    build.atualizar();
    let Estado {
        pasta,
        plataforma,
        nome,
        modelo,
        servidor,
    } = estado;
    let pasta = &mut **pasta;
    let plataforma = &mut **plataforma;
    let nome = *nome;
    let modelo = &mut **modelo;
    let mut fechar = false;
    let mut resposta = None;
    fechar |= tema::cabecalho_modal(
        ui,
        "Build do jogo",
        Some("Exporta o jogo pronto para distribuição"),
        true,
    );
    let mut enter = false;
    let altura = tema::altura_corpo_modal(ctx, 440.0, 210.0);
    egui::ScrollArea::vertical()
        .id_salt("build_scroll")
        .min_scrolled_height(0.0)
        .max_height(altura)
        .show(ui, |ui| {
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
                let padrao_antes = exportar::pasta_sugerida(&projeto.raiz, nome, antes)
                    .to_string_lossy()
                    .into_owned();
                if pasta.trim() == padrao_antes {
                    *pasta = exportar::pasta_sugerida(&projeto.raiz, nome, *plataforma)
                        .to_string_lossy()
                        .into_owned();
                }
            }
            ui.add_space(4.0);
            let descricao = if plataforma.e_web() {
                "Gera index.html, WebAssembly (.wasm) e assets para navegador."
            } else if plataforma.e_android() {
                "Gera um .apk ARM64 assinado (debug) para celulares Android."
            } else if plataforma.e_windows_cruzado() {
                "Gera o jogo com executável .exe e assets para Windows."
            } else {
                "Executável e assets, para este sistema operacional."
            };
            ui.add(egui::Label::new(descricao).wrap());
            ui.add_space(8.0);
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
            enter = !pasta.trim().is_empty()
                && campo.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter));

            if plataforma.e_web() {
                let instalado = exportar::modelo_web_padrao_valido(None);
                let dica = if instalado {
                    "Em branco usa o modelo padrão já instalado.".to_string()
                } else if exportar::rodando_do_codigo() {
                    format!(
                        "Em branco: compila {} + wasm-bindgen (ou baixa pelo botão acima).",
                        exportar::ALVO_WEB
                    )
                } else {
                    format!(
                        "Pasta com editor.ron, chronos_jogo.js e .wasm da versão {}.",
                        crate::inicio::VERSAO
                    )
                };
                secao_modelo(
                    ui,
                    ctx,
                    modelo,
                    build,
                    console,
                    SecaoModelo {
                        plataforma: exportar::Plataforma::Web,
                        rotulo_curto: "Web",
                        titulo: "Modelo Web",
                        dica_campo: "Em branco usa o modelo padrão ou compila wasm32",
                        dica_ausente: dica,
                        alvos: &[("Pasta...", Alvo::Pasta)],
                        instalado,
                    },
                );
            } else if plataforma.e_android() {
                let instalado = exportar::modelo_android_padrao_valido(None);
                let dica = if instalado {
                    "Em branco usa o modelo padrão instalado (empacota com o Android SDK)."
                        .to_string()
                } else if exportar::rodando_do_codigo() {
                    "Em branco: compila ARM64 com cargo-ndk + Android SDK em ~/Android/Sdk (ou baixa pelo botão acima)."
                        .to_string()
                } else {
                    format!(
                        "Pasta com editor.ron e libchronos_engine.so ARM64 da versão {} (requer Android SDK).",
                        crate::inicio::VERSAO
                    )
                };
                secao_modelo(
                    ui,
                    ctx,
                    modelo,
                    build,
                    console,
                    SecaoModelo {
                        plataforma: exportar::Plataforma::Android,
                        rotulo_curto: "Android",
                        titulo: "Modelo Android",
                        dica_campo: "Em branco usa o modelo padrão ou compila com cargo-ndk",
                        dica_ausente: dica,
                        alvos: &[
                            ("Pasta...", Alvo::Pasta),
                            ("Arquivo...", Alvo::Arquivo(&["so"])),
                        ],
                        instalado,
                    },
                );
            } else if plataforma.e_windows_cruzado() {
                let instalado = exportar::modelo_windows_padrao_valido(None);
                let dica = if instalado {
                    "Em branco usa o modelo padrão já instalado.".to_string()
                } else if exportar::rodando_do_codigo() {
                    format!(
                        "Em branco: compila com cargo-xwin ({}) ou baixa pelo botão acima.",
                        exportar::ALVO_WINDOWS
                    )
                } else {
                    format!(
                        "Pasta com editor.ron ou chronos_engine.exe da versão {}.",
                        crate::inicio::VERSAO
                    )
                };
                secao_modelo(
                    ui,
                    ctx,
                    modelo,
                    build,
                    console,
                    SecaoModelo {
                        plataforma: exportar::Plataforma::Windows,
                        rotulo_curto: "Windows",
                        titulo: "Modelo Windows",
                        dica_campo: "Em branco usa o modelo padrão ou cargo-xwin",
                        dica_ausente: dica,
                        alvos: &[
                            ("Pasta...", Alvo::Pasta),
                            ("Arquivo...", Alvo::Arquivo(&["exe"])),
                        ],
                        instalado,
                    },
                );
            }
            if plataforma.tem_servidor() {
                ui.add_space(8.0);
                ui.checkbox(servidor, "Servidor dedicado (sem janela)")
                    .on_hover_text(
                        "O jogo abre sem tela, hospeda na porta configurada em Multiplayer \
                         e escreve o Console no terminal.",
                    );
            }
        });
    let preenchido = !pasta.trim().is_empty();
    let mut construir = enter;
    tema::rodape_modal(ui, |ui| {
        construir |= tema::botao_destaque(ui, "Construir", preenchido).clicked();
        fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
    });
    if construir {
        let destino = expandir(pasta.trim());
        let modelo_escolhido = (!modelo.trim().is_empty()).then(|| expandir(modelo.trim()));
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
                    servidor: **servidor && plataforma.tem_servidor(),
                });
            }
            Err(erro) => console.escrever(format!("Erro: {erro}")),
        }
        fechar = true;
    }
    (fechar, resposta)
}
