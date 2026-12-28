//! A parte "Baixar versões" da aba Editores. O índice e os pacotes são lidos
//! fora da interface, para ela não travar.

use std::{sync::Arc, sync::atomic::Ordering, thread::JoinHandle};

use bevy_egui::egui::{self, vec2};

use crate::{
    Hub,
    baixar::{self, Progresso, Versao},
    dados::{self, Editor},
    seletor::{self, Alvo},
    tema,
};

/// As versões publicadas, se o `hub.ron` não diz outro índice.
const INDICE_PADRAO: &str =
    "https://github.com/PaulinFiori/chronos-engine/releases/latest/download/versoes.ron";

fn endereco(indice: &str) -> &str {
    if indice.trim().is_empty() {
        INDICE_PADRAO
    } else {
        indice
    }
}

/// Onde instalar, se o `hub.ron` não diz.
const PASTA_PADRAO: &str = "~/Chronos";

struct Instalacao {
    versao: String,
    total: u64,
    progresso: Arc<Progresso>,
    tarefa: JoinHandle<Result<Editor, String>>,
}

struct InstalacaoModelo {
    versao: String,
    plataforma: String,
    total: u64,
    progresso: Arc<Progresso>,
    tarefa: JoinHandle<Result<std::path::PathBuf, String>>,
}

#[derive(Default)]
pub struct Versoes {
    procura: Option<JoinHandle<Result<Vec<Versao>, String>>>,
    /// `None` antes da primeira busca no índice.
    oferecidas: Option<Vec<Versao>>,
    /// Modelos de exportação disponíveis (`web`, `android`, `windows-x86_64`).
    modelos: Vec<Versao>,
    instalacao: Option<Instalacao>,
    instalacao_modelo: Option<InstalacaoModelo>,
    erro: String,
    /// `CHRONOS_HUB_INSTALAR=0.2.0`, para as capturas automáticas.
    instalar_ao_achar: Option<String>,
    /// Sem editor nenhum: a mais nova do índice é instalada assim que ele chega.
    primeiro_uso: bool,
}

impl Versoes {
    pub fn ocupado(&self) -> bool {
        self.procura.is_some() || self.instalacao.is_some() || self.instalacao_modelo.is_some()
    }

    fn procurar(&mut self, indice: &str) {
        let indice = endereco(indice).to_string();
        self.erro.clear();
        self.oferecidas = None;
        self.modelos.clear();
        self.procura = Some(std::thread::spawn(move || {
            baixar::ler_todas_do_indice(&indice)
        }));
    }

    fn instalar(&mut self, versao: Versao, pasta: &str) {
        let pasta = dados::expandir(if pasta.trim().is_empty() {
            PASTA_PADRAO
        } else {
            pasta
        });
        self.erro.clear();
        let progresso = Arc::new(Progresso::default());
        let (nome, total) = (versao.versao.clone(), versao.tamanho);
        let dele = progresso.clone();
        self.instalacao = Some(Instalacao {
            versao: nome,
            total,
            progresso,
            tarefa: std::thread::spawn(move || baixar::instalar(&versao, &pasta, &dele)),
        });
    }

    fn instalar_modelo(&mut self, modelo: Versao) {
        let Some(base) = baixar::pasta_modelos() else {
            self.erro = "Não foi possível determinar a pasta de modelos.".into();
            return;
        };
        self.erro.clear();
        let progresso = Arc::new(Progresso::default());
        let (versao, plataforma, total) = (
            modelo.versao.clone(),
            modelo.plataforma.clone(),
            modelo.tamanho,
        );
        let dele = progresso.clone();
        self.instalacao_modelo = Some(InstalacaoModelo {
            versao,
            plataforma,
            total,
            progresso,
            tarefa: std::thread::spawn(move || baixar::instalar_modelo(&modelo, &base, &dele)),
        });
    }
}

fn rotulo_modelo(plataforma: &str) -> &str {
    match plataforma {
        "web" => "Web",
        "android" => "Android",
        "windows-x86_64" => "Windows",
        outra => outra,
    }
}

