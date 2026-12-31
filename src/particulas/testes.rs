//! Emissão e relógio sem janela, um passo de 1/60 s por vez.

use super::*;
use crate::{
    cena::UsaScripts, console::Console, jogo::preparar_passo_de_teste, projeto::Projeto,
    scripts::Scripts,
};

fn mundo(nome: &str) -> (World, std::path::PathBuf) {
    let raiz =
        std::env::temp_dir().join(format!("chronos-particulas-{}-{nome}", std::process::id()));
    std::fs::create_dir_all(raiz.join("scripts")).unwrap();
    let mut world = World::new();
    preparar_passo_de_teste(&mut world);
    world.init_resource::<Jogo>();
    world.init_resource::<Scripts>();
    world.init_resource::<Console>();
    world.init_resource::<Mundo>();
    world.init_resource::<Emissores>();
    world.insert_resource(Projeto { raiz: raiz.clone() });
    world
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
    world.schedule_scope(FixedUpdate, |_, passo| {
        passo.add_systems(avancar.after(despachar));
    });
    world.resource_mut::<Jogo>().iniciar(Default::default());
    (world, raiz)
}

fn emissor(world: &mut World, particulas: Particulas) -> Entity {
    world
        .spawn((NaCena(0), Name::new("E"), Transform::default(), particulas))
        .id()
}

fn script(world: &mut World, raiz: &std::path::Path, alvo: Entity, codigo: &str) {
    std::fs::write(raiz.join("scripts/a.rhai"), codigo).unwrap();
    world
        .entity_mut(alvo)
        .insert(UsaScripts(vec!["scripts/a.rhai".into()]));
}

fn passos(world: &mut World, n: u32) {
    for _ in 0..n {
        world.run_schedule(FixedUpdate);
    }
    let erros: Vec<_> = world
        .resource::<Console>()
        .0
        .iter()
        .filter(|l| l.contains("Erro"))
        .collect();
    assert!(erros.is_empty(), "{erros:?}");
}

fn vivas(world: &World, e: Entity) -> Vec<Particula> {
    world
        .resource::<Emissores>()
        .0
        .get(&e)
        .map_or_else(Vec::new, |e| e.particulas.clone())
}

/// Paradas na origem e de vida longa, para contar.
fn contaveis() -> Particulas {
    Particulas {
        emitindo: false,
        por_segundo: 60.0,
        vida: (10.0, 10.0),
        velocidade: (1.0, 1.0),
        direcao: (1.0, 0.0, 0.0),
        abertura: 0.0,
        ..default()
    }
}

