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
