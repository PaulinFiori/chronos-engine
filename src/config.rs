//! Configurações do projeto (`assets/projeto.ron`, vão junto no build) e as
//! preferências do editor (`~/.config/chronos-engine/`, de cada usuário).

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    entrada::{Acao, acoes_iniciais},
    projeto::Projeto,
};

pub const ARQUIVO_DO_PROJETO: &str = "projeto.ron";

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
        }
    }
}

impl ConfigDoProjeto {
    pub fn carregar(projeto: &Projeto) -> Self {
        ler(&projeto.raiz.join(ARQUIVO_DO_PROJETO))
    }

    pub fn gravar(&self, projeto: &Projeto) -> Result<(), String> {
        gravar(&projeto.raiz.join(ARQUIVO_DO_PROJETO), self)
    }
}

#[derive(Resource, Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct Preferencias {
    /// Tamanho da interface: 1 é o normal.
    pub escala: f32,
    pub grade: bool,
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
}

impl Default for Preferencias {
    fn default() -> Self {
        Self {
            escala: 1.0,
            grade: true,
            sensibilidade: 1.0,
            zoom: 1.0,
            passo_do_giro: 15.0,
            passo_do_movimento: 0.5,
            passo_da_escala: 0.25,
            projeto_em_grade: false,
            editor_externo: String::new(),
        }
    }
}

impl Preferencias {
    /// `CHRONOS_PREFERENCIAS` troca o arquivo, para testes e capturas.
    pub fn caminho() -> Option<PathBuf> {
        if let Some(caminho) = std::env::var_os("CHRONOS_PREFERENCIAS") {
            return Some(caminho.into());
        }
        let casa = PathBuf::from(std::env::var_os("HOME")?);
        Some(casa.join(".config/chronos-engine/preferencias.ron"))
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
    let Ok(texto) = std::fs::read_to_string(caminho) else {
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
    std::fs::write(caminho, texto + "\n").map_err(|e| e.to_string())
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
        std::fs::remove_dir_all(raiz).unwrap();
    }
}
