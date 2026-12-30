//! Ações de eventos sem script, sem janela.

use bevy::ecs::system::RunSystemOnce;

use super::*;
use crate::{
    cena::{NaCena, Tipo},
    console::Console,
    jogo::{Jogo, preparar_passo_de_teste},
    logica::Logica,
    parentesco::Pai,
    projeto::Projeto,
};

fn ligacao(evento: &str, alvo: &str, acao: AcaoPronta, atraso: f32) -> Ligacao {
    Ligacao {
        evento: evento.into(),
        alvo: alvo.into(),
        acao: Some(acao),
        atraso,
        ..default()
    }
}

/// "Porta" sem script nenhum, e "Luz" com um filho.
fn mundo(eventos: Vec<Ligacao>) -> (World, Entity, Entity) {
    let mut world = World::new();
    preparar_passo_de_teste(&mut world);
    world.init_resource::<Jogo>();
    world.init_resource::<Scripts>();
    world.init_resource::<Console>();
    world.init_resource::<Mundo>();
    world.insert_resource(Projeto {
        raiz: std::env::temp_dir(),
    });
    let vazio = || (Tipo::Vazio, Transform::default());
    world.spawn((
        NaCena(0),
        Name::new("Porta"),
        vazio(),
        Logica {
            eventos,
            ..default()
        },
    ));
    let luz = world.spawn((NaCena(1), Name::new("Luz"), vazio())).id();
    let filho = world
        .spawn((NaCena(2), Name::new("Filho"), vazio(), Pai::novo(1)))
        .id();
    world.resource_mut::<Jogo>().iniciar(Default::default());
    (world, luz, filho)
}

fn passo(world: &mut World) {
    world.run_schedule(FixedUpdate);
    world.run_system_once(aplicar_visibilidade).unwrap();
}

#[test]
fn varias_acoes_no_mesmo_evento_com_atraso_e_evento_em_cadeia() {
    let (mut world, luz, filho) = mundo(vec![
        ligacao("ao_iniciar", "Luz", AcaoPronta::Esconder, 0.0),
        ligacao("ao_iniciar", "Luz", AcaoPronta::TocarSom, 0.0),
        ligacao("ao_iniciar", "Luz", AcaoPronta::Mostrar, 0.5),
        ligacao("ao_iniciar", "", AcaoPronta::Emitir("abriu".into()), 1.0),
        ligacao("abriu", "Luz", AcaoPronta::Destruir, 0.0),
    ]);
    // O passo dura o que o `Time` diz; sem relógio, adianta-se à mão.
    world
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_secs_f32(0.1));
    passo(&mut world);
    let escondido = |world: &World, e| world.get::<Visibility>(e) == Some(&Visibility::Hidden);
    assert!(escondido(&world, luz) && escondido(&world, filho));
    assert_eq!(world.resource::<Mundo>().estados[&luz].som, Some(true));
    for _ in 0..4 {
        passo(&mut world);
    }
    assert!(escondido(&world, luz), "0.4 s: ainda não");
    for _ in 0..2 {
        passo(&mut world);
    }
    assert!(!escondido(&world, luz) && !escondido(&world, filho));
    assert!(world.get_entity(luz).is_ok());
    for _ in 0..6 {
        passo(&mut world);
    }
    assert!(world.get_entity(luz).is_err(), "o evento emitido destrói");
    assert!(world.resource::<Console>().0.is_empty());
}

#[test]
fn alvo_que_nao_existe_vira_aviso_e_o_formato_antigo_continua_lendo() {
    let (mut world, ..) = mundo(vec![ligacao(
        "ao_iniciar",
        "Sumiu",
        AcaoPronta::Mostrar,
        0.0,
    )]);
    passo(&mut world);
    assert_eq!(
        world.resource::<Console>().0,
        ["Evento: não há objeto \"Sumiu\""]
    );

    let antiga = "(evento: \"abriu\", funcao: \"acender\")";
    let lida: Ligacao = ron::from_str(antiga).unwrap();
    assert_eq!((lida.acao, lida.atraso), (None, 0.0));
    let nova = ligacao("abriu", "Luz", AcaoPronta::Animar("andar".into()), 0.5);
    let texto = ron::to_string(&nova).unwrap();
    assert!(!texto.contains("funcao"));
    assert_eq!(ron::from_str::<Ligacao>(&texto).unwrap(), nova);
}

#[test]
fn aplicar_cor_so_marca_o_material_quando_troca() {
    let mut app = App::new();
    app.init_resource::<Jogo>()
        .init_resource::<Mundo>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_systems(Update, aplicar_cor);
    let material = app
        .world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial::default());
    let objeto = app
        .world_mut()
        .spawn((NaCena(0), MeshMaterial3d(material.clone())))
        .id();
    let mudou = |app: &App| {
        app.world()
            .entity(objeto)
            .get_ref::<MeshMaterial3d<StandardMaterial>>()
            .unwrap()
            .last_changed()
    };
    app.update();
    let antes = mudou(&app);
    app.update();
    app.update();
    assert_eq!(mudou(&app), antes, "sem cor pedida, nada muda");

    app.world_mut()
        .resource_mut::<Jogo>()
        .iniciar(Default::default());
    let cor: rhai::Array = vec![255_i64.into(), 0_i64.into(), 0_i64.into()];
    app.world_mut()
        .resource_mut::<Mundo>()
        .estados
        .entry(objeto)
        .or_default()
        .variaveis
        .insert("cor".into(), cor.into());
    app.update();
    let pintado = mudou(&app);
    assert_ne!(pintado, antes);
    let novo = app
        .world()
        .entity(objeto)
        .get::<MeshMaterial3d<StandardMaterial>>()
        .unwrap();
    assert_ne!(novo.0, material);
    app.update();
    assert_eq!(mudou(&app), pintado, "a mesma cor não marca de novo");
}
