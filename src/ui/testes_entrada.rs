//! Teclado e mouse nos controles, sem janela de verdade: as entradas são
//! postas à mão e os nós saem do mesmo cálculo que desenha na tela.

use std::time::Duration;

use bevy::{
    prelude::*,
    time::TimeUpdateStrategy,
    window::{PrimaryWindow, Window},
};

use super::*;
use crate::{
    cena::{Instantaneo, PedidoDeCena},
    config::ConfigDoProjeto,
    entrada::Entradas,
    fisica::FisicaPlugin,
    jogo::JogoPlugin,
    opcoes::Opcoes,
    projeto::Projeto,
};

const VISTA: Vec2 = Vec2::new(1280.0, 720.0);

fn botao(texto: &str, opcao: Option<Opcao>) -> Tipo {
    Tipo::Botao {
        texto: texto.into(),
        tamanho: (200.0, 50.0),
        ancora: Ancora::Centro,
        ativo: true,
        opcao,
        aparencia: default(),
    }
}

fn barra() -> Tipo {
    Tipo::Barra {
        tamanho: (200.0, 30.0),
        ancora: Ancora::Centro,
        valor: 5.0,
        minimo: 0.0,
        maximo: 10.0,
        passo: 1.0,
        ativo: true,
        opcao: None,
        aparencia: default(),
    }
}

/// O canvas e os três controles, um embaixo do outro.
fn montar(
    mut commands: Commands,
    objetos: Query<(Entity, &NaCena, &Transform, &Tipo, Option<&Pai>)>,
    fonte: Res<FonteDaInterface>,
    servidor: Res<AssetServer>,
    mut desenhados: ResMut<Desenhados>,
) {
    if !desenhados.0.is_empty() {
        return;
    }
    let elementos: Vec<Elemento> = objetos
        .iter()
        .map(|(entidade, numero, transform, tipo, pai)| Elemento {
            entidade,
            numero: numero.0,
            pai: pai.map(|p| p.numero),
            transform: *transform,
            tipo,
            variaveis: None,
            oculto: false,
            revelado: false,
        })
        .collect();
    for (dono, desenho) in calcular(&elementos, VISTA, &Contexto::default()) {
        let camera = Entity::PLACEHOLDER;
        let (raiz, nos, criados) = criar_nos(
            &mut commands,
            camera,
            dono,
            &desenho,
            &fonte.0,
            &servidor,
            Vec::new(),
        );
        let feito = Desenhado {
            raiz,
            camera,
            nos,
            criados,
            desenho,
        };
        desenhados.0.insert(dono, feito);
    }
}

fn app() -> (App, [Entity; 3]) {
    let raiz = std::env::temp_dir().join(format!("chronos-entrada-{}", std::process::id()));
    std::fs::create_dir_all(&raiz).unwrap();
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
        JogoPlugin,
        FisicaPlugin,
        interacao::InteracaoPlugin,
    ))
    .init_asset::<Font>()
    .init_asset::<Image>()
    .init_resource::<Desenhados>()
    .init_resource::<Opcoes>()
    .init_resource::<ButtonInput<KeyCode>>()
    .init_resource::<ButtonInput<MouseButton>>()
    .insert_resource(FonteDaInterface(default()))
    .insert_resource(ConfigDoProjeto::default())
    .add_message::<PedidoDeCena>()
    .add_systems(Update, montar)
    .insert_resource(Projeto { raiz })
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 60.0,
    )));
    app.finish();
    app.cleanup();
    // Sem o plugin das opções, que leria a pasta do usuário.
    app.world_mut()
        .resource_mut::<Opcoes>()
        .recalcular(&ConfigDoProjeto::default());
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    let canvas = Tipo::Canvas {
        largura: VISTA.x,
        altura: VISTA.y,
    };
    app.world_mut()
        .spawn((NaCena(0), Name::new("Tela"), Transform::default(), canvas));
    let tipos = [
        botao("Um", None),
        barra(),
        botao("Pular", Some(Opcao::Tecla("pular".into()))),
    ];
    let mut n = 0;
    let controles = tipos.map(|tipo| {
        n += 1;
        app.world_mut()
            .spawn((
                NaCena(n),
                Name::new(format!("C{n}")),
                Transform::from_xyz(0.0, 100.0 * (2.0 - n as f32), 0.0),
                tipo,
                Pai::novo(0),
            ))
            .id()
    });
    app.world_mut()
        .resource_mut::<Jogo>()
        .iniciar(Instantaneo::default());
    for _ in 0..3 {
        app.update();
    }
    (app, controles)
}

