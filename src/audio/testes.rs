use std::time::Duration;

use super::*;
use crate::scripts::DoObjeto;

/// Os sons são os da demonstração.
const DEMO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testes/audio/assets");

fn app() -> App {
    let mut app = App::new();
    app.insert_resource(Projeto { raiz: DEMO.into() })
        .insert_resource(crate::config::ConfigDoProjeto::default())
        .init_resource::<Jogo>()
        .init_resource::<Time>()
        .init_resource::<Mundo>()
        .init_resource::<Console>()
        .init_resource::<Scripts>()
        .init_resource::<Mesa>()
        .init_resource::<Opcoes>()
        .init_resource::<Assets<Faixa>>()
        .add_message::<MudouFora>()
        .add_systems(Update, tocar);
    app.world_mut().resource_mut::<Jogo>().modo = Modo::Jogando;
    app.world_mut()
        .spawn((NaCena(0), Tipo::Camera, Transform::default()));
    app
}

fn fonte(app: &mut App, audio: Audio, posicao: Vec3) -> Entity {
    let audio = Audio {
        arquivo: "audios/radio.ogg".into(),
        ..audio
    };
    let onde = Transform::from_translation(posicao);
    app.world_mut()
        .spawn((NaCena(1), Tipo::Vazio, onde, audio))
        .id()
}

fn passar(app: &mut App, segundos: f32) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(segundos));
    app.update();
}

fn pedir(app: &mut App, objeto: Entity, pedido: impl FnOnce(&mut DoObjeto)) {
    let mut mundo = app.world_mut().resource_mut::<Mundo>();
    pedido(mundo.estados.entry(objeto).or_default());
}

/// (volume, esquerda, direita, saindo) de cada som.
fn tocando(app: &mut App) -> Vec<(f32, f32, f32, bool)> {
    let mut consulta = app.world_mut().query::<&Som>();
    consulta
        .iter(app.world())
        .map(|s| {
            let [e, d] = s.ouvidos();
            (s.volume, e, d, s.saindo())
        })
        .collect()
}

#[test]
fn o_volume_cai_com_a_distancia_e_muda_de_lado() {
    let audio = Audio {
        distancia_minima: 2.0,
        distancia_maxima: 10.0,
        queda: Queda::Linear,
        ..Default::default()
    };
    let olhando = Transform::default();
    let em = |z: f32| audio.ouvidos(&olhando, Vec3::new(0.0, 0.0, z));
    assert_eq!(em(-1.0), [1.0, 1.0]);
    assert_eq!(em(-6.0), [0.5, 0.5]);
    assert_eq!(em(-10.0), [0.0, 0.0]);
    let a_direita = Vec3::new(6.0, 0.0, 0.0);
    let [e, d] = audio.ouvidos(&olhando, a_direita);
    assert!((d - 0.5).abs() < 1e-4 && e < 0.1, "à direita: {e} {d}");
    // Virado para trás, o mesmo som fica à esquerda.
    let virado = Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::PI));
    let [e, d] = audio.ouvidos(&virado, a_direita);
    assert!(e > 0.49 && d < 0.1, "de costas: {e} {d}");
    // Na queda natural, o meio do caminho já está bem mais baixo.
    let natural = Audio {
        queda: Queda::Natural,
        ..audio.clone()
    };
    let [e, _] = natural.ouvidos(&olhando, Vec3::new(0.0, 0.0, -6.0));
    assert!(e > 0.0 && e < 0.25, "{e}");
}

