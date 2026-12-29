//! Painel Rede: a sessão do Play (jogadores, ping, tráfego), atraso e perda
//! simulados, e o Play com várias janelas do jogo.

use std::process::{Child, Command, Stdio};

use bevy::prelude::*;
use bevy_egui::egui;

use super::tema;
use crate::{
    config::Preferencias,
    console::Console,
    jogo::Jogo,
    projeto::Projeto,
    rede::{FilaDaRede, Rede},
    scripts::{
        Scripts,
        rede::{Hospedagem, PedidoDeRede},
    },
};

pub(super) const MAXIMO_NO_PLAY: u8 = 4;

/// As outras janelas do jogo abertas pelo Play; fecham no Parar e com o editor.
#[derive(Resource, Default)]
pub(super) struct Janelas {
    processos: Vec<Child>,
    /// Este Play já pediu a sala.
    pedida: bool,
    abertas: bool,
}

impl Janelas {
    fn fechar(&mut self) {
        for mut processo in self.processos.drain(..) {
            // Só os que este editor abriu. Quem já saiu não dá erro que importe.
            let _ = processo.kill();
            let _ = processo.wait();
        }
        self.pedida = false;
        self.abertas = false;
    }
}

impl Drop for Janelas {
    fn drop(&mut self) {
        self.fechar();
    }
}

/// Com mais de um jogador no Play, hospeda e abre as outras janelas.
#[allow(clippy::too_many_arguments)]
pub(super) fn acompanhar_play(
    mut janelas: ResMut<Janelas>,
    jogo: Res<Jogo>,
    preferencias: Res<Preferencias>,
    projeto: Res<Projeto>,
    rede: Res<Rede>,
    mut fila: ResMut<FilaDaRede>,
    mut console: ResMut<Console>,
) {
    if !jogo.rodando() {
        if janelas.pedida || !janelas.processos.is_empty() {
            janelas.fechar();
        }
        return;
    }
    let jogadores = preferencias.jogadores_no_play.min(MAXIMO_NO_PLAY);
    if jogadores < 2 {
        return;
    }
    if !janelas.pedida {
        janelas.pedida = true;
        if rede.convite().is_none() {
            fila.pedidos.push(PedidoDeRede::Hospedar(Hospedagem {
                anunciar: false,
                ..Default::default()
            }));
        }
        return;
    }
    // As outras só abrem com a sala já ouvindo.
    let Some((porta, impressao)) = rede.convite().filter(|_| !janelas.abertas) else {
        return;
    };
    janelas.abertas = true;
    let endereco = format!("127.0.0.1:{porta}#{impressao}");
    for numero in 2..=jogadores {
        match abrir(&projeto, &endereco, numero) {
            Ok(processo) => janelas.processos.push(processo),
            Err(erro) => console.escrever(format!(
                "Rede: não foi possível abrir o jogador {numero}: {erro}"
            )),
        }
    }
}

fn abrir(projeto: &Projeto, endereco: &str, numero: u8) -> std::io::Result<Child> {
    let pasta = projeto.raiz.parent().unwrap_or(&projeto.raiz);
    // Cada janela com os próprios salvamentos e opções.
    let dados = std::env::temp_dir().join(format!("chronos-jogador-{numero}"));
    Command::new(std::env::current_exe()?)
        .args(["--jogo", "--projeto"])
        .arg(pasta)
        .args(["--entrar", endereco, "--apelido"])
        .arg(format!("Jogador {numero}"))
        .env("CHRONOS_DADOS", dados)
        .env_remove("CHRONOS_SCREENSHOT")
        .stdin(Stdio::null())
        .spawn()
}

