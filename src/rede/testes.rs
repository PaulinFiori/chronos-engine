//! Anfitrião e clientes no mesmo processo, com a engine inteira sem janela e a
//! rede em memória.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use bevy::{prelude::*, time::TimeUpdateStrategy, window::PrimaryWindow};
use chronos_rede::{
    Ponta,
    cliente::Cliente,
    memoria::Memoria,
    sala::ConfigDaSala,
    transporte::{Condicao, Controle, Simulada},
};

use super::{FilaDaRede, Rede, RedePlugin, comp::IdDeRede, versao_do_jogo};
use crate::{
    cena::{self, Instantaneo, NaCena, PedidoDeCena},
    config::ConfigDoProjeto,
    console::Console,
    fisica::{FisicaPlugin, Mundo},
    jogo::{Jogo, JogoPlugin, Modo},
    projeto::Projeto,
    scripts::{
        Scripts,
        rede::{Para, PedidoDeRede},
    },
};

const CENA: &str = r#"(objetos: [
    (nome: "Camera", tipo: Camera),
    (nome: "Chao", posicao: (0.0, -0.5, 0.0), tipo: Vazio,
     fisica: Some((colisores: [(forma: Caixa(tamanho: (60.0, 1.0, 60.0)))]))),
    (nome: "Mesa", tipo: Vazio, scripts: ["scripts/mesa.rhai"], rede: Some(())),
    (nome: "Peao", posicao: (0.0, 1.0, 0.0), tipo: Vazio, scripts: ["scripts/peao.rhai"],
     rede: Some((dono: 2, so_com_jogador: true))),
    (nome: "Heroi", posicao: (3.0, 1.0, 0.0), tipo: Vazio, scripts: ["scripts/heroi.rhai"],
     fisica: Some((personagem: Some(()))),
     rede: Some((dono: 2, prever: true, variaveis: ["passos"]))),
])"#;

const MESA: &str = r#"
fn ao_iniciar(obj) { obj.recebidas = 0; obj.de = 0; obj.caidos = 0; obj }
fn ao_receber(obj, nome, valor, de, jogo) {
    if !tem_autoridade() {
        obj.recebidas += 1;
        obj.de = de;
        return obj;
    }
    if nome == "jogar" {
        obj.recebidas += valor;
        obj.de = de;
        definir_estado("mesa", valor);
        definir_privado(de, "mao", [valor, valor]);
        definir_privado(1, "mao", [99]);
        enviar_para(de, "ok", valor);
    }
    if nome == "criar" { criar("prefabs/ficha.ron", 1.0, 2.0, 3.0); }
    if nome == "destruir" { destruir("Peao"); }
    obj
}
fn ao_jogador_cair(obj, jogador, jogo) { obj.caidos += 1; obj }
"#;

const PEAO: &str = r#"
fn mover(obj, dt, jogo) {
    if jogo.acao.direita { obj.x += 0.1; }
    obj
}
"#;

const HEROI: &str = r#"
fn ao_iniciar(obj) { obj.passos = 0; obj }
fn mover(obj, dt, jogo) {
    if jogo.acao.direita { obj.x += 4.0 * dt; obj.passos += 1; }
    let ponto = mouse_no_chao();
    obj.mira_x = if ponto != () { ponto.x } else { -99.0 };
    obj.mira_z = if ponto != () { ponto.z } else { -99.0 };
    obj
}
"#;

struct Mesa {
    raiz: PathBuf,
    memoria: Memoria,
    anfitriao: App,
    clientes: Vec<App>,
}

