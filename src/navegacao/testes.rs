//! A grade e o caminho, só com geometria.

use super::*;
use crate::{
    console::Console, fisica::Mundo, jogo::preparar_passo_de_teste, projeto::Projeto,
    scripts::Scripts,
};
use bevy::ecs::system::RunSystemOnce;

/// Caixas paradas: (centro, tamanho).
fn mapa(caixas: &[(Vec3, Vec3)]) -> Mapa {
    let mut tudo = Triangulos::default();
    for &(centro, tamanho) in caixas {
        let malha = Mesh::from(Cuboid::from_size(tamanho));
        juntar(
            &mut tudo,
            &malha,
            bevy::math::Affine3A::from_translation(centro),
        );
    }
    Mapa::novo(tudo, ConfigDaNavegacao::default())
}

fn chao() -> (Vec3, Vec3) {
    (Vec3::new(0.0, -0.1, 0.0), Vec3::new(20.0, 0.2, 20.0))
}

fn comprimento(de: Vec3, pontos: &[Vec3]) -> f32 {
    let mut anterior = de;
    pontos
        .iter()
        .map(|&p| {
            let trecho = anterior.distance(p);
            anterior = p;
            trecho
        })
        .sum()
}

#[test]
fn no_aberto_vai_direto() {
    let m = mapa(&[chao()]);
    let de = Vec3::new(-6.0, 0.9, -3.0);
    let ate = Vec3::new(5.0, 0.9, 4.0);
    let pontos = m.caminho(de, ate).unwrap();
    assert_eq!(pontos.len(), 1, "{pontos:?}");
    assert!(pontos[0].distance(ate) < 0.01, "{pontos:?}");
}

#[test]
fn contorna_a_parede_sem_encostar() {
    // Uma parede em x = 0 que só deixa passar em z > 5.
    let parede = (Vec3::new(0.0, 1.5, -2.5), Vec3::new(0.4, 3.0, 15.0));
    let m = mapa(&[chao(), parede]);
    let de = Vec3::new(-3.0, 0.9, 0.0);
    let ate = Vec3::new(3.0, 0.9, 0.0);
    let pontos = m.caminho(de, ate).unwrap();
    assert!(pontos.iter().any(|p| p.z > 5.2), "{pontos:?}");
    assert!(pontos.len() <= 4, "sem puxar a corda: {pontos:?}");
    // Nenhum trecho passa a menos de 0,3 m da parede.
    let mut anterior = de;
    for &p in &pontos {
        for i in 0..=50 {
            let q = anterior.lerp(p, i as f32 / 50.0);
            let fora = Vec2::new((q.x.abs() - 0.2).max(0.0), (q.z - 5.0).max(0.0));
            assert!(q.z > 5.0 || q.x.abs() > 0.5, "atravessou em {q}");
            assert!(q.z <= 5.0 || fora.length() > 0.25, "encostou em {q}");
        }
        anterior = p;
    }
    let total = comprimento(de, &pontos);
    assert!(total > 11.0 && total < 16.0, "{total}");
}

#[test]
fn sem_passagem_nao_ha_caminho() {
    // Um quadrado fechado em volta do destino.
    let lado = |x: f32, z: f32, lx: f32, lz: f32| (Vec3::new(x, 1.5, z), Vec3::new(lx, 3.0, lz));
    let m = mapa(&[
        chao(),
        lado(4.0, -2.0, 4.4, 0.4),
        lado(4.0, 2.0, 4.4, 0.4),
        lado(2.0, 0.0, 0.4, 4.4),
        lado(6.0, 0.0, 0.4, 4.4),
    ]);
    let fora = Vec3::new(-4.0, 0.9, 0.0);
    assert!(m.caminho(fora, Vec3::new(4.0, 0.9, 0.0)).is_none());
    // Dentro da parede também não.
    assert!(m.caminho(fora, Vec3::new(12.0, 0.9, 30.0)).is_none());
}

