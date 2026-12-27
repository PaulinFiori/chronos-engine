use std::time::Duration;

use bevy::{prelude::*, time::TimeUpdateStrategy};

use super::*;
use crate::{
    cena::{Instantaneo, PedidoDeCena},
    fisica::FisicaPlugin,
    jogo::JogoPlugin,
    scripts::Pedido,
};

const PARTE: &str = r#"(objetos: [
    (nome: "Camera", posicao: (0.0, 0.0, 0.0), rotacao: (0.0, 0.0, 0.0), tipo: Camera),
    (nome: "Base", posicao: (1.0, 0.0, 0.0), rotacao: (0.0, 0.0, 0.0), tipo: Vazio),
    (nome: "Torre", posicao: (1.0, 2.0, 0.0), rotacao: (0.0, 0.0, 0.0), tipo: Vazio, pai: Some(1)),
])"#;

fn app(nome: &str) -> App {
    let raiz = std::env::temp_dir().join(format!("chronos-trechos-{}-{nome}", std::process::id()));
    std::fs::create_dir_all(&raiz).unwrap();
    std::fs::write(raiz.join("parte.ron"), PARTE).unwrap();
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
        JogoPlugin,
        FisicaPlugin,
        TrechosPlugin,
    ))
    .init_resource::<ButtonInput<KeyCode>>()
    .add_message::<PedidoDeCena>()
    .insert_resource(Projeto { raiz })
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 60.0,
    )));
    app.finish();
    app.cleanup();
    app
}

fn jogar(app: &mut App, quadros: u32) {
    if !app.world().resource::<Jogo>().rodando() {
        app.world_mut()
            .resource_mut::<Jogo>()
            .iniciar(Instantaneo::default());
    }
    for _ in 0..quadros {
        app.update();
    }
}

fn nomes(app: &mut App) -> Vec<String> {
    let mut nomes: Vec<String> = app
        .world_mut()
        .query_filtered::<&Name, With<NaCena>>()
        .iter(app.world())
        .map(|n| n.to_string())
        .collect();
    nomes.sort();
    nomes
}

#[test]
fn o_trecho_entra_e_sai_com_a_distancia() {
    let mut app = app("distancia");
    let camera = app
        .world_mut()
        .spawn((
            NaCena(0),
            Name::new("Camera"),
            Transform::default(),
            Tipo::Camera,
        ))
        .id();
    let trecho = app
        .world_mut()
        .spawn((
            NaCena(1),
            Name::new("Vila"),
            Transform::from_xyz(100.0, 0.0, 0.0),
            Tipo::Trecho {
                cena: "parte.ron".into(),
                raio: 20.0,
                alvo: String::new(),
            },
        ))
        .id();
    jogar(&mut app, 3);
    assert_eq!(nomes(&mut app), ["Camera", "Vila"]);

    let mover = |app: &mut App, x: f32| {
        app.world_mut()
            .get_mut::<Transform>(camera)
            .unwrap()
            .translation
            .x = x;
    };
    mover(&mut app, 90.0);
    // O arquivo é lido em outra thread.
    for _ in 0..200 {
        jogar(&mut app, 1);
        if app.world().resource::<Trechos>().dentro(trecho) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(nomes(&mut app), ["Base", "Camera", "Torre", "Vila"]);
    let base = app
        .world_mut()
        .query::<(Entity, &Name, &Transform)>()
        .iter(app.world())
        .find(|o| o.1.as_str() == "Base")
        .map(|o| (o.0, o.2.translation))
        .unwrap();
    assert_eq!(base.1, Vec3::new(101.0, 0.0, 0.0));

    // Na folga da borda, fica; além dela, sai, e o destruído não volta.
    mover(&mut app, 78.0);
    jogar(&mut app, 3);
    assert_eq!(nomes(&mut app).len(), 4);
    app.world_mut().despawn(base.0);
    mover(&mut app, 0.0);
    jogar(&mut app, 3);
    assert_eq!(nomes(&mut app), ["Camera", "Vila"]);
    mover(&mut app, 100.0);
    for _ in 0..200 {
        jogar(&mut app, 1);
        if app.world().resource::<Trechos>().dentro(trecho) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(nomes(&mut app), ["Camera", "Torre", "Vila"]);

    // Um script manda sair mesmo com a câmera em cima.
    app.world()
        .resource::<Scripts>()
        .pedir(Pedido::Trecho("Vila".into(), false));
    jogar(&mut app, 3);
    assert_eq!(nomes(&mut app), ["Camera", "Vila"]);
}
