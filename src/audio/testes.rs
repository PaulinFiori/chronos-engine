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
        .init_resource::<Avulsos>()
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
fn a_fonte_criada_durante_o_play_toca_uma_vez_so() {
    let mut app = app();
    let repetindo = Audio {
        repetir: true,
        ..Default::default()
    };
    fonte(&mut app, repetindo.clone(), Vec3::ZERO);
    app.update();
    assert_eq!(tocando(&mut app).len(), 1);
    // Como um objeto feito com `criar()` no meio do Play.
    let nova = fonte(&mut app, repetindo.clone(), Vec3::ZERO);
    app.update();
    assert_eq!(tocando(&mut app).len(), 2, "a nova não tocou");
    app.update();
    app.update();
    assert_eq!(tocando(&mut app).len(), 2, "alguém tocou de novo");
    // Parar o som não o faz voltar sozinho.
    pedir(&mut app, nova, |o| o.som = Some(false));
    app.update();
    app.update();
    assert_eq!(tocando(&mut app).len(), 1);
    // Na pausa, a fonte nova também toca uma vez só.
    app.world_mut().resource_mut::<Jogo>().modo = Modo::Pausado;
    fonte(&mut app, repetindo, Vec3::ZERO);
    app.update();
    app.update();
    app.world_mut().resource_mut::<Jogo>().modo = Modo::Jogando;
    app.update();
    assert_eq!(tocando(&mut app).len(), 2);
    // Parar e rodar de novo: cada fonte volta a tocar uma vez.
    app.world_mut().resource_mut::<Jogo>().modo = Modo::Editando;
    app.update();
    app.world_mut().resource_mut::<Mundo>().estados.clear();
    app.world_mut().resource_mut::<Jogo>().modo = Modo::Jogando;
    app.update();
    app.update();
    assert_eq!(tocando(&mut app).len(), 3);
    // Na troca de cena, as antigas calam e as da cena nova tocam.
    let mut consulta = app.world_mut().query_filtered::<Entity, With<Audio>>();
    let velhas: Vec<Entity> = consulta.iter(app.world()).collect();
    for velha in velhas {
        app.world_mut().despawn(velha);
    }
    fonte(&mut app, Audio::default(), Vec3::ZERO);
    app.world_mut().resource_mut::<Jogo>().cenas_trocadas += 1;
    app.update();
    app.update();
    app.update();
    assert_eq!(tocando(&mut app).len(), 1);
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

/// O Play inteiro: scripts, o passo de 60 Hz e o som.
fn app_com_scripts(pasta: &str, arquivos: &[(&str, &str)], globais: &[&str]) -> App {
    let raiz = std::env::temp_dir().join(format!("chronos-audio-{}-{pasta}", std::process::id()));
    std::fs::create_dir_all(raiz.join("audios")).unwrap();
    std::fs::copy(
        format!("{DEMO}/audios/efeito.ogg"),
        raiz.join("audios/efeito.ogg"),
    )
    .unwrap();
    for (nome, texto) in arquivos {
        let caminho = raiz.join(nome);
        std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        std::fs::write(caminho, texto).unwrap();
    }
    let config = crate::config::ConfigDoProjeto {
        scripts_globais: globais.iter().map(|g| g.to_string()).collect(),
        ..Default::default()
    };
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
        crate::jogo::JogoPlugin,
        crate::fisica::FisicaPlugin,
    ))
    .init_resource::<ButtonInput<KeyCode>>()
    .add_message::<crate::cena::PedidoDeCena>()
    .add_message::<MudouFora>()
    .init_resource::<Assets<Faixa>>()
    .init_resource::<Mesa>()
    .init_resource::<Avulsos>()
    .init_resource::<Opcoes>()
    .insert_resource(Projeto { raiz })
    .insert_resource(config)
    .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::from_secs_f64(1.0 / 60.0),
    ))
    .add_systems(Update, tocar);
    app.finish();
    app.cleanup();
    app.world_mut().resource_mut::<Jogo>().modo = Modo::Jogando;
    app
}

fn quadros(app: &mut App, quantos: usize) {
    for _ in 0..quantos {
        app.update();
    }
}

/// (dono, arquivo, volume, tom, grupo)
fn avulsos(app: &mut App) -> Vec<(Option<Entity>, String, f32, f32, Grupo)> {
    let mut consulta = app.world_mut().query::<&Som>();
    consulta
        .iter(app.world())
        .map(|s| (s.dono, s.arquivo().to_string(), s.volume, s.tom, s.grupo()))
        .collect()
}

fn dizeres(app: &App) -> String {
    app.world().resource::<Console>().0.join("\n")
}

