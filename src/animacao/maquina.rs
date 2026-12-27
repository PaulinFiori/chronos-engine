//! Misturas por valor, transições com condições e camadas por osso: o que se
//! monta no painel Animador, sem script.

use rhai::Map;
use serde::{Deserialize, Serialize};

/// Valores que a engine calcula sozinha, para misturas e condições. Além
/// destes valem `acao:<nome>`, `apertou:<nome>` e as variáveis do objeto.
pub const DA_ENGINE: [(&str, &str); 3] = [
    ("velocidade", "Velocidade no chão (m/s)"),
    ("vertical", "Velocidade para cima (m/s)"),
    ("no_chao", "No chão (1 ou 0)"),
];

/// Animações escolhidas e misturadas por um valor (parado, andar, correr).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Mistura {
    pub parametro: String,
    /// (valor em que a animação vale sozinha, nome dela).
    pub pontos: Vec<(f32, String)>,
}

/// O peso de cada ponto para um valor: os dois vizinhos, em linha reta.
pub fn pesos(valores: &[f32], x: f32) -> Vec<(usize, f32)> {
    let mut ordem: Vec<usize> = (0..valores.len()).collect();
    ordem.sort_by(|a, b| valores[*a].total_cmp(&valores[*b]));
    let Some(&primeiro) = ordem.first() else {
        return Vec::new();
    };
    if x <= valores[primeiro] {
        return vec![(primeiro, 1.0)];
    }
    for par in ordem.windows(2) {
        let (a, b) = (par[0], par[1]);
        if x <= valores[b] {
            let trecho = valores[b] - valores[a];
            let f = if trecho > 0.0 {
                (x - valores[a]) / trecho
            } else {
                1.0
            };
            return [(a, 1.0 - f), (b, f)]
                .into_iter()
                .filter(|p| p.1 > 1e-4)
                .collect();
        }
    }
    vec![(ordem[ordem.len() - 1], 1.0)]
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Operador {
    #[default]
    Maior,
    Menor,
    MaiorOuIgual,
    MenorOuIgual,
    Igual,
    Diferente,
}

impl Operador {
    pub const TODOS: [Self; 6] = [
        Self::Maior,
        Self::Menor,
        Self::MaiorOuIgual,
        Self::MenorOuIgual,
        Self::Igual,
        Self::Diferente,
    ];

    pub fn sinal(self) -> &'static str {
        match self {
            Self::Maior => ">",
            Self::Menor => "<",
            Self::MaiorOuIgual => ">=",
            Self::MenorOuIgual => "<=",
            Self::Igual => "=",
            Self::Diferente => "diferente de",
        }
    }

    pub fn vale(self, a: f32, b: f32) -> bool {
        match self {
            Self::Maior => a > b,
            Self::Menor => a < b,
            Self::MaiorOuIgual => a >= b,
            Self::MenorOuIgual => a <= b,
            Self::Igual => (a - b).abs() < 1e-3,
            Self::Diferente => (a - b).abs() >= 1e-3,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Condicao {
    pub parametro: String,
    pub operador: Operador,
    pub valor: f32,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Transicao {
    /// Vazio vale a partir de qualquer um.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub de: String,
    /// Vazio desliga a camada (só nas camadas).
    pub para: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub condicoes: Vec<Condicao>,
    /// Só depois que a animação de origem chegar ao fim.
    pub ao_terminar: bool,
    /// Segundos de mistura; sem ele vale a do componente.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duracao: Option<f32>,
}

impl Transicao {
    /// `atual` é o estado de agora (vazio se nada toca).
    pub fn vale(&self, atual: &str, terminou: bool, valores: &Parametros) -> bool {
        // Sem condição nenhuma, trocaria no mesmo instante em que se chega.
        if self.condicoes.is_empty() && !self.ao_terminar {
            return false;
        }
        (self.de.is_empty() || self.de == atual)
            && self.para != atual
            && (!self.ao_terminar || terminou)
            && self
                .condicoes
                .iter()
                .all(|c| c.operador.vale(valores.valor(&c.parametro), c.valor))
    }
}

/// Uma camada toca por cima da base só nos ossos abaixo (e inclusive) de um.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct CamadaDeOsso {
    pub nome: String,
    pub osso: String,
    /// De 0 a 1.
    pub peso: f32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub transicoes: Vec<Transicao>,
}

impl Default for CamadaDeOsso {
    fn default() -> Self {
        Self {
            nome: String::new(),
            osso: String::new(),
            peso: 1.0,
            transicoes: Vec::new(),
        }
    }
}

/// O que um objeto oferece às condições num passo.
pub struct Parametros<'a> {
    pub velocidade: f32,
    pub vertical: f32,
    pub no_chao: bool,
    pub variaveis: Option<&'a Map>,
    /// Quanto a ação está acionada, de 0 a 1.
    pub acao: &'a dyn Fn(&str) -> f32,
    pub apertou: &'a dyn Fn(&str) -> bool,
}

impl Parametros<'_> {
    pub fn valor(&self, nome: &str) -> f32 {
        if let Some(acao) = nome.strip_prefix("acao:") {
            return (self.acao)(acao);
        }
        if let Some(acao) = nome.strip_prefix("apertou:") {
            return f32::from((self.apertou)(acao));
        }
        match nome {
            "velocidade" => self.velocidade,
            "vertical" => self.vertical,
            "no_chao" => f32::from(self.no_chao),
            _ => self
                .variaveis
                .and_then(|v| v.get(nome))
                .and_then(|v| {
                    v.as_float()
                        .map(|f| f as f32)
                        .or_else(|_| v.as_int().map(|i| i as f32))
                        .or_else(|_| v.as_bool().map(f32::from))
                        .ok()
                })
                .unwrap_or(0.0),
        }
    }
}
