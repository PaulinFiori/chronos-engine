//! Teclado e mouse nos controles, sem janela de verdade: as entradas são
//! postas à mão e os nós saem do mesmo cálculo que desenha na tela.

use std::{
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

use bevy::{
    prelude::*,
    time::TimeUpdateStrategy,
    window::{PrimaryWindow, Window},
};

use super::*;
use crate::{
    cena::{Instantaneo, PedidoDeCena, UsaScripts},
    config::ConfigDoProjeto,
    entrada::Entradas,
    fisica::FisicaPlugin,
    jogo::JogoPlugin,
    logica::MouseNaInterface,
    opcoes::Opcoes,
    projeto::Projeto,
};

const VISTA: Vec2 = Vec2::new(1280.0, 720.0);

fn botao(texto: &str, opcao: Option<Opcao>) -> Tipo {
    Tipo::Botao {
        texto: texto.into(),
        tipografia: String::new(),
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
            &Handle::default(),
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
    static VEZ: AtomicU32 = AtomicU32::new(0);
    let raiz = std::env::temp_dir().join(format!(
        "chronos-entrada-{}-{}",
        std::process::id(),
        VEZ.fetch_add(1, Ordering::Relaxed)
    ));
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

const ITEM: &str = r#"
fn variaveis() { #{ log: "", alvo: "", arrastou: false } }
fn ao_pressionar(obj, p) { obj.log += "P"; obj }
fn ao_arrastar(obj, p) { obj.log += "A"; obj.x += p.idx; obj.y += p.idy; obj }
fn ao_soltar(obj, p) { obj.log += "S"; obj.alvo = p.sobre; obj.arrastou = p.arrastou; obj }
fn ao_cancelar_arrasto(obj, p) { obj.log += "C"; obj }
"#;

const OLHO: &str = r#"
fn variaveis() { #{ apertou: 0, soltou: 0, cancelou: 0, jogo_apertou: 0, jogo_soltou: 0, sobre: "", quem: "" } }
fn atualizar(obj, dt, jogo) {
    if jogo.ponteiro.apertou { obj.apertou += 1; }
    if jogo.ponteiro.soltou { obj.soltou += 1; }
    if jogo.ponteiro.cancelou { obj.cancelou += 1; }
    if jogo.mouse.apertou.esquerdo { obj.jogo_apertou += 1; }
    if jogo.mouse.soltou.esquerdo { obj.jogo_soltou += 1; }
    if jogo.ponteiro.soltou { obj.quem = jogo.ponteiro.pressionado; }
    obj.sobre = jogo.ponteiro.sobre;
    obj
}
"#;

fn imagem(tamanho: f32) -> Tipo {
    Tipo::Imagem {
        arquivo: String::new(),
        cor: (255, 255, 255),
        opacidade: 1.0,
        tamanho: (tamanho, tamanho),
        preenchimento: 1.0,
        ancora: Ancora::Centro,
    }
}

/// No lugar dos três controles: um item (à esquerda), um destino (à direita) e
/// quem observa o `jogo`.
struct Arrasto {
    app: App,
    item: Entity,
    olho: Entity,
}

impl Arrasto {
    fn novo(mouse_do_item: MouseNaInterface, canvas: f32) -> Self {
        let (mut app, controles) = app();
        let raiz = app.world().resource::<Projeto>().raiz.clone();
        std::fs::write(raiz.join("item.rhai"), ITEM).unwrap();
        std::fs::write(raiz.join("olho.rhai"), OLHO).unwrap();
        app.world_mut().resource_mut::<Jogo>().encerrar();
        for e in controles {
            app.world_mut().despawn(e);
        }
        let mundo = app.world_mut();
        for mut tipo in mundo.query::<&mut Tipo>().iter_mut(mundo) {
            if let Tipo::Canvas { largura, altura } = &mut *tipo {
                (*largura, *altura) = (VISTA.x * canvas, VISTA.y * canvas);
            }
        }
        let logica = Logica {
            mouse: mouse_do_item,
            ..default()
        };
        let item = mundo
            .spawn((
                NaCena(1),
                Name::new("Item"),
                Transform::from_xyz(-200.0 * canvas, 0.0, 2.0),
                imagem(100.0 * canvas),
                Pai::novo(0),
                logica,
                UsaScripts(vec!["item.rhai".into()]),
            ))
            .id();
        mundo.spawn((
            NaCena(2),
            Name::new("Destino"),
            Transform::from_xyz(200.0 * canvas, 0.0, 1.0),
            imagem(100.0 * canvas),
            Pai::novo(0),
        ));
        let olho = mundo
            .spawn((
                NaCena(3),
                Name::new("Olho"),
                Transform::default(),
                Tipo::Vazio,
                UsaScripts(vec!["olho.rhai".into()]),
                Logica {
                    na_pausa: true,
                    ..default()
                },
            ))
            .id();
        mundo.resource_mut::<Desenhados>().0.clear();
        mundo.resource_mut::<Jogo>().iniciar(Instantaneo::default());
        let mut teste = Self { app, item, olho };
        teste.ponteiro(ITEM_EM, false);
        teste
    }

    fn ponteiro(&mut self, onde: Vec2, apertado: bool) {
        mouse(&mut self.app, onde, apertado);
        // Sem o plugin de entrada, o "acabou de apertar" não se apaga sozinho.
        self.app
            .world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        self.app.update();
    }

    fn ler(&self, e: Entity, nome: &str) -> String {
        self.app.world().resource::<Mundo>().estados[&e].variaveis[nome].to_string()
    }

    fn do_olho(&self) -> [String; 5] {
        [
            "apertou",
            "soltou",
            "cancelou",
            "jogo_apertou",
            "jogo_soltou",
        ]
        .map(|n| self.ler(self.olho, n))
    }
}

const ITEM_EM: Vec2 = Vec2::new(440.0, 360.0);
const DESTINO_EM: Vec2 = Vec2::new(840.0, 360.0);

#[test]
fn arrastar_uma_imagem_ate_outra_sem_acionar_o_jogo() {
    // O mesmo em telas com escala 1, 2 e 0,5.
    for canvas in [1.0, 0.5, 2.0] {
        let mut t = Arrasto::novo(MouseNaInterface::Padrao, canvas);
        t.ponteiro(ITEM_EM, true);
        t.ponteiro(ITEM_EM + Vec2::new(200.0, 10.0), true);
        t.ponteiro(DESTINO_EM, true);
        t.ponteiro(DESTINO_EM, false);
        assert_eq!(t.ler(t.item, "log"), "PAAS", "canvas {canvas}");
        assert_eq!(t.ler(t.item, "alvo"), "Destino");
        assert_eq!(t.ler(t.item, "arrastou"), "true");
        let posicao = t.app.world().get::<Transform>(t.item).unwrap().translation;
        let esperado = Vec2::new(200.0 * canvas, 0.0);
        assert!(posicao.truncate().distance(esperado) < 0.01, "{posicao}");
        // O script de interface vê tudo; o jogo, nada.
        assert_eq!(t.do_olho(), ["1", "1", "0", "0", "0"]);
        assert_eq!(t.ler(t.olho, "quem"), "Item");
    }
}

#[test]
fn clicar_sem_arrastar_e_soltar_fora_do_destino() {
    let mut t = Arrasto::novo(MouseNaInterface::Padrao, 1.0);
    t.ponteiro(ITEM_EM, true);
    t.ponteiro(ITEM_EM + Vec2::new(1.0, 0.0), true);
    t.ponteiro(ITEM_EM + Vec2::new(1.0, 0.0), false);
    assert_eq!(t.ler(t.item, "log"), "PS");
    assert_eq!(t.ler(t.item, "arrastou"), "false");
    t.ponteiro(ITEM_EM, true);
    t.ponteiro(Vec2::new(640.0, 100.0), true);
    t.ponteiro(Vec2::new(640.0, 100.0), false);
    assert_eq!(t.ler(t.item, "log"), "PSPAS");
    assert_eq!(t.ler(t.item, "alvo"), "");
}

#[test]
fn imagem_que_deixa_passar_entrega_o_clique_ao_jogo() {
    let mut t = Arrasto::novo(MouseNaInterface::Passa, 1.0);
    t.ponteiro(ITEM_EM, true);
    t.ponteiro(ITEM_EM, false);
    assert_eq!(t.ler(t.item, "log"), "");
    assert_eq!(t.do_olho(), ["1", "1", "0", "1", "1"]);
}

#[test]
fn o_arrasto_funciona_na_pausa_do_jogo() {
    let mut t = Arrasto::novo(MouseNaInterface::Padrao, 1.0);
    t.app.world_mut().resource_mut::<Jogo>().pausa_do_jogo = true;
    t.ponteiro(ITEM_EM, true);
    t.ponteiro(DESTINO_EM, true);
    t.ponteiro(DESTINO_EM, false);
    assert_eq!(t.ler(t.item, "log"), "PAS");
    assert_eq!(t.do_olho(), ["1", "1", "0", "0", "0"]);
}

#[test]
fn esc_botao_direito_e_perder_o_foco_cancelam() {
    for jeito in 0..3 {
        let mut t = Arrasto::novo(MouseNaInterface::Padrao, 1.0);
        t.ponteiro(ITEM_EM, true);
        t.ponteiro(DESTINO_EM, true);
        let mundo = t.app.world_mut();
        match jeito {
            0 => mundo
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Escape),
            1 => mundo
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Right),
            _ => {
                let mut janelas = mundo.query::<&mut Window>();
                janelas.single_mut(mundo).unwrap().focused = false;
            }
        }
        if jeito == 1 {
            // `mouse` limpa os toques do quadro: atualiza direto.
            t.app.update();
        } else {
            t.ponteiro(DESTINO_EM, true);
        }
        t.ponteiro(DESTINO_EM, true);
        t.ponteiro(DESTINO_EM, false);
        assert_eq!(t.ler(t.item, "log"), "PAC", "jeito {jeito}");
        assert_eq!(t.do_olho(), ["1", "0", "1", "0", "0"], "jeito {jeito}");
    }
}

/// O MCP arrasta como o mouse: pela posição que ele dá, com quem está na frente.
#[test]
fn a_ia_arrasta_e_nao_clica_no_que_esta_coberto() {
    use crate::entrada::{MouseSimulado, Simulada};
    let mut t = Arrasto::novo(MouseNaInterface::Padrao, 1.0);
    // O cursor de verdade está em cima do destino: não pode contar.
    t.ponteiro(DESTINO_EM, false);
    t.app.world_mut().resource_mut::<Jogo>().alternar_pausa();
    let avancar = |t: &mut Arrasto, onde: Option<Vec2>, segurar: bool, clicar: Option<&str>| {
        let mut entradas = t.app.world_mut().resource_mut::<Entradas>();
        entradas.simular(Some(Simulada {
            seguradas: segurar
                .then(|| "mouse_esquerdo".into())
                .into_iter()
                .collect(),
            mouse: onde.map(|posicao| MouseSimulado {
                posicao,
                ..default()
            }),
            clicar: clicar.map(Into::into),
            ..default()
        }));
        t.app.world_mut().resource_mut::<Jogo>().avancar(2);
        for _ in 0..4 {
            t.app.update();
        }
    };
    avancar(&mut t, Some(ITEM_EM), true, None);
    avancar(&mut t, Some(DESTINO_EM), true, None);
    // Soltar sem dar a posição solta onde estava.
    avancar(&mut t, None, false, None);
    assert_eq!(t.ler(t.item, "log"), "PAS");
    assert_eq!(t.ler(t.item, "alvo"), "Destino");
    assert_eq!(t.do_olho(), ["1", "1", "0", "0", "0"]);

    // Um botão debaixo de uma imagem não se clica, nem pelo nome.
    let mundo = t.app.world_mut();
    for (n, nome, tipo, z) in [
        (4, "Baixo", botao("Baixo", None), 0.0),
        (5, "Tampa", imagem(300.0), 5.0),
    ] {
        mundo.spawn((
            NaCena(n),
            Name::new(nome),
            Transform::from_xyz(0.0, -200.0, z),
            tipo,
            Pai::novo(0),
        ));
    }
    mundo.resource_mut::<Desenhados>().0.clear();
    t.app.update();
    avancar(&mut t, None, false, Some("Baixo"));
    let entradas = t.app.world().resource::<Entradas>();
    assert_eq!(
        entradas.simulada().unwrap().sem_alvo.as_deref(),
        Some("Baixo")
    );
}

const CONTA: &str = r#"
fn variaveis() { #{ cliques: 0 } }
fn ao_clicar(obj) { obj.cliques += 1; obj }
"#;

const PEDE: &str = r#"
fn atualizar(obj, dt) {
    focar("C3");
    obj
}
"#;

fn menus(app: &App) -> &interacao::Menus {
    app.world().resource::<interacao::Menus>()
}

/// Põe os controles dentro de um Grupo de tela inteira, depois de desenhados.
fn em_tela(app: &mut App, controles: &[Entity]) {
    let mundo = app.world_mut();
    mundo.spawn((
        NaCena(10),
        Name::new("Menu"),
        Transform::default(),
        Tipo::Grupo {
            direcao: elementos::Direcao::Coluna,
            espacamento: 0.0,
            margem: 0.0,
            alinhamento: elementos::Alinhamento::Centro,
            tamanho: (0.0, 0.0),
            tela_inteira: true,
            cor: (0, 0, 0),
            opacidade: 0.0,
            ancora: Ancora::Centro,
        },
        Pai::novo(0),
    ));
    for &e in controles {
        mundo.entity_mut(e).insert(Pai::novo(10));
    }
    app.update();
}

/// Liga um script ao objeto e recomeça o Play.
fn com_script(app: &mut App, e: Entity, arquivo: &str, fonte: &str) {
    let raiz = app.world().resource::<Projeto>().raiz.clone();
    std::fs::write(raiz.join(arquivo), fonte).unwrap();
    app.world_mut().resource_mut::<Jogo>().encerrar();
    app.world_mut()
        .entity_mut(e)
        .insert(UsaScripts(vec![arquivo.into()]));
    app.world_mut()
        .resource_mut::<Jogo>()
        .iniciar(Instantaneo::default());
    for _ in 0..3 {
        app.update();
    }
}

#[test]
fn o_menu_ja_nasce_com_o_foco_no_primeiro() {
    let (mut app, controles @ [um, barra, _]) = app();
    assert_eq!(menus(&app).foco, None, "botão solto não é menu");
    em_tela(&mut app, &controles);
    assert_eq!(menus(&app).foco, Some(um));
    assert!(menus(&app).mostrar_foco);
    tecla(&mut app, KeyCode::ArrowDown);
    assert_eq!(menus(&app).foco, Some(barra), "uma seta já anda");
}

#[test]
fn o_primeiro_enter_no_menu_ja_aperta() {
    let (mut app, controles @ [um, _, _]) = app();
    com_script(&mut app, um, "conta.rhai", CONTA);
    em_tela(&mut app, &controles);
    tecla(&mut app, KeyCode::Enter);
    for _ in 0..3 {
        app.update();
    }
    let cliques = &app.world().resource::<Mundo>().estados[&um].variaveis["cliques"];
    assert_eq!(cliques.to_string(), "1");
}

#[test]
fn sem_menu_o_enter_e_o_espaco_ficam_com_o_jogo() {
    let (mut app, _) = app();
    for codigo in [KeyCode::Space, KeyCode::Enter] {
        tecla(&mut app, codigo);
        assert_eq!(menus(&app).foco, None);
    }
}

#[test]
fn o_jogo_pausado_e_um_menu_mesmo_sem_tela() {
    let (mut app, [um, _, _]) = app();
    app.world_mut().resource_mut::<Jogo>().pausa_do_jogo = true;
    app.update();
    assert_eq!(menus(&app).foco, Some(um));
}

#[test]
fn a_tela_que_abre_tira_o_foco_do_botao_solto() {
    let (mut app, [um, barra, pular]) = app();
    tecla(&mut app, KeyCode::ArrowDown);
    assert_eq!(menus(&app).foco, Some(um));
    em_tela(&mut app, &[barra, pular]);
    assert_eq!(menus(&app).foco, Some(barra));
}

#[test]
fn no_menu_o_mouse_assume_o_foco_e_ao_sair_ele_fica() {
    let (mut app, controles @ [um, barra, _]) = app();
    em_tela(&mut app, &controles);
    mouse(&mut app, VISTA / 2.0, false);
    assert_eq!(menus(&app).foco, Some(barra));
    assert!(!menus(&app).mostrar_foco);
    mouse(&mut app, Vec2::ZERO, false);
    assert_eq!(menus(&app).foco, Some(barra));
    assert!(menus(&app).mostrar_foco);
    tecla(&mut app, KeyCode::ArrowUp);
    assert_eq!(menus(&app).foco, Some(um));
}

#[test]
fn focar_por_script_escolhe_o_controle() {
    let (mut app, [um, _, pular]) = app();
    com_script(&mut app, um, "pede.rhai", PEDE);
    assert_eq!(menus(&app).foco, Some(pular));
    assert!(menus(&app).mostrar_foco);
}