#[test]
fn seguem_a_escala_do_tempo_a_pausa_e_o_quadro() {
    let (mut world, raiz) = mundo("tempo");
    let lenta = emissor(
        &mut world,
        Particulas {
            emitindo: true,
            ..contaveis()
        },
    );
    let real = emissor(
        &mut world,
        Particulas {
            emitindo: true,
            tempo_real: true,
            ..contaveis()
        },
    );
    passos(&mut world, 60);
    assert_eq!(vivas(&world, lenta).len(), 60);

    world.resource_mut::<Jogo>().escala_do_tempo = 0.5;
    passos(&mut world, 60);
    // Meio segundo de mundo, um segundo real.
    assert!((89..=90).contains(&vivas(&world, lenta).len()));
    assert_eq!(vivas(&world, real).len(), 120);

    world.resource_mut::<Jogo>().alternar_pausa();
    let antes = vivas(&world, real)[0].idade;
    passos(&mut world, 30);
    assert_eq!(vivas(&world, real)[0].idade, antes);
    world.resource_mut::<Jogo>().avancar(1);
    passos(&mut world, 5);
    assert!((vivas(&world, real)[0].idade - antes - 1.0 / 60.0).abs() < 1e-4);
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn o_script_liga_a_emissao_e_pede_rajadas() {
    let (mut world, raiz) = mundo("script");
    let e = emissor(&mut world, contaveis());
    script(
        &mut world,
        &raiz,
        e,
        "fn atualizar(obj, dt) {
            obj.n = if \"n\" in obj { obj.n + 1 } else { 1 };
            if obj.n == 1 { rajada(); rajada(5); }
            if obj.n == 3 { obj.emitindo = true; }
            if obj.n == 6 { obj.emitindo = false; }
            obj
        }",
    );
    passos(&mut world, 1);
    assert_eq!(vivas(&world, e).len(), 25);
    passos(&mut world, 9);
    // Três passos ligado: uma por passo.
    assert_eq!(vivas(&world, e).len(), 28);
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn o_tracante_voa_ate_o_ponto_e_some() {
    let (mut world, raiz) = mundo("tracante");
    let e = emissor(
        &mut world,
        Particulas {
            velocidade: (30.0, 30.0),
            rajada: 1,
            ..contaveis()
        },
    );
    script(
        &mut world,
        &raiz,
        e,
        "fn ao_iniciar(obj) { rajada_ate(0, 3, -4); obj }",
    );
    passos(&mut world, 1);
    let tiro = vivas(&world, e);
    assert_eq!(tiro.len(), 1);
    assert!(tiro[0].velocidade.distance(Vec3::new(0.0, 18.0, -24.0)) < 1e-3);
    // 5 m a 30 m/s: 10 passos.
    passos(&mut world, 9);
    assert!(
        vivas(&world, e)[0]
            .posicao
            .distance(Vec3::new(0.0, 2.7, -3.6))
            < 0.01
    );
    passos(&mut world, 2);
    assert!(vivas(&world, e).is_empty());
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn a_faisca_nasce_solta_e_destroi_o_objeto() {
    let (mut world, raiz) = mundo("faisca");
    let [(_, faisca), ..] = Particulas::modelos();
    let quantas = faisca.rajada as usize;
    let e = emissor(&mut world, faisca);
    passos(&mut world, 1);
    assert_eq!(vivas(&world, e).len(), quantas);
    passos(&mut world, 30);
    assert!(world.get_entity(e).is_err());
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn o_maximo_limita_e_os_modelos_vao_e_voltam_no_arquivo() {
    let (mut world, raiz) = mundo("maximo");
    let e = emissor(
        &mut world,
        Particulas {
            emitindo: true,
            por_segundo: 6000.0,
            maximo: 30,
            ..contaveis()
        },
    );
    passos(&mut world, 5);
    assert_eq!(vivas(&world, e).len(), 30);
    for (nome, modelo) in Particulas::modelos() {
        let texto = ron::to_string(&modelo).unwrap();
        assert_eq!(
            ron::from_str::<Particulas>(&texto).unwrap(),
            modelo,
            "{nome}"
        );
    }
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn ficam_no_mundo_ou_acompanham_o_objeto() {
    for no_mundo in [true, false] {
        let (mut world, raiz) = mundo(&format!("mundo{no_mundo}"));
        let e = emissor(
            &mut world,
            Particulas {
                velocidade: (0.0, 0.0),
                rajada: 1,
                ao_iniciar: true,
                no_mundo,
                ..contaveis()
            },
        );
        passos(&mut world, 1);
        world.get_mut::<Transform>(e).unwrap().translation.x = 5.0;
        passos(&mut world, 1);
        let p = vivas(&world, e)[0].clone();
        // Relativa, a posição continua zero: quem anda é o emissor.
        assert_eq!(p.posicao, Vec3::ZERO, "{no_mundo}");
        std::fs::remove_dir_all(raiz).unwrap();
    }
}

#[test]
fn as_curvas_e_a_folha_de_quadros() {
    let p = Particulas {
        tamanho: (1.0, 0.0),
        curva_de_tamanho: vec![(1.0, 0.0), (0.0, 0.0), (0.5, 2.0)],
        curva_de_cor: vec![(0.0, (255, 0, 0, 255)), (0.5, (0, 0, 255, 0))],
        folha: (4, 2),
        ..default()
    };
    assert_eq!(p.tamanho_em(0.25), 1.0);
    assert_eq!(p.tamanho_em(0.75), 1.0);
    assert!(
        p.cor_em(0.0)
            .abs_diff_eq(Vec4::new(1.0, 0.0, 0.0, 1.0), 1e-4)
    );
    assert!(
        p.cor_em(0.9)
            .abs_diff_eq(Vec4::new(0.0, 0.0, 1.0, 0.0), 1e-4)
    );
    // Pela vida: o sexto quadro fica na segunda linha, segunda coluna.
    let (canto, passo) = p.quadro_em(0.0, 5.5 / 8.0);
    assert_eq!((canto, passo), (Vec2::new(0.25, 0.5), Vec2::new(0.25, 0.5)));
    let com_ritmo = Particulas {
        quadros_por_segundo: 10.0,
        ..p
    };
    assert_eq!(com_ritmo.quadro_em(0.95, 0.0).0, Vec2::new(0.25, 0.0));
    // Sem curvas, valem o começo e o fim.
    assert_eq!(Particulas::default().tamanho_em(0.0), 0.1);
}

#[test]
fn cada_forma_de_emissao_nasce_no_lugar_dela() {
    let nascer = |emissao, raio| {
        let p = Particulas {
            emissao,
            raio,
            abertura: 0.0,
            ..default()
        };
        let mut emissor = Emissor::default();
        (0..200)
            .map(|_| emissor.nascer(&p, &Transform::default(), Vec3::Y))
            .collect::<Vec<_>>()
    };
    for (lugar, _) in nascer(FormaDeEmissao::Anel, 2.0) {
        assert!((lugar.length() - 2.0).abs() < 1e-4 && lugar.y.abs() < 1e-4);
    }
    for (lugar, direcao) in nascer(FormaDeEmissao::Cone, 2.0) {
        assert!(lugar.length() <= 2.0001 && direcao.abs_diff_eq(Vec3::Y, 1e-4));
    }
    let caixa = FormaDeEmissao::Caixa {
        tamanho: (2.0, 4.0, 6.0),
    };
    let lugares = nascer(caixa, 0.0);
    assert!(
        lugares
            .iter()
            .all(|(l, _)| l.abs().cmple(Vec3::new(1.0, 2.0, 3.0)).all())
    );
    assert!(lugares.iter().any(|(l, _)| l.z.abs() > 2.0));
    // Na malha: só em cima do triângulo, saindo pela face dele.
    let superficie = Superficie::de(&crate::fisica::Triangulos {
        vertices: vec![Vec3::ZERO, Vec3::Z, Vec3::X],
        indices: vec![[0, 1, 2]],
    });
    let p = Particulas {
        emissao: FormaDeEmissao::Malha,
        abertura: 0.0,
        ..default()
    };
    let mut emissor = Emissor {
        superficie: Some(Arc::new(superficie)),
        ..default()
    };
    for _ in 0..100 {
        let (lugar, direcao) = emissor.nascer(&p, &Transform::default(), Vec3::X);
        assert!(lugar.y == 0.0 && lugar.x >= 0.0 && lugar.z >= 0.0 && lugar.x + lugar.z <= 1.0001);
        assert!(direcao.abs_diff_eq(Vec3::Y, 1e-4), "{direcao}");
    }
}

#[test]
fn a_particula_bate_quica_e_deixa_rastro() {
    let p = Particulas {
        direcao: (0.0, -1.0, 0.0),
        abertura: 0.0,
        velocidade: (6.0, 6.0),
        vida: (5.0, 5.0),
        colisao: Some(Colisao {
            quique: 0.5,
            desgaste: 0.0,
        }),
        rastro: 0.1,
        ..default()
    };
    // Um chão em y = -1.
    let chao = |de: Vec3, ate: Vec3| {
        (de.y > -1.0 && ate.y <= -1.0).then(|| (Vec3::new(de.x, -1.0, de.z), Vec3::Y))
    };
    let mut emissor = Emissor::default();
    let onde = Transform::default();
    emissor.soltar(&p, &onde, 1, None);
    for _ in 0..20 {
        emissor.avancar(&p, &onde, false, 0.0, Vec3::ZERO, 1.0 / 60.0, &chao);
    }
    let particula = &emissor.particulas[0];
    assert!((particula.velocidade.y - 3.0).abs() < 1e-4, "{particula:?}");
    assert!(particula.posicao.y > -1.0);
    // Só os últimos 0,1 s do caminho.
    assert!((6..=8).contains(&particula.trilha.len()), "{particula:?}");
    // Gastando tudo na batida, some nela.
    let fragil = Particulas {
        colisao: Some(Colisao {
            quique: 0.5,
            desgaste: 1.0,
        }),
        ..p
    };
    let mut emissor = Emissor::default();
    emissor.soltar(&fragil, &onde, 1, None);
    for _ in 0..20 {
        emissor.avancar(&fragil, &onde, false, 0.0, Vec3::ZERO, 1.0 / 60.0, &chao);
    }
    assert!(emissor.particulas.is_empty());
}

#[test]
fn um_objeto_tem_varios_emissores() {
    let (mut world, raiz) = mundo("varios");
    let parado = Particulas {
        por_segundo: 0.0,
        vida: (10.0, 10.0),
        rajada: 3,
        ..default()
    };
    let p = Particulas {
        nome: "fogo".into(),
        outros: vec![Particulas {
            nome: "fumaca".into(),
            rajada: 5,
            ..parado.clone()
        }],
        ..parado
    };
    let e = emissor(&mut world, p);
    script(
        &mut world,
        &raiz,
        e,
        "fn ao_iniciar(obj) { rajada_de(\"fumaca\"); obj }\n\
         fn atualizar(obj, dt) { if obj.n == () { obj.n = 1; } obj }",
    );
    passos(&mut world, 2);
    let contar = |world: &World| {
        let emissor = &world.resource::<Emissores>().0[&e];
        (emissor.particulas.len(), emissor.outros[0].particulas.len())
    };
    assert_eq!(contar(&world), (0, 5));
    // Sem nome, a rajada é de todos.
    world.resource_mut::<Emissores>().pedir(
        e,
        Rajada {
            quantas: None,
            ate: None,
            emissor: None,
        },
    );
    passos(&mut world, 1);
    assert_eq!(contar(&world), (3, 10));
    std::fs::remove_dir_all(raiz).unwrap();
}

#[test]
fn o_formato_antigo_continua_igual_e_o_novo_volta_como_foi() {
    let antigo = ron::to_string(&Particulas::default()).unwrap();
    for campo in [
        "emissao", "textura", "folha", "curva", "rastro", "colisao", "outros",
    ] {
        assert!(!antigo.contains(campo), "{campo}: {antigo}");
    }
    let novo = Particulas {
        emissao: FormaDeEmissao::Caixa {
            tamanho: (1.0, 2.0, 3.0),
        },
        textura: Some("imagens/a.png".into()),
        folha: (2, 2),
        curva_de_tamanho: vec![(0.0, 1.0)],
        rastro: 0.2,
        colisao: Some(Colisao::default()),
        outros: vec![Particulas::default()],
        ..default()
    };
    let texto = ron::to_string(&novo).unwrap();
    assert_eq!(ron::from_str::<Particulas>(&texto).unwrap(), novo);
}
