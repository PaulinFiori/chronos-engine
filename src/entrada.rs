//! Teclas, botões do mouse, controle e o mapa de entrada do projeto (ações com
//! nome).

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

use bevy::{
    input::{
        gamepad::{
            GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent,
            RawGamepadButtonChangedEvent, RawGamepadEvent,
        },
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    },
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
    "enter" => Enter, "tab" => Tab, "esc" => Escape, "apagar" => Backspace,
    "cima" => ArrowUp, "baixo" => ArrowDown, "esquerda" => ArrowLeft, "direita" => ArrowRight,
}

pub const BOTOES: &[(&str, MouseButton)] = &[
    ("mouse_esquerdo", MouseButton::Left),
    ("mouse_direito", MouseButton::Right),
    ("mouse_meio", MouseButton::Middle),
];

/// De onde vem uma entrada do controle.
#[derive(Debug, Clone, Copy)]
pub enum DoControle {
    Botao(GamepadButton),
    /// LT e RT, com o quanto foram apertados.
    Gatilho(GamepadButton),
    /// Um botão traseiro, pelo código do sistema (Linux: `BTN_TRIGGER_HAPPY`).
    Extra(u16),
    /// Uma direção do analógico esquerdo ou do direito.
    Esquerdo(Vec2),
    Direito(Vec2),
}

macro_rules! controle {
    ($($nome:literal, $rotulo:literal => $fonte:expr),* $(,)?) => {
        /// (nome no mapa de entrada, rótulo na tela, origem). Os botões têm os
        /// nomes do Xbox e valem pela posição nos outros.
        pub const CONTROLE: &[(&str, &str, DoControle)] = &[$(($nome, $rotulo, $fonte)),*];
    };
}

use DoControle::{Botao, Direito, Esquerdo, Extra, Gatilho};

controle! {
    "controle_a", "A (baixo)" => Botao(GamepadButton::South),
    "controle_b", "B (direita)" => Botao(GamepadButton::East),
    "controle_x", "X (esquerda)" => Botao(GamepadButton::West),
    "controle_y", "Y (cima)" => Botao(GamepadButton::North),
    "controle_lb", "LB" => Botao(GamepadButton::LeftTrigger),
    "controle_rb", "RB" => Botao(GamepadButton::RightTrigger),
    "controle_lt", "LT" => Gatilho(GamepadButton::LeftTrigger2),
    "controle_rt", "RT" => Gatilho(GamepadButton::RightTrigger2),
    "controle_ls", "Apertar o analógico esquerdo" => Botao(GamepadButton::LeftThumb),
    "controle_rs", "Apertar o analógico direito" => Botao(GamepadButton::RightThumb),
    "controle_start", "Start" => Botao(GamepadButton::Start),
    "controle_select", "Select" => Botao(GamepadButton::Select),
    "controle_cima", "Direcional para cima" => Botao(GamepadButton::DPadUp),
    "controle_baixo", "Direcional para baixo" => Botao(GamepadButton::DPadDown),
    "controle_esquerda", "Direcional para a esquerda" => Botao(GamepadButton::DPadLeft),
    "controle_direita", "Direcional para a direita" => Botao(GamepadButton::DPadRight),
    "controle_guia", "Botão central (Xbox/PS)" => Botao(GamepadButton::Mode),
    "controle_c", "C" => Botao(GamepadButton::C),
    "controle_z", "Z" => Botao(GamepadButton::Z),
    "controle_extra1", "Extra 1 (traseiro)" => Extra(704),
    "controle_extra2", "Extra 2 (traseiro)" => Extra(705),
    "controle_extra3", "Extra 3 (traseiro)" => Extra(706),
    "controle_extra4", "Extra 4 (traseiro)" => Extra(707),
    "controle_extra5", "Extra 5 (traseiro)" => Extra(708),
    "controle_extra6", "Extra 6 (traseiro)" => Extra(709),
    "controle_extra7", "Extra 7 (traseiro)" => Extra(710),
    "controle_extra8", "Extra 8 (traseiro)" => Extra(711),
    "controle_extra9", "Extra 9 (traseiro)" => Extra(712),
    "controle_extra10", "Extra 10 (traseiro)" => Extra(713),
    "controle_extra11", "Extra 11 (traseiro)" => Extra(714),
    "controle_extra12", "Extra 12 (traseiro)" => Extra(715),
    "controle_extra13", "Extra 13 (traseiro)" => Extra(716),
    "controle_extra14", "Extra 14 (traseiro)" => Extra(717),
    "controle_extra15", "Extra 15 (traseiro)" => Extra(718),
    "controle_extra16", "Extra 16 (traseiro)" => Extra(719),
    "lstick_cima", "Analógico esquerdo para cima" => Esquerdo(Vec2::Y),
    "lstick_baixo", "Analógico esquerdo para baixo" => Esquerdo(Vec2::NEG_Y),
    "lstick_esquerda", "Analógico esquerdo para a esquerda" => Esquerdo(Vec2::NEG_X),
    "lstick_direita", "Analógico esquerdo para a direita" => Esquerdo(Vec2::X),
    "rstick_cima", "Analógico direito para cima" => Direito(Vec2::Y),
    "rstick_baixo", "Analógico direito para baixo" => Direito(Vec2::NEG_Y),
    "rstick_esquerda", "Analógico direito para a esquerda" => Direito(Vec2::NEG_X),
    "rstick_direita", "Analógico direito para a direita" => Direito(Vec2::X),
}

