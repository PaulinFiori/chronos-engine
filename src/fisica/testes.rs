//! Simulação sem janela, um quadro de 1/60 s por vez.

use std::{path::PathBuf, time::Duration};

use bevy::time::TimeUpdateStrategy;

use super::*;
use crate::cena::Tipo;
use crate::{
    cena::{Instantaneo, NaCena, PedidoDeCena, UsaScripts},
    config::ConfigDoProjeto,
    console::Console,
    jogo::{Jogo, JogoPlugin, Modo},
    logica::{Ligacao, Logica, Valor},
    projeto::Projeto,
    scripts::Scripts,
};

fn app(pasta: &str) -> App {
    let raiz = std::env::temp_dir().join(format!("chronos-fisica-{}-{pasta}", std::process::id()));
    std::fs::create_dir_all(&raiz).unwrap();
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
        JogoPlugin,
        FisicaPlugin,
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

fn objeto(app: &mut App, nome: &str, posicao: Vec3, tipo: Tipo, fisica: Fisica) -> Entity {
    let ordem = app.world_mut().query::<&NaCena>().iter(app.world()).count();
    app.world_mut()
        .spawn((
            NaCena(ordem as u32),
            Name::new(nome.to_string()),
            Transform::from_translation(posicao),
            tipo,
            fisica,
        ))
        .id()
}

fn caixa(x: f32, y: f32, z: f32) -> Tipo {
    Tipo::Caixa {
        tamanho: (x, y, z),
        cor: (0, 0, 0),
    }
}

fn com_colisor(tipo: &Tipo, corpo: Option<Corpo>) -> Fisica {
    Fisica {
        colisores: vec![Colisor::do_tipo(tipo)],
        corpo,
        ..default()
    }
}

fn chao(app: &mut App) -> Entity {
    let tipo = Tipo::Plano {
        tamanho: 40.0,
        cor: (0, 0, 0),
    };
    let fisica = com_colisor(&tipo, None);
    objeto(app, "Chao", Vec3::ZERO, tipo, fisica)
}

fn cubo(app: &mut App, nome: &str, posicao: Vec3, corpo: Option<Corpo>) -> Entity {
    let tipo = caixa(1.0, 1.0, 1.0);
    let fisica = com_colisor(&tipo, corpo);
    objeto(app, nome, posicao, tipo, fisica)
}

fn script(app: &mut App, alvo: Entity, nome: &str, codigo: &str) {
    let raiz: PathBuf = app.world().resource::<Projeto>().raiz.clone();
    std::fs::write(raiz.join(nome), codigo).unwrap();
    app.world_mut()
        .entity_mut(alvo)
        .insert(UsaScripts(vec![nome.into()]));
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

fn posicao(app: &App, e: Entity) -> Vec3 {
    app.world().get::<Transform>(e).unwrap().translation
}

#[test]
fn filho_acompanha_o_pai_que_o_script_move() {
    let mut app = app("filho");
    let pai = cubo(&mut app, "Pai", Vec3::ZERO, None);
    let filho = objeto(
        &mut app,
        "Camera",
        Vec3::new(0.0, 4.0, 9.0),
        Tipo::Camera,
        Fisica::default(),
    );
    let numero = app.world().get::<NaCena>(pai).unwrap().0;
    app.world_mut()
        .entity_mut(filho)
        .insert(crate::parentesco::Pai::novo(numero));
    script(
        &mut app,
        pai,
        "andar.rhai",
        "fn atualizar(obj, dt) { obj.x += 1.0 * dt; obj }",
    );

    jogar(&mut app, 120);
    let esperado = posicao(&app, pai) + Vec3::new(0.0, 4.0, 9.0);
    // O primeiro quadro só registra onde o pai está.
    assert!(posicao(&app, filho).distance(esperado) < 0.05);
    assert!(posicao(&app, pai).x > 1.5);
    sem_erros(&app);
}

fn sem_erros(app: &App) {
    let texto = app.world().resource::<Console>().0.join("\n");
    assert!(!texto.contains("Erro"), "{texto}");
}

#[test]
fn corpo_dinamico_cai_e_para_no_chao_e_o_estatico_fica() {
    let mut app = app("queda");
    chao(&mut app);
    let solto = cubo(&mut app, "Caixa", Vec3::Y * 3.0, Some(Corpo::default()));
    let parado = cubo(&mut app, "Parede", Vec3::new(5.0, 3.0, 0.0), None);

    jogar(&mut app, 180);
    assert!(
        (posicao(&app, solto).y - 0.5).abs() < 0.03,
        "{}",
        posicao(&app, solto)
    );
    assert_eq!(posicao(&app, parado), Vec3::new(5.0, 3.0, 0.0));
}

#[test]
fn camera_lenta_desacelera_e_pausa_congela() {
    let queda = |ativo: bool, nome: &str| {
        let mut app = app(nome);
        let solto = cubo(&mut app, "Caixa", Vec3::Y * 50.0, Some(Corpo::default()));
        jogar(&mut app, 1);
        if ativo {
            app.world_mut().resource_mut::<Jogo>().escala_do_tempo = 0.3;
        }
        jogar(&mut app, 60);
        let caiu = 50.0 - posicao(&app, solto).y;
        app.world_mut().resource_mut::<Jogo>().alternar_pausa();
        let antes = posicao(&app, solto);
        jogar(&mut app, 30);
        assert_eq!(posicao(&app, solto), antes);
        caiu
    };
    let (normal, lento) = (queda(false, "normal"), queda(true, "lento"));
    assert!(normal > 4.0 && lento < normal * 0.15, "{normal} {lento}");
}

fn heroi(app: &mut App, posicao: Vec3) -> Entity {
    let tipo = Tipo::Capsula {
        raio: 0.4,
        comprimento: 1.0,
        cor: (0, 0, 0),
    };
    let fisica = Fisica {
        personagem: Some(Personagem::default()),
        ..default()
    };
    objeto(app, "Heroi", posicao, tipo, fisica)
}

#[test]
fn personagem_para_na_parede_fica_no_chao_e_pula() {
    let mut app = app("personagem");
    chao(&mut app);
    let tipo = caixa(1.0, 4.0, 10.0);
    let fisica = com_colisor(&tipo, None);
    objeto(&mut app, "Parede", Vec3::new(3.0, 2.0, 0.0), tipo, fisica);
    let jogador = heroi(&mut app, Vec3::Y * 0.95);
    script(
        &mut app,
        jogador,
        "andar.rhai",
        "fn atualizar(obj, dt) { obj.x += 5.0 * dt; if obj.x > 2.0 && obj.no_chao && obj.z == 0.0 { obj.vy = 5.0; obj.z += 0.001; } obj }",
    );

    jogar(&mut app, 15);
    assert!(
        (posicao(&app, jogador).y - 0.9).abs() < 0.08,
        "{}",
        posicao(&app, jogador)
    );
    let mut maior = 0.0f32;
    for _ in 0..90 {
        jogar(&mut app, 1);
        maior = maior.max(posicao(&app, jogador).y);
    }
    let fim = posicao(&app, jogador);
    assert!(maior > 1.8, "não pulou: {maior}");
    // A parede começa em x = 2,5 e a cápsula tem 0,4 de raio.
    assert!((fim.x - 2.09).abs() < 0.05, "{fim}");
    assert!((fim.y - 0.9).abs() < 0.08, "{fim}");
    sem_erros(&app);
}

#[test]
fn personagem_empurra_caixa() {
    let mut app = app("empurrao");
    chao(&mut app);
    let bloco = cubo(
        &mut app,
        "Caixa",
        Vec3::new(2.0, 0.5, 0.0),
        Some(Corpo::default()),
    );
    let jogador = heroi(&mut app, Vec3::Y * 0.92);
    script(
        &mut app,
        jogador,
        "andar.rhai",
        "fn atualizar(obj, dt) { obj.x += 3.0 * dt; obj }",
    );
    jogar(&mut app, 120);
    assert!(posicao(&app, bloco).x > 2.5, "{}", posicao(&app, bloco));
    sem_erros(&app);
}

#[test]
fn gatilho_e_colisao_avisam_os_scripts() {
    let mut app = app("avisos");
    chao(&mut app);
    let tipo = caixa(2.0, 1.0, 2.0);
    let mut fisica = com_colisor(&tipo, None);
    fisica.colisores[0].gatilho = true;
    let zona = objeto(&mut app, "Zona", Vec3::new(0.0, 2.0, 0.0), tipo, fisica);
    // Cada aviso deixa uma marca na posição do próprio objeto.
    script(
        &mut app,
        zona,
        "zona.rhai",
        "fn ao_entrar_gatilho(obj, outro) { obj.x += 1.0; obj } fn ao_sair_gatilho(obj, outro) { obj.z += 1.0; obj }",
    );
    let bola = cubo(&mut app, "Caixa", Vec3::Y * 4.0, Some(Corpo::default()));
    script(
        &mut app,
        bola,
        "bola.rhai",
        "fn ao_colidir(obj, outro, jogo) { if outro == \"Chao\" { obj.impulso_y = 8.0; } obj }",
    );

    let mut maior_depois_do_chao = 0.0f32;
    let mut tocou = false;
    for _ in 0..150 {
        jogar(&mut app, 1);
        let y = posicao(&app, bola).y;
        tocou |= y < 0.6;
        if tocou {
            maior_depois_do_chao = maior_depois_do_chao.max(y);
        }
    }
    let marca = posicao(&app, zona);
    assert!(marca.x >= 1.0 && marca.z >= 1.0, "{marca}");
    assert!(
        maior_depois_do_chao > 1.5,
        "não quicou: {maior_depois_do_chao}"
    );
    sem_erros(&app);
}

#[test]
fn raio_acha_o_objeto_da_frente() {
    let mut app = app("raio");
    let quem = cubo(&mut app, "Quem", Vec3::ZERO, None);
    cubo(&mut app, "Alvo", Vec3::new(5.0, 0.0, 0.0), None);
    script(
        &mut app,
        quem,
        "olhar.rhai",
        "fn atualizar(obj, dt) { let t = raio(obj.x, 0.0, 0.0, 1.0, 0.0, 0.0, 50.0); if t != () && t.nome == \"Alvo\" { obj.y = t.distancia; } obj }",
    );
    jogar(&mut app, 2);
    assert!(
        (posicao(&app, quem).y - 4.5).abs() < 0.01,
        "{}",
        posicao(&app, quem)
    );
    sem_erros(&app);
}

#[test]
fn juntas_seguram_o_corpo() {
    let juntas = [
        TipoDeJunta::Fixa,
        TipoDeJunta::Esferica,
        TipoDeJunta::Dobradica {
            eixo: (0.0, 0.0, 1.0),
            limites: None,
        },
        TipoDeJunta::Distancia {
            minima: 0.0,
            maxima: 2.0,
        },
        TipoDeJunta::Mola {
            distancia: 1.0,
            rigidez: 200.0,
        },
        TipoDeJunta::Deslizante {
            eixo: (1.0, 0.0, 0.0),
            limites: Some((-1.0, 1.0)),
        },
    ];
    for (i, tipo) in juntas.into_iter().enumerate() {
        let mut app = app(&format!("junta{i}"));
        let preso = cubo(&mut app, "Caixa", Vec3::Y * 10.0, Some(Corpo::default()));
        app.world_mut()
            .get_mut::<Fisica>(preso)
            .unwrap()
            .juntas
            .push(Junta {
                tipo,
                com: None,
                ancora: (1.0, 0.0, 0.0),
            });
        jogar(&mut app, 180);
        let fim = posicao(&app, preso);
        assert!(fim.y > 6.0 && fim.is_finite(), "{tipo:?}: {fim}");
    }
}

#[test]
fn malha_escala_e_travas() {
    let mut app = app("malha");
    chao(&mut app);
    let tipo = Tipo::Esfera {
        raio: 0.5,
        cor: (0, 0, 0),
    };
    let fisica = Fisica {
        colisores: vec![Colisor::novo(Forma::Malha { convexa: false })],
        corpo: Some(Corpo {
            travar_posicao: (true, false, true),
            velocidade_inicial: (5.0, 0.0, 0.0),
            ..default()
        }),
        ..default()
    };
    let bola = objeto(&mut app, "Bola", Vec3::Y * 4.0, tipo, fisica);
    app.world_mut().get_mut::<Transform>(bola).unwrap().scale = Vec3::splat(2.0);
    jogar(&mut app, 180);
    let fim = posicao(&app, bola);
    assert!((fim.y - 1.0).abs() < 0.05 && fim.x.abs() < 1e-3, "{fim}");
}

#[test]
fn parar_descarta_a_simulacao() {
    let mut app = app("parar");
    cubo(&mut app, "Caixa", Vec3::Y * 3.0, Some(Corpo::default()));
    let corpos = |app: &mut App| {
        app.world_mut()
            .query::<&avian3d::prelude::RigidBody>()
            .iter(app.world())
            .count()
    };
    jogar(&mut app, 5);
    assert_eq!(corpos(&mut app), 1);
    app.world_mut().resource_mut::<Jogo>().modo = crate::jogo::Modo::Editando;
    app.update();
    assert_eq!(corpos(&mut app), 0);
    jogar(&mut app, 5);
    assert_eq!(corpos(&mut app), 1);
}

#[test]
fn fisica_vai_e_volta_no_arquivo_da_cena() {
    let tipo = caixa(1.0, 1.0, 1.0);
    let mut fisica = com_colisor(&tipo, Some(Corpo::default()));
    fisica.juntas.push(Junta {
        tipo: TipoDeJunta::Fixa,
        com: Some("Outro".into()),
        ancora: (1.0, 0.0, 0.0),
    });
    fisica.forca = Some(ForcaConstante::default());
    let texto = ron::to_string(&fisica).unwrap();
    assert_eq!(ron::from_str::<Fisica>(&texto).unwrap(), fisica);
}

#[test]
fn script_controla_o_tempo_com_uma_tecla() {
    let mut app = app("tempo");
    let dono = cubo(&mut app, "Dono", Vec3::ZERO, None);
    script(
        &mut app,
        dono,
        "tempo.rhai",
        "fn atualizar(obj, dt, jogo) { if jogo.apertou.q { escala_do_tempo(if jogo.escala < 1.0 { 1.0 } else { 0.3 }); } obj }",
    );
    jogar(&mut app, 1);
    app.world_mut().resource_mut::<Jogo>().teclado_livre = true;
    let apertar_q = |app: &mut App| {
        let mut teclado = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        teclado.reset_all();
        teclado.press(KeyCode::KeyQ);
        jogar(app, 1);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world().resource::<Jogo>().escala_do_tempo
    };
    assert_eq!(apertar_q(&mut app), 0.3);
    assert_eq!(apertar_q(&mut app), 1.0);
    sem_erros(&app);
}

fn valor(app: &App, e: Entity, nome: &str) -> i64 {
    let mundo = app.world().resource::<Mundo>();
    mundo.estados[&e]
        .variaveis
        .get(nome)
        .and_then(|v| v.as_int().ok())
        .unwrap_or(-999)
}

fn nomes(app: &mut App) -> Vec<String> {
    let mut consulta = app.world_mut().query::<&Name>();
    let mut nomes: Vec<String> = consulta.iter(app.world()).map(|n| n.to_string()).collect();
    nomes.sort();
    nomes
}

#[test]
fn iniciar_roda_uma_vez_e_as_variaveis_duram_com_o_valor_do_inspetor() {
    let mut app = app("variaveis");
    let a = objeto(&mut app, "A", Vec3::ZERO, Tipo::Vazio, Fisica::default());
    script(
        &mut app,
        a,
        "v.rhai",
        "fn variaveis() { #{ passo: 1, vida: faixa(10, 0, 100) } }
         fn ao_iniciar(obj) { obj.inicios = 1; obj.total = obj.vida; obj }
         fn atualizar(obj, dt) { obj.total += obj.passo; obj }",
    );
    let mut logica = Logica::default();
    logica.variaveis.insert("passo".into(), Valor::Inteiro(5));
    app.world_mut().entity_mut(a).insert(logica);
    jogar(&mut app, 4);
    sem_erros(&app);
    let quadros = (valor(&app, a, "total") - 10) / 5;
    assert!(quadros >= 3, "{quadros}");
    assert_eq!(valor(&app, a, "inicios"), 1);
    assert_eq!(valor(&app, a, "vida"), 10);
}

#[test]
fn timers_grupos_e_eventos_ligados_chamam_o_alvo() {
    let mut app = app("eventos");
    let porta = objeto(
        &mut app,
        "Porta",
        Vec3::ZERO,
        Tipo::Vazio,
        Fisica::default(),
    );
    let luz = objeto(&mut app, "Luz", Vec3::ZERO, Tipo::Vazio, Fisica::default());
    script(
        &mut app,
        porta,
        "porta.rhai",
        "fn ao_iniciar(obj) { depois(0.05, \"abrir\"); a_cada(0.02, \"bater\"); obj.batidas = 0; obj }
         fn abrir(obj) { emitir(\"abriu\", 7); avisar_grupo(\"lampadas\", \"piscar\"); obj }
         fn bater(obj) { obj.batidas += 1; if obj.batidas == 3 { cancelar(\"bater\"); } obj }",
    );
    script(
        &mut app,
        luz,
        "luz.rhai",
        "fn ao_iniciar(obj) { obj.piscou = 0; obj.acesa = 0; obj.viu = grupo(\"lampadas\").len; obj }
         fn acender(obj, quem, forca, valor) { if quem == \"Porta\" { obj.acesa += forca + valor; } obj }
         fn piscar(obj, quem) { obj.piscou += 1; obj }",
    );
    app.world_mut().entity_mut(porta).insert(Logica {
        eventos: vec![Ligacao {
            evento: "abriu".into(),
            alvo: "Luz".into(),
            funcao: "acender".into(),
            args: vec![Valor::Inteiro(100)],
        }],
        ..default()
    });
    app.world_mut().entity_mut(luz).insert(Logica {
        grupos: vec!["lampadas".into()],
        ..default()
    });
    jogar(&mut app, 30);
    sem_erros(&app);
    assert_eq!(valor(&app, luz, "acesa"), 107);
    assert_eq!(valor(&app, luz, "piscou"), 1);
    assert_eq!(valor(&app, luz, "viu"), 1);
    assert_eq!(valor(&app, porta, "batidas"), 3);
}

#[test]
fn script_cria_e_destroi_objetos_com_fisica() {
    let mut app = app("criar");
    chao(&mut app);
    let raiz = app.world().resource::<Projeto>().raiz.clone();
    std::fs::write(
        raiz.join("bola.ron"),
        "(objetos: [(nome: \"Bola\", tipo: Esfera(raio: 0.5, cor: (0,0,0)),
            fisica: Some((corpo: Some(()), colisores: [(forma: Esfera(raio: 0.5))])))])",
    )
    .unwrap();
    let dono = objeto(&mut app, "Dono", Vec3::ZERO, Tipo::Vazio, Fisica::default());
    script(
        &mut app,
        dono,
        "dono.rhai",
        "fn ao_iniciar(obj) { criar(\"bola.ron\", 0, 3, 0); obj.nome2 = criar(\"bola.ron\", 4.0, 3.0, 0.0); depois(0.5, \"limpar\"); obj }
         fn limpar(obj) { destruir(\"bola 2\"); obj }",
    );
    jogar(&mut app, 10);
    sem_erros(&app);
    assert_eq!(nomes(&mut app), ["Chao", "Dono", "bola", "bola 2"]);
    let mut consulta = app.world_mut().query::<(Entity, &Name)>();
    let bola = consulta
        .iter(app.world())
        .find(|(_, n)| n.as_str() == "bola")
        .unwrap()
        .0;
    jogar(&mut app, 80);
    sem_erros(&app);
    assert_eq!(nomes(&mut app), ["Chao", "Dono", "bola"]);
    // O criado ganhou corpo, caiu e parou no chão.
    let y = posicao(&app, bola).y;
    assert!((y - 0.5).abs() < 0.1, "{y}");
}

#[test]
fn acao_do_mapa_de_entrada_dispara_o_evento() {
    let mut app = app("acao");
    app.insert_resource(ConfigDoProjeto::default());
    let a = objeto(&mut app, "A", Vec3::ZERO, Tipo::Vazio, Fisica::default());
    script(
        &mut app,
        a,
        "a.rhai",
        "fn ao_iniciar(obj) { obj.pulos = 0; obj.segurando = 0; obj }
         fn atualizar(obj, dt, jogo) { if jogo.acao.pular { obj.segurando = 1; } obj }
         fn pular(obj, quem) { obj.pulos += 1; obj }",
    );
    app.world_mut().entity_mut(a).insert(Logica {
        eventos: vec![Ligacao {
            evento: "ao_apertar:pular".into(),
            alvo: String::new(),
            funcao: "pular".into(),
            args: Vec::new(),
        }],
        ..default()
    });
    jogar(&mut app, 2);
    app.world_mut().resource_mut::<Jogo>().teclado_livre = true;
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    jogar(&mut app, 1);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();
    jogar(&mut app, 3);
    sem_erros(&app);
    assert_eq!(valor(&app, a, "segurando"), 1);
    assert_eq!(valor(&app, a, "pulos"), 1);
}

#[test]
fn ponto_de_parada_pausa_o_jogo_e_guarda_os_passos() {
    let mut app = app("parada");
    let a = objeto(&mut app, "A", Vec3::ZERO, Tipo::Vazio, Fisica::default());
    script(
        &mut app,
        a,
        "p.rhai",
        "fn dobro(n) {\n    n * 2\n}\nfn atualizar(obj, dt) {\n    let a = 1;\n    let b = dobro(a);\n    obj.x = b;\n    obj\n}",
    );
    app.world()
        .resource::<Scripts>()
        .definir_pontos([("p.rhai".to_string(), [6].into())].into());
    jogar(&mut app, 3);
    sem_erros(&app);
    assert_eq!(app.world().resource::<Jogo>().modo, Modo::Pausado);
    let parada = app.world().resource::<Scripts>().parada().unwrap();
    assert_eq!(parada.objeto, "A");
    let linhas: Vec<usize> = parada.passos.iter().map(|p| p.linha).collect();
    assert_eq!(linhas, [6, 2, 7, 8]);
    assert!(parada.passos[1].nivel > parada.passos[0].nivel);
    assert!(
        parada.passos[2]
            .variaveis
            .contains(&("b".into(), "2".into()))
    );
    assert_eq!(posicao(&app, a).x, 2.0);
}
