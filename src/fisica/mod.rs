//! Componentes de física, como são editados e gravados na cena. A simulação,
//! que só existe durante o Play, fica em `simulacao.rs`.

mod gerar;
mod malha;
mod personagem;
mod simulacao;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::cena::Tipo;

pub use gerar::{GerarColisor, PedeColisor, do_arquivo as colisores_do_arquivo};
pub use malha::{Malhas, Modelo, Triangulos, juntar};
pub use simulacao::{FisicaPlugin, Mundo, alvos_do_raio};

/// Todos os componentes de física de um objeto.
#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Fisica {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corpo: Option<Corpo>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub colisores: Vec<Colisor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub personagem: Option<Personagem>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub juntas: Vec<Junta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forca: Option<ForcaConstante>,
}

impl Fisica {
    pub fn vazia(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TipoDeCorpo {
    /// Movido por gravidade, forças e colisões.
    #[default]
    Dinamico,
    /// Movido só por scripts; empurra os dinâmicos.
    Cinematico,
    Estatico,
}

/// O Rigidbody da Unity.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Corpo {
    pub tipo: TipoDeCorpo,
    pub massa: f32,
    pub arrasto: f32,
    pub arrasto_angular: f32,
    /// 1 é a gravidade normal, 0 flutua.
    pub gravidade: f32,
    /// Para objetos rápidos não atravessarem os outros.
    pub deteccao_continua: bool,
    pub travar_posicao: (bool, bool, bool),
    pub travar_rotacao: (bool, bool, bool),
    pub velocidade_inicial: (f32, f32, f32),
}

impl Default for Corpo {
    fn default() -> Self {
        Self {
            tipo: TipoDeCorpo::Dinamico,
            massa: 1.0,
            arrasto: 0.0,
            arrasto_angular: 0.05,
            gravidade: 1.0,
            deteccao_continua: false,
            travar_posicao: (false, false, false),
            travar_rotacao: (false, false, false),
            velocidade_inicial: (0.0, 0.0, 0.0),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Forma {
    Caixa {
        tamanho: (f32, f32, f32),
    },
    Esfera {
        raio: f32,
    },
    /// `altura` conta as duas pontas, como na Unity.
    Capsula {
        raio: f32,
        altura: f32,
    },
    Cilindro {
        raio: f32,
        altura: f32,
    },
    /// Usa a malha do próprio objeto. Em corpos dinâmicos é sempre convexa.
    Malha {
        convexa: bool,
    },
    /// A malha dividida em partes convexas: segue a forma côncava e funciona
    /// em corpos dinâmicos.
    Decomposta,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Colisor {
    pub forma: Forma,
    #[serde(default)]
    pub centro: (f32, f32, f32),
    /// Is Trigger: avisa os scripts, mas não bloqueia.
    #[serde(default)]
    pub gatilho: bool,
    /// Começa fora da física; liga por evento ("Ligar colisor") ou script.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub desligado: bool,
    #[serde(default = "atrito_padrao")]
    pub atrito: f32,
    #[serde(default)]
    pub elasticidade: f32,
    /// De 0 a 7.
    #[serde(default)]
    pub camada: u8,
    /// Um bit para cada camada com que colide.
    #[serde(default = "todas")]
    pub colide_com: u8,
}

fn atrito_padrao() -> f32 {
    0.6
}

fn todas() -> u8 {
    u8::MAX
}

impl Colisor {
    pub fn novo(forma: Forma) -> Self {
        Self {
            forma,
            centro: (0.0, 0.0, 0.0),
            gatilho: false,
            desligado: false,
            atrito: atrito_padrao(),
            elasticidade: 0.0,
            camada: 0,
            colide_com: todas(),
        }
    }

    /// Colisor já no tamanho do objeto, como a Unity faz ao adicionar.
    pub fn ajustado(forma: Forma, tipo: &Tipo) -> Self {
        let (meia, centro_y) = match *tipo {
            // O plano não tem espessura: o colisor fica logo abaixo dele.
            Tipo::Plano { tamanho, .. } => (Vec3::new(tamanho / 2.0, 0.05, tamanho / 2.0), -0.05),
            Tipo::Caixa {
                tamanho: (x, y, z), ..
            } => (Vec3::new(x, y, z) / 2.0, 0.0),
            Tipo::Esfera { raio, .. } => (Vec3::splat(raio), 0.0),
            Tipo::Capsula {
                raio, comprimento, ..
            } => (Vec3::new(raio, comprimento / 2.0 + raio, raio), 0.0),
            Tipo::Sprite {
                tamanho: (w, h), ..
            } => (Vec3::new(w / 2.0, h / 2.0, 0.5), 0.0),
            _ => (Vec3::splat(0.5), 0.0),
        };
        let raio = meia.x.max(meia.z);
        let forma = match forma {
            // Modelo é quase sempre cenário: a malha exata.
            Forma::Malha { .. } if matches!(tipo, Tipo::Modelo { .. }) => {
                Forma::Malha { convexa: false }
            }
            Forma::Caixa { .. } => Forma::Caixa {
                tamanho: (meia.x * 2.0, meia.y * 2.0, meia.z * 2.0),
            },
            Forma::Esfera { .. } => Forma::Esfera {
                raio: raio.max(meia.y),
            },
            Forma::Capsula { .. } => Forma::Capsula {
                raio,
                altura: meia.y * 2.0,
            },
            Forma::Cilindro { .. } => Forma::Cilindro {
                raio,
                altura: meia.y * 2.0,
            },
            Forma::Malha { .. } | Forma::Decomposta => forma,
        };
        let mut colisor = Self::novo(forma);
        if !matches!(forma, Forma::Malha { .. } | Forma::Decomposta) {
            colisor.centro.1 = centro_y;
        }
        colisor
    }

    /// A forma que combina com o objeto.
    pub fn do_tipo(tipo: &Tipo) -> Self {
        let forma = match tipo {
            Tipo::Terreno { .. } | Tipo::Vegetacao { .. } | Tipo::MapaDeBlocos { .. } => {
                Forma::Malha { convexa: false }
            }
            Tipo::Esfera { .. } => Forma::Esfera { raio: 0.5 },
            Tipo::Capsula { .. } => Forma::Capsula {
                raio: 0.5,
                altura: 2.0,
            },
            _ => Forma::Caixa {
                tamanho: (1.0, 1.0, 1.0),
            },
        };
        Self::ajustado(forma, tipo)
    }
}

/// O Character Controller: uma cápsula que anda, escorrega nas paredes e não
/// tomba. O script a move mudando `obj.x`, `obj.y` e `obj.z`.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Personagem {
    pub raio: f32,
    pub altura: f32,
    /// Em graus. Acima disso a rampa não conta como chão.
    pub inclinacao_maxima: f32,
    /// Altura máxima que ele sobe andando, e acompanha na descida.
    #[serde(skip_serializing_if = "e_o_degrau_padrao")]
    pub degrau: f32,
    pub gravidade: bool,
    /// Quanto empurra os corpos dinâmicos.
    pub empurrao: f32,
    /// A gravidade dele não desacelera com a câmera lenta.
    #[serde(alias = "ignora_chronos")]
    pub ignora_camera_lenta: bool,
}

const DEGRAU: f32 = 0.3;

/// Fica fora do arquivo, para um editor anterior continuar abrindo a cena.
fn e_o_degrau_padrao(degrau: &f32) -> bool {
    *degrau == DEGRAU
}

impl Default for Personagem {
    fn default() -> Self {
        Self {
            raio: 0.4,
            altura: 1.8,
            inclinacao_maxima: 45.0,
            degrau: DEGRAU,
            gravidade: true,
            empurrao: 1.0,
            ignora_camera_lenta: true,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum TipoDeJunta {
    Fixa,
    /// Hinge: gira em volta de um eixo. Limites em graus.
    Dobradica {
        eixo: (f32, f32, f32),
        limites: Option<(f32, f32)>,
    },
    /// Ball joint: gira em qualquer direção.
    Esferica,
    Mola {
        distancia: f32,
        rigidez: f32,
    },
    /// Corda ou haste.
    Distancia {
        minima: f32,
        maxima: f32,
    },
    Deslizante {
        eixo: (f32, f32, f32),
        limites: Option<(f32, f32)>,
    },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Junta {
    pub tipo: TipoDeJunta,
    /// Nome do outro objeto. Sem ele, prende no mundo.
    #[serde(default)]
    pub com: Option<String>,
    /// Ponto da junta, relativo a este objeto.
    #[serde(default)]
    pub ancora: (f32, f32, f32),
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
#[serde(deny_unknown_fields, default)]
pub struct ForcaConstante {
    pub forca: (f32, f32, f32),
    pub torque: (f32, f32, f32),
}

#[cfg(test)]
mod testes;
