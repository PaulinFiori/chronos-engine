//! Teclado e controle pelo mesmo mapa, sem janela e sem controle de verdade.

use bevy::ecs::system::RunSystemOnce;

use super::*;
use crate::{
    cena::{NaCena, UsaScripts},
    config::ConfigDoProjeto,
    console::Console,
    fisica::Mundo,
    jogo::{Jogo, juntar_entradas, preparar_passo_de_teste},
    logica::{Ligacao, Logica},
    projeto::Projeto,
    scripts::Scripts,
};

/// O mesmo script para os dois: só usa ações.
const SCRIPT: &str = r#"
fn atualizar(obj, dt, jogo) {
    if jogo.apertou_acao.pular { print("pulou"); }
    if jogo.soltou_acao.pular { print("soltou"); }
    if jogo.valor.frente > 0.0 { print("frente " + round(jogo.valor.frente * 100.0).to_int()); }
    obj
}
fn avisado(obj, outro) { print("evento"); obj }
"#;

fn mundo(nome: &str) -> (World, std::path::PathBuf) {
    let raiz = std::env::temp_dir().join(format!("chronos-entrada-{}-{nome}", std::process::id()));
    std::fs::create_dir_all(raiz.join("scripts")).unwrap();
    std::fs::write(raiz.join("scripts/a.rhai"), SCRIPT).unwrap();
    let mut world = World::new();
    preparar_passo_de_teste(&mut world);
    world.init_resource::<Jogo>();
    world.init_resource::<Scripts>();
    world.init_resource::<Console>();
    world.init_resource::<Mundo>();
    world.insert_resource(ConfigDoProjeto::default());
    world.insert_resource(Projeto { raiz: raiz.clone() });
    world.spawn((
        NaCena(0),
        Name::new("A"),
        Transform::default(),
        UsaScripts(vec!["scripts/a.rhai".into()]),
        Logica {
            eventos: vec![Ligacao {
                evento: "ao_apertar:pular".into(),
                alvo: String::new(),
                funcao: "avisado".into(),
                args: Vec::new(),
                ..default()
            }],
            ..default()
        },
    ));
    let mut jogo = world.resource_mut::<Jogo>();
    jogo.iniciar(Default::default());
    jogo.teclado_livre = true;
    (world, raiz)
}

fn passo(world: &mut World) -> Vec<String> {
    world.run_schedule(FixedUpdate);
    limpar_o_quadro(world);
    std::mem::take(&mut world.resource_mut::<Console>().0)
}

/// O que o Bevy faz no fim de cada quadro de tela.
fn limpar_o_quadro(world: &mut World) {
    world.resource_mut::<ButtonInput<KeyCode>>().clear();
    for mut controle in world.query::<&mut Gamepad>().iter_mut(world) {
        controle.digital_mut().clear();
    }
}

fn controle(world: &mut World, mudar: impl FnOnce(&mut Gamepad)) {
    let mut consulta = world.query::<&mut Gamepad>();
    mudar(&mut consulta.single_mut(world).unwrap());
}