fn tecla(app: &mut App, codigo: KeyCode) {
    let mut jogo = app.world_mut().resource_mut::<Jogo>();
    jogo.teclado_livre = true;
    jogo.mouse_livre = true;
    let mut teclado = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    teclado.press(codigo);
    app.update();
    let mut teclado = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    teclado.clear();
    teclado.release(codigo);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.update();
}

fn mouse(app: &mut App, onde: Vec2, apertado: bool) {
    let mut jogo = app.world_mut().resource_mut::<Jogo>();
    jogo.teclado_livre = true;
    jogo.mouse_livre = true;
    let mut janelas = app.world_mut().query::<&mut Window>();
    janelas
        .single_mut(app.world_mut())
        .unwrap()
        .set_cursor_position(Some(onde));
    let mut botoes = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    botoes.clear();
    if apertado {
        botoes.press(MouseButton::Left);
    } else {
        botoes.release(MouseButton::Left);
    }
    app.update();
}

fn valor(app: &App, e: Entity) -> f64 {
    app.world().resource::<Mundo>().estados[&e].variaveis["valor"]
        .as_float()
        .unwrap()
}

#[test]
fn o_teclado_anda_ajusta_a_barra_e_troca_a_tecla() {
    let (mut app, [um, barra, pular]) = app();
    let foco = |app: &App| app.world().resource::<interacao::Menus>().foco;
    tecla(&mut app, KeyCode::ArrowDown);
    assert_eq!(
        foco(&app),
        Some(um),
        "a primeira direção põe o foco no de cima"
    );
    tecla(&mut app, KeyCode::ArrowDown);
    assert_eq!(foco(&app), Some(barra));
    tecla(&mut app, KeyCode::ArrowRight);
    assert_eq!(valor(&app, barra), 6.0);
    assert_eq!(foco(&app), Some(barra), "na barra, o lado muda o valor");
    tecla(&mut app, KeyCode::ArrowDown);
    assert_eq!(foco(&app), Some(pular));
    tecla(&mut app, KeyCode::Enter);
    assert_eq!(
        app.world().resource::<interacao::Menus>().capturando,
        Some(pular)
    );
    tecla(&mut app, KeyCode::KeyJ);
    let opcoes = app.world().resource::<Opcoes>();
    assert_eq!(opcoes.rotulo_da_acao("pular"), "J / A (baixo)");
    assert!(
        !app.world().resource::<Entradas>().segurada("j"),
        "a tecla usada no menu não chega ao jogo"
    );
}

#[test]
fn o_mouse_arrasta_a_barra() {
    let (mut app, [_, barra, _]) = app();
    // A barra está no meio da vista, com 200 de largura.
    let meio = VISTA / 2.0;
    mouse(&mut app, meio, false);
    mouse(&mut app, meio, true);
    mouse(&mut app, meio + Vec2::new(60.0, 0.0), true);
    assert_eq!(valor(&app, barra), 8.0);
    mouse(&mut app, meio - Vec2::new(500.0, 0.0), true);
    assert_eq!(valor(&app, barra), 0.0, "fora da barra, fica na ponta");
    mouse(&mut app, meio, false);
}