fn projeto(nome: &str) -> PathBuf {
    let raiz = std::env::temp_dir().join(format!("chronos-rede-{}-{nome}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    for pasta in ["cenas", "scripts", "prefabs"] {
        std::fs::create_dir_all(raiz.join(pasta)).unwrap();
    }
    let gravar = |arquivo: &str, texto: &str| std::fs::write(raiz.join(arquivo), texto).unwrap();
    gravar("cenas/principal.ron", CENA);
    gravar(
        "cenas/menu.ron",
        r#"(objetos: [(nome: "Camera", tipo: Camera)])"#,
    );
    gravar("scripts/mesa.rhai", MESA);
    gravar("scripts/peao.rhai", PEAO);
    gravar("scripts/heroi.rhai", HEROI);
    gravar(
        "prefabs/ficha.ron",
        r#"(objetos: [(nome: "Ficha", tipo: Vazio, rede: Some(()))])"#,
    );
    raiz
}

fn config() -> ConfigDoProjeto {
    ConfigDoProjeto {
        nome: "Mesa".into(),
        ..default()
    }
}

fn app(raiz: &Path, cena: &str) -> App {
    app_com(raiz, cena, config())
}

fn app_com(raiz: &Path, cena: &str, config: ConfigDoProjeto) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
        JogoPlugin,
        FisicaPlugin,
        RedePlugin,
    ))
    .init_resource::<ButtonInput<KeyCode>>()
    .add_message::<PedidoDeCena>()
    .insert_resource(Projeto {
        raiz: raiz.to_path_buf(),
    })
    .insert_resource(config)
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 60.0,
    )));
    app.finish();
    app.cleanup();
    let lida = cena::ler(&raiz.join(cena)).unwrap();
    let mut commands = app.world_mut().commands();
    for (i, objeto) in (0..).zip(lida.objetos) {
        cena::criar(&mut commands, i, objeto);
    }
    app.world_mut().flush();
    let mut jogo = app.world_mut().resource_mut::<Jogo>();
    jogo.iniciar(Instantaneo::default());
    jogo.cena_do_play = Some(cena.into());
    jogo.teclado_livre = true;
    app.update();
    app.update();
    app
}

fn sala(raiz: &Path) -> ConfigDaSala {
    ConfigDaSala {
        nome: "Teste".into(),
        senha: String::new(),
        maximo: 4,
        entrar_no_meio: true,
        reconexao: 30.0,
        jogo: versao_do_jogo(
            &Projeto {
                raiz: raiz.to_path_buf(),
            },
            &config(),
        ),
    }
}

impl Mesa {
    fn nova(nome: &str) -> Self {
        let raiz = projeto(nome);
        let memoria = Memoria::default();
        let mut anfitriao = app(&raiz, "cenas/principal.ron");
        let ponta = Box::new(memoria.servidor());
        anfitriao
            .world_mut()
            .resource_mut::<Rede>()
            .hospedar_em(ponta, sala(&raiz), true);
        Self {
            raiz,
            memoria,
            anfitriao,
            clientes: Vec::new(),
        }
    }

    fn entrar(&mut self, condicao: Condicao) {
        let mut novo = app(&self.raiz, "cenas/menu.ron");
        let memoria = self.memoria.clone();
        let controle = Controle::default();
        controle.mudar(condicao);
        let fabrica = Box::new(move || {
            let ponta = Box::new(memoria.conectar());
            Ok(Box::new(Simulada::nova(ponta, controle.clone())) as Box<dyn Ponta>)
        });
        let cliente = Cliente::novo(fabrica, sala(&self.raiz).jogo, "Bia", "");
        let mundo = novo.world_mut();
        mundo.resource_mut::<Rede>().seguir(cliente);
        mundo
            .resource_mut::<crate::rede::comp::MundoDaRede>()
            .cliente = true;
        self.clientes.push(novo);
    }

    fn rodar(&mut self, quadros: u32) {
        for _ in 0..quadros {
            self.anfitriao.update();
            for c in &mut self.clientes {
                c.update();
            }
        }
    }
}

fn por_nome(app: &mut App, nome: &str) -> Option<Entity> {
    let mut consulta = app.world_mut().query::<(Entity, &Name)>();
    consulta
        .iter(app.world())
        .find(|o| o.1.as_str() == nome)
        .map(|o| o.0)
}

fn posicao(app: &mut App, nome: &str) -> Vec3 {
    let e = por_nome(app, nome).unwrap_or_else(|| panic!("sem {nome}: {}", console(app)));
    app.world().get::<Transform>(e).unwrap().translation
}

fn valor(app: &mut App, nome: &str, variavel: &str) -> i64 {
    let e = por_nome(app, nome).unwrap_or_else(|| panic!("sem {nome}: {}", console(app)));
    app.world()
        .resource::<Mundo>()
        .estados
        .get(&e)
        .and_then(|s| s.variaveis.get(variavel))
        .and_then(|v| v.as_int().ok())
        .unwrap_or(-999)
}

fn apertar(app: &mut App, tecla: KeyCode, sim: bool) {
    let mut teclas = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    if sim {
        teclas.press(tecla);
    } else {
        teclas.release(tecla);
    }
}

fn enviar(app: &mut App, nome: &str, valor: i64) {
    let pedido = PedidoDeRede::Enviar {
        para: Para::Anfitriao,
        nome: nome.into(),
        valor: chronos_rede::Valor::Inteiro(valor),
    };
    app.world_mut()
        .resource_mut::<FilaDaRede>()
        .pedidos
        .push(pedido);
}

