//! Pausa, controles da interface e salvamento, de ponta a ponta e sem janela.

use std::{path::PathBuf, time::Duration};

use bevy::{prelude::*, time::TimeUpdateStrategy};

use crate::{
    cena::{Instantaneo, NaCena, PedidoDeCena, Tipo, UsaScripts},
    console::Console,
    fisica::{FisicaPlugin, Mundo},
    jogo::{Jogo, JogoPlugin},
    logica::{Ligacao, Logica, Salva},
    projeto::Projeto,
    scripts::{Interacao, Pedido, Scripts},
    visual::{Ajuste, VisualNoPlay},
};

fn app(nome: &str) -> App {
    let raiz = std::env::temp_dir().join(format!("chronos-menus-{}-{nome}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    std::fs::create_dir_all(raiz.join("cenas")).unwrap();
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

fn raiz(app: &App) -> PathBuf {
    app.world().resource::<Projeto>().raiz.clone()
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

fn objeto(app: &mut App, ordem: u32, nome: &str, tipo: Tipo, logica: Logica) -> Entity {
    app.world_mut()
        .spawn((
            NaCena(ordem),
            Name::new(nome.to_string()),
            Transform::default(),
            tipo,
            logica,
        ))
        .id()
}

fn script(app: &mut App, alvo: Entity, nome: &str, codigo: &str) {
    std::fs::write(raiz(app).join(nome), codigo).unwrap();
    app.world_mut()
        .entity_mut(alvo)
        .insert(UsaScripts(vec![nome.into()]));
}

fn pedir(app: &mut App, pedido: Pedido) {
    app.world().resource::<Scripts>().pedir(pedido);
    jogar(app, 2);
}

fn valor(app: &App, e: Entity, nome: &str) -> i64 {
    app.world().resource::<Mundo>().estados[&e]
        .variaveis
        .get(nome)
        .and_then(|v| v.as_int().ok())
        .unwrap_or(-999)
}

fn por_nome(app: &mut App, nome: &str) -> Option<Entity> {
    let mut consulta = app.world_mut().query::<(Entity, &Name)>();
    consulta
        .iter(app.world())
        .find(|o| o.1.as_str() == nome)
        .map(|o| o.0)
}

fn sem_erros(app: &App) {
    let texto = app.world().resource::<Console>().0.join("\n");
    assert!(!texto.contains("Erro"), "{texto}");
}

const CONTA: &str = "fn ao_iniciar(obj) { obj.n = 0; obj.t = 0; a_cada(0.05, \"tique\"); obj }
     fn tique(obj) { obj.t += 1; obj }
     fn atualizar(obj, dt, jogo) { obj.n += 1; obj }";

#[test]
fn na_pausa_o_mundo_para_e_a_interface_continua() {
    let mut app = app("pausa");
    let mundo = objeto(&mut app, 0, "Mundo", Tipo::Vazio, Logica::default());
    let tela = Tipo::Canvas {
        largura: 1280.0,
        altura: 720.0,
    };
    let interface = objeto(&mut app, 1, "Tela", tela, Logica::default());
    let marcado = Logica {
        na_pausa: true,
        ..default()
    };
    let marcado = objeto(&mut app, 2, "Segue", Tipo::Vazio, marcado);
    for e in [mundo, interface, marcado] {
        script(&mut app, e, "conta.rhai", CONTA);
    }
    jogar(&mut app, 10);
    pedir(&mut app, Pedido::Pausar(Some(true)));
    let antes = [mundo, interface, marcado].map(|e| (valor(&app, e, "n"), valor(&app, e, "t")));
    jogar(&mut app, 30);
    assert_eq!(valor(&app, mundo, "n"), antes[0].0);
    assert_eq!(valor(&app, mundo, "t"), antes[0].1);
    for (i, e) in [(1, interface), (2, marcado)] {
        assert!(valor(&app, e, "n") >= antes[i].0 + 29);
        assert!(valor(&app, e, "t") > antes[i].1);
    }
    pedir(&mut app, Pedido::Pausar(None));
    jogar(&mut app, 10);
    assert!(valor(&app, mundo, "n") > antes[0].0);
    sem_erros(&app);
}

#[test]
fn o_clique_chama_o_script_e_as_ligacoes() {
    let mut app = app("clique");
    let botao = Tipo::Vazio;
    let logica = Logica {
        eventos: vec![Ligacao {
            evento: "ao_clicar".into(),
            alvo: "Outro".into(),
            funcao: "ouviu".into(),
            ..default()
        }],
        ..default()
    };
    let botao = objeto(&mut app, 0, "Botao", botao, logica);
    let outro = objeto(&mut app, 1, "Outro", Tipo::Vazio, Logica::default());
    script(
        &mut app,
        botao,
        "b.rhai",
        "fn ao_iniciar(obj) { obj.c = 0; obj.v = 0; obj }
         fn ao_clicar(obj) { obj.c += 1; obj }
         fn ao_mudar(obj, valor) { obj.v = valor; obj }",
    );
    script(
        &mut app,
        outro,
        "o.rhai",
        "fn ao_iniciar(obj) { obj.ouviu = 0; obj }
         fn ouviu(obj, quem) { obj.ouviu += 1; obj }",
    );
    jogar(&mut app, 3);
    pedir(&mut app, Pedido::Interface(botao, Interacao::Clique));
    pedir(
        &mut app,
        Pedido::Interface(botao, Interacao::Mudou(7_i64.into())),
    );
    assert_eq!(valor(&app, botao, "c"), 1);
    assert_eq!(valor(&app, botao, "v"), 7);
    assert_eq!(valor(&app, outro, "ouviu"), 1);
    sem_erros(&app);
}

#[test]
fn salvar_e_carregar_devolvem_o_que_foi_marcado() {
    let mut app = app("salvar");
    let raiz = raiz(&app);
    std::fs::write(
        raiz.join("cenas/a.ron"),
        r#"(objetos: [
            (nome: "Camera", tipo: Camera),
            (nome: "Heroi", tipo: Vazio, scripts: ["h.rhai"],
             logica: Some((salva: (posicao: true, variaveis: true)))),
            (nome: "Moeda", tipo: Vazio, logica: Some((salva: (visivel: true)))),
            (nome: "Solto", tipo: Vazio, scripts: ["h.rhai"]),
        ])"#,
    )
    .unwrap();
    std::fs::write(
        raiz.join("h.rhai"),
        "fn variaveis() { #{ vida: 100 } }
         fn atualizar(obj, dt) { obj }",
    )
    .unwrap();
    let heroi = Logica {
        salva: Salva {
            posicao: true,
            variaveis: true,
            visivel: false,
        },
        ..default()
    };
    let moeda = Logica {
        salva: Salva {
            visivel: true,
            ..default()
        },
        ..default()
    };
    let heroi = objeto(&mut app, 1, "Heroi", Tipo::Vazio, heroi);
    objeto(&mut app, 2, "Moeda", Tipo::Vazio, moeda);
    let solto = objeto(&mut app, 3, "Solto", Tipo::Vazio, Logica::default());
    for e in [heroi, solto] {
        app.world_mut()
            .entity_mut(e)
            .insert(UsaScripts(vec!["h.rhai".into()]));
    }
    jogar(&mut app, 3);
    app.world_mut().resource_mut::<Jogo>().cena_do_play = Some("cenas/a.ron".into());
    let pasta = raiz.join("dados");
    app.world()
        .resource::<Scripts>()
        .progresso
        .write()
        .unwrap()
        .pasta = Some(pasta.clone());

    app.world_mut()
        .get_mut::<Transform>(heroi)
        .unwrap()
        .translation = Vec3::new(3.0, 1.0, 0.0);
    let mut mundo = app.world_mut().resource_mut::<Mundo>();
    let estado = mundo.estados.get_mut(&heroi).unwrap();
    estado.variaveis.insert("vida".into(), 40_i64.into());
    // A moeda foi apanhada.
    pedir(&mut app, Pedido::Destruir("Moeda".into()));
    pedir(&mut app, Pedido::SalvarJogo(2));
    sem_erros(&app);
    assert!(crate::salvar::existe(&pasta, 2));

    pedir(&mut app, Pedido::CarregarJogo(2));
    jogar(&mut app, 3);
    let heroi = por_nome(&mut app, "Heroi").unwrap();
    assert_eq!(
        app.world().get::<Transform>(heroi).unwrap().translation,
        Vec3::new(3.0, 1.0, 0.0)
    );
    assert_eq!(valor(&app, heroi, "vida"), 40);
    assert!(por_nome(&mut app, "Moeda").is_none());
    let solto = por_nome(&mut app, "Solto").unwrap();
    assert_eq!(valor(&app, solto, "vida"), 100);
    sem_erros(&app);
}

#[test]
fn o_script_ajusta_o_visual_so_durante_o_play() {
    let mut app = app("visual");
    app.init_resource::<VisualNoPlay>();
    let caixa = objeto(&mut app, 0, "Caixa", Tipo::Vazio, Logica::default());
    script(
        &mut app,
        caixa,
        "v.rhai",
        "fn ao_iniciar(obj) { neblina(2, 8); exposicao(1.5); obj }",
    );
    jogar(&mut app, 3);
    assert_eq!(
        app.world().resource::<VisualNoPlay>().ajustes,
        [Ajuste::Neblina(2.0, 8.0), Ajuste::Exposicao(1.5)]
    );
}

#[test]
fn o_script_le_e_troca_a_fonte_sem_sujar_a_cena() {
    let mut app = app("fonte");
    let tipo = Tipo::Texto {
        texto: "Ação".into(),
        tipografia: "fontes/a.ttf".into(),
        tamanho: 20.0,
        cor: (1, 1, 1),
        opacidade: 1.0,
        ancora: Default::default(),
    };
    let e = objeto(&mut app, 0, "T", tipo.clone(), Logica::default());
    script(
        &mut app,
        e,
        "f.rhai",
        "fn ao_iniciar(obj) { obj.lida = obj.tipografia; obj.tipografia = \"fontes/b.ttf\"; obj }",
    );
    jogar(&mut app, 3);
    let variaveis = &app.world().resource::<Mundo>().estados[&e].variaveis;
    assert_eq!(variaveis["lida"].to_string(), "fontes/a.ttf");
    assert_eq!(variaveis["tipografia"].to_string(), "fontes/b.ttf");
    // O componente da cena não muda: o Parar não deixa nada a salvar.
    app.world_mut().resource_mut::<Jogo>().encerrar();
    app.update();
    assert_eq!(app.world().get::<Tipo>(e), Some(&tipo));
    sem_erros(&app);
}
