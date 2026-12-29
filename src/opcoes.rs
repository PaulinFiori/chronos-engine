//! As escolhas do jogador (volume, janela e teclas), guardadas na pasta de dados
//! dele e válidas na próxima abertura.

use std::{collections::BTreeMap, path::PathBuf};

use bevy::{
    prelude::*,
    window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode},
};
use serde::{Deserialize, Serialize};

use crate::{
    audio::{Grupo, Volumes},
    config::ConfigDoProjeto,
    entrada::{Acao, BOTOES, CONTROLE, Marca, TECLAS},
    jogo::Jogo,
    salvar,
};

const ARQUIVO: &str = "opcoes.ron";

/// Só o que o jogador mudou: o resto segue o projeto.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default)]
pub struct Escolhas {
    pub volume: Option<f32>,
    /// O volume de cada grupo do mixer que o jogador mudou.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub grupos: BTreeMap<String, f32>,
    pub tela_cheia: Option<bool>,
    pub sincronizacao: Option<bool>,
    pub resolucao: Option<(u32, u32)>,
    /// Código do idioma escolhido pelo jogador (ex.: "en", "pt-BR").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idioma: Option<String>,
    /// Entradas trocadas, por ação.
    pub teclas: BTreeMap<String, Vec<String>>,
}

/// Uma mudança pedida por um controle, um evento ou um script.
#[derive(Debug, Clone, PartialEq)]
pub enum Ajuste {
    Volume(f32),
    VolumeDoGrupo(Grupo, f32),
    TelaCheia(bool),
    Sincronizacao(bool),
    Resolucao(u32, u32),
    Idioma(String),
    /// A entrada nova de uma ação.
    Tecla(String, String),
    Restaurar,
}

#[derive(Resource, Debug)]
pub struct Opcoes {
    pub escolhas: Escolhas,
    pub volume: f32,
    pub grupos: Volumes,
    pub tela_cheia: bool,
    pub sincronizacao: bool,
    pub largura: u32,
    pub altura: u32,
    pub idioma: String,
    /// O mapa de entrada como está valendo.
    pub acoes: Vec<Acao>,
    /// A resolução que o projeto pede.
    do_projeto: (u32, u32),
    /// O controle em uso, para os nomes dos botões.
    pub marca: Marca,
    pub pasta: Option<PathBuf>,
    /// Falta gravar.
    sujo: bool,
}

impl Default for Opcoes {
    fn default() -> Self {
        Self {
            escolhas: Escolhas::default(),
            volume: 1.0,
            grupos: Volumes::default(),
            tela_cheia: false,
            sincronizacao: true,
            largura: 1280,
            altura: 720,
            idioma: String::new(),
            acoes: Vec::new(),
            do_projeto: (1280, 720),
            marca: Marca::default(),
            pasta: None,
            sujo: false,
        }
    }
}

/// As resoluções da lista, da menor para a maior.
pub fn resolucoes_comuns() -> Vec<(u32, u32)> {
    vec![
        (1280, 720),
        (1366, 768),
        (1600, 900),
        (1920, 1080),
        (2560, 1440),
    ]
}

fn do_teclado(entrada: &str) -> bool {
    TECLAS.iter().any(|t| t.0 == entrada) || BOTOES.iter().any(|b| b.0 == entrada)
}

fn rotulo(marca: Marca, entrada: &str) -> String {
    if let Some(botao) = entrada.strip_prefix("mouse_") {
        return format!("Mouse {botao}");
    }
    if TECLAS.iter().any(|t| t.0 == entrada) {
        return match entrada {
            "espaco" => "Espaço".into(),
            "esc" => "Esc".into(),
            e if e.len() == 1 => e.to_uppercase(),
            e => e[..1].to_uppercase() + &e[1..],
        };
    }
    marca.rotulo(entrada)
}

impl Opcoes {
    /// Aplica as escolhas por cima do que o projeto pede.
    pub fn recalcular(&mut self, config: &ConfigDoProjeto) {
        let e = &self.escolhas;
        self.do_projeto = (config.largura, config.altura);
        self.volume = e.volume.unwrap_or(1.0).clamp(0.0, 1.0);
        for grupo in Grupo::TODOS {
            let escolhido = e.grupos.get(grupo.chave()).copied().unwrap_or(1.0);
            *self.grupos.de_mut(grupo) = escolhido.clamp(0.0, 1.0);
        }
        self.tela_cheia = e.tela_cheia.unwrap_or(config.tela_cheia);
        self.sincronizacao = e.sincronizacao.unwrap_or(true);
        (self.largura, self.altura) = e.resolucao.unwrap_or(self.do_projeto);
        self.idioma = e
            .idioma
            .clone()
            .unwrap_or_else(|| config.idioma_padrao.clone());
        self.acoes = config.acoes.clone();
        for acao in &mut self.acoes {
            if let Some(entradas) = e.teclas.get(&acao.nome) {
                acao.entradas = entradas.clone();
            }
        }
    }