fn console(app: &App) -> String {
    app.world().resource::<Console>().0.join("\n")
}

fn sem_erros(app: &App) {
    let texto = console(app);
    assert!(!texto.to_lowercase().contains("erro"), "{texto}");
}

#[test]
fn quem_entra_recebe_a_cena_o_estado_e_so_o_proprio_segredo() {
    let mut m = Mesa::nova("entrada");
    m.rodar(5);
    m.entrar(Condicao::default());
    m.rodar(60);
    let c = &mut m.clientes[0];
    let peao = por_nome(c, "Peao").unwrap_or_else(|| panic!("{}", console(c)));
    assert_eq!(c.world().get::<IdDeRede>(peao), Some(&IdDeRede(3)));
    assert!(c.world().get::<NaCena>(peao).is_some_and(|n| n.0 > 0));

    enviar(c, "jogar", 7);
    m.rodar(30);
    assert_eq!(valor(&mut m.anfitriao, "Mesa", "recebidas"), 7);
    assert_eq!(valor(&mut m.anfitriao, "Mesa", "de"), 2);
    let c = &mut m.clientes[0];
    assert_eq!(valor(c, "Mesa", "recebidas"), 1, "a resposta não chegou");
    let (estado, privados) = c
        .world()
        .resource::<Scripts>()
        .rede(|r| (r.estado.clone(), r.privados.clone()));
    assert_eq!(estado["mesa"], chronos_rede::Valor::Inteiro(7));
    // A mão do jogador 1 nunca chega aqui.
    assert_eq!(privados.keys().copied().collect::<Vec<_>>(), vec![2]);
    assert!(privados[&2].contains_key("mao"));
    sem_erros(&m.anfitriao);
    sem_erros(&m.clientes[0]);
}

#[test]
fn os_comandos_do_cliente_movem_o_objeto_dele_nas_duas_pontas() {
    let mut m = Mesa::nova("comandos");
    m.entrar(Condicao {
        atraso_ms: 60.0,
        variacao_ms: 20.0,
        perda: 0.1,
    });
    m.rodar(90);
    apertar(&mut m.clientes[0], KeyCode::KeyD, true);
    m.rodar(60);
    apertar(&mut m.clientes[0], KeyCode::KeyD, false);
    m.rodar(90);
    let no_anfitriao = posicao(&mut m.anfitriao, "Peao").x;
    assert!(no_anfitriao > 2.0, "andou {no_anfitriao}");
    let no_cliente = posicao(&mut m.clientes[0], "Peao").x;
    assert!(
        (no_cliente - no_anfitriao).abs() < 0.05,
        "{no_cliente} e {no_anfitriao}"
    );
    sem_erros(&m.anfitriao);
    sem_erros(&m.clientes[0]);
}

#[test]
fn a_predicao_move_na_hora_e_concorda_com_o_anfitriao() {
    let mut m = Mesa::nova("predicao");
    m.entrar(Condicao {
        atraso_ms: 150.0,
        variacao_ms: 0.0,
        perda: 0.0,
    });
    m.rodar(150);
    let antes = posicao(&mut m.clientes[0], "Heroi").x;
    apertar(&mut m.clientes[0], KeyCode::KeyD, true);
    m.rodar(4);
    let logo = posicao(&mut m.clientes[0], "Heroi").x;
    assert!(logo > antes + 0.1, "não andou na hora: {antes} -> {logo}");
    assert!(posicao(&mut m.anfitriao, "Heroi").x < antes + 0.05);
    m.rodar(56);
    apertar(&mut m.clientes[0], KeyCode::KeyD, false);
    m.rodar(90);
    let no_anfitriao = posicao(&mut m.anfitriao, "Heroi");
    let no_cliente = posicao(&mut m.clientes[0], "Heroi");
    assert!(no_anfitriao.x > 5.0, "{no_anfitriao}");
    assert!(
        no_cliente.distance(no_anfitriao) < 0.1,
        "{no_cliente} e {no_anfitriao}"
    );
    assert!(valor(&mut m.anfitriao, "Heroi", "passos") > 40);
    assert!(valor(&mut m.clientes[0], "Heroi", "passos") > 40);
}

