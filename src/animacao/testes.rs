//! O relógio das animações, sem janela e sem modelo de verdade.

use super::*;
use crate::{
    cena::{self, UsaScripts},
    console::Console,
    jogo::{Jogo, preparar_passo_de_teste},
    logica::{Ligacao, Logica},
    projeto::Projeto,
};

const PASSO: f32 = 1.0 / 60.0;

fn modelo() -> Vec<DoModelo> {
    [("parado", 1.0), ("andando", 0.5), ("atacando", 0.75)]
        .map(|(nome, duracao)| DoModelo {
            nome: nome.into(),
            duracao,
        })
        .to_vec()
}

fn animacao() -> Animacao {
    let marca = |nome: &str, quadro, ate| Marca {
        nome: nome.into(),
        quadro,
        ate,
    };
    Animacao {
        inicial: Some("parado".into()),
        clipes: BTreeMap::from([
            (
                "andando".into(),
                Clipe {
                    eventos: vec![marca("passo", 0, None)],
                    ..default()
                },
            ),
            (
                "atacando".into(),
                Clipe {
                    repetir: false,
                    eventos: vec![marca("golpe", 18, Some(26))],
                    ..default()
                },
            ),
        ]),
        ..default()
    }
}

fn animar(nome: &str) -> Comando {
    Comando::Animar {
        nome: nome.into(),
        reiniciar: false,
        transicao: None,
        velocidade: None,
        repetir: None,
    }
}

/// Toca `nome` e anda `passos` quadros; devolve (quadro, aviso).
fn rodar(t: &mut Tocador, nome: &str, passos: u32) -> Vec<(u32, String)> {
    let (animacao, modelo) = (animacao(), modelo());
    let mut avisos = Vec::new();
    t.comecar(animar(nome), &animacao, &modelo, &mut avisos)
        .unwrap();
    let mut saida = Vec::new();
    let anotar = |quadro, avisos: &mut Vec<Aviso>, saida: &mut Vec<(u32, String)>| {
        for aviso in avisos.drain(..) {
            let texto = match aviso {
                Aviso::Marca(m) => m,
                Aviso::Terminou(c) => format!("terminou {c}"),
            };
            saida.push((quadro, texto));
        }
    };
    anotar(0, &mut avisos, &mut saida);
    for quadro in 1..=passos {
        t.avancar(PASSO, &animacao, &modelo, &mut avisos);
        anotar(quadro, &mut avisos, &mut saida);
    }
    saida
}

fn de(lista: &[(u32, &str)]) -> Vec<(u32, String)> {
    lista.iter().map(|(q, n)| (*q, n.to_string())).collect()
}

#[test]
fn a_janela_abre_e_fecha_nos_quadros_marcados() {
    let mut t = Tocador::default();
    assert_eq!(
        rodar(&mut t, "atacando", 90),
        de(&[(18, "golpe"), (26, "golpe:fim"), (45, "terminou atacando")])
    );
    assert_eq!(t.tocando(&modelo()), ("atacando".into(), 45));
}

#[test]
fn quem_repete_emite_a_cada_volta() {
    let mut t = Tocador::default();
    assert_eq!(
        rodar(&mut t, "andando", 61),
        de(&[(0, "passo"), (30, "passo"), (60, "passo")])
    );
    // Pedir de novo a que já toca não recomeça.
    assert_eq!(rodar(&mut t, "andando", 0), de(&[]));
    assert_eq!(t.tocando(&modelo()), ("andando".into(), 1));
}