fn e_modelo_exportacao(plataforma: &str) -> bool {
    matches!(plataforma, "web" | "android") || (plataforma == "windows-x86_64" && !cfg!(windows))
}

/// O Hub não vem com editor: sem nenhum, busca e instala o mais novo.
pub fn baixar_o_primeiro(hub: &mut Hub) {
    hub.versoes.primeiro_uso = true;
    hub.versoes.procurar(&hub.lista.indice);
}

/// Começa a busca pedida pela linha de comando das capturas.
pub fn do_ambiente(hub: &mut Hub) {
    hub.versoes.instalar_ao_achar = std::env::var("CHRONOS_HUB_INSTALAR").ok();
    if std::env::var_os("CHRONOS_HUB_BUSCAR").is_some() || hub.versoes.instalar_ao_achar.is_some() {
        hub.versoes.procurar(&hub.lista.indice);
    }
}

/// Recolhe o que terminou: o índice lido ou um editor instalado.
pub fn acompanhar(hub: &mut Hub) {
    if hub
        .versoes
        .procura
        .as_ref()
        .is_some_and(|t| t.is_finished())
        && let Some(tarefa) = hub.versoes.procura.take()
    {
        match tarefa
            .join()
            .unwrap_or_else(|_| Err("a busca falhou".into()))
        {
            Ok(todas) => {
                let aqui = baixar::plataforma();
                let mut oferecidas: Vec<Versao> = todas
                    .iter()
                    .filter(|v| v.plataforma == aqui)
                    .cloned()
                    .collect();
                oferecidas.sort_by_cached_key(|v| {
                    let numeros = v.versao.split(['.', '-', '+']);
                    let numeros: Vec<u64> = numeros.map(|n| n.parse().unwrap_or(0)).collect();
                    std::cmp::Reverse(numeros)
                });
                let modelos: Vec<Versao> = todas
                    .into_iter()
                    .filter(|v| e_modelo_exportacao(&v.plataforma))
                    .collect();
                let pedida = hub.versoes.instalar_ao_achar.take();
                let primeiro = std::mem::take(&mut hub.versoes.primeiro_uso);
                if let Some(versao) = escolher(&oferecidas, pedida.as_deref(), primeiro) {
                    let pasta = hub.lista.pasta_dos_editores.clone();
                    hub.versoes.instalar(versao.clone(), &pasta);
                }
                hub.versoes.oferecidas = Some(oferecidas);
                hub.versoes.modelos = modelos;
            }
            Err(erro) => hub.versoes.erro = erro,
        }
    }
    if hub
        .versoes
        .instalacao
        .as_ref()
        .is_some_and(|i| i.tarefa.is_finished())
        && let Some(instalacao) = hub.versoes.instalacao.take()
    {
        let resultado = instalacao.tarefa.join();
        match resultado.unwrap_or_else(|_| Err("a instalação falhou".into())) {
            Ok(editor) => {
                hub.mensagem = format!("Chronos {} instalado.", editor.versao);
                hub.lista.adicionar_editor(editor);
                hub.gravar();
            }
            Err(erro) => hub.versoes.erro = format!("Chronos {}: {erro}", instalacao.versao),
        }
    }
    if hub
        .versoes
        .instalacao_modelo
        .as_ref()
        .is_some_and(|i| i.tarefa.is_finished())
        && let Some(instalacao) = hub.versoes.instalacao_modelo.take()
    {
        let resultado = instalacao.tarefa.join();
        match resultado.unwrap_or_else(|_| Err("a instalação do modelo falhou".into())) {
            Ok(_) => {
                hub.mensagem = format!(
                    "Modelo {} (v{}) instalado.",
                    rotulo_modelo(&instalacao.plataforma),
                    instalacao.versao
                );
            }
            Err(erro) => {
                hub.versoes.erro = format!(
                    "Modelo {} (v{}): {erro}",
                    rotulo_modelo(&instalacao.plataforma),
                    instalacao.versao
                );
            }
        }
    }
}

