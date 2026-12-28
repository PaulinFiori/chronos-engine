//! Modal de exportação (Build do jogo).

use bevy_egui::egui;

use super::{Resposta, expandir, seletor, seletor::Alvo, tema};
use crate::{console::Console, exportar, projeto::Projeto};

pub(super) struct Estado<'a> {
    pub pasta: &'a mut String,
    pub plataforma: &'a mut exportar::Plataforma,
    pub nome: &'a str,
    pub modelo: &'a mut String,
}

pub(super) fn desenhar(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    estado: &mut Estado<'_>,
    projeto: &Projeto,
    console: &mut Console,
) -> (bool, Option<Resposta>) {
    let Estado {
        pasta,
        plataforma,
        nome,
        modelo,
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
    let altura = tema::altura_corpo_modal(ctx, 420.0, 210.0);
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
                                *pasta =
                                    exportar::pasta_sugerida(&projeto.raiz, nome, *plataforma)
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
                            ui.add_space(8.0);
                            ui.weak(
                                "Modelo Web (opcional: pasta com editor.ron, chronos_jogo.js e .wasm)",
                            );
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
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(dica)
                                        .size(12.0)
                                        .color(tema::paleta().fraco),
                                )
                                .wrap(),
                            );
                        } else if plataforma.e_android() {
                            ui.add_space(8.0);
                            ui.weak(
                                "Modelo Android (opcional: pasta com editor.ron e libchronos_engine.so ARM64)",
                            );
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
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(dica)
                                        .size(12.0)
                                        .color(tema::paleta().fraco),
                                )
                                .wrap(),
                            );
                        } else if plataforma.e_windows_cruzado() {
                            ui.add_space(8.0);
                            ui.weak(
                                "Modelo Windows (opcional: pasta com editor.ron ou chronos_engine.exe)",
                            );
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
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(dica)
                                        .size(12.0)
                                        .color(tema::paleta().fraco),
                                )
                                .wrap(),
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
                });
            }
            Err(erro) => console.escrever(format!("Erro: {erro}")),
        }
        fechar = true;
    }
    (fechar, resposta)
}