#[test]
fn interromper_fecha_a_janela_e_a_mistura_soma_um() {
    let (animacao, modelo) = (animacao(), modelo());
    let mut t = Tocador::default();
    rodar(&mut t, "atacando", 20);
    let avisos = rodar(&mut t, "parado", 3);
    assert_eq!(avisos, de(&[(0, "golpe:fim")]));
    let pose = t.pose(&animacao, &modelo);
    assert_eq!(pose.len(), 2);
    let soma: f32 = pose.iter().map(|p| p.2).sum();
    assert!((soma - 1.0).abs() < 1e-5, "{pose:?}");
    // Passada a transição (0,15 s), só sobra a nova.
    rodar(&mut t, "parado", 10);
    assert_eq!(t.pose(&animacao, &modelo).len(), 1);
    // Parar mantém a pose e o tempo deixa de andar.
    let mut avisos = Vec::new();
    t.comecar(Comando::Parar, &animacao, &modelo, &mut avisos)
        .unwrap();
    let antes = t.pose(&animacao, &modelo);
    t.avancar(PASSO, &animacao, &modelo, &mut avisos);
    assert_eq!(t.pose(&animacao, &modelo), antes);
    assert_eq!(t.tocando(&modelo).0, "");
    assert!(
        t.comecar(animar("voar"), &animacao, &modelo, &mut avisos)
            .is_err()
    );
}

const PERSONAGEM: &str = r#"
fn ao_iniciar(obj) { obj.vezes = 0; obj }
fn atualizar(obj, dt, jogo) {
    obj.vezes += 1;
    if obj.vezes == 2 { animar("atacando"); }
    obj
}
fn ao_animacao(obj, evento, jogo) {
    print(evento + " " + obj.vezes + " " + obj.quadro_da_animacao);
    obj
}
fn ao_terminar_animacao(obj, nome) { print("fim " + nome); animar("parado"); obj }
fn ligado(obj, outro) { print("ligado " + obj.animacao); obj }
"#;

