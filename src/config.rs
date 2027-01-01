//! Configurações do projeto (`assets/projeto.ron`, vão junto no build) e as
//! preferências do editor (`~/.config/chronos-engine/`, de cada usuário).

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use std::path::PathBuf;
use std::{collections::BTreeMap, path::Path};

use bevy::prelude::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::audio::Volumes;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use crate::editor::tema::Tema;
use crate::navegacao::ConfigDaNavegacao;
use crate::{
    entrada::{Acao, acoes_iniciais},
    fisica::GerarColisor,
    projeto::Projeto,
    rede::comp::ConfigDaRede,
    ui::carregamento::Carregamento,
};

pub const ARQUIVO_DO_PROJETO: &str = "projeto.ron";

/// Orientação da tela no Android. O padrão é travado na horizontal.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OrientacaoAndroid {
    #[default]
    Horizontal,
    Vertical,
    Livre,
}

impl OrientacaoAndroid {
    pub fn atributo(self) -> &'static str {
        match self {
            Self::Horizontal => "sensorLandscape",
            Self::Vertical => "sensorPortrait",
            Self::Livre => "unspecified",
        }
    }
}

fn e_orientacao_padrao(o: &OrientacaoAndroid) -> bool {
    *o == OrientacaoAndroid::default()
}

#[derive(Resource, Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigDoProjeto {
    /// Título da janela e nome do executável no build.
    pub nome: String,
    /// Relativa a `assets/`.
    pub cena_inicial: String,
    /// Aceleração para baixo, em m/s².
    pub gravidade: f32,
    pub largura: u32,
    pub altura: u32,
    pub tela_cheia: bool,
    /// Mapa de entrada: as ações que os scripts consultam pelo nome.
    pub acoes: Vec<Acao>,
    /// Quanto os analógicos do controle precisam inclinar para valer (0 a 0.9).
    #[serde(skip_serializing_if = "e_a_zona_padrao")]
    pub zona_morta: f32,
    /// O colisor que cada modelo ganha ao ir para a cena (escolhido ao importar).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub colisores_de_modelos: BTreeMap<String, GerarColisor>,
    /// Fonte padrão da interface do jogo, em `fontes/`; vazia é a Noto Sans da
    /// engine. Não muda a do editor.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tipografia_padrao: String,
    /// Brilho em volta do que é muito claro (bloom), de 0 (desligado) a 1.
    #[serde(skip_serializing_if = "sem_brilho")]
    pub brilho_ao_redor: f32,
    /// Comprime as texturas suaves (BC1/BC3) onde a placa aceita.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub comprimir_texturas: bool,
    /// Megabytes de malhas e texturas mandados à placa por quadro (0 = sem limite).
    #[serde(skip_serializing_if = "zero")]
    pub envio_por_quadro_mb: u32,
    /// As medidas do inimigo na área navegável.
    #[serde(skip_serializing_if = "e_a_navegacao_padrao")]
    pub navegacao: ConfigDaNavegacao,
    /// Scripts sem objeto, que valem em todas as cenas, em ordem.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scripts_globais: Vec<String>,
    /// O volume de cada grupo de som, o equilíbrio que o jogo quer.
    #[serde(skip_serializing_if = "e_o_mixer_padrao")]
    pub mixer: Volumes,
    /// Multiplayer. Fica fora do arquivo se nunca mudado.
    #[serde(skip_serializing_if = "e_a_rede_padrao")]
    pub rede: ConfigDaRede,
    /// Os eventos que o projeto declara, para escolher nas listas.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub eventos: Vec<String>,
    /// A tela entre uma cena e outra.
    #[serde(skip_serializing_if = "e_o_carregamento_padrao")]
    pub carregamento: Carregamento,
    /// Projeto 2D (câmera ortográfica, vista e física no plano XY). Falso nos antigos.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub modo_2d: bool,
    /// Código do idioma padrão em `assets/idiomas/` (ex.: "pt-BR"); vazio usa o primeiro.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub idioma_padrao: String,
    /// Imagem de ícone do jogo (relativa a `assets/`, usada no APK Android e favicon Web).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icone: String,
    /// Orientação da tela no Android (Horizontal por padrão).
    #[serde(default, skip_serializing_if = "e_orientacao_padrao")]
    pub orientacao_android: OrientacaoAndroid,
    /// Máximo de operações Rhai por chamada de script (proteção contra laço infinito).
    #[serde(
        default = "limite_de_operacoes_padrao",
        skip_serializing_if = "e_o_limite_padrao"
    )]
    pub limite_de_operacoes: u64,
    /// O editor que abriu o projeto por último pelo Hub; vazio nos antigos.
    pub versao_do_editor: String,
}

