#[test]
fn um_prefab_pela_metade_ainda_cria_a_ultima_leitura_boa() {
    let pasta = std::env::temp_dir().join(format!("chronos-prefab-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let caminho = pasta.join("bala.ron");
    let mut bons = super::PrefabsBons::default();
    let bom = "(objetos: [(nome: \"Bala\", tipo: Vazio)])";
    std::fs::write(&caminho, bom).unwrap();
    assert_eq!(super::ler_prefab(&caminho, &mut bons).unwrap().len(), 1);
    std::fs::write(&caminho, &bom[..bom.len() / 2]).unwrap();
    assert_eq!(super::ler_prefab(&caminho, &mut bons).unwrap().len(), 1);
    std::fs::remove_file(&caminho).unwrap();
    assert!(super::ler_prefab(&caminho, &mut bons).is_err());
    std::fs::remove_dir_all(pasta).unwrap();
}

use super::*;

fn app_sem_janela(caminho: &Path) -> App {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_plugins(CenaPlugin);
    app.world_mut().resource_mut::<ArquivoDaCena>().caminho = caminho.into();
    app.update();
    app
}

fn pedir(app: &mut App, pedido: PedidoDeCena) {
    app.world_mut().write_message(pedido);
    app.update();
}

fn temporario(nome: &str) -> PathBuf {
    std::env::temp_dir().join(format!("chronos-{}-{nome}.ron", std::process::id()))
}

#[test]
fn edicao_salva_volta_ao_recarregar() {
    let caminho = temporario("ida-e-volta");
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
    std::fs::copy(&original, &caminho).unwrap();
    let mut app = app_sem_janela(&caminho);

    // Sem mexer em nada, salvar mantém o mesmo conteúdo.
    pedir(&mut app, PedidoDeCena::Salvar);
    assert_eq!(ler(&caminho).unwrap(), ler(&original).unwrap());

    let mut consulta = app.world_mut().query::<(&Name, &mut Transform)>();
    for (nome, mut transform) in consulta.iter_mut(app.world_mut()) {
        if nome.as_str() == "Jogador" {
            transform.translation.x = 3.5;
        }
    }
    pedir(&mut app, PedidoDeCena::Salvar);
    pedir(&mut app, PedidoDeCena::Carregar);
    pedir(&mut app, PedidoDeCena::Salvar);

    let salva = ler(&caminho).unwrap();
    assert_eq!(salva.objetos.len(), 5);
    assert_eq!(salva.objetos[1].posicao.0, 3.5);
    std::fs::remove_file(caminho).unwrap();
}

#[test]
fn mudar_o_tipo_atualiza_a_malha_e_e_salvo() {
    let caminho = temporario("tipo");
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
    std::fs::copy(original, &caminho).unwrap();
    let mut app = app_sem_janela(&caminho);
    app.update();

    let mut consulta = app
        .world_mut()
        .query::<(Entity, &mut Tipo, &Mesh3d, &Name)>();
    let (jogador, malha_antes) = {
        let (entidade, mut tipo, malha, _) = consulta
            .iter_mut(app.world_mut())
            .find(|item| item.3.as_str() == "Jogador")
            .unwrap();
        *tipo = Tipo::Caixa {
            tamanho: (1.0, 2.0, 3.0),
            cor: (1, 2, 3),
        };
        (entidade, malha.0.id())
    };
    app.update();
    assert_ne!(
        app.world().get::<Mesh3d>(jogador).unwrap().0.id(),
        malha_antes
    );

    pedir(&mut app, PedidoDeCena::Salvar);
    let salva = ler(&caminho).unwrap();
    assert_eq!(
        salva.objetos[1].tipo,
        Tipo::Caixa {
            tamanho: (1.0, 2.0, 3.0),
            cor: (1, 2, 3),
        }
    );
    std::fs::remove_file(caminho).unwrap();
}

#[test]
fn restaurar_traz_de_volta_o_que_foi_excluido() {
    use bevy::ecs::system::RunSystemOnce;

    let caminho = temporario("restaurar");
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
    std::fs::copy(original, &caminho).unwrap();
    let mut app = app_sem_janela(&caminho);
    let retrato = |app: &mut App| {
        app.world_mut()
            .run_system_once(|objetos: DadosDaCena| capturar(&objetos))
            .unwrap()
    };
    let antes = retrato(&mut app);

    let mut consulta = app.world_mut().query::<(Entity, &Name)>();
    let (jogador, _) = consulta
        .iter(app.world())
        .find(|(_, n)| n.as_str() == "Jogador")
        .unwrap();
    app.world_mut().despawn(jogador);
    assert_eq!(retrato(&mut app).0.len(), antes.0.len() - 1);

    pedir(&mut app, PedidoDeCena::Restaurar(antes.clone()));
    assert_eq!(retrato(&mut app), antes);
    std::fs::remove_file(caminho).unwrap();
}

#[test]
fn papel_antigo_vira_script_e_some_do_arquivo() {
    let caminho = temporario("papel");
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
    std::fs::copy(original, &caminho).unwrap();
    let mut app = app_sem_janela(&caminho);

    pedir(&mut app, PedidoDeCena::Salvar);
    let salva = ler(&caminho).unwrap();
    assert_eq!(salva.objetos[1].scripts, ["scripts/jogador.rhai"]);
    assert_eq!(salva.objetos[2].scripts, ["scripts/inimigo.rhai"]);
    assert!(!std::fs::read_to_string(&caminho).unwrap().contains("papel"));
    std::fs::remove_file(caminho).unwrap();
}

#[test]
fn arquivo_com_erro_nao_e_sobrescrito() {
    let caminho = temporario("com-erro");
    std::fs::write(&caminho, "(objetos: [").unwrap();
    let mut app = app_sem_janela(&caminho);

    pedir(&mut app, PedidoDeCena::Salvar);
    assert_eq!(std::fs::read_to_string(&caminho).unwrap(), "(objetos: [");
    std::fs::remove_file(caminho).unwrap();
}

#[test]
fn o_pai_e_salvo_leva_o_filho_e_o_desfazer_nao_move_duas_vezes() {
    use bevy::ecs::system::RunSystemOnce;

    let caminho = temporario("pai");
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
    std::fs::copy(original, &caminho).unwrap();
    let mut app = app_sem_janela(&caminho);
    let achar = |app: &mut App, nome: &str| {
        let mut consulta = app.world_mut().query::<(Entity, &Name, &NaCena)>();
        let item = consulta
            .iter(app.world())
            .find(|item| item.1.as_str() == nome)
            .unwrap();
        (item.0, item.2.0)
    };
    let posicao = |app: &App, e| app.world().get::<Transform>(e).unwrap().translation;
    let retrato = |app: &mut App| {
        app.world_mut()
            .run_system_once(|objetos: DadosDaCena| capturar(&objetos))
            .unwrap()
    };

    let (jogador, numero) = achar(&mut app, "Jogador");
    let (camera, _) = achar(&mut app, "Camera");
    app.world_mut().entity_mut(camera).insert(Pai::novo(numero));
    app.update();
    let antes = retrato(&mut app);
    let inicio = posicao(&app, camera);

    app.world_mut()
        .get_mut::<Transform>(jogador)
        .unwrap()
        .translation
        .x += 2.0;
    app.update();
    assert_eq!(posicao(&app, camera), inicio + Vec3::X * 2.0);

    pedir(&mut app, PedidoDeCena::Salvar);
    assert_eq!(ler(&caminho).unwrap().objetos[4].pai, Some(1));

    pedir(&mut app, PedidoDeCena::Restaurar(antes.clone()));
    app.update();
    assert_eq!(retrato(&mut app), antes);
    std::fs::remove_file(caminho).unwrap();
}

#[test]
fn pai_em_ciclo_e_recusado() {
    let caminho = temporario("ciclo");
    let objeto = |pai| format!("(nome: \"a\", pai: Some({pai}), tipo: Camera)");
    std::fs::write(&caminho, format!("(objetos: [{}])", objeto(0))).unwrap();
    assert!(ler(&caminho).unwrap_err().contains("pai"));
    std::fs::remove_file(caminho).unwrap();
}

#[test]
fn salvar_como_troca_o_arquivo_e_grava_os_tipos_novos() {
    let caminho = temporario("antes-de-salvar-como");
    let outro = temporario("salvar-como");
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
    std::fs::copy(original, &caminho).unwrap();
    let mut app = app_sem_janela(&caminho);
    app.world_mut().spawn((
        NaCena(9),
        Name::new("Foco"),
        Transform::default(),
        Audio {
            arquivo: "audios/passo.ogg".into(),
            ..default()
        },
        Tipo::Holofote {
            lumens: 100.0,
            alcance: 5.0,
            angulo: 30.0,
            angulo_interno: None,
            cor: (255, 255, 255),
            raio: 0.0,
            ligada: true,
        },
        DoPrefab {
            arquivo: "prefabs/foco.ron".into(),
            parte: 0,
            no_pai: None,
        },
    ));

    pedir(&mut app, PedidoDeCena::SalvarComo(outro.clone()));
    assert_eq!(app.world().resource::<ArquivoDaCena>().caminho, outro);
    let salva = ler(&outro).unwrap();
    assert_eq!(salva.objetos.len(), 6);
    assert_eq!(
        salva.objetos[5].audio.as_ref().unwrap().arquivo,
        "audios/passo.ogg"
    );
    assert_eq!(
        salva.objetos[5].prefab.as_ref().unwrap().arquivo,
        "prefabs/foco.ron"
    );
    assert_eq!(ler(&caminho).unwrap().objetos.len(), 5);
    std::fs::remove_file(caminho).unwrap();
    std::fs::remove_file(outro).unwrap();
}

#[test]
fn modelo_usa_material_e_shader_do_projeto_recarrega_e_restaura_original() {
    use crate::visual::shader::{ComShader, Shaders};

    let raiz = std::env::temp_dir().join(format!("chronos-mat-modelo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    std::fs::create_dir_all(raiz.join("cenas")).unwrap();
    std::fs::create_dir_all(raiz.join("materiais")).unwrap();
    std::fs::create_dir_all(raiz.join("shaders")).unwrap();
    let cena_path = raiz.join("cenas/principal.ron");
    std::fs::write(&cena_path, "(objetos: [(nome: \"Camera\", tipo: Camera)])").unwrap();
    let mat_path = raiz.join("materiais/heroi.ron");
    std::fs::write(
        &mat_path,
        "(cor: (255, 0, 0), metalico: 0.2, rugosidade: 0.4)",
    )
    .unwrap();
    let shader_path = raiz.join("shaders/brilho.wgsl");
    std::fs::write(&shader_path, crate::projeto::SHADER_NOVO).unwrap();

    let mut app = App::new();
    app.insert_resource(Projeto { raiz: raiz.clone() })
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<bevy::shader::Shader>>()
        .init_resource::<Assets<ComShader>>()
        .init_resource::<crate::visual::Texturas>()
        .init_resource::<Shaders>()
        .add_plugins(CenaPlugin);
    app.world_mut().resource_mut::<ArquivoDaCena>().caminho = cena_path;
    app.update();

    let mat_original = app
        .world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial::from_color(Color::srgb_u8(10, 20, 30)));
    let malha = app
        .world_mut()
        .resource_mut::<Assets<Mesh>>()
        .add(Cuboid::default());
    let mat_filho_cena = app
        .world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial::from_color(Color::srgb_u8(0, 255, 0)));

    // Simula a hierarquia de um glTF (raiz -> nó intermediário -> malha filha)
    // e também um objeto da cena (com NaCena) para garantir que ele não seja alterado.
    let modelo = app
        .world_mut()
        .spawn((
            NaCena(10),
            Name::new("Heroi"),
            Transform::default(),
            Tipo::Modelo {
                arquivo: "modelos/heroi.glb".into(),
            },
        ))
        .id();
    let no_interno = app.world_mut().spawn(Transform::default()).id();
    let parte_gltf = app
        .world_mut()
        .spawn((
            Transform::default(),
            Mesh3d(malha.clone()),
            MeshMaterial3d(mat_original.clone()),
        ))
        .id();
    let objeto_filho_cena = app
        .world_mut()
        .spawn((
            NaCena(11),
            Name::new("Espada"),
            Transform::default(),
            Mesh3d(malha),
            MeshMaterial3d(mat_filho_cena.clone()),
        ))
        .id();
    app.world_mut()
        .entity_mut(modelo)
        .add_children(&[no_interno, objeto_filho_cena]);
    app.world_mut()
        .entity_mut(no_interno)
        .add_children(&[parte_gltf]);

    // 1. Sem UsaMaterial: mantém o material original do glTF.
    app.update();
    assert_eq!(
        app.world()
            .get::<MeshMaterial3d<StandardMaterial>>(parte_gltf)
            .unwrap()
            .0,
        mat_original
    );

    // 2. Com UsaMaterial PBR: sobrescreve a malha filha do glTF, mas não invade objeto NaCena.
    app.world_mut()
        .entity_mut(modelo)
        .insert(UsaMaterial("materiais/heroi.ron".into()));
    app.update();
    let aplicado = app
        .world()
        .get::<MeshMaterial3d<StandardMaterial>>(parte_gltf)
        .unwrap()
        .0
        .clone();
    assert_ne!(aplicado, mat_original);
    let cor = app
        .world()
        .resource::<Assets<StandardMaterial>>()
        .get(&aplicado)
        .unwrap()
        .base_color
        .to_srgba();
    assert!((cor.red - 1.0).abs() < 1e-3 && cor.blue < 1e-3);
    assert_eq!(
        app.world()
            .get::<MeshMaterial3d<StandardMaterial>>(objeto_filho_cena)
            .unwrap()
            .0,
        mat_filho_cena
    );

    // 3. Hot-reload do material (altera cor e incrementa VersaoDosMateriais).
    std::fs::write(
        &mat_path,
        "(cor: (0, 0, 255), metalico: 0.2, rugosidade: 0.4)",
    )
    .unwrap();
    app.world_mut().resource_mut::<VersaoDosMateriais>().0 += 1;
    app.update();
    let recarregado = app
        .world()
        .get::<MeshMaterial3d<StandardMaterial>>(parte_gltf)
        .unwrap()
        .0
        .clone();
    let cor_nova = app
        .world()
        .resource::<Assets<StandardMaterial>>()
        .get(&recarregado)
        .unwrap()
        .base_color
        .to_srgba();
    assert!(cor_nova.red < 1e-3 && (cor_nova.blue - 1.0).abs() < 1e-3);

    // 4. Material com shader .wgsl: troca para MeshMaterial3d<ComShader>.
    std::fs::write(
        &mat_path,
        "(cor: (255, 255, 255), metalico: 0.0, rugosidade: 0.5, shader: \"shaders/brilho.wgsl\")",
    )
    .unwrap();
    app.world_mut().resource_mut::<VersaoDosMateriais>().0 += 1;
    app.update();
    assert!(
        app.world()
            .get::<MeshMaterial3d<ComShader>>(parte_gltf)
            .is_some()
    );
    assert!(
        app.world()
            .get::<MeshMaterial3d<StandardMaterial>>(parte_gltf)
            .is_none()
    );

    // 5. Removendo UsaMaterial: restaura exatamente o material original do glTF.
    app.world_mut().entity_mut(modelo).remove::<UsaMaterial>();
    app.update();
    assert!(
        app.world()
            .get::<MeshMaterial3d<ComShader>>(parte_gltf)
            .is_none()
    );
    assert_eq!(
        app.world()
            .get::<MeshMaterial3d<StandardMaterial>>(parte_gltf)
            .unwrap()
            .0,
        mat_original
    );

    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn luzes_coloridas_retrocompativeis_e_dinamicas_no_play() {
    // 1. Formato antigo sem cor/ligada/raio continua abrindo como branco/ligada.
    let antiga = "(objetos: [
        (nome: \"Camera\", tipo: Camera),
        (nome: \"Sol\", tipo: Sol(lux: 10000.0)),
        (nome: \"Tocha\", tipo: LuzPontual(lumens: 500.0, alcance: 8.0)),
        (nome: \"Foco\", tipo: Holofote(lumens: 800.0, alcance: 12.0, angulo: 30.0)),
    ])";
    let cena = interpretar(antiga).unwrap();
    assert!(matches!(
        cena.objetos[1].tipo,
        Tipo::Sol {
            cor: (255, 255, 255),
            ligada: true,
            ..
        }
    ));
    assert!(matches!(
        cena.objetos[2].tipo,
        Tipo::LuzPontual {
            cor: (255, 255, 255),
            raio: 0.0,
            ligada: true,
            ..
        }
    ));

    // 2. Atualização in-place durante o Play via variáveis do script (sem recriar componente).
    let caminho = temporario("luzes-dinamicas");
    std::fs::write(&caminho, antiga).unwrap();
    let mut app = app_sem_janela(&caminho);
    app.init_resource::<crate::jogo::Jogo>()
        .init_resource::<crate::fisica::Mundo>();
    app.update();
    app.update();

    let tocha = app
        .world_mut()
        .query_filtered::<(Entity, &Name), With<NaCena>>()
        .iter(app.world())
        .find(|(_, n)| n.as_str() == "Tocha")
        .unwrap()
        .0;

    app.world_mut().resource_mut::<crate::jogo::Jogo>().modo = crate::jogo::Modo::Jogando;
    let mut vars = rhai::Map::new();
    vars.insert(
        "cor_luz".into(),
        rhai::Array::from([255i64.into(), 132i64.into(), 45i64.into()]).into(),
    );
    vars.insert("intensidade_luz".into(), 850.0_f64.into());
    vars.insert("alcance_luz".into(), 5.0_f64.into());
    vars.insert("sombra_luz".into(), false.into());
    app.world_mut()
        .resource_mut::<crate::fisica::Mundo>()
        .estados
        .entry(tocha)
        .or_default()
        .variaveis = vars;
    app.update();

    let luz = app.world().get::<PointLight>(tocha).unwrap();
    assert_eq!(luz.intensity, 850.0);
    assert_eq!(luz.range, 5.0);
    assert!(!luz.shadow_maps_enabled);
    let srgb = luz.color.to_srgba();
    assert!((srgb.red - 1.0).abs() < 0.02);
    assert!((srgb.green - 132.0 / 255.0).abs() < 0.02);
    assert!((srgb.blue - 45.0 / 255.0).abs() < 0.02);

    // Ao sair do Play, volta aos valores da cena.
    app.world_mut().resource_mut::<crate::jogo::Jogo>().modo = crate::jogo::Modo::Editando;
    app.update();
    let luz = app.world().get::<PointLight>(tocha).unwrap();
    assert_eq!(luz.intensity, 500.0);
    assert_eq!(luz.range, 8.0);
    assert!(luz.shadow_maps_enabled);

    std::fs::remove_file(caminho).unwrap();
}

/// Carrega cada cena, e a restaura como o Parar faz: nada disso é uma edição.
#[test]
fn nenhuma_cena_do_repositorio_abre_como_modificada() {
    use bevy::ecs::system::RunSystemOnce;

    let raiz = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut pastas = vec![raiz.join("assets/cenas")];
    for grupo in ["testes", "projetos"] {
        for entrada in std::fs::read_dir(raiz.join(grupo)).unwrap().flatten() {
            pastas.push(entrada.path().join("assets/cenas"));
            pastas.push(entrada.path().join("cenas"));
        }
    }
    if let Some(extra) = std::env::var_os("CHRONOS_CENAS_A_CONFERIR") {
        pastas.push(extra.into());
    }
    let mut conferidas = 0;
    for caminho in pastas
        .iter()
        .filter_map(|p| std::fs::read_dir(p).ok())
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|c| c.extension().is_some_and(|e| e == "ron"))
    {
        let Ok(salva) = ler(&caminho) else { continue };
        let mut app = app_sem_janela(&caminho);
        let retrato = |app: &mut App| {
            app.world_mut()
                .run_system_once(|objetos: DadosDaCena| capturar(&objetos))
                .unwrap()
        };
        let aberta = retrato(&mut app);
        assert!(!aberta.difere_de(Some(&salva)), "{}", caminho.display());
        pedir(&mut app, PedidoDeCena::Restaurar(aberta.clone()));
        let restaurada = retrato(&mut app);
        assert!(!restaurada.difere_de(Some(&salva)), "{}", caminho.display());
        assert!(restaurada.equivale(&aberta), "{}", caminho.display());
        conferidas += 1;
    }
    println!("{conferidas} cenas conferidas");
    assert!(conferidas > 10);
}

#[test]
fn cenas_antigas_herdam_a_fonte_e_a_escolhida_vai_e_volta() {
    let antiga = r#"(objetos: [
        (nome: "C", tipo: Camera),
        (nome: "T", tipo: Texto(texto: "Oi", tamanho: 20.0, cor: (1, 2, 3))),
        (nome: "B", tipo: Botao(texto: "Ir", tamanho: (10.0, 10.0))),
    ])"#;
    let mut cena = super::formato::interpretar(antiga).unwrap();
    let texto = super::formato::texto(&cena).unwrap();
    assert!(!texto.contains("tipografia"), "{texto}");

    let Tipo::Texto { tipografia, .. } = &mut cena.objetos[1].tipo else {
        panic!("é um texto");
    };
    assert!(tipografia.is_empty());
    *tipografia = "fontes/x.otf".into();
    let texto = super::formato::texto(&cena).unwrap();
    assert!(texto.contains("tipografia: \"fontes/x.otf\""), "{texto}");
    assert_eq!(super::formato::interpretar(&texto).unwrap(), cena);
}
