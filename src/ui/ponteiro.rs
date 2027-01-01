//! O ponteiro (mouse ou dedo) sobre a interface: o que os scripts leem em
//! `jogo.ponteiro` e o que um elemento recebe enquanto é pressionado.

use bevy::prelude::*;
use rhai::{Dynamic, Map};

use crate::{cena::Tipo, logica::MouseNaInterface};

/// A partir de quantos pontos da vista um aperto vira arrasto.
pub const ARRASTO: f32 = 4.0;

/// O elemento fica com o mouse? Senão, ele passa para o que está atrás.
pub fn fica_com_o_mouse(tipo: &Tipo, modo: MouseNaInterface) -> bool {
    match modo {
        MouseNaInterface::Bloqueia => true,
        MouseNaInterface::Passa => false,
        MouseNaInterface::Padrao => match tipo {
            Tipo::Texto { .. } => false,
            Tipo::Grupo { opacidade, .. } => *opacidade > 0.0,
            _ => true,
        },
    }
}

/// O ponteiro desde o último passo do jogo, sem importar quem ficou com o
/// clique. Posições em pontos da vista do jogo.
#[derive(Resource, Default, Debug, Clone)]
pub struct Ponteiro {
    pub posicao: Vec2,
    pub movimento: Vec2,
    pub apertou: bool,
    pub segurado: bool,
    pub soltou: bool,
    pub cancelou: bool,
    /// Onde o aperto começou.
    pub inicio: Vec2,
    /// O elemento da frente sob o ponteiro, fora o pressionado.
    pub sobre: String,
    /// O elemento que recebeu o aperto.
    pub pressionado: String,
}

impl Ponteiro {
    /// Esquece o que um passo já viu.
    pub fn consumir(&mut self) {
        self.movimento = Vec2::ZERO;
        self.apertou = false;
        self.soltou = false;
        self.cancelou = false;
        // O nome fica para o passo que vê o `soltou` ou o `cancelou`.
        if !self.segurado {
            self.pressionado.clear();
        }
    }

    pub fn mapa(&self) -> Map {
        let mut m = Map::new();
        for (chave, valor) in [
            ("x", self.posicao.x),
            ("y", self.posicao.y),
            ("dx", self.movimento.x),
            ("dy", self.movimento.y),
            ("inicio_x", self.inicio.x),
            ("inicio_y", self.inicio.y),
        ] {
            m.insert(chave.into(), Dynamic::from_float(f64::from(valor)));
        }
        for (chave, valor) in [
            ("apertou", self.apertou),
            ("segurado", self.segurado),
            ("soltou", self.soltou),
            ("cancelou", self.cancelou),
        ] {
            m.insert(chave.into(), valor.into());
        }
        m.insert("sobre".into(), self.sobre.clone().into());
        m.insert("pressionado".into(), self.pressionado.clone().into());
        m
    }
}

/// O que um evento de ponteiro leva ao script do elemento.
#[derive(Debug, Clone, Default)]
pub struct Dados {
    pub posicao: Vec2,
    /// Desde o evento anterior.
    pub movimento: Vec2,
    pub inicio: Vec2,
    /// O `obj.x` e `obj.y` que poriam o elemento sob o ponteiro.
    pub no_canvas: Vec2,
    /// Quantos pontos da vista vale um pixel do Canvas.
    pub fator: f32,
    pub arrastou: bool,
    pub sobre: String,
}

impl Dados {
    pub fn mapa(&self) -> Map {
        let fator = self.fator.max(0.001);
        let mut m = Map::new();
        for (chave, valor) in [
            ("x", self.posicao.x),
            ("y", self.posicao.y),
            ("dx", self.movimento.x),
            ("dy", self.movimento.y),
            ("inicio_x", self.inicio.x),
            ("inicio_y", self.inicio.y),
            ("ix", self.no_canvas.x),
            ("iy", self.no_canvas.y),
            ("idx", self.movimento.x / fator),
            ("idy", -self.movimento.y / fator),
        ] {
            m.insert(chave.into(), Dynamic::from_float(f64::from(valor)));
        }
        m.insert("arrastou".into(), self.arrastou.into());
        m.insert("sobre".into(), self.sobre.clone().into());
        m
    }
}

/// O momento de um evento de ponteiro.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fase {
    Pressionar,
    Arrastar,
    Soltar,
    Cancelar,
}

impl Fase {
    pub fn funcao(self) -> &'static str {
        match self {
            Self::Pressionar => "ao_pressionar",
            Self::Arrastar => "ao_arrastar",
            Self::Soltar => "ao_soltar",
            Self::Cancelar => "ao_cancelar_arrasto",
        }
    }
}