fn mundo(tempo_real: bool) -> (World, Entity, std::path::PathBuf) {
    let raiz = std::env::temp_dir().join(format!(
        "chronos-animacao-{}-{tempo_real}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(raiz.join("scripts")).unwrap();
    std::fs::write(raiz.join("scripts/personagem.rhai"), PERSONAGEM).unwrap();
    let mut world = World::new();
    preparar_passo_de_teste(&mut world);
    world.init_resource::<Jogo>();
    world.init_resource::<Scripts>();
    world.init_resource::<Console>();
    world.init_resource::<Mundo>();
    world.insert_resource(Time::<()>::default());
    world
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_secs_f32(PASSO));
    world.insert_resource(Projeto { raiz: raiz.clone() });
    world
        .resource_mut::<Clipes>()
        .0
        .insert("modelos/boneco.glb".into(), Arc::new(modelo()));
    let entidade = world
        .spawn((
            NaCena(0),
            Name::new("Boneco"),
            Transform::default(),
            Tipo::Modelo {
                arquivo: "modelos/boneco.glb".into(),
            },
            UsaScripts(vec!["scripts/personagem.rhai".into()]),
            Animacao {
                tempo_real,
                ..animacao()
            },
            Logica {
                eventos: vec![Ligacao {
                    evento: "golpe".into(),
                    alvo: String::new(),
                    funcao: "ligado".into(),
                    args: Vec::new(),
                    ..default()
                }],
                ..default()
            },
        ))
        .id();
    world.resource_mut::<Jogo>().iniciar(Default::default());
    (world, entidade, raiz)
}

fn quadros(world: &mut World, n: u32) -> Vec<String> {
    for _ in 0..n {
        world.run_schedule(FixedUpdate);
    }
    std::mem::take(&mut world.resource_mut::<Console>().0)
}

#[test]
fn o_evento_do_golpe_chega_no_quadro_certo_pelos_scripts() {
    let (mut world, entidade, raiz) = mundo(false);
    // O ataque começa no quadro 2 do jogo; o golpe é 18 quadros depois.
    assert!(quadros(&mut world, 19).is_empty());
    let saiu = quadros(&mut world, 1);
    assert_eq!(saiu, ["Boneco: golpe 20 18", "Boneco: ligado atacando"]);
    assert_eq!(quadros(&mut world, 8), ["Boneco: golpe:fim 28 26"]);
    assert_eq!(quadros(&mut world, 19), ["Boneco: fim atacando"]);
    let estado = &world.resource::<Mundo>().estados[&entidade];
    assert_eq!(estado.animacao, "parado");
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn a_escala_do_tempo_e_a_pausa_valem_menos_para_quem_segue_o_tempo_real() {
    for (tempo_real, golpe_em) in [(false, 38), (true, 20)] {
        let (mut world, _, raiz) = mundo(tempo_real);
        world.resource_mut::<Jogo>().escala_do_tempo = 0.5;
        assert!(quadros(&mut world, golpe_em - 1).is_empty());
        world.resource_mut::<Jogo>().alternar_pausa();
        assert!(quadros(&mut world, 60).is_empty());
        // "Quadro": o golpe sai no único quadro pedido.
        world.resource_mut::<Jogo>().avancar_um_quadro();
        let saiu = quadros(&mut world, 1);
        assert_eq!(saiu.len(), 2, "{tempo_real}: {saiu:?}");
        std::fs::remove_dir_all(raiz).unwrap();
    }
}

#[test]
fn a_cena_guarda_as_animacoes_e_abre_sem_elas() {
    let texto = "(objetos: [(nome: \"C\", tipo: Camera), (nome: \"B\", tipo: Modelo(arquivo: \"m.glb\"),\
        animacao: Some((inicial: Some(\"parado\"), clipes: {\"atacando\": (repetir: false,\
        eventos: [(nome: \"golpe\", quadro: 18, ate: Some(26))])})))])";
    let cena = cena::interpretar(texto).unwrap();
    assert_eq!(cena.objetos[0].animacao, None);
    let lida = cena.objetos[1].animacao.clone().unwrap();
    assert_eq!(lida.transicao, 0.15);
    assert_eq!(lida.eventos(), ["golpe", "golpe:fim"]);
    let de_novo = cena::interpretar(&cena::texto(&cena).unwrap()).unwrap();
    assert_eq!(de_novo, cena);
}

#[test]
fn o_script_da_demonstracao_alterna_parado_andando_e_atacando() {
    let (mut world, entidade, raiz) = mundo(false);
    std::fs::write(
        raiz.join("scripts/personagem.rhai"),
        include_str!("../../testes/animacao/assets/scripts/boneco.rhai"),
    )
    .unwrap();
    world.insert_resource(crate::config::ConfigDoProjeto::default());
    // O mundo de teste liga o golpe a uma função que a demonstração não tem.
    world.entity_mut(entidade).remove::<Logica>();
    world.resource_mut::<Jogo>().teclado_livre = true;
    let tocando = |world: &World| {
        world.resource::<Mundo>().estados[&entidade]
            .animacao
            .clone()
    };
    let tecla = |world: &mut World, tecla, apertar: bool| {
        let mut teclado = world.resource_mut::<ButtonInput<KeyCode>>();
        if apertar {
            teclado.press(tecla);
        } else {
            teclado.release(tecla);
        }
    };
    let limpar = |world: &mut World| world.resource_mut::<ButtonInput<KeyCode>>().clear();

    quadros(&mut world, 2);
    assert_eq!(tocando(&world), "parado");
    tecla(&mut world, KeyCode::KeyW, true);
    quadros(&mut world, 1);
    assert_eq!(tocando(&world), "andando");
    limpar(&mut world);
    tecla(&mut world, KeyCode::Space, true);
    assert!(quadros(&mut world, 1).is_empty());
    assert_eq!(tocando(&world), "atacando");
    limpar(&mut world);
    tecla(&mut world, KeyCode::Space, false);
    // Com o W ainda apertado, o ataque vai até o fim.
    assert!(quadros(&mut world, 17).is_empty());
    assert_eq!(quadros(&mut world, 1), ["Boneco: golpe no quadro 18"]);
    assert_eq!(quadros(&mut world, 8), ["Boneco: golpe:fim no quadro 26"]);
    quadros(&mut world, 25);
    assert_eq!(tocando(&world), "andando");
    std::fs::remove_dir_all(raiz).unwrap();
}

/// Parâmetros sem objeto: só a velocidade e o que estiver nas variáveis.
fn valores<'a>(velocidade: f32, variaveis: &'a rhai::Map) -> Parametros<'a> {
    Parametros {
        velocidade,
        vertical: 0.0,
        no_chao: true,
        variaveis: Some(variaveis),
        acao: &|_| 0.0,
        apertou: &|_| false,
    }
}

fn quando(parametro: &str, operador: Operador, valor: f32) -> Condicao {
    Condicao {
        parametro: parametro.into(),
        operador,
        valor,
    }
}

