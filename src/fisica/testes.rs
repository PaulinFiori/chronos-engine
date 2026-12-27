//! Simulação sem janela, um quadro de 1/60 s por vez.

use std::{path::PathBuf, time::Duration};

use bevy::{ecs::system::RunSystemOnce, time::TimeUpdateStrategy};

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
            ..default()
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
            ..default()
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

fn configurar_globais(app: &mut App, arquivos: &[(&str, &str)]) {
    let raiz = app.world().resource::<Projeto>().raiz.clone();
    for (nome, codigo) in arquivos {
        std::fs::write(raiz.join(nome), codigo).unwrap();
    }
    app.insert_resource(ConfigDoProjeto {
        scripts_globais: arquivos.iter().map(|a| a.0.to_string()).collect(),
        ..default()
    });
}

fn do_global(app: &App, nome: &str) -> String {
    app.world().resource::<Scripts>().global(nome)
}

#[test]
fn globais_rodam_antes_e_sao_lidos_e_mudados_por_qualquer_script() {
    let mut app = app("globais");
    configurar_globais(
        &mut app,
        &[(
            "placar.rhai",
            "fn variaveis() { #{ pontos: 10, lista: \"\" } }
             fn ao_iniciar(obj) { obj.quadros = 0; a_cada(0.1, \"tique\"); }
             fn atualizar(obj, dt, jogo) { obj.quadros += 1; jogo.global.lista += \"g\"; }
             fn tique(obj) { obj.tiques = if obj.tiques == () { 1 } else { obj.tiques + 1 }; }",
        )],
    );
    let a = cubo(&mut app, "A", Vec3::ZERO, None);
    script(
        &mut app,
        a,
        "a.rhai",
        "fn atualizar(obj, dt, jogo) {
             jogo.global.pontos += 1;
             jogo.global.lista += \"o\";
             obj.x = jogo.global.quadros;
             obj
         }",
    );
    jogar(&mut app, 30);
    let quadros: i64 = do_global(&app, "quadros").parse().unwrap();
    assert!(quadros >= 28, "{quadros}");
    assert_eq!(do_global(&app, "pontos"), (10 + quadros).to_string());
    assert!(do_global(&app, "lista").starts_with("gogo"));
    assert!(posicao(&app, a).x >= 27.0);
    assert!(do_global(&app, "tiques").parse::<i64>().unwrap() >= 3);
    sem_erros(&app);

    // Cada Play começa do zero.
    app.world_mut().resource_mut::<Jogo>().modo = Modo::Editando;
    app.update();
    jogar(&mut app, 2);
    assert!(do_global(&app, "pontos").parse::<i64>().unwrap() <= 12);
}

/// Como o `app`, mas com a cena lida de arquivo, para o Parar restaurar.
fn app_com_cena(pasta: &str, cenas: &[(&str, &str)]) -> App {
    let raiz = std::env::temp_dir().join(format!("chronos-cena-{}-{pasta}", std::process::id()));
    std::fs::create_dir_all(raiz.join("cenas")).unwrap();
    for (nome, texto) in cenas {
        std::fs::write(raiz.join(nome), texto).unwrap();
    }
    let primeira = raiz.join(cenas[0].0);
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
    ))
    .init_resource::<Assets<StandardMaterial>>()
    .init_resource::<ButtonInput<KeyCode>>()
    .insert_resource(Projeto { raiz })
    .add_plugins((crate::cena::CenaPlugin, JogoPlugin, FisicaPlugin))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 60.0,
    )));
    app.world_mut()
        .resource_mut::<crate::cena::ArquivoDaCena>()
        .caminho = primeira;
    app.finish();
    app.cleanup();
    app.update();
    app
}