/// O que instalar sem ninguém clicar. O índice lido vem da mais nova para a
/// mais antiga.
fn escolher<'a>(
    oferecidas: &'a [Versao],
    pedida: Option<&str>,
    primeiro_uso: bool,
) -> Option<&'a Versao> {
    match pedida {
        Some(pedida) => oferecidas.iter().find(|v| v.versao == pedida),
        None => oferecidas.first().filter(|_| primeiro_uso),
    }
}

fn tamanho(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1048576 => format!("{:.0} KB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MB", bytes as f64 / 1048576.0),
    }
}

pub fn desenhar(ui: &mut egui::Ui, hub: &mut Hub) {
    ui.add_space(16.0);
    ui.label(
        egui::RichText::new("Baixar versões")
            .font(tema::fonte_forte(15.0))
            .color(tema::paleta().titulo),
    );
    ui.add_space(8.0);
    let (mut procurar, mut gravar, mut instalar, mut instalar_modelo) = (false, false, None, None);
    tema::cartao()
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let fraco = |texto: &str| egui::RichText::new(texto).color(tema::paleta().fraco);
            ui.label(fraco(
                "Endereço do índice (https://, file:// ou um arquivo)",
            ));
            ui.horizontal(|ui| {
                let largura = (ui.available_width() - 150.0).max(120.0);
                let campo = ui.add_sized(
                    [largura, 26.0],
                    egui::TextEdit::singleline(&mut hub.lista.indice)
                        .hint_text("Vazio: as versões publicadas no GitHub")
                        .margin(egui::Margin::symmetric(8, 4)),
                );
                gravar |= campo.lost_focus();
                let enter = campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let livre = hub.versoes.procura.is_none();
                let botao = egui::Button::new("Procurar versões")
                    .min_size(vec2(0.0, 26.0))
                    .corner_radius(5);
                procurar = ui.add_enabled(livre, botao).clicked() || enter && livre;
            });
            ui.add_space(6.0);
            ui.label(fraco("Instalar em (uma pasta por versão)"));
            let (campo, escolhida) = seletor::campo(
                ui,
                &mut hub.lista.pasta_dos_editores,
                PASTA_PADRAO,
                &[("Escolher...", Alvo::Pasta)],
                dados::casa(),
            );
            gravar |= campo.lost_focus() || escolhida;
        });
    ui.add_space(8.0);

    if !hub.versoes.erro.is_empty() {
        ui.colored_label(tema::paleta().perigo, &hub.versoes.erro);
        ui.add_space(8.0);
    }
    if hub.versoes.procura.is_some() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.weak("Lendo o índice...");
        });
    }
    let base_modelos = baixar::pasta_modelos();
    if let Some(oferecidas) = &hub.versoes.oferecidas {
        if oferecidas.is_empty() {
            ui.weak(format!(
                "O índice não tem versões para {}.",
                baixar::plataforma()
            ));
        }
        for versao in oferecidas {
            let instalada = hub
                .lista
                .editor(&versao.versao)
                .is_some_and(|e| e.versao == versao.versao && e.executavel.is_file());
            let instalacao = hub.versoes.instalacao.as_ref();
            let desta = instalacao.filter(|i| i.versao == versao.versao);
            let modelos_desta: Vec<&Versao> = hub
                .versoes
                .modelos
                .iter()
                .filter(|m| m.versao == versao.versao)
                .collect();
            tema::cartao()
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("Chronos {}", versao.versao))
                                .font(tema::fonte_forte(14.0))
                                .color(tema::paleta().titulo),
                        );
                        ui.weak(tamanho(versao.tamanho));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(i) = desta {
                                if ui.button("Cancelar").clicked() {
                                    i.progresso.cancelar.store(true, Ordering::Relaxed);
                                }
                                let baixado = i.progresso.baixado.load(Ordering::Relaxed);
                                let parte = baixado as f32 / i.total.max(1) as f32;
                                // Cheia, ainda falta conferir e abrir o pacote.
                                let texto = if baixado >= i.total {
                                    "Instalando...".to_string()
                                } else {
                                    format!("{} de {}", tamanho(baixado), tamanho(i.total))
                                };
                                ui.add(
                                    egui::ProgressBar::new(parte)
                                        .desired_width(220.0)
                                        .text(texto),
                                );
                            } else if instalada {
                                tema::selo(
                                    ui,
                                    "Instalada",
                                    tema::paleta().selecao,
                                    tema::paleta().destaque,
                                );
                            } else {
                                let livre = instalacao.is_none();
                                if tema::botao_destaque(ui, "Instalar", livre).clicked() {
                                    instalar = Some(versao.clone());
                                }
                            }
                        });
                    });
                    if !modelos_desta.is_empty() {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.weak("Modelos de exportação:");
                            for modelo in modelos_desta {
                                let rotulo = rotulo_modelo(&modelo.plataforma);
                                let ja_tem = base_modelos.as_deref().is_some_and(|b| {
                                    baixar::modelo_instalado(b, &modelo.versao, &modelo.plataforma)
                                });
                                let baixando_este =
                                    hub.versoes.instalacao_modelo.as_ref().filter(|m| {
                                        m.versao == modelo.versao
                                            && m.plataforma == modelo.plataforma
                                    });
                                if let Some(m) = baixando_este {
                                    let baixado = m.progresso.baixado.load(Ordering::Relaxed);
                                    let parte = baixado as f32 / m.total.max(1) as f32;
                                    let texto = if baixado >= m.total {
                                        format!("{rotulo}: instalando...")
                                    } else {
                                        format!(
                                            "{rotulo}: {} / {}",
                                            tamanho(baixado),
                                            tamanho(m.total)
                                        )
                                    };
                                    ui.add(
                                        egui::ProgressBar::new(parte)
                                            .desired_width(170.0)
                                            .text(texto),
                                    );
                                    if ui.small_button("Cancelar").clicked() {
                                        m.progresso.cancelar.store(true, Ordering::Relaxed);
                                    }
                                } else if ja_tem {
                                    tema::selo(
                                        ui,
                                        &format!("{rotulo} ✓"),
                                        tema::paleta().selecao,
                                        tema::paleta().sucesso,
                                    );
                                } else {
                                    let livre = hub.versoes.instalacao_modelo.is_none();
                                    let botao = egui::Button::new(format!(
                                        "Baixar {rotulo} ({})",
                                        tamanho(modelo.tamanho)
                                    ))
                                    .small()
                                    .corner_radius(5);
                                    if ui.add_enabled(livre, botao).clicked() {
                                        instalar_modelo = Some(modelo.clone());
                                    }
                                }
                            }
                        });
                    }
                });
            ui.add_space(8.0);
        }
    }

    if gravar || procurar || instalar.is_some() {
        hub.gravar();
    }
    if procurar {
        let indice = hub.lista.indice.clone();
        hub.versoes.procurar(&indice);
    }
    if let Some(versao) = instalar {
        let pasta = hub.lista.pasta_dos_editores.clone();
        hub.versoes.instalar(versao, &pasta);
    }
    if let Some(modelo) = instalar_modelo {
        hub.versoes.instalar_modelo(modelo);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn no_primeiro_uso_instala_a_mais_nova_e_so_nele() {
        let versao = |v: &str| Versao {
            versao: v.into(),
            plataforma: baixar::plataforma(),
            url: String::new(),
            tamanho: 0,
            sha256: String::new(),
        };
        let lista = [versao("0.10.0"), versao("0.9.0")];
        let escolhida = |pedida, primeiro| escolher(&lista, pedida, primeiro).map(|v| &*v.versao);
        assert_eq!(escolhida(None, true), Some("0.10.0"));
        assert_eq!(escolhida(None, false), None);
        assert_eq!(escolhida(Some("0.9.0"), true), Some("0.9.0"));
        assert!(escolher(&[], None, true).is_none());
    }
}
