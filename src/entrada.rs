//! Teclas, botões do mouse e o mapa de entrada do projeto (ações com nome).

use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    prelude::*,
};
use serde::{Deserialize, Serialize};

macro_rules! teclas {
    ($($nome:literal => $codigo:ident),* $(,)?) => {
        /// Nomes usados em `jogo.tecla` e no mapa de entrada.
        pub const TECLAS: &[(&str, KeyCode)] = &[$(($nome, KeyCode::$codigo)),*];
    };
}

teclas! {
    "a" => KeyA, "b" => KeyB, "c" => KeyC, "d" => KeyD, "e" => KeyE, "f" => KeyF,
    "g" => KeyG, "h" => KeyH, "i" => KeyI, "j" => KeyJ, "k" => KeyK, "l" => KeyL,
    "m" => KeyM, "n" => KeyN, "o" => KeyO, "p" => KeyP, "q" => KeyQ, "r" => KeyR,
    "s" => KeyS, "t" => KeyT, "u" => KeyU, "v" => KeyV, "w" => KeyW, "x" => KeyX,
    "y" => KeyY, "z" => KeyZ,
    "0" => Digit0, "1" => Digit1, "2" => Digit2, "3" => Digit3, "4" => Digit4,
    "5" => Digit5, "6" => Digit6, "7" => Digit7, "8" => Digit8, "9" => Digit9,
    "espaco" => Space, "shift" => ShiftLeft, "ctrl" => ControlLeft, "alt" => AltLeft,
    "enter" => Enter, "tab" => Tab, "esc" => Escape,
    "cima" => ArrowUp, "baixo" => ArrowDown, "esquerda" => ArrowLeft, "direita" => ArrowRight,
}

pub const BOTOES: &[(&str, MouseButton)] = &[
    ("mouse_esquerdo", MouseButton::Left),
    ("mouse_direito", MouseButton::Right),
    ("mouse_meio", MouseButton::Middle),
];

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Acao {
    pub nome: String,
    /// Nomes de [`TECLAS`] ou [`BOTOES`]; qualquer um aciona.
    pub entradas: Vec<String>,
}

pub fn acoes_iniciais() -> Vec<Acao> {
    let acao = |nome: &str, entradas: &[&str]| Acao {
        nome: nome.into(),
        entradas: entradas.iter().map(|e| e.to_string()).collect(),
    };
    vec![
        acao("frente", &["w", "cima"]),
        acao("tras", &["s", "baixo"]),
        acao("esquerda", &["a", "esquerda"]),
        acao("direita", &["d", "direita"]),
        acao("pular", &["espaco"]),
        acao("atirar", &["mouse_esquerdo"]),
    ]
}

/// Movimento do mouse juntado entre os passos fixos do jogo.
#[derive(Resource, Default)]
pub struct MouseAcumulado {
    pub movimento: Vec2,
    pub rolagem: f32,
}

pub fn juntar_mouse(
    mut juntado: ResMut<MouseAcumulado>,
    movimento: Option<Res<AccumulatedMouseMotion>>,
    rolagem: Option<Res<AccumulatedMouseScroll>>,
) {
    if let Some(movimento) = movimento {
        juntado.movimento += movimento.delta;
    }
    if let Some(rolagem) = rolagem {
        juntado.rolagem += rolagem.delta.y;
    }
}