    /// Lê o arquivo do jogador. Sem ele, ou estragado, vale o projeto.
    pub fn carregar(&mut self, config: &ConfigDoProjeto) {
        self.pasta = salvar::pasta_de_dados(&config.nome);
        let texto = self
            .pasta
            .as_ref()
            .and_then(|p| salvar::ler_texto_salvo(&p.join(ARQUIVO)).ok().flatten());
        self.escolhas = texto
            .and_then(|t| ron::from_str(&t).map_err(|e| warn!("{ARQUIVO}: {e}")).ok())
            .unwrap_or_default();
        self.sujo = false;
        self.recalcular(config);
    }

    pub fn gravar(&mut self) -> Result<(), String> {
        if !std::mem::take(&mut self.sujo) {
            return Ok(());
        }
        let pasta = self.pasta.as_ref().ok_or("sem pasta do usuário")?;
        let formato = ron::ser::PrettyConfig::default();
        let texto =
            ron::ser::to_string_pretty(&self.escolhas, formato).map_err(|e| e.to_string())?;
        salvar::gravar_inteiro(&pasta.join(ARQUIVO), &texto)
    }

    pub fn ajustar(&mut self, ajuste: Ajuste, config: &ConfigDoProjeto) {
        match ajuste {
            Ajuste::Volume(v) if v.is_finite() => self.escolhas.volume = Some(v.clamp(0.0, 1.0)),
            Ajuste::Volume(_) => return,
            Ajuste::VolumeDoGrupo(grupo, v) if v.is_finite() => {
                let grupos = &mut self.escolhas.grupos;
                grupos.insert(grupo.chave().into(), v.clamp(0.0, 1.0));
            }
            Ajuste::VolumeDoGrupo(..) => return,
            Ajuste::TelaCheia(v) => self.escolhas.tela_cheia = Some(v),
            Ajuste::Sincronizacao(v) => self.escolhas.sincronizacao = Some(v),
            Ajuste::Resolucao(l, a) => {
                self.escolhas.resolucao = Some((l.clamp(320, 16_384), a.clamp(200, 16_384)))
            }
            Ajuste::Idioma(codigo) => {
                let limpo = codigo.trim();
                self.escolhas.idioma = (!limpo.is_empty()).then(|| limpo.to_string());
            }
            Ajuste::Tecla(acao, entrada) => {
                let Some(atual) = self.acoes.iter().find(|a| a.nome == acao) else {
                    return;
                };
                // Teclado troca teclado; controle troca controle.
                let teclado = do_teclado(&entrada);
                let mut novas: Vec<String> = atual
                    .entradas
                    .iter()
                    .filter(|e| do_teclado(e) != teclado)
                    .cloned()
                    .collect();
                if teclado {
                    novas.insert(0, entrada);
                } else {
                    novas.push(entrada);
                }
                self.escolhas.teclas.insert(acao, novas);
            }
            Ajuste::Restaurar => self.escolhas = Escolhas::default(),
        }
        self.sujo = true;
        self.recalcular(config);
    }

    /// Como a ação aparece num botão: a tecla e o botão do controle.
    pub fn rotulo_da_acao(&self, acao: &str) -> String {
        let Some(acao) = self.acoes.iter().find(|a| a.nome == acao) else {
            return "?".into();
        };
        let primeira = |teclado: bool| {
            acao.entradas
                .iter()
                .find(|e| do_teclado(e) == teclado && !e.starts_with("lstick_"))
                .map(|e| rotulo(self.marca, e))
        };
        let controle = CONTROLE
            .iter()
            .any(|c| acao.entradas.iter().any(|e| e == c.0));
        match (primeira(true), primeira(false).filter(|_| controle)) {
            (Some(t), Some(c)) => format!("{t} / {c}"),
            (Some(t), None) => t,
            (None, Some(c)) => c,
            (None, None) => "—".into(),
        }
    }

    pub fn resolucoes(&self) -> Vec<(u32, u32)> {
        let mut lista = resolucoes_comuns();
        for extra in [self.do_projeto, (self.largura, self.altura)] {
            if !lista.contains(&extra) {
                lista.push(extra);
            }
        }
        lista.sort_unstable();
        lista
    }

