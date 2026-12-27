//! O que os elementos clicáveis e os grupos guardam na cena.

use crate::audio::Grupo;
use serde::{Deserialize, Serialize};

/// Cores e letra de um botão, barra, caixa de marcar ou lista.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Aparencia {
    pub normal: (u8, u8, u8),
    /// Com o mouse em cima ou com o foco.
    pub sobre: (u8, u8, u8),
    pub apertado: (u8, u8, u8),
    pub desativado: (u8, u8, u8),
    /// A parte cheia da barra, a marca e o contorno do foco.
    pub destaque: (u8, u8, u8),
    pub cor_do_texto: (u8, u8, u8),
    /// Tamanho da letra, em pixels da referência.
    pub fonte: f32,
    pub opacidade: f32,
    /// Imagem de fundo, relativa a `assets/`; vazio é só a cor.
    pub imagem: String,
}

impl Default for Aparencia {
    fn default() -> Self {
        Self {
            normal: (62, 68, 84),
            sobre: (86, 96, 120),
            apertado: (40, 45, 58),
            desativado: (52, 52, 56),
            destaque: (90, 160, 255),
            cor_do_texto: (255, 255, 255),
            fonte: 24.0,
            opacidade: 1.0,
            imagem: String::new(),
        }
    }
}

pub fn aparencia_padrao(a: &Aparencia) -> bool {
    *a == Aparencia::default()
}

pub fn sim() -> bool {
    true
}

pub fn e_sim(v: &bool) -> bool {
    *v
}

/// Um controle ligado a algo da engine: ele mostra e muda o valor sozinho.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Opcao {
    /// Barra: o volume geral.
    Volume,
    /// Barra: o volume de um grupo do mixer.
    VolumeDoGrupo(Grupo),
    /// Caixa de marcar.
    TelaCheia,
    /// Caixa de marcar: sincronização vertical.
    Sincronizacao,
    /// Lista: o tamanho da janela.
    Resolucao,
    /// Lista: o idioma do jogo (arquivos em `assets/idiomas/`).
    Idioma,
    /// Botão: troca a tecla ou o botão da ação.
    Tecla(String),
    /// Botão: só fica ativo se o espaço de salvamento existir (0 é o atual).
    Salvamento(u32),
}

impl Opcao {
    pub fn nome(&self) -> &'static str {
        match self {
            Self::Volume => "Volume geral",
            Self::VolumeDoGrupo(Grupo::Musica) => "Volume da música",
            Self::VolumeDoGrupo(Grupo::Efeitos) => "Volume dos efeitos",
            Self::VolumeDoGrupo(Grupo::Voz) => "Volume da voz",
            Self::TelaCheia => "Tela cheia",
            Self::Sincronizacao => "Sincronização vertical",
            Self::Resolucao => "Resolução",
            Self::Idioma => "Idioma",
            Self::Tecla(_) => "Trocar tecla",
            Self::Salvamento(_) => "Só com salvamento",
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum Direcao {
    #[default]
    Coluna,
    Linha,
}

/// Onde os filhos ficam no eixo cruzado ao da direção.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum Alinhamento {
    Inicio,
    #[default]
    Centro,
    Fim,
    Esticar,
}

impl Alinhamento {
    pub const TODOS: [Self; 4] = [Self::Inicio, Self::Centro, Self::Fim, Self::Esticar];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Inicio => "Início",
            Self::Centro => "Centro",
            Self::Fim => "Fim",
            Self::Esticar => "Esticar",
        }
    }
}