const ZONA_MORTA: f32 = 0.15;
pub const LIMITE_DE_OPERACOES_PADRAO: u64 = 100_000;
pub const LIMITE_DE_OPERACOES_MIN: u64 = 10_000;
pub const LIMITE_DE_OPERACOES_MAX: u64 = 5_000_000;

fn limite_de_operacoes_padrao() -> u64 {
    LIMITE_DE_OPERACOES_PADRAO
}

fn e_o_limite_padrao(v: &u64) -> bool {
    *v == LIMITE_DE_OPERACOES_PADRAO
}

/// Fica fora do arquivo, para um editor anterior continuar abrindo o projeto.
fn e_a_zona_padrao(zona: &f32) -> bool {
    *zona == ZONA_MORTA
}

fn e_o_mixer_padrao(v: &Volumes) -> bool {
    *v == Volumes::default()
}

fn zero(v: &u32) -> bool {
    *v == 0
}

fn sem_brilho(v: &f32) -> bool {
    *v <= 0.0
}

fn e_a_navegacao_padrao(n: &ConfigDaNavegacao) -> bool {
    *n == ConfigDaNavegacao::default()
}

fn e_a_rede_padrao(r: &ConfigDaRede) -> bool {
    *r == ConfigDaRede::default()
}

fn e_o_carregamento_padrao(c: &Carregamento) -> bool {
    *c == Carregamento::default()
}

impl Default for ConfigDoProjeto {
    fn default() -> Self {
        Self {
            nome: "Meu Jogo".into(),
            cena_inicial: "cenas/principal.ron".into(),
            gravidade: 9.81,
            largura: 1280,
            altura: 720,
            tela_cheia: false,
            acoes: acoes_iniciais(),
            zona_morta: ZONA_MORTA,
            tipografia_padrao: String::new(),
            brilho_ao_redor: 0.0,
            comprimir_texturas: false,
            envio_por_quadro_mb: 0,
            colisores_de_modelos: BTreeMap::new(),
            navegacao: ConfigDaNavegacao::default(),
            scripts_globais: Vec::new(),
            mixer: Volumes::default(),
            eventos: Vec::new(),
            rede: ConfigDaRede::default(),
            carregamento: Carregamento::default(),
            modo_2d: false,
            idioma_padrao: String::new(),
            icone: String::new(),
            orientacao_android: OrientacaoAndroid::default(),
            limite_de_operacoes: LIMITE_DE_OPERACOES_PADRAO,
            versao_do_editor: String::new(),
        }
    }
}

impl ConfigDoProjeto {
    pub fn carregar(projeto: &Projeto) -> Self {
        ler(&projeto.raiz.join(ARQUIVO_DO_PROJETO))
    }

    /// Como [`Self::carregar`], mas um arquivo ruim é um erro, e não o padrão.
    pub fn tentar_ler(projeto: &Projeto) -> Result<Self, String> {
        let caminho = projeto.raiz.join(ARQUIVO_DO_PROJETO);
        let texto = std::fs::read_to_string(caminho).map_err(|e| e.to_string())?;
        ron::from_str(&texto).map_err(|e| e.to_string())
    }

    pub fn gravar(&self, projeto: &Projeto) -> Result<(), String> {
        gravar(&projeto.raiz.join(ARQUIVO_DO_PROJETO), self)
    }