fn transicao(de: &str, para: &str, condicoes: Vec<Condicao>) -> Transicao {
    Transicao {
        de: de.into(),
        para: para.into(),
        condicoes,
        duracao: Some(0.0),
        ..default()
    }
}

#[test]
fn os_pesos_da_mistura_ficam_entre_os_dois_vizinhos() {
    let pontos = [4.0, 0.0, 2.0];
    assert_eq!(maquina::pesos(&pontos, -1.0), [(1, 1.0)]);
    assert_eq!(maquina::pesos(&pontos, 0.5), [(1, 0.75), (2, 0.25)]);
    assert_eq!(maquina::pesos(&pontos, 2.0), [(2, 1.0)]);
    assert_eq!(maquina::pesos(&pontos, 9.0), [(0, 1.0)]);
    assert!(maquina::pesos(&[], 1.0).is_empty());
}

#[test]
fn a_mistura_escolhe_pelo_valor() {
    let mut animacao = animacao();
    animacao.misturas.insert(
        "andar".into(),
        Mistura {
            parametro: "velocidade".into(),
            pontos: vec![(0.0, "parado".into()), (2.0, "andando".into())],
        },
    );
    let modelo = modelo();
    let (mut t, mut avisos, vazio) = (Tocador::default(), Vec::new(), rhai::Map::new());
    t.comecar(animar("andar"), &animacao, &modelo, &mut avisos)
        .unwrap();
    for (velocidade, parado, andando) in [(0.0, 1.0, 0.0), (0.5, 0.75, 0.25), (5.0, 0.0, 1.0)] {
        t.decidir(
            &animacao,
            &modelo,
            &valores(velocidade, &vazio),
            &mut avisos,
        )
        .unwrap();
        let pose = t.pose(&animacao, &modelo);
        let peso = |i| pose.iter().filter(|p| p.0 == i).map(|p| p.2).sum::<f32>();
        assert!((peso(0) - parado).abs() < 1e-5, "{velocidade}: {pose:?}");
        assert!((peso(1) - andando).abs() < 1e-5, "{velocidade}: {pose:?}");
    }
}

#[test]
fn as_transicoes_seguem_as_condicoes_e_o_fim() {
    let mut animacao = animacao();
    let mut volta = transicao("atacando", "parado", Vec::new());
    volta.ao_terminar = true;
    animacao.transicoes = vec![
        transicao(
            "parado",
            "andando",
            vec![quando("velocidade", Operador::Maior, 0.1)],
        ),
        transicao(
            "andando",
            "parado",
            vec![quando("velocidade", Operador::Menor, 0.1)],
        ),
        transicao("", "atacando", vec![quando("furia", Operador::Igual, 1.0)]),
        volta,
        // Sem condição nenhuma, não troca.
        transicao("parado", "atacando", Vec::new()),
    ];
    let modelo = modelo();
    let (mut t, mut avisos) = (Tocador::default(), Vec::new());
    t.iniciar(&animacao, &modelo, &mut avisos);
    let mut variaveis = rhai::Map::new();
    let passo = |t: &mut Tocador, velocidade, variaveis: &rhai::Map, passos| {
        for _ in 0..passos {
            let mut avisos = Vec::new();
            t.avancar(PASSO, &animacao, &modelo, &mut avisos);
            t.decidir(
                &animacao,
                &modelo,
                &valores(velocidade, variaveis),
                &mut avisos,
            )
            .unwrap();
        }
        t.tocando(&modelo).0
    };
    assert_eq!(passo(&mut t, 0.0, &variaveis, 2), "parado");
    assert_eq!(passo(&mut t, 2.0, &variaveis, 1), "andando");
    assert_eq!(passo(&mut t, 0.0, &variaveis, 1), "parado");
    variaveis.insert("furia".into(), true.into());
    assert_eq!(passo(&mut t, 0.0, &variaveis, 1), "atacando");
    variaveis.clear();
    // "atacando" dura 45 quadros e não repete.
    assert_eq!(passo(&mut t, 0.0, &variaveis, 44), "atacando");
    assert_eq!(passo(&mut t, 0.0, &variaveis, 1), "parado");
}