#[test]
fn passa_por_uma_porta_de_um_metro() {
    let m = mapa(&[
        chao(),
        (Vec3::new(0.0, 1.5, -5.5), Vec3::new(0.4, 3.0, 10.0)),
        (Vec3::new(0.0, 1.5, 5.5), Vec3::new(0.4, 3.0, 10.0)),
    ]);
    let pontos = m
        .caminho(Vec3::new(-3.0, 0.9, 3.0), Vec3::new(3.0, 0.9, 3.0))
        .unwrap();
    assert!(pontos.iter().any(|p| p.z.abs() < 0.5), "{pontos:?}");
}

#[test]
fn sobe_a_escada_ate_o_andar_de_cima() {
    let mut caixas = vec![chao()];
    // Degraus de 0,25 m e um patamar de 2 m.
    for i in 0..8 {
        let altura = 0.25 * (i + 1) as f32;
        caixas.push((
            Vec3::new(0.15 + 0.3 * i as f32, altura / 2.0, 0.0),
            Vec3::new(0.3, altura, 2.0),
        ));
    }
    caixas.push((Vec3::new(4.4, 1.0, 0.0), Vec3::new(4.0, 2.0, 2.0)));
    let m = mapa(&caixas);
    let de = Vec3::new(-4.0, 0.9, 0.0);
    let ate = Vec3::new(5.0, 2.9, 0.0);
    let pontos = m.caminho(de, ate).unwrap();
    assert!(pontos.last().unwrap().distance(ate) < 0.05, "{pontos:?}");
    // Do chão ao lado, o patamar (2 m) só se alcança pela escada: no máximo
    // pela lateral do primeiro degrau.
    let de_lado = m.caminho(Vec3::new(4.0, 0.9, 4.0), ate).unwrap();
    assert!(de_lado.iter().any(|p| p.x < 0.3), "{de_lado:?}");
}

#[test]
fn piso_debaixo_de_uma_ponte_continua_andavel() {
    let ponte = (Vec3::new(0.0, 2.6, 0.0), Vec3::new(4.0, 0.2, 4.0));
    let baixa = (Vec3::new(6.0, 1.2, 0.0), Vec3::new(2.0, 0.2, 4.0));
    let m = mapa(&[chao(), ponte, baixa]);
    let sob = m.caminho(Vec3::new(-6.0, 0.9, 0.0), Vec3::new(0.0, 0.9, 0.0));
    assert!(sob.is_some_and(|p| p.len() == 1));
    // Sob a baixa não cabe: para na beira.
    let fim = m.caminho(Vec3::new(-6.0, 0.9, 0.0), Vec3::new(6.0, 0.9, 0.0));
    assert!(fim.is_none() || fim.unwrap().last().unwrap().x < 5.0);
}

#[test]
fn so_o_cenario_parado_entra_na_area() {
    let mut fisica = Fisica {
        colisores: vec![Colisor::novo(Forma::Esfera { raio: 1.0 })],
        ..default()
    };
    assert!(e_cenario(&fisica, false));
    assert!(!e_cenario(&fisica, true));
    fisica.colisores[0].gatilho = true;
    assert!(!e_cenario(&fisica, false));
    fisica.colisores[0].gatilho = false;
    fisica.personagem = Some(default());
    assert!(!e_cenario(&fisica, false));
}