#[test]
fn script_global_toca_avulso_com_as_opcoes_e_o_mixer() {
    let global = r#"
        fn ao_iniciar(obj) {
            tocar_audio("audios/efeito.ogg", #{ volume: 0.8, tom: 1.05, grupo: "voz" });
        }
    "#;
    let mut app = app_com_scripts("global", &[("scripts/g.rhai", global)], &["scripts/g.rhai"]);
    app.world_mut().resource_mut::<Opcoes>().grupos.voz = 0.5;
    quadros(&mut app, 4);
    let sons = avulsos(&mut app);
    assert_eq!(sons.len(), 1, "{sons:?} {}", dizeres(&app));
    let (dono, arquivo, volume, tom, grupo) = sons[0].clone();
    assert!(dono.is_none());
    assert_eq!(arquivo, "audios/efeito.ogg");
    assert!((volume - 0.4).abs() < 1e-4, "{volume}");
    assert!((tom - 1.05).abs() < 1e-4);
    assert_eq!(grupo, Grupo::Voz);
    // O volume_do_grupo vale para o que já está tocando.
    app.world_mut()
        .resource_mut::<Mesa>()
        .mudar(Grupo::Voz, 0.0, 0.0);
    quadros(&mut app, 1);
    assert_eq!(avulsos(&mut app)[0].2, 0.0);
    // Parar corta, e o pedido não sobra para o próximo Play.
    app.world_mut().resource_mut::<Jogo>().modo = Modo::Editando;
    quadros(&mut app, 2);
    assert!(avulsos(&mut app).is_empty());
}

#[test]
fn arquivo_inexistente_ou_invalido_avisa_uma_vez_e_o_jogo_segue() {
    let global = r#"
        fn atualizar(obj, dt) {
            tocar_audio("audios/nao_existe.wav");
            tocar_audio("audios/estragado.ogg");
            tocar_audio("audios/efeito.ogg", #{ volme: 1.0 });
        }
    "#;
    let mut app = app_com_scripts(
        "ruim",
        &[
            ("scripts/g.rhai", global),
            ("audios/estragado.ogg", "isto não é áudio"),
        ],
        &["scripts/g.rhai"],
    );
    quadros(&mut app, 6);
    let texto = dizeres(&app);
    for arquivo in ["nao_existe.wav", "estragado.ogg"] {
        let aviso = format!("Erro no áudio audios/{arquivo}");
        assert_eq!(texto.matches(&aviso).count(), 1, "{texto}");
    }
    assert!(texto.contains("volme"), "{texto}");
    // O que está certo toca, até o teto.
    assert!(!avulsos(&mut app).is_empty());
    quadros(&mut app, 100);
    assert_eq!(avulsos(&mut app).len(), MAXIMO_DE_AVULSOS);
}

#[test]
fn a_pausa_do_jogo_so_nao_para_o_avulso_que_pede() {
    let mut app = app_com_scripts("pausa", &[], &[]);
    quadros(&mut app, 1);
    app.world_mut().resource_mut::<Jogo>().pausa_do_jogo = true;
    let som = |na_pausa| SomAvulso {
        na_pausa,
        ..SomAvulso::novo("audios/efeito.ogg")
    };
    let mut fila = app.world_mut().resource_mut::<Avulsos>();
    fila.pedir(0, som(false));
    fila.pedir(0, som(true));
    quadros(&mut app, 1);
    let mut consulta = app.world_mut().query::<(&Som, &PlaybackSettings)>();
    let mut pausados: Vec<(bool, bool)> = consulta
        .iter(app.world())
        .map(|(s, p)| (s.na_pausa, p.paused))
        .collect();
    pausados.sort();
    assert_eq!(pausados, [(false, true), (true, false)]);
}

#[test]
fn criar_toca_o_prefab_e_a_troca_de_cena_so_mantem_quem_pede() {
    let cena = r#"(objetos: [(nome: "Camera", tipo: Camera, posicao: (0.0, 0.0, 0.0),
        rotacao: (0.0, 0.0, 0.0), escala: (1.0, 1.0, 1.0))])"#;
    let prefab = r#"(objetos: [(nome: "Som", tipo: Vazio, posicao: (0.0, 0.0, 0.0),
        rotacao: (0.0, 0.0, 0.0), escala: (1.0, 1.0, 1.0),
        audio: Some((arquivo: "audios/efeito.ogg", repetir: true)))])"#;
    let global = r#"
        fn ao_iniciar(obj) { depois(0.1, "nascer"); depois(0.3, "sair"); }
        fn nascer(obj) { criar("prefabs/som.ron", 0.0, 0.0, 0.0); }
        fn sair(obj) {
            tocar_audio("audios/efeito.ogg", #{ tom: 0.5 });
            tocar_audio("audios/efeito.ogg", #{ tom: 2.0, manter_na_troca: true });
            trocar_cena("cenas/fim.ron");
        }
    "#;
    let mut app = app_com_scripts(
        "troca",
        &[
            ("scripts/g.rhai", global),
            ("prefabs/som.ron", prefab),
            ("cenas/fim.ron", cena),
        ],
        &["scripts/g.rhai"],
    );
    quadros(&mut app, 15);
    let sons = avulsos(&mut app);
    assert_eq!(sons.len(), 1, "o criado não tocou: {}", dizeres(&app));
    assert!(sons[0].0.is_some());
    quadros(&mut app, 30);
    let sons = avulsos(&mut app);
    assert_eq!(
        app.world().resource::<Jogo>().cenas_trocadas,
        1,
        "{}",
        dizeres(&app)
    );
    assert_eq!(sons.len(), 1, "{sons:?} {}", dizeres(&app));
    assert_eq!(sons[0].3, 2.0);
}