    pub fn existe_salvamento(&self, espaco: u32) -> bool {
        self.pasta
            .as_ref()
            .is_some_and(|p| salvar::existe(p, espaco.max(1)))
    }
}

/// Lê o arquivo ao começar o Play e acompanha o mapa de entrada do projeto.
fn acompanhar(
    jogo: Res<Jogo>,
    config: Option<Res<ConfigDoProjeto>>,
    mut opcoes: ResMut<Opcoes>,
    mut rodava: Local<bool>,
) {
    let Some(config) = config else {
        return;
    };
    let comecou = jogo.rodando() && !std::mem::replace(&mut *rodava, jogo.rodando());
    *rodava = jogo.rodando();
    if comecou {
        opcoes.carregar(&config);
    } else if config.is_changed() {
        opcoes.recalcular(&config);
    }
}

/// Grava quando o jogador solta o mouse, para uma barra não gravar a cada ponto.
fn gravar_escolhas(mut opcoes: ResMut<Opcoes>, botoes: Option<Res<ButtonInput<MouseButton>>>) {
    if !opcoes.sujo || botoes.is_some_and(|b| b.pressed(MouseButton::Left)) {
        return;
    }
    if let Err(erro) = opcoes.gravar() {
        error!("opções não salvas: {erro}");
    }
}

/// Leva as escolhas à janela. Só no build: o editor não muda de tamanho.
fn aplicar_na_janela(
    jogo: Res<Jogo>,
    opcoes: Res<Opcoes>,
    mut janela: Query<&mut Window, With<PrimaryWindow>>,
    mut aplicado: Local<Option<(bool, bool, u32, u32)>>,
) {
    if !jogo.rodando() {
        return;
    }
    let querido = (
        opcoes.tela_cheia,
        opcoes.sincronizacao,
        opcoes.largura,
        opcoes.altura,
    );
    if *aplicado == Some(querido) {
        return;
    }
    let Ok(mut janela) = janela.single_mut() else {
        return;
    };
    let (cheia, vsync, largura, altura) = querido;
    janela.present_mode = if vsync {
        PresentMode::AutoVsync
    } else {
        PresentMode::AutoNoVsync
    };
    // Em tela cheia a resolução é a do monitor.
    janela.mode = if cheia {
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    } else {
        // No navegador quem manda no tamanho é a página: fixar a resolução
        // cortaria o jogo em janelas menores.
        if !cfg!(target_arch = "wasm32") {
            janela.resolution.set(largura as f32, altura as f32);
        }
        WindowMode::Windowed
    };
    *aplicado = Some(querido);
}

/// `janela`: no build, a resolução e a tela cheia valem; no editor, não.
pub struct OpcoesPlugin {
    pub janela: bool,
}

impl Plugin for OpcoesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Opcoes>()
            .add_systems(PreUpdate, acompanhar)
            .add_systems(Last, gravar_escolhas);
        if self.janela {
            app.add_systems(Update, aplicar_na_janela);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn trocar_uma_tecla_mantem_o_controle_e_volta_no_arquivo() {
        let pasta = std::env::temp_dir().join(format!("chronos-opcoes-{}", std::process::id()));
        let config = ConfigDoProjeto::default();
        let mut o = Opcoes {
            pasta: Some(pasta.clone()),
            ..Default::default()
        };
        o.recalcular(&config);
        assert_eq!(o.rotulo_da_acao("pular"), "Espaço / A (baixo)");
        o.ajustar(Ajuste::Tecla("pular".into(), "j".into()), &config);
        o.ajustar(Ajuste::Volume(3.0), &config);
        o.ajustar(Ajuste::VolumeDoGrupo(Grupo::Musica, 0.25), &config);
        assert_eq!((o.grupos.musica, o.grupos.voz), (0.25, 1.0));
        assert_eq!(o.rotulo_da_acao("pular"), "J / A (baixo)");
        o.ajustar(Ajuste::Tecla("pular".into(), "controle_b".into()), &config);
        assert_eq!(o.rotulo_da_acao("pular"), "J / B (direita)");
        o.gravar().unwrap();
        let lido: Escolhas =
            ron::from_str(&std::fs::read_to_string(pasta.join(ARQUIVO)).unwrap()).unwrap();
        assert_eq!(lido, o.escolhas);
        assert_eq!(lido.volume, Some(1.0));
        o.ajustar(Ajuste::Restaurar, &config);
        assert_eq!(o.rotulo_da_acao("pular"), "Espaço / A (baixo)");
        std::fs::remove_dir_all(pasta).unwrap();
    }
}