#[test]
fn o_caminho_responde_desde_o_primeiro_passo_do_play() {
    let raiz = std::env::temp_dir().join(format!("chronos-navegacao-{}", std::process::id()));
    std::fs::create_dir_all(raiz.join("scripts")).unwrap();
    std::fs::write(
        raiz.join("scripts/a.rhai"),
        "fn atualizar(obj, dt) { let c = caminho(obj.x, obj.y, obj.z, 4.0, 0.9, 0.0); \
         obj.x = if c == () { -1.0 } else { c.distancia }; obj }",
    )
    .unwrap();
    let mut world = World::new();
    preparar_passo_de_teste(&mut world);
    world.init_resource::<Jogo>();
    world.init_resource::<Scripts>();
    world.init_resource::<Console>();
    world.init_resource::<Mundo>();
    world.init_resource::<Assets<Mesh>>();
    world.init_resource::<MapaAtual>();
    world.insert_resource(Projeto { raiz: raiz.clone() });
    let chao = Fisica {
        colisores: vec![Colisor::novo(Forma::Caixa {
            tamanho: (20.0, 0.2, 20.0),
        })],
        ..default()
    };
    world.spawn((
        NaCena(0),
        Name::new("Chao"),
        Transform::from_xyz(0.0, -0.1, 0.0),
        Tipo::Vazio,
        chao,
    ));
    let agente = world
        .spawn((
            NaCena(1),
            Name::new("Agente"),
            Transform::from_xyz(0.0, 0.9, 0.0),
            UsaScripts(vec!["scripts/a.rhai".into()]),
        ))
        .id();
    world.resource_mut::<Jogo>().iniciar(Default::default());
    // No jogo, `preparar` vem antes do passo, que reinicia os scripts.
    world.run_system_once(preparar).unwrap();
    world.run_schedule(FixedUpdate);
    let console = &world.resource::<Console>().0;
    let x = world.get::<Transform>(agente).unwrap().translation.x;
    assert!((x - 4.0).abs() < 0.1, "{x} {console:?}");
    let _ = std::fs::remove_dir_all(raiz);
}

#[test]
fn obstaculo_fecha_a_passagem_reta_sem_refazer_a_grade() {
    let m = mapa(&[chao()]);
    let de = Vec3::new(-5.0, 0.9, 0.0);
    let ate = Vec3::new(5.0, 0.9, 0.0);
    m.definir_extras(Extras {
        obstaculos: vec![grade::Caixa {
            centro: Vec3::new(0.0, 1.0, 0.0),
            meia: Vec3::new(0.5, 1.0, 3.0),
            giro: Quat::IDENTITY,
        }],
        ..default()
    });
    let pontos = m.caminho(de, ate).unwrap();
    assert!(pontos.iter().any(|p| p.z.abs() > 3.2), "{pontos:?}");
    assert!(comprimento(de, &pontos) > 11.0);
    m.definir_extras(Extras::default());
    assert_eq!(m.caminho(de, ate).unwrap().len(), 1);
}

#[test]
fn area_cara_e_contornada_e_area_barata_atrai() {
    let m = mapa(&[chao()]);
    let de = Vec3::new(-5.0, 0.9, 0.0);
    let ate = Vec3::new(5.0, 0.9, 0.0);
    let area = |z: f32, meia_z: f32, custo: f32| {
        (
            grade::Caixa {
                centro: Vec3::new(0.0, 0.0, z),
                meia: Vec3::new(3.0, 0.5, meia_z),
                giro: Quat::IDENTITY,
            },
            custo,
        )
    };
    m.definir_extras(Extras {
        areas: vec![area(0.0, 2.0, 20.0)],
        ..default()
    });
    let pontos = m.caminho(de, ate).unwrap();
    assert!(pontos.iter().any(|p| p.z.abs() > 1.9), "{pontos:?}");
    // Uma estrada ao lado vale o desvio.
    m.definir_extras(Extras {
        areas: vec![area(2.0, 0.5, 0.2)],
        ..default()
    });
    let pontos = m.caminho(de, ate).unwrap();
    assert!(pontos.iter().any(|p| p.z > 1.4), "{pontos:?}");
}