/// Uma câmera com tela de mentira, olhando para baixo, e o cursor no meio dela.
fn apontar(app: &mut App, x: f32, z: f32) {
    use bevy::camera::RenderTargetInfo;
    let mut projecao = Projection::Perspective(PerspectiveProjection::default());
    projecao.update(800.0, 600.0);
    let mut camera = Camera::default();
    camera.computed.target_info = Some(RenderTargetInfo {
        physical_size: UVec2::new(800, 600),
        scale_factor: 1.0,
    });
    camera.computed.clip_from_view = projecao.get_clip_from_view();
    let entidade = por_nome(app, "Camera").unwrap();
    app.world_mut().entity_mut(entidade).insert((
        camera,
        Transform::from_xyz(x, 10.0, z).looking_to(Vec3::NEG_Y, Vec3::NEG_Z),
    ));
    // Uma janela de mentira, para o cursor seguir o caminho de um jogo de verdade.
    let mut janela = Window::default();
    janela.set_cursor_position(Some(Vec2::new(400.0, 300.0)));
    app.world_mut().spawn((janela, PrimaryWindow));
    app.world_mut().resource_mut::<Jogo>().mouse_livre = true;
}

#[test]
fn a_mira_do_mouse_e_a_de_quem_controla_o_objeto() {
    let mut m = Mesa::nova("mira");
    m.entrar(Condicao::default());
    m.rodar(60);
    let mira = |app: &mut App, eixo: &str| {
        let e = por_nome(app, "Heroi").unwrap();
        app.world().resource::<Mundo>().estados[&e].variaveis[eixo]
            .as_float()
            .unwrap()
    };
    // O anfitrião aponta para um lado e o dono do herói, para outro.
    apontar(&mut m.anfitriao, -5.0, 5.0);
    apontar(&mut m.clientes[0], 2.0, -3.0);
    m.rodar(30);
    for app in [&mut m.anfitriao, &mut m.clientes[0]] {
        assert!((mira(app, "mira_x") - 2.0).abs() < 0.01, "{}", console(app));
        assert!((mira(app, "mira_z") + 3.0).abs() < 0.01, "{}", console(app));
    }
    sem_erros(&m.anfitriao);
}

#[test]
fn criar_e_destruir_chegam_a_todos_e_a_quem_entra_depois() {
    let mut m = Mesa::nova("criar");
    m.entrar(Condicao::default());
    m.rodar(60);
    enviar(&mut m.clientes[0], "criar", 0);
    enviar(&mut m.clientes[0], "destruir", 0);
    m.rodar(40);
    for app in [&mut m.anfitriao, &mut m.clientes[0]] {
        assert!(posicao(app, "ficha").distance(Vec3::new(1.0, 2.0, 3.0)) < 0.01);
        assert!(por_nome(app, "Peao").is_none());
    }
    m.entrar(Condicao::default());
    m.rodar(60);
    let tarde = &mut m.clientes[1];
    assert!(posicao(tarde, "ficha").distance(Vec3::new(1.0, 2.0, 3.0)) < 0.01);
    assert!(por_nome(tarde, "Peao").is_none());
    sem_erros(&m.clientes[1]);
}

#[test]
fn quem_cai_volta_na_mesma_vaga_e_o_anfitriao_saindo_avisa() {
    let mut m = Mesa::nova("queda");
    m.entrar(Condicao::default());
    m.rodar(60);
    enviar(&mut m.clientes[0], "jogar", 5);
    m.rodar(30);
    m.memoria.derrubar(0);
    m.rodar(400);
    assert_eq!(valor(&mut m.anfitriao, "Mesa", "caidos"), 1);
    let c = &mut m.clientes[0];
    let (eu, privados) = c
        .world()
        .resource::<Scripts>()
        .rede(|r| (r.eu, r.privados.clone()));
    assert_eq!(eu, 2, "{}", console(c));
    assert!(privados[&2].contains_key("mao"));

    m.anfitriao.world_mut().resource_mut::<Jogo>().modo = Modo::Editando;
    m.rodar(30);
    let c = &mut m.clientes[0];
    assert!(!c.world().resource::<Scripts>().rede(|r| r.ativa));
    assert!(console(c).contains("parou"), "{}", console(c));
}