/// O que o painel mostra e pede.
pub(super) fn desenhar(
    ui: &mut egui::Ui,
    preferencias: &mut Preferencias,
    rede: &Rede,
    fila: &mut FilaDaRede,
    scripts: &Scripts,
    rodando: bool,
    console: &mut Console,
) {
    let cores = tema::paleta();
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.label(tema::titulo("Testar em rede"));
            ui.horizontal(|ui| {
                ui.label("Jogadores no Play");
                let antes = preferencias.jogadores_no_play;
                ui.add(
                    egui::DragValue::new(&mut preferencias.jogadores_no_play)
                        .range(1..=MAXIMO_NO_PLAY),
                );
                if antes != preferencias.jogadores_no_play
                    && let Err(erro) = preferencias.gravar()
                {
                    console.escrever(format!("Erro: {erro}"));
                }
            });
            ui.weak("Com mais de um, o Play hospeda e abre as outras janelas. Salve a cena antes.");

            ui.add_space(8.0);
            ui.label(tema::titulo("Condições simuladas"));
            let (mut condicao, trafego) = rede.controle.ler();
            let antes = condicao;
            egui::Grid::new("condicoes_da_rede")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label("Atraso de ida");
                    ui.add(egui::Slider::new(&mut condicao.atraso_ms, 0.0..=500.0).suffix(" ms"));
                    ui.end_row();
                    ui.label("Variação");
                    ui.add(egui::Slider::new(&mut condicao.variacao_ms, 0.0..=200.0).suffix(" ms"));
                    ui.end_row();
                    ui.label("Perda");
                    let mut perda = condicao.perda * 100.0;
                    ui.add(egui::Slider::new(&mut perda, 0.0..=50.0).suffix(" %"));
                    condicao.perda = perda / 100.0;
                    ui.end_row();
                });
            if condicao != antes {
                rede.controle.mudar(condicao);
            }
            ui.weak("Valem para o tráfego deste editor, nos dois sentidos.");

            ui.add_space(8.0);
            ui.label(tema::titulo("Sessão"));
            let (ativa, modo, sala, codigo, erro, jogadores, ping) = scripts.rede(|r| {
                (
                    r.ativa,
                    r.modo,
                    r.nome_da_sala.clone(),
                    r.codigo.clone(),
                    r.erro.clone(),
                    r.jogadores.clone(),
                    r.ping,
                )
            });
            if !erro.is_empty() {
                ui.colored_label(cores.erro, erro);
            }
            if !rodando || !ativa {
                ui.weak("Sem sessão: dê Play num jogo que hospede ou entre numa sala.");
                return;
            }
            let modo = match modo {
                "anfitriao" => "Anfitrião",
                "servidor" => "Servidor",
                _ => "Cliente",
            };
            ui.label(format!("{modo} da sala \"{sala}\""));
            if modo == "Cliente" {
                ui.label(format!("Ping: {ping} ms"));
            }
            if !codigo.is_empty() {
                ui.label(format!("Código: {codigo}"));
            }
            if let Some((porta, impressao)) = rede.convite()
                && ui
                    .button("Copiar convite da rede local")
                    .on_hover_text("Troque 127.0.0.1 pelo endereço deste computador.")
                    .clicked()
            {
                ui.ctx().copy_text(format!("127.0.0.1:{porta}#{impressao}"));
            }
            ui.label(format!(
                "Enviado: {} KB em {} pacotes. Recebido: {} KB em {}.",
                trafego.enviados / 1024,
                trafego.pacotes_enviados,
                trafego.recebidos / 1024,
                trafego.pacotes_recebidos,
            ));
            ui.add_space(4.0);
            egui::Grid::new("jogadores_da_rede")
                .num_columns(5)
                .striped(true)
                .show(ui, |ui| {
                    for titulo in ["Vaga", "Nome", "Situação", "Ping", ""] {
                        ui.label(tema::titulo(titulo));
                    }
                    ui.end_row();
                    for j in &jogadores {
                        ui.label(j.id.to_string());
                        ui.label(&j.nome);
                        let (situacao, cor) = if j.bot {
                            ("bot", cores.fraco)
                        } else if !j.conectado {
                            ("caiu", cores.erro)
                        } else if j.pronto {
                            ("pronto", cores.sucesso)
                        } else {
                            ("na sala", cores.fraco)
                        };
                        ui.colored_label(cor, situacao);
                        ui.label(format!("{} ms", j.ping_ms));
                        if modo != "Cliente" && ui.button("Expulsar").clicked() {
                            fila.pedidos.push(PedidoDeRede::Expulsar(j.id));
                        }
                        ui.end_row();
                    }
                });
        });
}
