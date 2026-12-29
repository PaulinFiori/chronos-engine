//! Modal de configuração do servidor MCP (Acesso para IAs).

use std::path::Path;

use bevy_egui::egui;
use chronos_ui::seletor::{self, Alvo};

use super::{expandir, tema};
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
                tema::secao_modal(ui, "Pastas para importar", |ui| {
                    pastas_liberadas(ui, mcp, console);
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

/// De onde a IA pode copiar imagens, sons e modelos para o projeto.
fn pastas_liberadas(ui: &mut egui::Ui, mcp: &mut Mcp, console: &mut Console) {
    let cores = tema::paleta();
    ui.add(
        egui::Label::new(
            egui::RichText::new(
                "A IA só vê e copia imagens, sons e modelos 3D das pastas daqui e das \
                 subpastas, nunca os arquivos ocultos. A lista esvazia quando o editor fecha.",
            )
            .size(12.0)
            .color(cores.fraco),
        )
        .wrap(),
    );
    ui.add_space(8.0);
    if mcp.pastas_liberadas.is_empty() {
        nenhuma_pasta(ui);
    }
    let mut retirar = None;
    for (i, pasta) in mcp.pastas_liberadas.iter().enumerate() {
        if cartao_da_pasta(ui, pasta) {
            retirar = Some(i);
        }
        ui.add_space(4.0);
    }
    if let Some(i) = retirar {
        let pasta = mcp.pastas_liberadas.remove(i);
        // Liberada de novo, os arquivos são contados outra vez.
        ui.data_mut(|d| d.remove::<(usize, bool)>(egui::Id::new(("mcp_contagem", &pasta))));
        console.escrever(format!("MCP: a IA não importa mais de {}", pasta.display()));
    }
    ui.add_space(4.0);
    let id = egui::Id::new("mcp_nova_pasta");
    let mut nova: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let (campo, escolhida) = seletor::campo(
        ui,
        &mut nova,
        "Cole um caminho ou escolha a pasta",
        &[("Escolher pasta...", Alvo::Pasta)],
        crate::config::casa(),
    );
    let enter = campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let mut liberar = false;
    // Escolher no seletor já libera; o botão é para o caminho digitado.
    if !nova.trim().is_empty() {
        ui.add_space(6.0);
        liberar = tema::botao_destaque(ui, "Liberar pasta", true).clicked();
    }
    if (escolhida || enter || liberar) && !nova.trim().is_empty() {
        match mcp.liberar_pasta(&expandir(nova.trim())) {
            Ok(()) => {
                console.escrever(format!("MCP: a IA pode importar de {}", nova.trim()));
                nova.clear();
            }
            Err(erro) => console.escrever(format!("Erro: {erro}")),
        }
    }
    ui.data_mut(|d| d.insert_temp(id, nova));
}

fn nenhuma_pasta(ui: &mut egui::Ui) {
    let cores = tema::paleta();
    let tamanho = egui::vec2(ui.available_width(), 52.0);
    let (area, _) = ui.allocate_exact_size(tamanho, egui::Sense::hover());
    tema::tracejado(ui.painter(), area, false);
    ui.painter().text(
        area.center() - egui::vec2(0.0, 8.0),
        egui::Align2::CENTER_CENTER,
        "Nenhuma pasta liberada",
        tema::fonte_forte(13.0),
        cores.texto,
    );
    ui.painter().text(
        area.center() + egui::vec2(0.0, 10.0),
        egui::Align2::CENTER_CENTER,
        "A IA não importa nada",
        egui::FontId::proportional(12.0),
        cores.fraco,
    );
}

/// Uma pasta liberada. `true` quando pediram para retirá-la.
fn cartao_da_pasta(ui: &mut egui::Ui, pasta: &Path) -> bool {
    let cores = tema::paleta();
    // Contar percorre a pasta: uma vez só, não a cada quadro.
    let id = egui::Id::new(("mcp_contagem", pasta));
    let (arquivos, cortada) = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| {
        let contagem = Mcp::importaveis(pasta);
        ui.data_mut(|d| d.insert_temp(id, contagem));
        contagem
    });
    let contagem = match (arquivos, cortada) {
        (0, false) => "nada para importar".to_string(),
        (1, false) => "1 arquivo".to_string(),
        (n, false) => format!("{n} arquivos"),
        (n, true) => format!("{n} arquivos ou mais"),
    };
    let nome = pasta
        .file_name()
        .unwrap_or(pasta.as_os_str())
        .to_string_lossy();
    let mut retirar = false;
    tema::cartao().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (area, _) = ui.allocate_exact_size(egui::vec2(28.0, 34.0), egui::Sense::hover());
            icone_de_pasta(ui.painter(), area.center(), cores.destaque);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                retirar = tema::botao_secundario(ui, "Retirar").clicked();
                ui.label(egui::RichText::new(contagem).size(12.0).color(cores.fraco));
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let nome = egui::RichText::new(nome).font(tema::fonte_forte(13.0));
                    ui.add(egui::Label::new(nome.color(cores.titulo)).truncate());
                    let caminho = egui::RichText::new(pasta.display().to_string())
                        .size(11.0)
                        .color(cores.fraco);
                    ui.add(egui::Label::new(caminho).truncate());
                });
            });
        });
    });
    retirar
}

fn icone_de_pasta(pintor: &egui::Painter, centro: egui::Pos2, cor: egui::Color32) {
    let p = |x: f32, y: f32| centro + egui::vec2(x, y);
    let aba = egui::Rect::from_min_max(p(-11.0, -9.0), p(-2.0, -4.0));
    let corpo = egui::Rect::from_min_max(p(-11.0, -6.0), p(11.0, 9.0));
    pintor.rect_filled(aba, 2.0, cor.gamma_multiply(0.7));
    pintor.rect_filled(corpo, 3.0, cor.gamma_multiply(0.85));
}