/// Quantos jogadores há, cada um com o seu controle.
pub const JOGADORES: usize = 4;

/// Botão que o sistema não nomeia e que não é um dos extras: o nome leva o código.
const OUTRO: &str = "controle_outro";

/// Os 16 bits de baixo do código de um botão sem nome.
fn codigo_do_sistema(codigo: u32) -> u16 {
    (codigo & 0xffff) as u16
}

/// Qual botão é o extra `n` (no Linux, `EV_KEY` e `BTN_TRIGGER_HAPPY`).
pub fn botao_extra(codigo: u16) -> GamepadButton {
    GamepadButton::Other(1 << 16 | u32::from(codigo))
}

/// Uma entrada que existe no mapa: tecla, mouse ou controle.
pub fn existe(nome: &str) -> bool {
    TECLAS.iter().any(|t| t.0 == nome)
        || BOTOES.iter().any(|b| b.0 == nome)
        || CONTROLE.iter().any(|c| c.0 == nome)
        || nome
            .strip_prefix(OUTRO)
            .is_some_and(|c| c.parse::<u16>().is_ok())
}

/// A família do controle, que muda o nome dos botões na tela.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Marca {
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
}

impl Marca {
    /// Pelo fabricante USB; sem ele, pelo nome. O resto vale como Xbox.
    pub fn de(fabricante: Option<u16>, nome: &str) -> Self {
        let nome = nome.to_lowercase();
        let tem = |p: &[&str]| p.iter().any(|p| nome.contains(p));
        match fabricante {
            Some(0x054c) => Self::PlayStation,
            Some(0x057e) => Self::Nintendo,
            Some(0x045e) => Self::Xbox,
            _ if tem(&[
                "playstation",
                "dualsense",
                "dualshock",
                "sony",
                "ps3",
                "ps4",
                "ps5",
            ]) =>
            {
                Self::PlayStation
            }
            _ if tem(&["nintendo", "switch", "joy-con"]) => Self::Nintendo,
            _ => Self::Xbox,
        }
    }