#[test]
fn a_camada_toca_por_cima_e_some_quando_acaba() {
    let mut animacao = animacao();
    animacao.camadas = vec![CamadaDeOsso {
        nome: "tronco".into(),
        osso: "peito".into(),
        ..default()
    }];
    let modelo = modelo();
    let (mut t, mut avisos) = (Tocador::default(), Vec::new());
    t.iniciar(&animacao, &modelo, &mut avisos);
    t.comecar(animar("andando"), &animacao, &modelo, &mut avisos)
        .unwrap();
    let na_camada = Comando::Camada("tronco".into(), Box::new(animar("atacando")));
    t.comecar(na_camada, &animacao, &modelo, &mut avisos)
        .unwrap();
    let passar = |t: &mut Tocador, n| {
        for _ in 0..n {
            t.avancar(PASSO, &animacao, &modelo, &mut Vec::new());
        }
    };
    passar(&mut t, 20);
    let partes = t.partes(&animacao, &modelo);
    let de_cima: Vec<_> = partes.iter().filter(|p| p.camada == Some(0)).collect();
    assert_eq!(de_cima.len(), 1, "{partes:?}");
    assert_eq!(de_cima[0].indice, 2);
    // Peso enorme contra a base, que soma 1: nos ossos dela, só ela aparece.
    assert!(de_cima[0].peso > 100.0);
    // A base continua andando.
    assert_eq!(t.tocando(&modelo).0, "andando");
    passar(&mut t, 90);
    assert!(
        t.partes(&animacao, &modelo)
            .iter()
            .all(|p| p.camada.is_none())
    );
    let errada = Comando::Camada("pernas".into(), Box::new(animar("atacando")));
    assert!(t.comecar(errada, &animacao, &modelo, &mut avisos).is_err());
}

#[test]
fn os_quadros_chave_interpolam() {
    let chave = |tempo, x, escala| Chave {
        tempo,
        posicao: (x, 0.0, 0.0),
        escala: (escala, 1.0, 1.0),
        ..default()
    };
    // Fora de ordem de propósito.
    let propria = Propria {
        duracao: 1.0,
        chaves: vec![chave(1.0, 4.0, 3.0), chave(0.0, 0.0, 1.0)],
    };
    assert_eq!(propria.em(0.0).posicao.x, 0.0);
    assert_eq!(propria.em(0.25).posicao.x, 1.0);
    assert_eq!(propria.em(0.5).escala.x, 2.0);
    assert_eq!(propria.em(5.0).posicao.x, 4.0);
    assert_eq!(Propria::default().em(0.3), Valores::default());
}

#[test]
fn a_raiz_anda_mesmo_quando_a_animacao_da_a_volta() {
    let trilho = Trilho {
        osso: "quadril".into(),
        tempos: vec![0.0, 1.0],
        locais: vec![Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 1.5, 2.0)],
        base: Mat3::IDENTITY,
    };
    let anda = |de, ate, repete| trilho.deslocamento(de, ate, 1.0, repete);
    assert!((anda(0.25, 0.5, true).z - 0.5).abs() < 1e-5);
    assert!((anda(0.75, 1.25, true).z - 1.0).abs() < 1e-5);
    assert!((anda(0.75, 1.25, false).z - 0.5).abs() < 1e-5);
    // Só no chão: a altura fica na pose.
    assert_eq!(anda(0.0, 0.5, true).y, 0.0);
    let preso = trilho.parado(Vec3::new(0.0, 1.25, 1.0));
    assert_eq!(preso, Vec3::new(0.0, 1.25, 0.0));
}

#[test]
fn renomear_leva_junto_quem_usa() {
    let mut animacao = Animacao::com_primeira();
    animacao.transicoes = vec![transicao("animação", "parado", Vec::new())];
    animacao.misturas.insert(
        "m".into(),
        Mistura {
            parametro: "velocidade".into(),
            pontos: vec![(0.0, "animação".into())],
        },
    );
    animacao.renomear("animação", "pulo");
    assert!(animacao.proprias.contains_key("pulo"));
    assert_eq!(animacao.inicial.as_deref(), Some("pulo"));
    assert_eq!(animacao.transicoes[0].de, "pulo");
    assert_eq!(animacao.misturas["m"].pontos[0].1, "pulo");
}