const CENA_A: &str = "(objetos: [
    (nome: \"Camera\", tipo: Camera),
    (nome: \"A\", tipo: Vazio, scripts: [\"a.rhai\"]),
])";
const CENA_B: &str = "(objetos: [
    (nome: \"Camera\", tipo: Camera),
    (nome: \"B\", tipo: Vazio, scripts: [\"b.rhai\"]),
    (nome: \"Filho\", pai: Some(1), tipo: Vazio),
])";

#[test]
fn trocar_cena_descarta_timers_e_estado_e_o_parar_volta() {
    let mut app = app_com_cena("troca", &[("cenas/a.ron", CENA_A), ("cenas/b.ron", CENA_B)]);
    let raiz = app.world().resource::<Projeto>().raiz.clone();
    std::fs::write(
        raiz.join("a.rhai"),
        "fn ao_iniciar(obj) { obj.x = 7.0; depois(0.5, \"velho\"); obj }
         fn velho(obj) { print(\"timer antigo\"); obj }
         fn atualizar(obj, dt, jogo) {
             jogo.global.pontos += 1;
             if jogo.global.pontos == 3 { trocar_cena(\"cenas/b.ron\"); }
             obj
         }",
    )
    .unwrap();
    std::fs::write(
        raiz.join("b.rhai"),
        "fn ao_iniciar(obj) { print(\"novo \" + obj.x); obj }",
    )
    .unwrap();
    configurar_globais(&mut app, &[("g.rhai", "fn variaveis() { #{ pontos: 0 } }")]);
    let salva = app
        .world()
        .resource::<crate::cena::ArquivoDaCena>()
        .salvo
        .clone();
    let antes = app
        .world_mut()
        .run_system_once(|o: crate::cena::DadosDaCena| crate::cena::capturar(&o))
        .unwrap();
    app.world_mut()
        .resource_mut::<Jogo>()
        .iniciar(antes.clone());
    for _ in 0..60 {
        app.update();
    }
    assert_eq!(nomes(&mut app), ["B", "Camera", "Filho"]);
    assert_eq!(do_global(&app, "pontos"), "3");
    let console = app.world().resource::<Console>().0.join("\n");
    assert!(console.contains("B: novo 0"), "{console}");
    assert!(!console.contains("timer antigo"), "{console}");
    sem_erros(&app);

    app.world_mut()
        .run_system_once(
            |mut jogo: ResMut<Jogo>, mut pedidos: MessageWriter<PedidoDeCena>| {
                jogo.parar(&mut pedidos);
            },
        )
        .unwrap();
    app.update();
    let depois = app
        .world_mut()
        .run_system_once(|o: crate::cena::DadosDaCena| crate::cena::capturar(&o))
        .unwrap();
    assert_eq!(depois, antes);
    let arquivo = app.world().resource::<crate::cena::ArquivoDaCena>();
    assert_eq!(arquivo.salvo, salva);
    assert!(arquivo.caminho.ends_with("cenas/a.ron"));
}

#[test]
fn trocar_para_cena_que_nao_existe_so_avisa() {
    let mut app = app("sem-cena");
    let a = cubo(&mut app, "A", Vec3::ZERO, None);
    script(
        &mut app,
        a,
        "a.rhai",
        "fn ao_iniciar(obj) { trocar_cena(\"cenas/nada.ron\"); obj }",
    );
    jogar(&mut app, 5);
    assert_eq!(nomes(&mut app), ["A"]);
    let console = app.world().resource::<Console>().0.join("\n");
    assert!(
        console.contains("Erro ao trocar para cenas/nada.ron"),
        "{console}"
    );
}

#[test]
fn o_fim_do_som_chama_o_script_e_as_ligacoes() {
    let mut app = app("fim-do-som");
    let radio = cubo(&mut app, "Radio", Vec3::ZERO, None);
    let luz = cubo(&mut app, "Luz", Vec3::X * 5.0, None);
    script(
        &mut app,
        radio,
        "radio.rhai",
        "fn ao_terminar_som(obj) { print(\"acabou\"); obj }",
    );
    script(
        &mut app,
        luz,
        "luz.rhai",
        "fn acender(obj, outro) { print(\"acesa por \" + outro); obj }",
    );
    app.world_mut().entity_mut(radio).insert(Logica {
        eventos: vec![Ligacao {
            evento: "ao_terminar_som".into(),
            alvo: "Luz".into(),
            funcao: "acender".into(),
            args: Vec::new(),
            ..default()
        }],
        ..default()
    });
    jogar(&mut app, 2);
    app.world()
        .resource::<Scripts>()
        .pedir(crate::scripts::Pedido::SomTerminou(radio));
    jogar(&mut app, 2);
    let console = app.world().resource::<Console>().0.join("\n");
    assert!(console.contains("Radio: acabou"), "{console}");
    assert!(console.contains("Luz: acesa por Radio"), "{console}");
    sem_erros(&app);
}

#[test]
fn mudar_a_escala_ou_a_fisica_no_play_refaz_o_corpo() {
    let mut app = app("remontar");
    let piso = chao(&mut app);
    let solto = cubo(&mut app, "Caixa", Vec3::Y * 2.0, Some(Corpo::default()));
    let preso = cubo(
        &mut app,
        "Presa",
        Vec3::new(8.0, 5.0, 0.0),
        Some(Corpo::default()),
    );
    app.world_mut()
        .get_mut::<Fisica>(preso)
        .unwrap()
        .juntas
        .push(Junta {
            tipo: TipoDeJunta::Fixa,
            com: None,
            ancora: (0.0, 0.0, 0.0),
        });
    jogar(&mut app, 120);
    assert!((posicao(&app, solto).y - 0.5).abs() < 0.03);

    app.world_mut().get_mut::<Transform>(solto).unwrap().scale = Vec3::splat(3.0);
    app.world_mut().get_mut::<Transform>(preso).unwrap().scale = Vec3::splat(2.0);
    jogar(&mut app, 180);
    assert!(
        (posicao(&app, solto).y - 1.5).abs() < 0.05,
        "{}",
        posicao(&app, solto)
    );
    // A junta foi refeita com o corpo novo.
    assert!(
        (posicao(&app, preso).y - 5.0).abs() < 0.1,
        "{}",
        posicao(&app, preso)
    );

    // Sem o colisor do chão, a caixa cai.
    app.world_mut()
        .get_mut::<Fisica>(piso)
        .unwrap()
        .colisores
        .clear();
    jogar(&mut app, 120);
    assert!(posicao(&app, solto).y < 0.0, "{}", posicao(&app, solto));
}

fn parado(app: &mut App, nome: &str, posicao: Vec3, tamanho: Vec3) -> Entity {
    let tipo = caixa(tamanho.x, tamanho.y, tamanho.z);
    let fisica = com_colisor(&tipo, None);
    objeto(app, nome, posicao, tipo, fisica)
}

/// Um herói que anda para +x a 3 m/s enquanto `obj.x` for menor que `ate`.
fn andarilho(app: &mut App, onde: Vec3, ate: f32) -> Entity {
    let j = heroi(app, onde);
    let codigo =
        format!("fn atualizar(obj, dt) {{ if obj.x < {ate:?} {{ obj.x += 3.0 * dt; }} obj }}");
    script(app, j, "andar.rhai", &codigo);
    j
}

#[test]
fn personagem_sobe_o_degrau_ate_a_altura_dele() {
    for (altura, sobe) in [(0.15, true), (0.3, true), (0.4, false), (0.6, false)] {
        let mut app = app(&format!("degrau{altura}"));
        chao(&mut app);
        parado(
            &mut app,
            "Degrau",
            Vec3::new(5.0, altura / 2.0, 0.0),
            Vec3::new(6.0, altura, 4.0),
        );
        let j = andarilho(&mut app, Vec3::Y * 0.95, 4.0);
        jogar(&mut app, 120);
        let fim = posicao(&app, j);
        if sobe {
            assert!(fim.x > 3.9, "degrau {altura}: {fim}");
            assert!(
                (fim.y - 0.91 - altura).abs() < 0.04,
                "degrau {altura}: {fim}"
            );
        } else {
            assert!(fim.x < 1.9 && fim.y < 1.0, "degrau {altura}: {fim}");
        }
        sem_erros(&app);
    }
}

#[test]
fn personagem_sobe_e_desce_uma_escada() {
    let mut app = app("escada");
    chao(&mut app);
    // Cinco degraus de 0,25 m de altura e 0,35 m de piso, de cada lado.
    for i in 1..=5 {
        let altura = 0.25 * i as f32;
        let comprimento = 2.0 + 0.7 * (5 - i) as f32;
        parado(
            &mut app,
            &format!("Degrau {i}"),
            Vec3::new(5.0, altura / 2.0, 0.0),
            Vec3::new(comprimento, altura, 3.0),
        );
    }
    let j = andarilho(&mut app, Vec3::Y * 0.95, 9.0);
    let (mut maior, mut no_ar, mut anterior) = (0.0f32, 0, posicao(&app, j));
    for quadro in 0..200 {
        jogar(&mut app, 1);
        let agora = posicao(&app, j);
        maior = maior.max(agora.y);
        no_ar += i32::from(quadro > 5 && !app.world().resource::<Mundo>().estados[&j].no_chao);
        assert!(
            (agora.y - anterior.y).abs() < 0.3,
            "pulo de {anterior} a {agora}"
        );
        anterior = agora;
    }
    assert!(
        (maior - (1.25 + 0.91)).abs() < 0.05,
        "não chegou ao topo: {maior}"
    );
    assert!(
        anterior.x > 8.9 && (anterior.y - 0.91).abs() < 0.04,
        "{anterior}"
    );
    assert_eq!(no_ar, 0, "saiu do chão na escada");
    sem_erros(&app);
}

#[test]
fn personagem_so_sobe_rampa_ate_a_inclinacao_maxima() {
    for (graus, sobe) in [(30.0f32, true), (40.0, true), (50.0, false), (65.0, false)] {
        let mut app = app(&format!("rampa{graus}"));
        chao(&mut app);
        let a = graus.to_radians();
        let centro = Vec3::new(2.0 + 4.0 * a.cos(), 4.0 * a.sin(), 0.0);
        let rampa = parado(&mut app, "Rampa", centro, Vec3::new(8.0, 0.2, 4.0));
        app.world_mut()
            .get_mut::<Transform>(rampa)
            .unwrap()
            .rotation = Quat::from_rotation_z(a);
        let j = andarilho(&mut app, Vec3::Y * 0.95, 20.0);
        let mut maior = 0.0f32;
        for _ in 0..90 {
            jogar(&mut app, 1);
            maior = maior.max(posicao(&app, j).y);
        }
        let fim = posicao(&app, j);
        if sobe {
            assert!(fim.y > 1.8, "rampa {graus}: {fim}");
        } else {
            assert!(maior < 1.0, "rampa {graus}: subiu até {maior}");
        }
        sem_erros(&app);
    }
}

#[test]
fn degrau_fica_fora_do_arquivo_quando_e_o_padrao() {
    let padrao = ron::to_string(&Personagem::default()).unwrap();
    assert!(!padrao.contains("degrau"), "{padrao}");
    let lido: Personagem = ron::from_str("(raio: 0.5)").unwrap();
    assert_eq!(lido.degrau, 0.3);
}

/// Um Modelo 3D com Mesh Collider, ainda sem as partes do arquivo.
fn modelo_com_malha(app: &mut App, posicao: Vec3, convexa: bool) -> Entity {
    let tipo = Tipo::Modelo {
        arquivo: "modelos/x.glb".into(),
    };
    let fisica = Fisica {
        colisores: vec![Colisor::novo(Forma::Malha { convexa })],
        ..default()
    };
    objeto(app, "Cenario", posicao, tipo, fisica)
}

/// O que o carregamento do arquivo faria: uma parte com malha dentro do objeto.
fn parte(app: &mut App, pai: Entity, onde: Vec3, tamanho: Vec3) {
    let malha = app
        .world_mut()
        .resource_mut::<Assets<Mesh>>()
        .add(Cuboid::from_size(tamanho));
    app.world_mut().spawn((
        ChildOf(pai),
        Mesh3d(malha),
        Transform::from_translation(onde),
    ));
}

#[test]
fn o_jogo_espera_o_modelo_e_o_colisor_segue_a_malha() {
    let mut app = app("malha-do-modelo");
    let cenario = modelo_com_malha(&mut app, Vec3::ZERO, false);
    let j = andarilho(&mut app, Vec3::Y * 0.95, 20.0);
    jogar(&mut app, 30);
    assert_eq!(posicao(&app, j), Vec3::Y * 0.95);
    assert!(app.world().resource::<Jogo>().esperando_modelos);

    // Um chão e uma parede em x = 3, como partes do mesmo arquivo.
    parte(
        &mut app,
        cenario,
        Vec3::new(0.0, -0.1, 0.0),
        Vec3::new(20.0, 0.2, 6.0),
    );
    parte(
        &mut app,
        cenario,
        Vec3::new(3.5, 1.5, 0.0),
        Vec3::new(1.0, 3.0, 6.0),
    );
    jogar(&mut app, 120);
    let fim = posicao(&app, j);
    assert!(!app.world().resource::<Jogo>().esperando_modelos);
    assert!((fim.x - 2.59).abs() < 0.05, "atravessou a parede: {fim}");
    assert!((fim.y - 0.9).abs() < 0.08, "atravessou o chão: {fim}");
    sem_erros(&app);
}

#[test]
fn modelo_sem_malha_nao_trava_o_jogo() {
    let mut app = app("modelo-vazio");
    let cenario = modelo_com_malha(&mut app, Vec3::ZERO, false);
    app.world_mut()
        .spawn((ChildOf(cenario), Transform::default()));
    jogar(&mut app, 5);
    assert!(!app.world().resource::<Jogo>().esperando_modelos);
    let avisos = &app.world().resource::<Console>().0;
    assert!(
        avisos.iter().any(|l| l.contains("Mesh Collider")),
        "{avisos:?}"
    );
}

/// Uma caixa que é gatilho e segue um osso de `dono` (o `NaCena` dele).
fn caixa_de_osso(app: &mut App, nome: &str, dono: u32, posicao: Vec3) -> Entity {
    let mut colisor = Colisor::novo(Forma::Caixa {
        tamanho: (1.0, 1.0, 1.0),
    });
    colisor.gatilho = true;
    let fisica = Fisica {
        colisores: vec![colisor],
        ..default()
    };
    let e = objeto(app, nome, posicao, Tipo::Vazio, fisica);
    app.world_mut().entity_mut(e).insert((
        crate::animacao::NoOsso::default(),
        crate::animacao::NoLugar,
        crate::parentesco::Pai::novo(dono),
    ));
    e
}

#[test]
fn caixa_de_dano_acerta_os_outros_e_nao_o_dono() {
    let mut app = app("caixa-de-dano");
    // A cápsula do personagem, o modelo dentro dela e a caixa num osso dele.
    let tipo = caixa(1.0, 2.0, 1.0);
    let heroi = objeto(
        &mut app,
        "Heroi",
        Vec3::ZERO,
        tipo.clone(),
        com_colisor(&tipo, None),
    );
    let modelo = objeto(&mut app, "Modelo", Vec3::ZERO, Tipo::Vazio, default());
    let numero = |app: &App, e: Entity| app.world().get::<NaCena>(e).unwrap().0;
    let do_heroi = numero(&app, heroi);
    app.world_mut()
        .entity_mut(modelo)
        .insert(crate::parentesco::Pai::novo(do_heroi));
    let dono = numero(&app, modelo);
    let punho = caixa_de_osso(&mut app, "Punho", dono, Vec3::X * 0.5);
    let alvo = cubo(&mut app, "Alvo", Vec3::X * 3.0, None);
    script(
        &mut app,
        punho,
        "punho",
        "fn ao_iniciar(obj) { obj.acertos = 0; obj.ultimo = \"\"; obj }
         fn ao_entrar_gatilho(obj, outro) { obj.acertos += 1; obj.ultimo = outro; obj }",
    );
    jogar(&mut app, 3);
    assert_eq!(valor(&app, punho, "acertos"), 0, "acertou o próprio dono");

    // O osso leva a caixa até o alvo.
    app.world_mut()
        .get_mut::<Transform>(punho)
        .unwrap()
        .translation = Vec3::X * 2.6;
    jogar(&mut app, 3);
    assert_eq!(valor(&app, punho, "acertos"), 1);
    assert!(posicao(&app, punho).distance(Vec3::X * 2.6) < 1e-3);
    assert_eq!(posicao(&app, alvo), Vec3::X * 3.0);

    // Desligada ela não acerta; religada dentro do alvo, acerta de novo.
    let desligar = |app: &mut App, ligado: bool| {
        app.world_mut()
            .resource_mut::<Mundo>()
            .estados
            .entry(punho)
            .or_default()
            .variaveis
            .insert("colisor_ligado".into(), ligado.into());
    };
    desligar(&mut app, false);
    jogar(&mut app, 3);
    desligar(&mut app, true);
    jogar(&mut app, 3);
    assert_eq!(valor(&app, punho, "acertos"), 2);
    sem_erros(&app);
}

#[test]
fn colisor_em_partes_segue_o_vao_de_um_modelo_dinamico() {
    let mut app = app("partes-convexas");
    chao(&mut app);
    let tipo = Tipo::Modelo {
        arquivo: "modelos/x.glb".into(),
    };
    let fisica = Fisica {
        corpo: Some(Corpo::default()),
        colisores: vec![Colisor::novo(Forma::Decomposta)],
        ..default()
    };
    // Uma ponte: tampo e dois pés. Cai por cima de um cubo que cabe no vão.
    let ponte = objeto(&mut app, "Ponte", Vec3::Y * 1.0, tipo, fisica);
    parte(&mut app, ponte, Vec3::Y * 0.9, Vec3::new(3.0, 0.2, 1.0));
    for x in [-1.3, 1.3] {
        parte(&mut app, ponte, Vec3::X * x, Vec3::new(0.4, 1.6, 1.0));
    }
    let dentro = cubo(&mut app, "Dentro", Vec3::Y * 0.5, Some(Corpo::default()));
    jogar(&mut app, 180);
    // Com um casco, o cubo seria cuspido para fora do vão.
    let cubo = posicao(&app, dentro);
    assert!(cubo.x.abs() < 0.2 && cubo.y < 0.7, "cubo em {cubo}");
    let ponte = posicao(&app, ponte);
    assert!(ponte.y < 0.95 && ponte.y > 0.6, "ponte em {ponte}");
    sem_erros(&app);
}

#[test]
fn gerar_colisor_faz_uma_caixa_por_parte() {
    let mut app = app("gerar-colisor");
    app.add_systems(Update, super::gerar::atender);
    let tipo = Tipo::Modelo {
        arquivo: "modelos/x.glb".into(),
    };
    let modelo = objeto(&mut app, "Mesa", Vec3::ZERO, tipo, default());
    app.world_mut()
        .entity_mut(modelo)
        .insert(super::PedeColisor(super::GerarColisor::CaixaPorParte));
    app.update();
    // Sem o modelo carregado o pedido espera.
    assert!(app.world().get::<super::PedeColisor>(modelo).is_some());
    parte(&mut app, modelo, Vec3::Y, Vec3::new(2.0, 0.2, 1.0));
    parte(&mut app, modelo, Vec3::X, Vec3::new(0.2, 1.0, 0.2));
    app.update();
    app.update();
    assert!(app.world().get::<super::PedeColisor>(modelo).is_none());
    let fisica = app.world().get::<Fisica>(modelo).unwrap();
    let mut centros: Vec<_> = fisica.colisores.iter().map(|c| c.centro).collect();
    centros.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(centros, [(0.0, 1.0, 0.0), (1.0, 0.0, 0.0)]);
}

#[test]
fn colisor_em_partes_vai_e_volta_no_arquivo() {
    let colisor = Colisor::novo(Forma::Decomposta);
    let texto = ron::to_string(&colisor).unwrap();
    assert_eq!(ron::from_str::<Colisor>(&texto).unwrap(), colisor);
}

#[test]
fn o_terreno_e_os_troncos_seguram_os_corpos() {
    use crate::{
        guardados::Dados,
        terreno::{Pincel, Relevo, Relevos},
        vegetacao::{Especie, Muda, Plantio, Plantios},
    };

    let mut app = app("terreno");
    app.init_resource::<Relevos>().init_resource::<Plantios>();
    let raiz = app.world().resource::<Projeto>().raiz.clone();
    let mut relevo = Relevo::novo(32.0, 65);
    relevo.pincelar(Pincel::Elevar, Vec2::ZERO, 10.0, 3.0);
    let plantio = Plantio {
        especies: vec![Especie {
            colisor: 1.0,
            tamanho: (1.0, 2.0),
            ..default()
        }],
        mudas: vec![Muda(0, 8.0, 0.0, 8.0, 0.0, 1.0)],
    };
    std::fs::write(raiz.join("relevo.ron"), relevo.texto().unwrap()).unwrap();
    std::fs::write(raiz.join("plantio.ron"), plantio.texto().unwrap()).unwrap();
    for (nome, tipo) in [
        (
            "Terreno",
            Tipo::Terreno {
                arquivo: "relevo.ron".into(),
            },
        ),
        (
            "Vegetação",
            Tipo::Vegetacao {
                arquivo: "plantio.ron".into(),
            },
        ),
    ] {
        let fisica = com_colisor(&tipo, None);
        objeto(&mut app, nome, Vec3::ZERO, tipo, fisica);
    }
    let morro = cubo(&mut app, "No morro", Vec3::Y * 8.0, Some(Corpo::default()));
    let tronco = cubo(
        &mut app,
        "No tronco",
        Vec3::new(8.0, 6.0, 8.0),
        Some(Corpo::default()),
    );
    jogar(&mut app, 240);
    assert!(
        (posicao(&app, morro).y - 3.5).abs() < 0.15,
        "{}",
        posicao(&app, morro)
    );
    assert!(
        (posicao(&app, tronco).y - 2.5).abs() < 0.15,
        "{}",
        posicao(&app, tronco)
    );
}

#[test]
fn fisica_2d_colide_com_tilemap_e_mantem_camadas_visuais() {
    use crate::{
        guardados::Dados,
        mapa::{MapaDeBlocos, Mapas, MapasNoPlay},
    };

    let mut app = app("fisica_2d");
    app.init_resource::<Mapas>()
        .init_resource::<MapasNoPlay>()
        .insert_resource(ConfigDoProjeto {
            modo_2d: true,
            ..default()
        });
    let raiz = app.world().resource::<Projeto>().raiz.clone();
    // Mapa 10x6 centrado na origem: linha 0 vai de y = -3 até y = -2.
    let mut mapa = MapaDeBlocos::novo(10, 6);
    mapa.retangulo(0, 0, 10, 1, 1);
    // Parede à direita em x = 9 (local x = 4..5).
    mapa.retangulo(9, 1, 1, 4, 2);
    std::fs::write(raiz.join("fase.ron"), mapa.texto().unwrap()).unwrap();
    let tipo_mapa = Tipo::MapaDeBlocos {
        arquivo: "fase.ron".into(),
        camada: -1,
        ordem: 0,
    };
    objeto(
        &mut app,
        "Fase",
        Vec3::ZERO,
        tipo_mapa.clone(),
        com_colisor(&tipo_mapa, None),
    );
    let sprite = Tipo::Sprite {
        arquivo: String::new(),
        cor: (255, 255, 255),
        opacidade: 1.0,
        tamanho: (1.0, 1.0),
        camada: 2,
        ordem: 0,
        espelhar_x: false,
        espelhar_y: false,
        pixelado: false,
        folha: (1, 1),
        quadro: 0,
    };
    // Caixa dinâmica com Z visual = 3.5 cai sobre o tilemap (y = -2) e mantém Z = 3.5!
    let caixa = objeto(
        &mut app,
        "Caixa2D",
        Vec3::new(0.0, 2.0, 3.5),
        sprite.clone(),
        com_colisor(&sprite, Some(Corpo::default())),
    );
    // Gatilho em Z visual = -2.0 na frente do jogador (que tem Z visual = 1.0).
    let mut col_gatilho = Colisor::ajustado(
        Forma::Caixa {
            tamanho: (1.0, 1.0, 1.0),
        },
        &sprite,
    );
    col_gatilho.gatilho = true;
    let moeda = objeto(
        &mut app,
        "Moeda",
        Vec3::new(2.0, -1.2, -2.0),
        sprite.clone(),
        Fisica {
            colisores: vec![col_gatilho],
            ..default()
        },
    );
    // Personagem 2D (plataforma) anda para a direita, pega a moeda e para na parede.
    let heroi = objeto(
        &mut app,
        "Heroi",
        Vec3::new(0.0, -1.0, 1.0),
        sprite,
        Fisica {
            personagem: Some(Personagem {
                raio: 0.4,
                altura: 1.0,
                ..default()
            }),
            ..default()
        },
    );
    script(
        &mut app,
        heroi,
        "heroi.rhai",
        "fn ao_iniciar(obj) { obj.pegou = 0; obj }
         fn atualizar(obj, dt) { obj.x += 5.0 * dt; obj }
         fn ao_entrar_gatilho(obj, outro) { if outro == \"Moeda\" { obj.pegou += 1; } obj }",
    );
    let _ = moeda;
    jogar(&mut app, 120);
    sem_erros(&app);
    // Caixa parou em cima do chão (y = -2 + 0.5 = -1.5) e manteve Z = 3.5.
    let p_caixa = posicao(&app, caixa);
    assert!((p_caixa.y - (-1.5)).abs() < 0.15, "{p_caixa}");
    assert!((p_caixa.z - 3.5).abs() < 1e-4, "{p_caixa}");
    // Herói pegou a moeda mesmo com Z visual diferente, e não atravessou a parede em x = 4.0.
    let p_heroi = posicao(&app, heroi);
    assert_eq!(valor(&app, heroi, "pegou"), 1);
    assert!(p_heroi.x < 3.7, "{p_heroi}");
    assert!((p_heroi.z - 1.0).abs() < 1e-4, "{p_heroi}");
}

#[test]
fn scripts_2d_usam_raio_2d_blocos_camera_e_top_down() {
    use crate::{
        guardados::Dados,
        mapa::{MapaDeBlocos, Mapas, MapasNoPlay},
        visual::{Ajuste, VisualNoPlay},
    };

    let mut app = app("scripts_2d");
    app.init_resource::<Mapas>()
        .init_resource::<MapasNoPlay>()
        .init_resource::<VisualNoPlay>()
        .insert_resource(ConfigDoProjeto {
            modo_2d: true,
            ..default()
        });
    let raiz = app.world().resource::<Projeto>().raiz.clone();
    // Mapa 6x6 centrado: (3, 3) tem centro em (0.5, 0.5).
    let mut mapa = MapaDeBlocos::novo(6, 6);
    mapa.definir(4, 3, 2); // parede em x = 1..2, y = 0..1
    std::fs::write(raiz.join("mundo.ron"), mapa.texto().unwrap()).unwrap();
    let tipo_mapa = Tipo::MapaDeBlocos {
        arquivo: "mundo.ron".into(),
        camada: -1,
        ordem: 0,
    };
    objeto(
        &mut app,
        "Mundo",
        Vec3::ZERO,
        tipo_mapa.clone(),
        com_colisor(&tipo_mapa, None),
    );
    let sprite = Tipo::Sprite {
        arquivo: String::new(),
        cor: (255, 255, 255),
        opacidade: 1.0,
        tamanho: (1.0, 1.0),
        camada: 0,
        ordem: 0,
        espelhar_x: false,
        espelhar_y: false,
        pixelado: false,
        folha: (4, 1),
        quadro: 0,
    };
    // Personagem top-down 2D (sem gravidade): anda em XY e testa raio_2d, bloco_em, mudar_bloco e camera_2d.
    let agente = objeto(
        &mut app,
        "Agente",
        Vec3::new(-1.0, 0.5, 0.0),
        sprite,
        Fisica {
            personagem: Some(Personagem {
                raio: 0.35,
                altura: 0.7,
                gravidade: false,
                ..default()
            }),
            ..default()
        },
    );
    script(
        &mut app,
        agente,
        "topdown.rhai",
        "fn ao_iniciar(obj) {
            obj.antes = bloco_em(\"Mundo\", 1.5, 0.5);
            camera_2d(14.0);
            obj.espelhar_x = true;
            obj.viu_parede = 0;
            obj
        }
        fn atualizar(obj, dt) {
            let t = raio_2d(obj.x, obj.y, 1.0, 0.0, 10.0);
            if t != () && t.nome == \"Mundo\" {
                obj.viu_parede = 1;
                mudar_bloco(\"Mundo\", 1.5, 0.5, 0);
            }
            obj.depois = bloco_em(\"Mundo\", 1.5, 0.5);
            obj.x += 4.0 * dt;
            obj.y += 1.0 * dt;
            obj
        }",
    );
    jogar(&mut app, 45);
    sem_erros(&app);
    assert_eq!(valor(&app, agente, "antes"), 2);
    assert_eq!(valor(&app, agente, "viu_parede"), 1);
    assert_eq!(valor(&app, agente, "depois"), 0);
    // Como a parede foi apagada durante o Play, o personagem atravessou x > 1.0 e subiu em Y!
    let p = posicao(&app, agente);
    assert!(p.x > 1.2 && p.y > 0.8, "{p}");
    assert!(
        app.world()
            .resource::<VisualNoPlay>()
            .ajustes
            .contains(&Ajuste::Ortografica(14.0))
    );
}
