//! Modo Play: scripts em passo fixo de 60 Hz. O comportamento dos objetos
//! (movimento, perseguição, câmera lenta) mora nos scripts de `assets/scripts/`.

use bevy::prelude::*;

use crate::{
    cena::{Instantaneo, NaCena, PedidoDeCena, UsaScripts},
    console::Console,
    fisica::{Mundo, alvos_do_raio},
    projeto::Projeto,
    scripts::{Entrada, Scripts},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Modo {
    #[default]
    Editando,
    Jogando,
    Pausado,
}

#[derive(Resource)]
pub struct Jogo {
    pub modo: Modo,
    /// Velocidade do mundo, mudada pelos scripts: 1 é normal, 0.3 é câmera lenta.
    pub escala_do_tempo: f32,
    /// Falso enquanto um campo de texto do editor está em uso.
    pub teclado_livre: bool,
    antes: Option<Instantaneo>,
    um_quadro: bool,
}

impl Default for Jogo {
    fn default() -> Self {
        Self {
            modo: Modo::default(),
            escala_do_tempo: 1.0,
            teclado_livre: false,
            antes: None,
            um_quadro: false,
        }
    }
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
        self.escala_do_tempo = 1.0;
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

/// Segundos (em tempo real) do quadro que está sendo simulado, se houver um.
#[derive(Resource, Default)]
pub struct Passo(pub Option<f32>);

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PassoDoJogo;

pub struct JogoPlugin;

impl Plugin for JogoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Jogo>()
            .init_resource::<Scripts>()
            .init_resource::<Console>()
            .init_resource::<Passo>()
            .init_resource::<Mundo>()
            .insert_resource(Time::<Fixed>::from_hz(60.0))
            .add_systems(FixedUpdate, simular.in_set(PassoDoJogo));
    }
}

fn simular(
    mut jogo: ResMut<Jogo>,
    tempo: Res<Time>,
    teclado: Res<ButtonInput<KeyCode>>,
    projeto: Res<Projeto>,
    mut scripts: ResMut<Scripts>,
    mut console: ResMut<Console>,
    mut atores: Query<(Entity, &NaCena, &Name, &mut Transform, Option<&UsaScripts>)>,
    mut passo: ResMut<Passo>,
    mut mundo: ResMut<Mundo>,
) {
    passo.0 = None;
    if !jogo.deve_avancar() {
        return;
    }
    jogo.um_quadro = false;
    let dt_real = tempo.delta_secs();
    passo.0 = Some(dt_real);
    let dt = dt_real * jogo.escala_do_tempo;

    // As teclas não chegam aos scripts enquanto se digita no editor.
    let teclado = jogo.teclado_livre.then_some(&*teclado);
    // Foto das posições antes do quadro, para a ordem dos scripts não importar.
    let posicoes: Vec<(String, Vec3)> = atores
        .iter()
        .map(|(_, _, nome, transform, _)| (nome.to_string(), transform.translation))
        .collect();
    let entrada = Entrada::nova(dt_real, jogo.escala_do_tempo, teclado, &posicoes);
    scripts.definir_alvos(alvos_do_raio(&mundo, |e| {
        atores.get(e).ok().map(|ator| *ator.3)
    }));

    let mut ordem: Vec<_> = atores.iter_mut().collect();
    ordem.sort_by_key(|ator| ator.1.0);
    for (entidade, _, _, mut transform, usados) in ordem {
        let estado = mundo.estados.entry(entidade).or_default();
        for arquivo in usados.iter().flat_map(|u| &u.0) {
            let mut novo = *transform;
            match scripts.executar(&projeto.raiz, arquivo, &mut novo, estado, dt, &entrada) {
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
    // Vale a partir da física deste quadro.
    if let Some(escala) = scripts.pedido_de_escala() {
        jogo.escala_do_tempo = escala;
    }
}