/// Uma tela com fundo e Z alto não pode tapar os próprios botões.
#[test]
fn o_fundo_do_grupo_nao_tapa_os_botoes_dele() {
    let (mut app, _) = app();
    let fundo = Tipo::Grupo {
        direcao: elementos::Direcao::Coluna,
        espacamento: 0.0,
        margem: 0.0,
        alinhamento: elementos::Alinhamento::Centro,
        tamanho: (0.0, 0.0),
        tela_inteira: true,
        cor: (0, 0, 0),
        opacidade: 0.8,
        ancora: Ancora::Centro,
    };
    let mundo = app.world_mut();
    let grupo = mundo
        .spawn((
            NaCena(10),
            Name::new("Pausa"),
            Transform::from_xyz(0.0, 0.0, 1000.0),
            fundo,
            Pai::novo(0),
        ))
        .id();
    let dentro = mundo
        .spawn((
            NaCena(11),
            Name::new("Continuar"),
            Transform::from_xyz(0.0, 0.0, 1.0),
            botao("Continuar", None),
            Pai::novo(10),
        ))
        .id();
    mundo.resource_mut::<Desenhados>().0.clear();
    app.update();
    // Sem o layout do bevy_ui, as medidas que ele daria vão à mão.
    let nos: Vec<(Entity, Entity)> = app.world().resource::<Desenhados>().0[&grupo]
        .nos
        .iter()
        .map(|n| (n.dono, n.no))
        .collect();
    for (dono, no) in nos {
        let tamanho = if dono == grupo {
            VISTA
        } else {
            Vec2::new(200.0, 50.0)
        };
        let mut no = app.world_mut().entity_mut(no);
        no.get_mut::<ComputedNode>().unwrap().size = tamanho;
        *no.get_mut::<UiGlobalTransform>().unwrap() =
            bevy::math::Affine2::from_translation(VISTA / 2.0).into();
    }
    // Os três do canvas saíram do desenho: só a pausa está na tela.
    let outros: Vec<Entity> = app
        .world()
        .resource::<Desenhados>()
        .0
        .keys()
        .copied()
        .collect();
    for dono in outros {
        if dono != grupo {
            app.world_mut().resource_mut::<Desenhados>().0.remove(&dono);
        }
    }
    mouse(&mut app, VISTA / 2.0, false);
    assert_eq!(
        app.world().resource::<interacao::Menus>().sobre,
        Some(dentro)
    );
}

/// Passar o mouse só muda cores: os nós são os mesmos, sem piscar.
#[test]
fn passar_o_mouse_nao_refaz_os_nos() {
    let (mut app, [um, _, _]) = app();
    let feito = &app.world().resource::<Desenhados>().0[&um];
    let (antes, criados) = (feito.desenho.clone(), feito.criados.clone());
    let fonte = feito.raiz;
    let mut depois = antes.clone();
    let Conteudo::Controle { fundo, .. } = &mut depois.conteudo else {
        panic!("é um botão");
    };
    *fundo = [1, 2, 3, 255];
    assert!(mesma_forma(&antes, &depois));
    let reuso = criados.clone();
    let mundo = app.world_mut();
    let servidor = mundo.resource::<AssetServer>().clone();
    let mut fila = bevy::ecs::world::CommandQueue::default();
    let mut commands = Commands::new(&mut fila, mundo);
    let (raiz, _, agora) = criar_nos(
        &mut commands,
        Entity::PLACEHOLDER,
        um,
        &depois,
        &default(),
        &servidor,
        reuso,
    );
    fila.apply(mundo);
    assert_eq!(agora, criados);
    assert_eq!(raiz, fonte);
}

/// O MCP clica pelo nome com o jogo pausado, avançando quadros.
#[test]
fn a_ia_clica_e_mexe_nos_controles_com_o_jogo_pausado() {
    use crate::entrada::Simulada;
    let (mut app, [um, barra, _]) = app();
    app.world_mut().resource_mut::<Jogo>().alternar_pausa();
    let avancar = |app: &mut App, clicar: Option<&str>, segurar: &[&str]| {
        let mut entradas = app.world_mut().resource_mut::<Entradas>();
        entradas.simular(Some(Simulada {
            clicar: clicar.map(Into::into),
            seguradas: segurar.iter().map(|s| s.to_string()).collect(),
            ..default()
        }));
        app.world_mut().resource_mut::<Jogo>().avancar(2);
        for _ in 0..6 {
            app.update();
        }
        let entradas = app.world().resource::<Entradas>();
        entradas.simulada().unwrap().sem_alvo.clone()
    };
    let foco = |app: &App| app.world().resource::<interacao::Menus>().foco;
    assert_eq!(avancar(&mut app, Some("C1"), &[]), None);
    assert_eq!(foco(&app), Some(um));
    assert_eq!(avancar(&mut app, Some("C2"), &[]), None);
    assert_eq!(avancar(&mut app, None, &["direita"]), None);
    assert_eq!(foco(&app), Some(barra), "entre os avanços o foco fica");
    assert_eq!(valor(&app, barra), 6.0);
    assert_eq!(avancar(&mut app, Some("Sumiu"), &[]), Some("Sumiu".into()));

    // Sem a IA, o jogo pausado larga o menu.
    app.world_mut().resource_mut::<Entradas>().simular(None);
    app.update();
    assert_eq!(foco(&app), None);
}