/// Anfitrião e `clientes` rodando um projeto de `testes/`.
fn demonstracao(pasta: &str, clientes: usize) -> Mesa {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testes")
        .join(pasta)
        .join("assets");
    let projeto = Projeto { raiz: raiz.clone() };
    let config = ConfigDoProjeto::carregar(&projeto);
    let jogo = versao_do_jogo(&projeto, &config);
    let memoria = Memoria::default();
    let mut anfitriao = app_com(&raiz, "cenas/principal.ron", config.clone());
    let dados = ConfigDaSala {
        jogo,
        ..sala(&raiz)
    };
    anfitriao.world_mut().resource_mut::<Rede>().hospedar_em(
        Box::new(memoria.servidor()),
        dados,
        true,
    );
    let mut mesa = Mesa {
        raiz: raiz.clone(),
        memoria: memoria.clone(),
        anfitriao,
        clientes: Vec::new(),
    };
    for _ in 0..clientes {
        let mut novo = app_com(&raiz, "cenas/principal.ron", config.clone());
        let memoria = memoria.clone();
        let fabrica = Box::new(move || Ok(Box::new(memoria.conectar()) as Box<dyn Ponta>));
        let cliente = Cliente::novo(fabrica, jogo, "Bia", "");
        novo.world_mut().resource_mut::<Rede>().seguir(cliente);
        novo.world_mut()
            .resource_mut::<crate::rede::comp::MundoDaRede>()
            .cliente = true;
        mesa.clientes.push(novo);
        mesa.rodar(20);
    }
    mesa
}

fn vista<T>(app: &App, f: impl FnOnce(&mut crate::scripts::rede::VistaDaRede) -> T) -> T {
    app.world().resource::<Scripts>().rede(f)
}

fn inteiro(app: &App, chave: &str) -> i64 {
    match vista(app, |r| r.estado.get(chave).cloned()) {
        Some(chronos_rede::Valor::Inteiro(n)) => n,
        _ => -999,
    }
}

fn pedir(app: &mut App, pedido: PedidoDeRede) {
    app.world_mut()
        .resource_mut::<FilaDaRede>()
        .pedidos
        .push(pedido);
}

#[test]
fn a_demonstracao_das_cartas_vai_ate_o_fim_com_maos_secretas() {
    let mut m = demonstracao("cartas", 3);
    pedir(&mut m.anfitriao, PedidoDeRede::Iniciar);
    m.rodar(40);
    let mut maos = std::collections::BTreeSet::new();
    for (i, c) in m.clientes.iter().enumerate() {
        let privados = vista(c, |r| r.privados.clone());
        let eu = i as u8 + 2;
        assert_eq!(
            privados.keys().copied().collect::<Vec<_>>(),
            vec![eu],
            "{}",
            console(c)
        );
        maos.insert(format!("{:?}", privados[&eu]));
    }
    assert_eq!(maos.len(), 3, "as mãos deviam ser diferentes");

    // Cada um joga a primeira carta quando é a vez dele.
    for _ in 0..60 {
        let vez = inteiro(&m.anfitriao, "vez");
        match vez {
            1 => enviar(&mut m.anfitriao, "jogar", 0),
            2..=4 => enviar(&mut m.clientes[vez as usize - 2], "jogar", 0),
            _ => {}
        }
        m.rodar(40);
    }
    for app in std::iter::once(&m.anfitriao).chain(&m.clientes) {
        let fase = vista(app, |r| r.estado.get("fase").cloned());
        assert_eq!(
            fase,
            Some(chronos_rede::Valor::Texto("fim".into())),
            "{}",
            console(app)
        );
        let pontos: i64 = (1..5).map(|j| inteiro(app, &format!("pontos{j}"))).sum();
        assert_eq!(pontos, 5);
        sem_erros(app);
    }
}

#[test]
fn a_demonstracao_da_arena_anda_e_pontua_com_um_bot() {
    let mut m = demonstracao("arena", 1);
    pedir(&mut m.anfitriao, PedidoDeRede::AdicionarBot);
    m.rodar(30);
    let antes = posicao(&mut m.clientes[0], "Jogador2");
    apertar(&mut m.clientes[0], KeyCode::KeyA, true);
    m.rodar(40);
    apertar(&mut m.clientes[0], KeyCode::KeyA, false);
    // O bot (jogador 3) vai atrás da moeda.
    m.rodar(600);
    let no_anfitriao = posicao(&mut m.anfitriao, "Jogador2");
    let no_cliente = posicao(&mut m.clientes[0], "Jogador2");
    assert!(no_anfitriao.x < antes.x - 2.0, "{antes} -> {no_anfitriao}");
    assert!(
        no_cliente.distance(no_anfitriao) < 0.1,
        "{no_cliente} e {no_anfitriao}"
    );
    let pontos = inteiro(&m.anfitriao, "pontos3");
    assert!(pontos > 0, "o bot não pontuou");
    assert_eq!(inteiro(&m.clientes[0], "pontos3"), pontos);
    sem_erros(&m.anfitriao);
    sem_erros(&m.clientes[0]);
}