#[test]
fn a_mesma_acao_vale_no_teclado_e_no_controle() {
    let (mut world, raiz) = mundo("acoes");
    let apertou = ["A: pulou", "A: evento"];

    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    assert_eq!(passo(&mut world), apertou);
    assert!(passo(&mut world).is_empty());
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
    assert_eq!(passo(&mut world), ["A: soltou"]);

    world.spawn(Gamepad::default());
    controle(&mut world, |c| c.digital_mut().press(GamepadButton::South));
    assert_eq!(passo(&mut world), apertou);
    controle(&mut world, |c| {
        c.digital_mut().release(GamepadButton::South)
    });
    assert_eq!(passo(&mut world), ["A: soltou"]);
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn o_analogico_da_o_quanto_inclinou_e_respeita_a_zona_morta() {
    let (mut world, raiz) = mundo("analogico");
    let entidade = world.spawn(Gamepad::default()).id();
    let inclinar = |world: &mut World, y: f32| {
        controle(world, |c| {
            c.analog_mut().set(GamepadAxis::LeftStickY, y);
        });
        passo(world)
    };
    assert!(inclinar(&mut world, 0.14).is_empty());
    assert_eq!(inclinar(&mut world, 1.0), ["A: frente 100"]);
    // (0.575 - 0.15) / 0.85 = metade do caminho.
    assert_eq!(inclinar(&mut world, 0.575), ["A: frente 50"]);
    assert!(inclinar(&mut world, -1.0).is_empty());
    // Desconectar solta tudo.
    assert_eq!(inclinar(&mut world, 1.0), ["A: frente 100"]);
    world.despawn(entidade);
    assert!(passo(&mut world).is_empty());
    assert!(!world.resource::<Entradas>().conectado);
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn um_toque_entre_dois_passos_chega_uma_vez_so() {
    let (mut world, raiz) = mundo("toque");
    world.spawn(Gamepad::default());
    for pelo_controle in [false, true] {
        // Um quadro de tela sem passo do jogo: aperta e solta.
        if pelo_controle {
            controle(&mut world, |c| {
                c.digital_mut().press(GamepadButton::South);
                c.digital_mut().release(GamepadButton::South);
            });
        } else {
            let mut teclado = world.resource_mut::<ButtonInput<KeyCode>>();
            teclado.press(KeyCode::Space);
            teclado.release(KeyCode::Space);
        }
        world.run_system_once(juntar_entradas).unwrap();
        limpar_o_quadro(&mut world);
        assert_eq!(passo(&mut world), ["A: pulou", "A: soltou", "A: evento"]);
        assert!(passo(&mut world).is_empty());
    }
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn o_que_se_aperta_com_o_jogo_pausado_nao_fica_na_fila() {
    let (mut world, raiz) = mundo("pausa");
    world.resource_mut::<Jogo>().alternar_pausa();
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    world.run_system_once(juntar_entradas).unwrap();
    limpar_o_quadro(&mut world);
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
    world.run_system_once(juntar_entradas).unwrap();
    limpar_o_quadro(&mut world);
    world.run_system_once(juntar_entradas).unwrap();
    world.resource_mut::<Jogo>().alternar_pausa();
    assert!(passo(&mut world).is_empty());
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn o_botao_das_configuracoes_so_acrescenta_o_que_falta() {
    let mut acoes = vec![
        Acao {
            nome: "pular".into(),
            entradas: vec!["espaco".into()],
        },
        Acao {
            nome: "gancho".into(),
            entradas: vec!["v".into()],
        },
    ];
    completar_com_controle(&mut acoes);
    completar_com_controle(&mut acoes);
    assert_eq!(acoes[0].entradas, ["espaco", "controle_a"]);
    assert_eq!(acoes[1].entradas, ["v"]);
    for entrada in acoes_iniciais().iter().flat_map(|a| &a.entradas) {
        assert!(existe(entrada), "{entrada}");
    }
}

#[test]
fn todos_os_botoes_tem_apertou_e_soltou_com_os_nomes_do_controle() {
    let (mut world, raiz) = mundo("botoes");
    std::fs::write(
        raiz.join("scripts/a.rhai"),
        r#"
fn atualizar(obj, dt, jogo) {
    let c = jogo.controle;
    if c.apertou.guia { print("guia " + c.nomes.guia); }
    if c.apertou.c { print("c"); }
    if c.apertou.z { print("z"); }
    if c.apertou.extra2 { print("extra2"); }
    if c.soltou.guia { print("soltou"); }
    if c.a { print(c.nomes.a); }
    obj
}
"#,
    )
    .unwrap();
    world.spawn(Gamepad::default());
    let extra = botao_extra(705);
    for botao in [
        GamepadButton::Mode,
        GamepadButton::C,
        GamepadButton::Z,
        extra,
    ] {
        controle(&mut world, |c| c.digital_mut().press(botao));
    }
    assert_eq!(
        passo(&mut world),
        ["A: guia Botão Xbox", "A: c", "A: z", "A: extra2"]
    );
    controle(&mut world, |c| c.digital_mut().release(GamepadButton::Mode));
    assert_eq!(passo(&mut world), ["A: soltou"]);
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn um_botao_sem_nome_entra_pelo_codigo_e_pode_virar_acao() {
    let mut entradas = Entradas::default();
    let mut gamepad = Gamepad::default();
    gamepad.digital_mut().press(botao_extra(999));
    let e = Entity::from_raw_u32(1).unwrap();
    entradas.juntar(None, None, [(e, &gamepad, "x")], 0.0);
    assert_eq!(
        entradas.apertada_agora(false).as_deref(),
        Some("controle_outro999")
    );
    assert!(existe("controle_outro999"));
    assert_eq!(Marca::Xbox.rotulo("controle_outro999"), "Botão 999");
    entradas.consumir();
    // Desconectar solta.
    entradas.juntar(None, None, [], 0.0);
    assert!(entradas.soltou("controle_outro999"));
}

#[test]
fn cada_jogador_ouve_o_proprio_controle() {
    let (mut world, raiz) = mundo("jogadores");
    std::fs::write(
        raiz.join("scripts/a.rhai"),
        r#"
fn atualizar(obj, dt, jogo) {
    if jogo.apertou_acao.pular { print("pulou"); }
    if jogo.controles[1].apertou.a { print("o segundo apertou"); }
    obj
}
fn avisado(obj, outro) { print("evento"); obj }
"#,
    )
    .unwrap();
    for (i, jogador) in [(1, 1), (2, 2)] {
        world.spawn((
            NaCena(i),
            Name::new(format!("J{jogador}")),
            Transform::default(),
            UsaScripts(vec!["scripts/a.rhai".into()]),
            Logica {
                jogador,
                ..default()
            },
        ));
    }
    let um = world.spawn(Gamepad::default()).id();
    let dois = world.spawn(Gamepad::default()).id();
    let apertar = |world: &mut World, quem: Entity, botao: GamepadButton| {
        let mut gamepad = world.get_mut::<Gamepad>(quem).unwrap();
        gamepad.digital_mut().press(botao);
        world.run_schedule(FixedUpdate);
        let mut gamepad = world.get_mut::<Gamepad>(quem).unwrap();
        gamepad.digital_mut().clear();
        gamepad.digital_mut().release(botao);
        let saida = std::mem::take(&mut world.resource_mut::<Console>().0);
        world.run_schedule(FixedUpdate);
        world
            .get_mut::<Gamepad>(quem)
            .unwrap()
            .digital_mut()
            .clear();
        world.resource_mut::<Console>().0.clear();
        saida
    };
    let so = |saida: Vec<String>, nomes: &[&str]| {
        let mut saida = saida;
        saida.sort();
        let mut nomes: Vec<String> = nomes.iter().map(|n| n.to_string()).collect();
        nomes.sort();
        assert_eq!(saida, nomes);
    };
    // O objeto A não tem jogador: ouve os dois.
    so(
        apertar(&mut world, um, GamepadButton::South),
        &["A: pulou", "J1: pulou", "A: evento"],
    );
    so(
        apertar(&mut world, dois, GamepadButton::South),
        &[
            "A: pulou",
            "J2: pulou",
            "A: evento",
            "A: o segundo apertou",
            "J1: o segundo apertou",
            "J2: o segundo apertou",
        ],
    );
    // Quem sai libera a vaga, e o próximo a entra nela.
    world.despawn(um);
    world.run_schedule(FixedUpdate);
    let novo = world.spawn(Gamepad::default()).id();
    world.run_schedule(FixedUpdate);
    assert_eq!(world.resource::<Entradas>().vaga(novo), Some(0));
    assert_eq!(world.resource::<Entradas>().vaga(dois), Some(1));
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn a_vibracao_vai_para_o_controle_certo_e_para_na_pausa() {
    use crate::vibracao::{self, Vibracoes};
    use bevy::input::gamepad::GamepadRumbleRequest;

    let (mut world, raiz) = mundo("vibracao");
    std::fs::write(
        raiz.join("scripts/a.rhai"),
        "fn ao_iniciar(obj) { vibrar_jogador(2, 0.5, 1); obj }",
    )
    .unwrap();
    world.init_resource::<Vibracoes>();
    world.init_resource::<Messages<GamepadRumbleRequest>>();
    world.spawn(Gamepad::default());
    let dois = world.spawn(Gamepad::default()).id();
    passo(&mut world);
    let tirar = |world: &mut World| -> Vec<GamepadRumbleRequest> {
        world.run_system_once(vibracao::atender).unwrap();
        world
            .resource_mut::<Messages<GamepadRumbleRequest>>()
            .drain()
            .collect()
    };
    let pedidos = tirar(&mut world);
    assert!(matches!(pedidos[..], [GamepadRumbleRequest::Add { gamepad, .. }] if gamepad == dois));
    world.resource_mut::<Jogo>().alternar_pausa();
    let pedidos = tirar(&mut world);
    assert_eq!(pedidos.len(), 2);
    assert!(
        pedidos
            .iter()
            .all(|p| matches!(p, GamepadRumbleRequest::Stop { .. }))
    );
    assert!(tirar(&mut world).is_empty());
    std::fs::remove_dir_all(raiz).unwrap();
}
