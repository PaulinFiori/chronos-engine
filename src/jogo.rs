//! Modo Play: movimento e Chronos em passo fixo de 60 Hz.

use bevy::prelude::*;

use crate::{
    cena::{Instantaneo, Papel, PedidoDeCena, UsaScript},
    console::Console,
    projeto::Projeto,
    scripts::Scripts,
};

const VELOCIDADE_JOGADOR: f32 = 5.0;
const VELOCIDADE_INIMIGO: f32 = 2.5;
const DISTANCIA_DO_INIMIGO: f32 = 1.4;

/// Regras da seção 4.2 do GDD do Chronos Edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chronos {
    pub barra: f32,
    pub ativo: bool,
}

impl Default for Chronos {
    fn default() -> Self {
        Self {
            barra: 100.0,
            ativo: false,
        }
    }
}

impl Chronos {
    pub const LIMIAR: f32 = 50.0;
    const DRENO: f32 = 20.0;

    pub fn alternar(&mut self) {
        self.ativo = !self.ativo && self.barra >= Self::LIMIAR;
    }

    pub fn avancar(&mut self, dt: f32) {
        if self.ativo {
            self.barra -= Self::DRENO * dt;
            // Margem para o erro de ponto flutuante não render um quadro a mais.
            if self.barra <= 0.001 {
                *self = Self {
                    barra: 0.0,
                    ativo: false,
                };
            }
        }
    }

    /// Fator de tempo dos inimigos. O jogador sempre fica em 1.0.
    pub fn escala_do_mundo(&self) -> f32 {
        if self.ativo { 0.3 } else { 1.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Modo {
    #[default]
    Editando,
    Jogando,
    Pausado,
}

#[derive(Resource, Default)]
pub struct Jogo {
    pub modo: Modo,
    pub chronos: Chronos,
    /// Falso enquanto um campo de texto do editor está em uso.
    pub teclado_livre: bool,
    antes: Option<Instantaneo>,
    um_quadro: bool,
}

impl Jogo {
    fn deve_avancar(&self) -> bool {
        self.modo == Modo::Jogando || self.um_quadro
    }

    pub fn rodando(&self) -> bool {
        self.modo != Modo::Editando
    }

    pub fn iniciar(&mut self, cena: Instantaneo) {
        self.antes = Some(cena);
        self.chronos = Chronos::default();
        self.modo = Modo::Jogando;
    }

    /// Volta a cena ao estado de antes do Play.
    pub fn parar(&mut self, pedidos: &mut MessageWriter<PedidoDeCena>) {
        if let Some(cena) = self.antes.take() {
            pedidos.write(PedidoDeCena::Restaurar(cena));
        }
        self.modo = Modo::Editando;
    }

    pub fn alternar_pausa(&mut self) {
        self.modo = match self.modo {
            Modo::Jogando => Modo::Pausado,
            Modo::Pausado => Modo::Jogando,
            Modo::Editando => Modo::Editando,
        };
    }

    pub fn avancar_um_quadro(&mut self) {
        self.um_quadro = self.modo == Modo::Pausado;
    }
}

pub struct JogoPlugin;

impl Plugin for JogoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Jogo>()
            .init_resource::<Scripts>()
            .init_resource::<Console>()
            .insert_resource(Time::<Fixed>::from_hz(60.0))
            .add_systems(Update, comandos_do_jogador)
            .add_systems(FixedUpdate, (simular, rodar_scripts).chain());
    }
}

fn comandos_do_jogador(mut jogo: ResMut<Jogo>, teclado: Res<ButtonInput<KeyCode>>) {
    if jogo.modo != Modo::Jogando || !jogo.teclado_livre {
        return;
    }
    if teclado.just_pressed(KeyCode::KeyQ) {
        jogo.chronos.alternar();
    }
    // Só para teste, até o combate existir e recarregar a barra.
    if teclado.just_pressed(KeyCode::KeyR) && !jogo.chronos.ativo {
        jogo.chronos.barra = 100.0;
    }
}

fn simular(
    mut jogo: ResMut<Jogo>,
    tempo: Res<Time>,
    teclado: Res<ButtonInput<KeyCode>>,
    mut atores: Query<(&Papel, &mut Transform)>,
) {
    if !jogo.deve_avancar() {
        return;
    }
    let dt = tempo.delta_secs();

    let mut direcao = Vec3::ZERO;
    if jogo.teclado_livre {
        for (tecla, passo) in [
            (KeyCode::KeyW, Vec3::NEG_Z),
            (KeyCode::KeyS, Vec3::Z),
            (KeyCode::KeyA, Vec3::NEG_X),
            (KeyCode::KeyD, Vec3::X),
        ] {
            if teclado.pressed(tecla) {
                direcao += passo;
            }
        }
    }
    let mut jogador = None;
    for (papel, mut transform) in &mut atores {
        if *papel == Papel::Jogador {
            transform.translation += direcao.normalize_or_zero() * VELOCIDADE_JOGADOR * dt;
            jogador = Some(transform.translation);
        }
    }

    let passo = VELOCIDADE_INIMIGO * jogo.chronos.escala_do_mundo() * dt;
    if let Some(jogador) = jogador {
        for (papel, mut transform) in &mut atores {
            if *papel != Papel::Inimigo {
                continue;
            }
            let mut ate = jogador - transform.translation;
            ate.y = 0.0;
            let falta = ate.length() - DISTANCIA_DO_INIMIGO;
            if falta > 0.0 {
                transform.translation += ate.normalize() * passo.min(falta);
            }
        }
    }
    jogo.chronos.avancar(dt);
}

/// Roda depois de `simular`. O Chronos também desacelera os scripts, menos o do jogador.
fn rodar_scripts(
    mut jogo: ResMut<Jogo>,
    tempo: Res<Time>,
    projeto: Res<Projeto>,
    mut scripts: ResMut<Scripts>,
    mut console: ResMut<Console>,
    mut atores: Query<(&UsaScript, Option<&Papel>, &mut Transform)>,
) {
    if !jogo.deve_avancar() {
        return;
    }
    jogo.um_quadro = false;
    for (script, papel, mut transform) in &mut atores {
        let escala = if papel == Some(&Papel::Jogador) {
            1.0
        } else {
            jogo.chronos.escala_do_mundo()
        };
        let dt = tempo.delta_secs() * escala;
        if let Err(erro) = scripts.executar(&projeto.raiz, &script.0, &mut transform, dt) {
            error!("{erro}");
            console.escrever(format!("Erro no script {erro}"));
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn quadros_ate_acabar(mut chronos: Chronos) -> u32 {
        chronos.alternar();
        let mut quadros = 0;
        while chronos.ativo {
            chronos.avancar(1.0 / 60.0);
            quadros += 1;
        }
        quadros
    }

    #[test]
    fn duracao_segue_o_gdd() {
        assert_eq!(quadros_ate_acabar(Chronos::default()), 300); // 5,0 s
        let minimo = Chronos {
            barra: 50.0,
            ativo: false,
        };
        assert_eq!(quadros_ate_acabar(minimo), 150); // 2,5 s
    }

    #[test]
    fn nao_liga_abaixo_do_limiar_e_desliga_manualmente() {
        let mut chronos = Chronos {
            barra: 49.0,
            ativo: false,
        };
        chronos.alternar();
        assert!(!chronos.ativo);

        chronos.barra = 100.0;
        chronos.alternar();
        assert_eq!(chronos.escala_do_mundo(), 0.3);
        chronos.alternar();
        assert_eq!(chronos.escala_do_mundo(), 1.0);
    }
}
