//! O que o objeto leva para os scripts: variáveis do Inspetor, grupos e
//! ligações de eventos. Tudo num campo só da cena, como a física.

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::acoes::AcaoPronta;

#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Logica {
    /// De qual jogador o objeto ouve o controle (1 a 4); 0 é de qualquer um.
    #[serde(skip_serializing_if = "e_qualquer")]
    pub jogador: u8,
    /// Só o que foi mudado no Inspetor; o resto vale o padrão do script.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub variaveis: BTreeMap<String, Valor>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub grupos: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub eventos: Vec<Ligacao>,
    /// Começa o Play escondido (uma tela de menu fechada).
    #[serde(skip_serializing_if = "nao")]
    pub oculto: bool,
    /// Os scripts e sons continuam com o jogo pausado. A interface já continua.
    #[serde(skip_serializing_if = "nao")]
    pub na_pausa: bool,
    /// Num elemento da interface, se ele fica com o mouse ou o deixa passar.
    #[serde(skip_serializing_if = "MouseNaInterface::e_padrao")]
    pub mouse: MouseNaInterface,
    /// O que o salvamento do jogo guarda deste objeto.
    #[serde(skip_serializing_if = "Salva::nada")]
    pub salva: Salva,
}

/// O que um elemento da interface faz com o mouse (e o toque).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum MouseNaInterface {
    /// Imagem e controles ficam com ele; Texto deixa passar; Grupo fica com ele
    /// quando tem fundo.
    #[default]
    Padrao,
    /// Fica com ele: o clique não chega ao jogo nem ao que está atrás.
    Bloqueia,
    /// É como se não estivesse ali para o mouse.
    Passa,
}

impl MouseNaInterface {
    pub const TODOS: [Self; 3] = [Self::Padrao, Self::Bloqueia, Self::Passa];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Padrao => "Padrão do tipo",
            Self::Bloqueia => "Bloqueia",
            Self::Passa => "Deixa passar",
        }
    }

    pub fn e_padrao(&self) -> bool {
        *self == Self::Padrao
    }
}

fn nao(v: &bool) -> bool {
    !*v
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Salva {
    /// Posição e giro.
    pub posicao: bool,
    /// As variáveis dos scripts (e o valor de um controle da interface).
    pub variaveis: bool,
    pub visivel: bool,
}

impl Salva {
    pub fn nada(&self) -> bool {
        *self == Self::default()
    }
}

fn e_na_hora(atraso: &f32) -> bool {
    *atraso <= 0.0
}

fn e_qualquer(jogador: &u8) -> bool {
    *jogador == 0
}

impl Logica {
    pub fn vazia(&self) -> bool {
        *self == Self::default()
    }
}

/// Quando `evento` acontece neste objeto, chama `funcao` nos scripts do alvo.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Ligacao {
    pub evento: String,
    /// Nome do objeto que recebe; vazio é o próprio.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub alvo: String,
    /// Vazia quando há uma `acao`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub funcao: String,
    /// Uma ação pronta, no lugar de chamar uma função.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acao: Option<AcaoPronta>,
    /// Segundos (do tempo do mundo) antes de acontecer.
    #[serde(default, skip_serializing_if = "e_na_hora")]
    pub atraso: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<Valor>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Valor {
    Numero(f64),
    Inteiro(i64),
    Logico(bool),
    Texto(String),
    Cor(u8, u8, u8),
}

impl Valor {
    /// Como o texto digitado num argumento vira um valor.
    pub fn de_texto(texto: &str) -> Self {
        let limpo = texto.trim();
        if let Ok(n) = limpo.parse() {
            Self::Inteiro(n)
        } else if let Some(n) = limpo.parse::<f64>().ok().filter(|n| n.is_finite()) {
            Self::Numero(n)
        } else if let Ok(b) = limpo.parse() {
            Self::Logico(b)
        } else {
            Self::Texto(limpo.trim_matches('"').to_string())
        }
    }

    pub fn como_texto(&self) -> String {
        match self {
            Self::Numero(n) => format!("{n:?}"),
            Self::Inteiro(n) => n.to_string(),
            Self::Logico(b) => b.to_string(),
            Self::Texto(t) => t.clone(),
            Self::Cor(r, g, b) => format!("cor({r}, {g}, {b})"),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_mouse_na_interface_so_vai_para_o_arquivo_se_mudado() {
        // Um projeto de antes não tem o campo.
        let antiga: Logica = ron::from_str("(oculto: true)").unwrap();
        assert_eq!(antiga.mouse, MouseNaInterface::Padrao);
        assert!(!ron::to_string(&antiga).unwrap().contains("mouse"));
        let passa: Logica = ron::from_str("(mouse: Passa)").unwrap();
        assert_eq!(passa.mouse, MouseNaInterface::Passa);
        assert!(ron::to_string(&passa).unwrap().contains("mouse:Passa"));
    }
}