    /// Anota qual editor abriu o projeto. Um arquivo que não dá para ler fica
    /// como está, para não trocar as configurações pelos padrões.
    pub fn registrar_versao(projeto: &Projeto, versao: &str) -> Result<(), String> {
        let caminho = projeto.raiz.join(ARQUIVO_DO_PROJETO);
        let mut config: Self = match std::fs::read_to_string(&caminho) {
            Ok(texto) => ron::from_str(&texto).map_err(|e| e.to_string())?,
            Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(erro) => return Err(erro.to_string()),
        };
        if config.versao_do_editor == versao {
            return Ok(());
        }
        config.versao_do_editor = versao.into();
        config.gravar(projeto)
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
#[derive(Resource, Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct Preferencias {
    /// Tamanho da interface: 1 é o normal.
    pub escala: f32,
    pub grade: bool,
    /// Os colisores de todos os objetos aparecem durante o Play.
    pub colisores_no_play: bool,
    /// Desenha na aba Cena por onde os inimigos andam.
    pub area_navegavel: bool,
    /// Multiplica o giro e o zoom da câmera da vista.
    pub sensibilidade: f32,
    pub zoom: f32,
    /// Graus por passo ao girar um objeto segurando Ctrl.
    pub passo_do_giro: f32,
    /// Unidades por passo ao mover um objeto segurando Ctrl.
    pub passo_do_movimento: f32,
    /// Quanto a escala muda por passo (0.25 é um quarto) segurando Ctrl.
    pub passo_da_escala: f32,
    /// O painel Projeto em grade, em vez de lista.
    pub projeto_em_grade: bool,
    /// Comando do editor externo de scripts; vazio usa o programa padrão do sistema.
    pub editor_externo: String,
    /// Cores da interface.
    pub tema: Tema,
    /// Com 2 a 4, o Play hospeda e abre as outras janelas do jogo.
    pub jogadores_no_play: u8,
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
impl Default for Preferencias {
    fn default() -> Self {
        Self {
            escala: 1.0,
            grade: true,
            colisores_no_play: false,
            area_navegavel: false,
            sensibilidade: 1.0,
            zoom: 1.0,
            passo_do_giro: 15.0,
            passo_do_movimento: 0.5,
            passo_da_escala: 0.25,
            projeto_em_grade: false,
            editor_externo: String::new(),
            tema: Tema::default(),
            jogadores_no_play: 1,
        }
    }
}

/// A pasta do usuário: `HOME`, ou `USERPROFILE` no Windows.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn casa() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
impl Preferencias {
    /// `CHRONOS_PREFERENCIAS` troca o arquivo, para testes e capturas.
    pub fn caminho() -> Option<PathBuf> {
        if let Some(caminho) = std::env::var_os("CHRONOS_PREFERENCIAS") {
            return Some(caminho.into());
        }
        Some(casa()?.join(".config/chronos-engine/preferencias.ron"))
    }

    pub fn carregar() -> Self {
        Self::caminho().map_or_else(Self::default, |c| ler(&c))
    }

    pub fn gravar(&self) -> Result<(), String> {
        let caminho = Self::caminho().ok_or("sem pasta do usuário")?;
        if let Some(pasta) = caminho.parent() {
            std::fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
        }
        gravar(&caminho, self)
    }
}

/// Sem arquivo, ou com um quebrado, valem os padrões.
fn ler<T: DeserializeOwned + Default>(caminho: &Path) -> T {
    let Ok(texto) = crate::arquivos::ler_texto(caminho) else {
        return T::default();
    };
    ron::from_str(&texto).unwrap_or_else(|erro| {
        error!("{}: {erro}", caminho.display());
        T::default()
    })
}

fn gravar<T: Serialize>(caminho: &Path, valor: &T) -> Result<(), String> {
    let formato = ron::ser::PrettyConfig::default();
    let texto = ron::ser::to_string_pretty(valor, formato).map_err(|e| e.to_string())?;
    std::fs::write(caminho, texto + "\n").map_err(|e| e.to_string())?;
    crate::vigia::anotar(caminho);
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_configuracao_volta_igual_e_sem_arquivo_vale_o_padrao() {
        let raiz = std::env::temp_dir().join(format!("chronos-config-{}", std::process::id()));
        std::fs::create_dir_all(&raiz).unwrap();
        let projeto = Projeto { raiz: raiz.clone() };
        assert_eq!(
            ConfigDoProjeto::carregar(&projeto),
            ConfigDoProjeto::default()
        );
        let nova = ConfigDoProjeto {
            nome: "Chronos Edge".into(),
            gravidade: 3.0,
            ..default()
        };
        nova.gravar(&projeto).unwrap();
        assert_eq!(ConfigDoProjeto::carregar(&projeto), nova);
        // Sem globais, o arquivo continua abrindo num editor anterior a eles.
        let texto = std::fs::read_to_string(raiz.join(ARQUIVO_DO_PROJETO)).unwrap();
        assert!(!texto.contains("scripts_globais"));
        ConfigDoProjeto::registrar_versao(&projeto, "9.9.9").unwrap();
        let lida = ConfigDoProjeto::carregar(&projeto);
        assert_eq!(
            (lida.versao_do_editor.as_str(), lida.gravidade),
            ("9.9.9", 3.0)
        );
        // Um arquivo quebrado não é trocado pelos padrões.
        std::fs::write(raiz.join(ARQUIVO_DO_PROJETO), "(nome:").unwrap();
        assert!(ConfigDoProjeto::registrar_versao(&projeto, "1.0.0").is_err());
        assert_eq!(
            std::fs::read_to_string(raiz.join(ARQUIVO_DO_PROJETO)).unwrap(),
            "(nome:"
        );
        std::fs::remove_dir_all(raiz).unwrap();
    }
}