    /// Como os scripts veem.
    pub fn codigo(self) -> &'static str {
        match self {
            Self::Xbox => "xbox",
            Self::PlayStation => "playstation",
            Self::Nintendo => "nintendo",
        }
    }

    /// O nome do botão como está escrito neste controle.
    pub fn rotulo(self, entrada: &str) -> String {
        let proprio = match (self, entrada) {
            (Self::PlayStation, "controle_a") => "Cruz (baixo)",
            (Self::PlayStation, "controle_b") => "Círculo (direita)",
            (Self::PlayStation, "controle_x") => "Quadrado (esquerda)",
            (Self::PlayStation, "controle_y") => "Triângulo (cima)",
            (Self::PlayStation, "controle_lb") => "L1",
            (Self::PlayStation, "controle_rb") => "R1",
            (Self::PlayStation, "controle_lt") => "L2",
            (Self::PlayStation, "controle_rt") => "R2",
            (Self::PlayStation, "controle_ls") => "L3",
            (Self::PlayStation, "controle_rs") => "R3",
            (Self::PlayStation, "controle_start") => "Options",
            (Self::PlayStation, "controle_select") => "Create/Share",
            (Self::PlayStation, "controle_guia") => "Botão PS",
            (Self::Nintendo, "controle_a") => "B (baixo)",
            (Self::Nintendo, "controle_b") => "A (direita)",
            (Self::Nintendo, "controle_x") => "Y (esquerda)",
            (Self::Nintendo, "controle_y") => "X (cima)",
            (Self::Nintendo, "controle_lb") => "L",
            (Self::Nintendo, "controle_rb") => "R",
            (Self::Nintendo, "controle_lt") => "ZL",
            (Self::Nintendo, "controle_rt") => "ZR",
            (Self::Nintendo, "controle_start") => "+",
            (Self::Nintendo, "controle_select") => "-",
            (Self::Nintendo, "controle_guia") => "Home",
            (_, "controle_guia") => "Botão Xbox",
            _ => "",
        };
        if !proprio.is_empty() {
            return proprio.into();
        }
        if let Some(codigo) = entrada.strip_prefix(OUTRO) {
            return format!("Botão {codigo}");
        }
        CONTROLE
            .iter()
            .find(|c| c.0 == entrada)
            .map_or_else(|| entrada.to_string(), |c| c.1.to_string())
    }
}

/// Um controle ligado, para a interface e os scripts.
pub type Controle<'a> = (Entity, &'a Gamepad, &'a str);

/// A partir de quanto um gatilho ou analógico conta como apertado.
const LIMIAR: f32 = 0.5;

/// Zona morta em círculo: dentro dela é zero, e o resto volta a ir de 0 a 1.
pub fn sem_zona_morta(alavanca: Vec2, zona: f32) -> Vec2 {
    let tamanho = alavanca.length();
    let zona = zona.clamp(0.0, 0.9);
    if tamanho <= zona || tamanho == 0.0 {
        return Vec2::ZERO;
    }
    alavanca / tamanho * ((tamanho - zona) / (1.0 - zona)).min(1.0)
}

/// O que o jogador fez desde o último passo do jogo. As telas são mais rápidas
/// ou mais lentas que os 60 passos por segundo: os toques ficam guardados até um
/// passo vê-los, uma vez só.
///
/// Com `simulada`, os aparelhos de verdade não contam: quem joga é o MCP.
#[derive(Resource, Default)]
pub struct Entradas {
    /// De 0 a 1, o que está segurado agora.
    valores: HashMap<Cow<'static, str>, f32>,
    apertadas: HashSet<Cow<'static, str>>,
    soltas: HashSet<Cow<'static, str>>,
    /// Usadas pela interface: não valem até serem soltas.
    engolidas: HashSet<Cow<'static, str>>,
    /// O texto digitado desde o último passo (`jogo.digitado`).
    pub digitado: String,
    pub conectado: bool,
    /// Do primeiro controle que conta aqui.
    pub marca: Marca,
    pub nome: String,
    /// Um por jogador: o controle da vaga dele (o primeiro tem também o
    /// teclado e o mouse).
    jogadores: Vec<Entradas>,
    /// Que controle ocupa cada vaga.
    vagas: [Option<Entity>; JOGADORES],
    /// Os analógicos, já sem a zona morta; Y para cima.
    pub esquerdo: Vec2,
    pub direito: Vec2,
    simulada: Option<Simulada>,
}

/// O que o MCP segura no lugar do teclado, do mouse e dos controles.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Simulada {
    pub seguradas: Vec<String>,
    pub mouse: Option<MouseSimulado>,
    /// O elemento da interface a clicar no próximo quadro.
    pub clicar: Option<String>,
    /// O clique que não achou o elemento na tela.
    pub sem_alvo: Option<String>,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct MouseSimulado {
    /// Na vista do jogo, em pixels.
    pub posicao: Vec2,
    /// O que ele anda em cada quadro.
    pub movimento: Vec2,
    pub rolagem: f32,
}

