//! Modal de configuração do servidor MCP (Acesso para IAs).

use bevy_egui::egui;

use super::tema;
use crate::{console::Console, mcp::Mcp, projeto::Projeto};

pub(super) fn acesso_para_ias(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    mcp: &mut Mcp,
    projeto: &Projeto,
    console: &mut Console,
) -> bool {
    let mut fechar = tema::cabecalho_modal(
        ui,
        "Acesso para IAs (MCP)",
        Some("Uma IA deste computador lê a cena, os arquivos, o Console e a vista"),
        true,
    );
    let cores = tema::paleta();
    let altura = tema::altura_corpo_modal(ctx, 420.0, 210.0);
    egui::ScrollArea::vertical()
        .id_salt("mcp_scroll")
        .min_scrolled_height(0.0)
        .max_height(altura)
        .show(ui, |ui| {
            tema::secao_modal(ui, "Estado do servidor", |ui| {
                ui.horizontal(|ui| {
                    if mcp.ativo() {
                        tema::selo(ui, "Ativo", cores.selecao, cores.sucesso);
                        ui.monospace(mcp.endereco());
                    } else {
                        tema::selo(ui, "Desligado", cores.botao, cores.fraco);
                        ui.label("Porta:");
                        ui.add(egui::DragValue::new(&mut mcp.acesso.porta).range(1024..=65535));
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let botao = if mcp.ativo() { "Desligar" } else { "Ligar" };
                    let clicou = if mcp.ativo() {
                        tema::botao_perigo(ui, botao, true).clicked()
                    } else {
                        tema::botao_destaque(ui, botao, true).clicked()
                    };
                    if clicou {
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
                    if !mcp.ativo()
                        && !mcp.acesso.token.is_empty()
                        && tema::botao_secundario(ui, "Gerar nova senha")
                            .on_hover_text("Os comandos antigos deixam de funcionar")
                            .clicked()
                    {
                        mcp.trocar_token();
                    }
                });
                if let Some(erro) = &mcp.erro {
                    ui.add_space(4.0);
                    ui.colored_label(cores.erro, erro);
                }
            });
            if mcp.ativo() {
                ui.add_space(8.0);
                tema::secao_modal(ui, "Permissões", |ui| {
                    let antes = mcp.permitir_alteracoes;
                    ui.checkbox(&mut mcp.permitir_alteracoes, "Permitir alterações");
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "A IA pode criar, mudar e excluir objetos e arquivos de assets/ \
                                 (o Ctrl+Z desfaz) e controlar o Play. Volta a ficar desligado \
                                 quando o editor fecha.",
                            )
                            .size(12.0)
                            .color(cores.fraco),
                        )
                        .wrap(),
                    );
                    if antes != mcp.permitir_alteracoes {
                        console.escrever(if antes {
                            "MCP: só leitura"
                        } else {
                            "MCP: alterações permitidas"
                        });
                    }
                });
                ui.add_space(8.0);
                tema::secao_modal(ui, "Como conectar", |ui| {
                    ui.label("Para conectar o Claude Code, rode na pasta em que você o usa:");
                    ui.add_space(4.0);
                    egui::Frame::new()
                        .fill(cores.campo)
                        .stroke(egui::Stroke::new(1.0, cores.borda))
                        .corner_radius(6)
                        .inner_margin(8)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let comando = egui::RichText::new(mcp.comando()).monospace();
                            ui.add(egui::Label::new(comando).wrap().selectable(true));
                        });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if tema::botao_secundario(ui, "Copiar comando").clicked() {
                            ui.ctx().copy_text(mcp.comando());
                        }
                        if tema::botao_secundario(ui, "Copiar .mcp.json")
                            .on_hover_text("Para quem não tem o comando claude no terminal")
                            .clicked()
                        {
                            ui.ctx().copy_text(mcp.configuracao_json());
                        }
                    });
                    ui.add_space(4.0);
                    ui.weak("O comando leva uma senha: não o publique nem o ponha no Git.");
                });
            }
        });
    tema::rodape_modal(ui, |ui| {
        fechar |= tema::botao_secundario(ui, "Fechar").clicked();
    });
    fechar
}