#[test]
fn um_cubo_sem_modelo_anima_posicao_escala_e_cor() {
    let (mut world, entidade, raiz) = mundo(false);
    let mut animacao = Animacao::com_primeira();
    let propria = animacao.proprias.get_mut("animação").unwrap();
    propria.chaves = vec![
        Chave::default(),
        Chave {
            tempo: 1.0,
            posicao: (0.0, 2.0, 0.0),
            escala: (2.0, 2.0, 2.0),
            cor: Some((200, 0, 0)),
            ..default()
        },
    ];
    animacao.clipes.insert(
        "animação".into(),
        Clipe {
            repetir: false,
            ..default()
        },
    );
    world
        .entity_mut(entidade)
        .remove::<(UsaScripts, Logica)>()
        .insert((
            Tipo::Caixa {
                tamanho: (1.0, 1.0, 1.0),
                cor: (255, 255, 255),
            },
            animacao,
            Transform::from_xyz(1.0, 1.0, 1.0),
        ));
    quadros(&mut world, 90);
    let transform = *world.get::<Transform>(entidade).unwrap();
    assert!(
        transform
            .translation
            .abs_diff_eq(Vec3::new(1.0, 3.0, 1.0), 1e-4)
    );
    assert!(transform.scale.abs_diff_eq(Vec3::splat(2.0), 1e-4));
    let cor = &world.resource::<Mundo>().estados[&entidade].variaveis["cor"];
    assert_eq!(cor.to_string(), "[200, 0, 0]");
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn a_demonstracao_do_animador_abre_e_o_boneco_tem_raiz_que_anda() {
    let pasta = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/animador/assets");
    let texto = std::fs::read_to_string(pasta.join("cenas/principal.ron")).unwrap();
    let cena = cena::interpretar(&texto).unwrap();
    assert!(cena.objetos.iter().any(|o| o.no_osso.is_some()));
    let trilhos = raiz::ler(&pasta.join("modelos/boneco.glb")).unwrap();
    assert!(trilhos.iter().flatten().all(|t| t.osso == "raiz"));
    // Uma delas (a investida) anda 1,5 m para a frente; as outras, nada.
    let andam: Vec<f32> = trilhos
        .iter()
        .flatten()
        .map(|t| {
            t.deslocamento(0.0, 40.0 / 60.0, 40.0 / 60.0, false)
                .length()
        })
        .filter(|d| *d > 0.01)
        .collect();
    assert_eq!(andam.len(), 1, "{andam:?}");
    assert!((andam[0] - 1.5).abs() < 0.05, "{andam:?}");
}

#[test]
fn o_movimento_da_raiz_leva_o_objeto_na_direcao_em_que_ele_olha() {
    let (mut world, entidade, raiz) = mundo(false);
    let trilho = Trilho {
        osso: "raiz".into(),
        tempos: vec![0.0, 0.5],
        locais: vec![Vec3::ZERO, Vec3::new(0.0, 0.0, 1.5)],
        base: Mat3::IDENTITY,
    };
    let mut raizes = Raizes::default();
    raizes.0.insert(
        "modelos/boneco.glb".into(),
        Arc::new(vec![None, Some(trilho), None]),
    );
    world.insert_resource(raizes);
    let mut animacao = animacao();
    animacao.inicial = Some("andando".into());
    animacao.movimento_da_raiz = true;
    animacao.clipes.insert(
        "andando".into(),
        Clipe {
            repetir: false,
            ..default()
        },
    );
    world
        .entity_mut(entidade)
        .remove::<(UsaScripts, Logica)>()
        .insert((
            animacao,
            Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
        ));
    // "andando" dura meio segundo: anda 1,5 m e para.
    quadros(&mut world, 90);
    let posicao = world.get::<Transform>(entidade).unwrap().translation;
    assert!(
        posicao.abs_diff_eq(Vec3::new(1.5, 0.0, 0.0), 1e-3),
        "{posicao}"
    );
    std::fs::remove_dir_all(raiz).unwrap();
}