impl Entradas {
    /// Troca os aparelhos pelo que o MCP pediu; `None` os devolve. O que
    /// continua segurado de um pedido para o outro não é apertado de novo.
    pub fn simular(&mut self, simulada: Option<Simulada>) {
        for jogador in self.jogadores.iter_mut().take(1) {
            jogador.simulada.clone_from(&simulada);
        }
        self.simulada = simulada;
    }

    pub fn simulada(&self) -> Option<&Simulada> {
        self.simulada.as_ref()
    }

    pub fn simulada_mut(&mut self) -> Option<&mut Simulada> {
        self.simulada.as_mut()
    }

    fn finge(&self, nome: &str) -> bool {
        self.simulada
            .as_ref()
            .is_some_and(|s| s.seguradas.iter().any(|n| n == nome))
    }

    pub fn valor(&self, nome: &str) -> f32 {
        if self.engolidas.contains(nome) {
            return 0.0;
        }
        self.valores.get(nome).copied().unwrap_or(0.0)
    }

    /// A interface usou esta entrada: os scripts não a veem até ser solta.
    pub fn engolir(&mut self, nome: &str) {
        let nome: Cow<'static, str> = nome.to_string().into();
        self.apertadas.remove(&nome);
        self.soltas.remove(&nome);
        self.engolidas.insert(nome);
        for jogador in &mut self.jogadores {
            jogador.engolir_so_este(self.engolidas.iter());
        }
    }

