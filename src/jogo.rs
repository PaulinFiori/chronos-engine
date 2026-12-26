//! Modo Play: Chronos e scripts em passo fixo de 60 Hz. O comportamento dos
//! objetos (movimento, perseguição) mora nos scripts de `assets/scripts/`.

use bevy::prelude::*;

use crate::{
    cena::{Instantaneo, NaCena, PedidoDeCena, UsaScripts},
    console::Console,
    projeto::Projeto,
    scripts::{Entrada, Scripts},
};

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
            .add_systems(FixedUpdate, simular);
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
    projeto: Res<Projeto>,
    mut scripts: ResMut<Scripts>,
    mut console: ResMut<Console>,
    mut atores: Query<(&NaCena, &Name, &mut Transform, Option<&UsaScripts>)>,
) {
    if !jogo.deve_avancar() {
        return;
    }
    jogo.um_quadro = false;
    let dt_real = tempo.delta_secs();
    let dt = dt_real * jogo.chronos.escala_do_mundo();

    // As teclas não chegam aos scripts enquanto se digita no editor.
    let teclado = jogo.teclado_livre.then_some(&*teclado);
    // Foto das posições antes do quadro, para a ordem dos scripts não importar.
    let posicoes: Vec<(String, Vec3)> = atores
        .iter()
        .map(|(_, nome, transform, _)| (nome.to_string(), transform.translation))
        .collect();
    let entrada = Entrada::nova(dt_real, teclado, &posicoes);

    let mut ordem: Vec<_> = atores.iter_mut().collect();
    ordem.sort_by_key(|ator| ator.0.0);
    for (_, _, mut transform, usados) in ordem {
        for arquivo in usados.iter().flat_map(|u| &u.0) {
            let mut novo = *transform;
            match scripts.executar(&projeto.raiz, arquivo, &mut novo, dt, &entrada) {
                Ok(()) => {
                    transform.set_if_neq(novo);
                }
                Err(erro) => {
                    error!("{erro}");
                    console.escrever(format!("Erro no script {erro}"));
                }
            }
        }
    }
    jogo.chronos.avancar(dt_real);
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