#[test]
fn entrada_saida_volume_e_tom_passam_aos_poucos() {
    let mut app = app();
    let ajustes = Audio {
        entrada: 1.0,
        saida: 1.0,
        repetir: true,
        ..Default::default()
    };
    let objeto = fonte(&mut app, ajustes, Vec3::ZERO);
    app.update();
    assert_eq!(tocando(&mut app)[0].0, 0.0);
    passar(&mut app, 0.5);
    assert!((tocando(&mut app)[0].0 - 0.5).abs() < 1e-3);
    passar(&mut app, 1.0);
    assert_eq!(tocando(&mut app)[0].0, 1.0);

    pedir(&mut app, objeto, |o| o.volume_do_som.para(0.5, 1.0));
    passar(&mut app, 0.5);
    assert!((tocando(&mut app)[0].0 - 0.75).abs() < 1e-3);

    pedir(&mut app, objeto, |o| o.som = Some(false));
    passar(&mut app, 0.5);
    let som = tocando(&mut app)[0];
    assert!(som.3 && som.0 > 0.2 && som.0 < 0.3, "{som:?}");
    passar(&mut app, 0.6);
    assert!(tocando(&mut app).is_empty());

    // Com o tempo pedido junto, ele vale no lugar do componente.
    pedir(&mut app, objeto, |o| {
        o.som = Some(true);
        o.transicao_do_som = Some(0.0);
    });
    app.update();
    assert!((tocando(&mut app)[0].0 - 0.5).abs() < 1e-3);
}

#[test]
fn mixer_do_projeto_do_jogo_e_do_jogador_se_multiplicam() {
    let mut app = app();
    let musica = Audio {
        grupo: Grupo::Musica,
        volume: 0.8,
        ..Default::default()
    };
    fonte(&mut app, musica, Vec3::ZERO);
    app.world_mut()
        .resource_mut::<crate::config::ConfigDoProjeto>()
        .mixer
        .musica = 0.5;
    let mut opcoes = app.world_mut().resource_mut::<Opcoes>();
    opcoes.volume = 0.5;
    opcoes.grupos.musica = 0.5;
    app.update();
    assert!((tocando(&mut app)[0].0 - 0.1).abs() < 1e-4);
    app.world_mut()
        .resource_mut::<Mesa>()
        .mudar(Grupo::Musica, 0.0, 2.0);
    passar(&mut app, 1.0);
    assert!((tocando(&mut app)[0].0 - 0.05).abs() < 1e-4);
    // Parar o jogo cala tudo e devolve o mixer do jogo.
    app.world_mut().resource_mut::<Jogo>().modo = Modo::Editando;
    app.update();
    assert!(tocando(&mut app).is_empty());
    assert_eq!(app.world().resource::<Mesa>().volume(Grupo::Musica), 1.0);
}

#[test]
fn o_som_3d_acompanha_o_objeto_e_some_com_ele() {
    let mut app = app();
    let radio = Audio {
        espacial: true,
        repetir: true,
        ..Default::default()
    };
    let objeto = fonte(&mut app, radio, Vec3::new(-5.0, 0.0, 0.0));
    app.update();
    let (_, e, d, _) = tocando(&mut app)[0];
    assert!(e > d, "{e} {d}");
    app.world_mut()
        .get_mut::<Transform>(objeto)
        .unwrap()
        .translation
        .x = 5.0;
    app.update();
    let (_, e, d, _) = tocando(&mut app)[0];
    assert!(d > e, "{e} {d}");
    app.world_mut().despawn(objeto);
    app.update();
    assert!(tocando(&mut app).is_empty());
}

#[test]
fn a_cena_antiga_abre_e_grava_como_era() {
    let texto = r#"(arquivo: "a.ogg", volume: 0.5, repetir: true, ao_iniciar: false)"#;
    let audio: Audio = ron::from_str(texto).unwrap();
    assert!(audio.tom == 1.0 && !audio.espacial && audio.grupo == Grupo::Efeitos);
    let gravado = ron::to_string(&audio).unwrap();
    assert_eq!(
        gravado,
        r#"(arquivo:"a.ogg",volume:0.5,repetir:true,ao_iniciar:false)"#
    );
    assert!(audio.conferir().is_ok());
    let ruim = Audio { tom: 0.0, ..audio };
    assert!(ruim.conferir().is_err());
}