#[test]
fn salto_liga_duas_plataformas_separadas() {
    let plataforma = |x: f32, y: f32| (Vec3::new(x, y, 0.0), Vec3::new(4.0, 0.2, 4.0));
    let m = mapa(&[plataforma(-4.0, -0.1), plataforma(4.0, 1.9)]);
    let de = Vec3::new(-4.0, 0.0, 0.0);
    let ate = Vec3::new(4.0, 2.0, 0.0);
    assert!(m.rota(de, ate, 0.4, 1.8).is_none());
    let salto = grade::Salto {
        de: Vec3::new(-2.6, 0.0, 0.0),
        ate: Vec3::new(2.6, 2.0, 0.0),
        ida_e_volta: false,
        altura: 1.0,
    };
    m.definir_extras(Extras {
        saltos: vec![salto],
        ..default()
    });
    let rota = m.rota(de, ate, 0.4, 1.8).unwrap();
    assert_eq!(
        rota.iter().filter(|t| t.salto.is_some()).count(),
        1,
        "{rota:?}"
    );
    assert!(m.rota(ate, de, 0.4, 1.8).is_none(), "só de ida");
}

#[test]
fn agente_largo_nao_passa_na_porta_do_estreito() {
    let m = mapa(&[
        chao(),
        (Vec3::new(0.0, 1.5, -5.5), Vec3::new(0.4, 3.0, 10.0)),
        (Vec3::new(0.0, 1.5, 5.5), Vec3::new(0.4, 3.0, 10.0)),
    ]);
    let de = Vec3::new(-3.0, 0.0, 0.0);
    let ate = Vec3::new(3.0, 0.0, 0.0);
    assert!(m.rota(de, ate, 0.3, 1.8).is_some());
    assert!(m.rota(de, ate, 1.2, 1.8).is_none());
}

mod andando {
    use std::time::Duration;

    use bevy::{prelude::*, time::TimeUpdateStrategy};

    use crate::{
        cena::{Instantaneo, NaCena, PedidoDeCena, Tipo},
        fisica::{Colisor, Fisica, FisicaPlugin, Forma},
        jogo::{Jogo, JogoPlugin},
        navegacao::{Agente, Destino, Nav, NavegacaoPlugin},
        projeto::Projeto,
    };