    fn engolir_so_este<'a>(&mut self, nomes: impl Iterator<Item = &'a Cow<'static, str>>) {
        for nome in nomes {
            self.apertadas.remove(nome);
            self.soltas.remove(nome);
            self.engolidas.insert(nome.clone());
        }
    }

    pub fn segurada(&self, nome: &str) -> bool {
        self.valor(nome) >= LIMIAR
    }

    pub fn apertou(&self, nome: &str) -> bool {
        self.apertadas.contains(nome)
    }

    pub fn soltou(&self, nome: &str) -> bool {
        self.soltas.contains(nome)
    }

    /// Verdadeiro se alguma entrada está sendo segurada agora.
    pub fn tem_segurada(&self) -> bool {
        !self.valores.is_empty()
    }

    /// Verdadeiro se alguma entrada foi apertada neste passo.
    pub fn tem_apertada(&self) -> bool {
        !self.apertadas.is_empty()
    }

    /// O primeiro nome apertado desde o último quadro, para capturar a entrada.
    pub fn apertada_agora(&self, menos_o_mouse: bool) -> Option<String> {
        let ordem = TECLAS
            .iter()
            .map(|t| t.0)
            .chain(CONTROLE.iter().map(|c| c.0))
            .chain(BOTOES.iter().map(|b| b.0).filter(|_| !menos_o_mouse));
        ordem
            .filter(|n| self.apertadas.contains(*n))
            .map(str::to_string)
            .next()
            .or_else(|| {
                let outro = self.apertadas.iter().find(|n| n.starts_with(OUTRO));
                outro.map(|n| n.to_string())
            })
    }

    /// As entradas de um jogador (0 é o primeiro).
    pub fn jogador(&self, i: usize) -> Option<&Entradas> {
        self.jogadores.get(i)
    }

    /// Em que vaga (jogador) o controle está.
    pub fn vaga(&self, controle: Entity) -> Option<usize> {
        self.vagas.iter().position(|v| *v == Some(controle))
    }

    /// Esquece os toques que um passo já viu (ou que ninguém vai ver).
    pub fn consumir(&mut self) {
        self.apertadas.clear();
        self.soltas.clear();
        self.digitado.clear();
        for jogador in &mut self.jogadores {
            jogador.consumir();
        }
    }

    /// Junta um quadro de tela. Todos os controles valem como um jogador só em
    /// `self`; cada jogador tem também o seu.
    pub fn juntar<'a>(
        &mut self,
        teclado: Option<&ButtonInput<KeyCode>>,
        botoes: Option<&ButtonInput<MouseButton>>,
        controles: impl IntoIterator<Item = Controle<'a>>,
        zona_morta: f32,
    ) {
        let simulando = self.simulada.is_some();
        let teclado = teclado.filter(|_| !simulando);
        let botoes = botoes.filter(|_| !simulando);
        let mut controles: Vec<Controle> = controles.into_iter().filter(|_| !simulando).collect();
        controles.sort_by_key(|c| c.0.index());
        // Quem saiu libera a vaga; quem chegou fica na primeira livre.
        for vaga in &mut self.vagas {
            if vaga.is_some_and(|e| !controles.iter().any(|c| c.0 == e)) {
                *vaga = None;
            }
        }
        for &(entidade, ..) in &controles {
            if !self.vagas.contains(&Some(entidade))
                && let Some(livre) = self.vagas.iter_mut().find(|v| v.is_none())
            {
                *livre = Some(entidade);
            }
        }
        self.juntar_um(teclado, botoes, &controles, zona_morta);
        self.jogadores.resize_with(JOGADORES, Self::default);
        self.jogadores[0].simulada.clone_from(&self.simulada);
        for (i, jogador) in self.jogadores.iter_mut().enumerate() {
            let dele: Vec<Controle> = controles
                .iter()
                .filter(|c| self.vagas[i] == Some(c.0))
                .copied()
                .collect();
            jogador.juntar_um(
                teclado.filter(|_| i == 0),
                botoes.filter(|_| i == 0),
                &dele,
                zona_morta,
            );
        }
    }

    fn juntar_um(
        &mut self,
        teclado: Option<&ButtonInput<KeyCode>>,
        botoes: Option<&ButtonInput<MouseButton>>,
        controles: &[Controle],
        zona_morta: f32,
    ) {
        self.conectado = !controles.is_empty();
        // O do primeiro jogador manda nos nomes.
        let principal = self
            .vagas
            .iter()
            .flatten()
            .find_map(|e| controles.iter().find(|c| c.0 == *e))
            .or_else(|| controles.first());
        self.marca = principal.map_or_else(Marca::default, |c| Marca::de(c.1.vendor_id(), c.2));
        self.nome = principal.map_or_else(String::new, |c| c.2.to_string());
        let controles: Vec<&Gamepad> = controles.iter().map(|c| c.1).collect();
        let maior = |a: Vec2, b: Vec2| if b.length() > a.length() { b } else { a };
        self.esquerdo = controles.iter().fold(Vec2::ZERO, |v, c| {
            maior(v, sem_zona_morta(c.left_stick(), zona_morta))
        });
        self.direito = controles.iter().fold(Vec2::ZERO, |v, c| {
            maior(v, sem_zona_morta(c.right_stick(), zona_morta))
        });
        if self.simulada.is_some() {
            for &(nome, _, fonte) in CONTROLE {
                match fonte {
                    Esquerdo(direcao) if self.finge(nome) => self.esquerdo += direcao,
                    Direito(direcao) if self.finge(nome) => self.direito += direcao,
                    _ => {}
                }
                self.conectado |= self.finge(nome);
            }
        }
        for &(nome, codigo) in TECLAS {
            let (segurada, apertada, solta) = teclado.map_or((false, false, false), |t| {
                (
                    t.pressed(codigo),
                    t.just_pressed(codigo),
                    t.just_released(codigo),
                )
            });
            self.anotar(nome.into(), f32::from(segurada), apertada, solta);
        }
        for &(nome, botao) in BOTOES {
            let (segurada, apertada, solta) = botoes.map_or((false, false, false), |b| {
                (
                    b.pressed(botao),
                    b.just_pressed(botao),
                    b.just_released(botao),
                )
            });
            self.anotar(nome.into(), f32::from(segurada), apertada, solta);
        }
        let digital = |botao: GamepadButton| {
            (
                f32::from(controles.iter().any(|c| c.pressed(botao))),
                controles.iter().any(|c| c.just_pressed(botao)),
                controles.iter().any(|c| c.just_released(botao)),
            )
        };
        for &(nome, _, fonte) in CONTROLE {
            let (valor, apertada, solta) = match fonte {
                Botao(botao) => digital(botao),
                Extra(codigo) => digital(botao_extra(codigo)),
                Gatilho(botao) => {
                    let valor = controles
                        .iter()
                        .filter_map(|c| c.get(botao))
                        .fold(0.0, f32::max);
                    (valor, false, false)
                }
                Esquerdo(direcao) => (self.esquerdo.dot(direcao).max(0.0), false, false),
                Direito(direcao) => (self.direito.dot(direcao).max(0.0), false, false),
            };
            self.anotar(nome.into(), valor, apertada, solta);
        }
        // Os botões sem nome que não são extras entram pelo código.
        let mut outros: Vec<u16> = controles
            .iter()
            .flat_map(|c| {
                let digital = c.digital();
                digital
                    .get_pressed()
                    .chain(digital.get_just_pressed())
                    .chain(digital.get_just_released())
            })
            .filter_map(|b| match b {
                GamepadButton::Other(c) => Some(codigo_do_sistema(*c)),
                _ => None,
            })
            .filter(|c| !CONTROLE.iter().any(|e| matches!(e.2, Extra(x) if x == *c)))
            .collect();
        outros.sort_unstable();
        outros.dedup();
        let mut nomes: HashSet<Cow<'static, str>> = outros
            .iter()
            .map(|c| format!("{OUTRO}{c}").into())
            .collect();
        // Um que estava segurado e sumiu (controle desconectado) é solto.
        nomes.extend(
            self.valores
                .keys()
                .filter(|n| n.starts_with(OUTRO))
                .cloned(),
        );
        for nome in nomes {
            let codigo: u16 = nome[OUTRO.len()..].parse().unwrap_or(0);
            let tem = |f: fn(&ButtonInput<GamepadButton>, &GamepadButton) -> bool| {
                controles.iter().any(|c| {
                    let digital = c.digital();
                    digital
                        .get_pressed()
                        .chain(digital.get_just_pressed())
                        .chain(digital.get_just_released())
                        .any(|b| {
                            matches!(b, GamepadButton::Other(x) if codigo_do_sistema(*x) == codigo)
                                && f(digital, b)
                        })
                })
            };
            let segurada = tem(|d, b| d.pressed(*b));
            let apertada = tem(|d, b| d.just_pressed(*b));
            let solta = tem(|d, b| d.just_released(*b));
            self.anotar(nome, f32::from(segurada), apertada, solta);
        }
    }

    fn anotar(&mut self, nome: Cow<'static, str>, valor: f32, apertada: bool, solta: bool) {
        let valor = if self.finge(&nome) { 1.0 } else { valor };
        let antes = self
            .valores
            .get(nome.as_ref())
            .is_some_and(|v| *v >= LIMIAR);
        let agora = valor >= LIMIAR;
        if !agora && !apertada && self.engolidas.remove(&nome) {
            self.valores.insert(nome, valor);
            return;
        }
        if apertada || agora && !antes {
            self.apertadas.insert(nome.clone());
        }
        if solta || antes && !agora {
            self.soltas.insert(nome.clone());
        }
        self.valores.insert(nome, valor);
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Acao {
    pub nome: String,
    /// Nomes de [`TECLAS`], [`BOTOES`] ou [`CONTROLE`]; qualquer um aciona.
    pub entradas: Vec<String>,
}

pub fn acoes_iniciais() -> Vec<Acao> {
    let acao = |nome: &str, entradas: &[&str]| Acao {
        nome: nome.into(),
        entradas: entradas.iter().map(|e| e.to_string()).collect(),
    };
    vec![
        acao("frente", &["w", "cima", "lstick_cima", "controle_cima"]),
        acao("tras", &["s", "baixo", "lstick_baixo", "controle_baixo"]),
        acao(
            "esquerda",
            &["a", "esquerda", "lstick_esquerda", "controle_esquerda"],
        ),
        acao(
            "direita",
            &["d", "direita", "lstick_direita", "controle_direita"],
        ),
        acao("pular", &["espaco", "controle_a"]),
        acao("atirar", &["mouse_esquerdo", "controle_rt"]),
    ]
}

/// Acrescenta às ações que têm nome de uma ação inicial as entradas de controle
/// dela que faltarem, para projetos de antes do controle.
pub fn completar_com_controle(acoes: &mut [Acao]) {
    for inicial in acoes_iniciais() {
        for acao in acoes.iter_mut().filter(|a| a.nome == inicial.nome) {
            for entrada in &inicial.entradas {
                let do_controle = CONTROLE.iter().any(|c| c.0 == entrada);
                if do_controle && !acao.entradas.contains(entrada) {
                    acao.entradas.push(entrada.clone());
                }
            }
        }
    }
}

/// Um toque na tela (celular ou tela sensível), em coordenadas da janela.
#[derive(Debug, Clone, Copy, Default)]
pub struct Toque {
    pub id: u64,
    pub posicao: Vec2,
    pub delta: Vec2,
    /// Posição normalizada na vista (0.0 a 1.0 em X e Y), preenchida em `jogo.rs`.
    pub normalizado: Vec2,
    pub comecou: bool,
    pub terminou: bool,
}

/// Movimento do mouse e toques juntados entre os passos fixos do jogo.
#[derive(Resource, Default)]
pub struct MouseAcumulado {
    pub movimento: Vec2,
    pub rolagem: f32,
    pub toques: Vec<Toque>,
}

pub fn juntar_mouse(
    mut juntado: ResMut<MouseAcumulado>,
    movimento: Option<Res<AccumulatedMouseMotion>>,
    rolagem: Option<Res<AccumulatedMouseScroll>>,
    toques: Option<Res<Touches>>,
) {
    if let Some(movimento) = movimento {
        juntado.movimento += movimento.delta;
    }
    if let Some(rolagem) = rolagem {
        juntado.rolagem += rolagem.delta.y;
    }
    if let Some(toques) = toques {
        let mut lista = Vec::new();
        for dedo in toques.iter() {
            lista.push(Toque {
                id: dedo.id(),
                posicao: dedo.position(),
                delta: dedo.delta(),
                normalizado: Vec2::ZERO,
                comecou: toques.just_pressed(dedo.id()),
                terminou: false,
            });
        }
        for dedo in toques.iter_just_released() {
            lista.push(Toque {
                id: dedo.id(),
                posicao: dedo.position(),
                delta: dedo.delta(),
                normalizado: Vec2::ZERO,
                comecou: false,
                terminou: true,
            });
        }
        juntado.toques = lista;
    }
}

/// `CHRONOS_CONTROLE=playstation,nintendo` liga controles de mentira, com alguns
/// botões apertados, para conferir na tela sem o aparelho.
pub fn controles_de_mentira(
    mut commands: Commands,
    mut quadro: Local<u32>,
    mut ligados: Local<Vec<Entity>>,
    mut conexoes: MessageWriter<GamepadConnectionEvent>,
    mut eventos: MessageWriter<RawGamepadEvent>,
) {
    *quadro += 1;
    let Ok(pedidos) = std::env::var("CHRONOS_CONTROLE") else {
        return;
    };
    if *quadro == 2 {
        for tipo in pedidos.split(',') {
            let (nome, fabricante) = match tipo {
                "playstation" => ("DualSense de mentira", 0x054c),
                "nintendo" => ("Pro Controller de mentira", 0x057e),
                _ => ("Xbox de mentira", 0x045e),
            };
            let gamepad = commands.spawn_empty().id();
            conexoes.write(GamepadConnectionEvent::new(
                gamepad,
                GamepadConnection::Connected {
                    name: nome.into(),
                    vendor_id: Some(fabricante),
                    product_id: Some(1),
                },
            ));
            ligados.push(gamepad);
        }
    }
    if *quadro == 10 {
        for (i, &gamepad) in ligados.iter().enumerate() {
            let botao = if i == 0 {
                GamepadButton::South
            } else {
                GamepadButton::East
            };
            eventos.write(RawGamepadButtonChangedEvent::new(gamepad, botao, 1.0).into());
            let gatilho =
                RawGamepadButtonChangedEvent::new(gamepad, GamepadButton::RightTrigger2, 0.7);
            eventos.write(gatilho.into());
            let x = if i == 0 { -0.25 } else { 0.25 };
            eventos
                .write(RawGamepadAxisChangedEvent::new(gamepad, GamepadAxis::LeftStickX, x).into());
        }
    }
}

#[cfg(test)]
mod testes;
