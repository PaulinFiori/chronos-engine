//! O que o objeto leva para os scripts: variáveis do Inspetor, grupos e
//! ligações de eventos. Tudo num campo só da cena, como a física.

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Logica {
    /// Só o que foi mudado no Inspetor; o resto vale o padrão do script.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub variaveis: BTreeMap<String, Valor>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub grupos: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub eventos: Vec<Ligacao>,
}

impl Logica {
    pub fn vazia(&self) -> bool {
        *self == Self::default()
    }
}

/// Quando `evento` acontece neste objeto, chama `funcao` nos scripts do alvo.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Ligacao {
    pub evento: String,
    /// Nome do objeto que recebe; vazio é o próprio.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub alvo: String,
    pub funcao: String,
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