    fn app(pasta: &str) -> App {
        let raiz =
            std::env::temp_dir().join(format!("chronos-agente-{}-{pasta}", std::process::id()));
        std::fs::create_dir_all(raiz.join("scripts")).unwrap();
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            JogoPlugin,
            FisicaPlugin,
            NavegacaoPlugin,
        ))
        .init_resource::<ButtonInput<KeyCode>>()
        .add_message::<PedidoDeCena>()
        .insert_resource(Projeto { raiz })
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        app.finish();
        app.cleanup();
        let chao = Fisica {
            colisores: vec![Colisor::novo(Forma::Caixa {
                tamanho: (30.0, 0.2, 30.0),
            })],
            ..default()
        };
        let e = objeto(&mut app, "Chao", Vec3::new(0.0, -0.1, 0.0));
        app.world_mut().entity_mut(e).insert(chao);
        app
    }

    fn objeto(app: &mut App, nome: &str, posicao: Vec3) -> Entity {
        let ordem = app.world_mut().query::<&NaCena>().iter(app.world()).count();
        app.world_mut()
            .spawn((
                NaCena(ordem as u32),
                Name::new(nome.to_string()),
                Transform::from_translation(posicao),
                Tipo::Vazio,
            ))
            .id()
    }

    fn agente(app: &mut App, nome: &str, posicao: Vec3, agente: Agente) -> Entity {
        let e = objeto(app, nome, posicao);
        app.world_mut().entity_mut(e).insert(Nav {
            agente: Some(agente),
            ..default()
        });
        e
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

    fn onde(app: &App, e: Entity) -> Vec3 {
        app.world().get::<Transform>(e).unwrap().translation
    }

    #[test]
    fn segue_o_objeto_e_para_na_distancia_pedida() {
        let mut app = app("segue");
        objeto(&mut app, "Alvo", Vec3::new(6.0, 0.0, 0.0));
        let a = agente(
            &mut app,
            "A",
            Vec3::new(-6.0, 0.0, 0.0),
            Agente {
                destino: Destino::Objeto("Alvo".into()),
                parada: 1.0,
                ..default()
            },
        );
        jogar(&mut app, 60);
        let meio = onde(&app, a).x;
        assert!((meio + 2.5).abs() < 0.3, "3,5 m/s: {meio}");
        jogar(&mut app, 240);
        let fim = onde(&app, a);
        assert!((5.0 - fim.x).abs() < 0.15 && fim.y.abs() < 0.05, "{fim}");
    }

    #[test]
    fn patrulha_passa_pelos_pontos_e_avisa_quem_chega() {
        let mut app = app("patrulha");
        objeto(&mut app, "P1", Vec3::new(3.0, 0.0, 0.0));
        objeto(&mut app, "P2", Vec3::new(-3.0, 0.0, 0.0));
        let a = agente(
            &mut app,
            "A",
            Vec3::ZERO,
            Agente {
                destino: Destino::Patrulha,
                patrulha: vec!["P1".into(), "P2".into()],
                espera: 0.2,
                velocidade: 6.0,
                parada: 0.1,
                ..default()
            },
        );
        let raiz = app.world().resource::<Projeto>().raiz.clone();
        std::fs::write(
            raiz.join("scripts/conta.rhai"),
            "fn ao_iniciar(obj) { obj.chegadas = 0; obj }
             fn ao_chegar(obj) { obj.chegadas += 1; obj }",
        )
        .unwrap();
        app.world_mut()
            .entity_mut(a)
            .insert(crate::cena::UsaScripts(vec!["scripts/conta.rhai".into()]));
        let (mut maior, mut menor) = (0.0f32, 0.0f32);
        jogar(&mut app, 1);
        for _ in 0..240 {
            jogar(&mut app, 1);
            maior = maior.max(onde(&app, a).x);
            menor = menor.min(onde(&app, a).x);
        }
        assert!(maior > 2.8 && menor < -2.8, "{menor} {maior}");
        let mundo = app.world().resource::<crate::fisica::Mundo>();
        let chegadas = mundo.estados[&a].variaveis["chegadas"].as_int().unwrap();
        assert!(chegadas >= 2, "{chegadas}");
    }

    #[test]
    fn dois_de_frente_desviam_sem_se_atravessar() {
        let mut app = app("desvio");
        let ir = |x: f32| Agente {
            destino: Destino::Ponto((x, 0.0, 0.0)),
            parada: 0.2,
            ..default()
        };
        let a = agente(&mut app, "A", Vec3::new(-4.0, 0.0, 0.0), ir(4.0));
        let b = agente(&mut app, "B", Vec3::new(4.0, 0.0, 0.0), ir(-4.0));
        let mut perto = f32::MAX;
        jogar(&mut app, 1);
        for _ in 0..300 {
            jogar(&mut app, 1);
            perto = perto.min(onde(&app, a).distance(onde(&app, b)));
        }
        assert!(perto > 0.6, "se atravessaram: {perto}");
        assert!((onde(&app, a).x - 4.0).abs() < 0.3, "{}", onde(&app, a));
        assert!((onde(&app, b).x + 4.0).abs() < 0.3, "{}", onde(&app, b));
    }

    #[test]
    fn pula_pela_ligacao_e_o_componente_vai_no_arquivo() {
        let nav = Nav {
            agente: Some(Agente {
                destino: Destino::Objeto("X".into()),
                ..default()
            }),
            obstaculo: false,
            salto: Some(Default::default()),
            area: Some(3.0),
        };
        let texto = ron::to_string(&nav).unwrap();
        assert_eq!(ron::from_str::<Nav>(&texto).unwrap(), nav);
        assert_eq!(ron::to_string(&Nav::default()).unwrap(), "()");
    }
}
