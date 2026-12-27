//! O cursor preso no jogo (`travar_mouse`), como na Unity: preso e escondido no
//! Play, solto com Esc, ao pausar ou quando a janela perde o foco, e preso de
//! novo com um clique no jogo.
//!
//! O modo pedido é `Locked`: o Wayland e o Windows o atendem. O X11 não, e o
//! Bevy cai para `Confined` (preso dentro da janela); lá o cursor é devolvido
//! ao centro da vista a cada quadro.

use bevy::{
    input::InputSystems,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use crate::jogo::{Jogo, Modo};

const BOTOES: [MouseButton; 3] = [MouseButton::Left, MouseButton::Right, MouseButton::Middle];

/// O pedido dos scripts e o que vale agora.
#[derive(Default, Debug)]
pub struct Trava {
    /// O último `travar_mouse()` de um script.
    pub pedida: bool,
    /// A pessoa (ou a engine) soltou: só um clique no jogo prende de novo.
    solta: bool,
    /// O cursor está preso.
    travada: bool,
}

impl Trava {
    pub fn pedir(&mut self, travar: bool) {
        self.pedida = travar;
        if !travar {
            self.solta = false;
        }
    }

    pub fn travada(&self) -> bool {
        self.travada
    }

    fn suspender(&mut self) {
        self.travada = false;
    }

    fn soltar(&mut self) {
        if self.travada {
            self.solta = true;
            self.travada = false;
        }
    }

    /// `pode`: jogando, com a janela em foco e a vista do jogo à mostra.
    /// `clicou`: um botão do mouse foi apertado sobre o jogo. Devolve se o
    /// clique serviu para prender, e não deve chegar ao script.
    fn atualizar(&mut self, pode: bool, esc: bool, clicou: bool) -> bool {
        if esc || !pode {
            self.soltar();
            return false;
        }
        let engolir = clicou && self.pedida && self.solta;
        if engolir {
            self.solta = false;
        }
        self.travada = self.pedida && !self.solta;
        engolir
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ControleDoCursor;

pub struct CursorPlugin;

impl Plugin for CursorPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PreUpdate,
            (controlar, aplicar)
                .chain()
                .in_set(ControleDoCursor)
                .after(InputSystems),
        );
    }
}

fn controlar(
    mut jogo: ResMut<Jogo>,
    janela: Query<&Window, With<PrimaryWindow>>,
    teclado: Res<ButtonInput<KeyCode>>,
    mut botoes: ResMut<ButtonInput<MouseButton>>,
) {
    let Ok(janela) = janela.single() else {
        return;
    };
    let area = jogo.area_do_jogo;
    let pode = jogo.modo == Modo::Jogando && janela.focused && area.is_some();
    let sobre = janela
        .cursor_position()
        .zip(area)
        .is_some_and(|(p, a)| a.contains(p));
    let clicou = sobre && BOTOES.iter().any(|&b| botoes.just_pressed(b));
    let esc = teclado.just_pressed(KeyCode::Escape);
    // Com o jogo pausado há um menu: o cursor volta, e prende de novo sozinho.
    if jogo.pausa_do_jogo || jogo.carregando {
        jogo.trava.suspender();
        return;
    }
    if jogo.trava.atualizar(pode, esc, clicou) {
        // Sem o `just_released` depois: o script não vê nada deste clique.
        for botao in BOTOES {
            botoes.reset(botao);
        }
    }
}

/// Leva o estado à janela, só quando muda.
fn aplicar(
    jogo: Res<Jogo>,
    mut janela: Query<(&mut Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut anterior: Local<Option<Vec2>>,
    mut aplicado: Local<bool>,
) {
    let Ok((mut janela, mut cursor)) = janela.single_mut() else {
        return;
    };
    let travada = jogo.trava.travada();
    if travada != *aplicado {
        *aplicado = travada;
        cursor.grab_mode = if travada {
            CursorGrabMode::Locked
        } else {
            CursorGrabMode::None
        };
        cursor.visible = !travada;
        *anterior = None;
    }
    if !travada {
        return;
    }
    // Com `Locked` o cursor não anda. Se andou, o sistema só o confinou (X11):
    // volta ao centro, para não parar na borda nem sair da vista.
    let posicao = janela.cursor_position();
    if let (Some(antes), Some(agora), Some(area)) = (*anterior, posicao, jogo.area_do_jogo)
        && antes.distance_squared(agora) > 0.25
        && area.center().distance_squared(agora) > 1.0
    {
        janela.set_cursor_position(Some(area.center()));
    }
    *anterior = posicao;
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn esc_e_perder_o_foco_soltam_e_so_um_clique_prende_de_novo() {
        let mut trava = Trava::default();
        assert!(!trava.atualizar(true, false, false));
        assert!(!trava.travada());
        trava.pedir(true);
        trava.atualizar(true, false, false);
        assert!(trava.travada());

        trava.atualizar(true, true, false);
        assert!(!trava.travada());
        // O script pede a cada quadro: o Esc continua valendo.
        trava.pedir(true);
        trava.atualizar(true, false, false);
        assert!(!trava.travada());
        assert!(trava.atualizar(true, false, true), "o clique é engolido");
        assert!(trava.travada());
        assert!(!trava.atualizar(true, false, true), "preso, o clique passa");

        // Pausa, ponto de parada ou perda de foco.
        trava.atualizar(false, false, false);
        trava.atualizar(true, false, false);
        assert!(!trava.travada());

        // Soltar pelo script limpa o Esc: o próximo pedido prende na hora.
        trava.pedir(false);
        trava.pedir(true);
        trava.atualizar(true, false, false);
        assert!(trava.travada());
    }

    #[test]
    fn o_clique_que_prende_nao_chega_ao_jogo_e_o_cursor_muda_na_janela() {
        let mut app = App::new();
        app.init_resource::<Jogo>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Update, (controlar, aplicar).chain());
        let mut janela = Window::default();
        janela.set_cursor_position(Some(Vec2::new(100.0, 100.0)));
        let janela = app
            .world_mut()
            .spawn((janela, CursorOptions::default(), PrimaryWindow))
            .id();
        let mut jogo = app.world_mut().resource_mut::<Jogo>();
        jogo.iniciar(default());
        jogo.area_do_jogo = Some(Rect::new(0.0, 0.0, 400.0, 300.0));
        jogo.trava.pedir(true);
        app.update();
        let cursor = |app: &App| {
            let c = app.world().get::<CursorOptions>(janela).unwrap();
            (c.grab_mode, c.visible)
        };
        assert_eq!(cursor(&app), (CursorGrabMode::Locked, false));

        let apertar = |app: &mut App, tecla| {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(tecla);
        };
        apertar(&mut app, KeyCode::Escape);
        app.update();
        assert_eq!(cursor(&app), (CursorGrabMode::None, true));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();

        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert_eq!(cursor(&app), (CursorGrabMode::Locked, false));
        let botoes = app.world().resource::<ButtonInput<MouseButton>>();
        assert!(!botoes.pressed(MouseButton::Left));
        assert!(!botoes.just_pressed(MouseButton::Left));

        // Parar solta e esquece o pedido.
        app.world_mut().resource_mut::<Jogo>().encerrar();
        app.update();
        assert_eq!(cursor(&app), (CursorGrabMode::None, true));
        assert!(!app.world().resource::<Jogo>().trava.pedida);
    }
}
