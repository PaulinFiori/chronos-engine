use super::entrada::*;
use super::*;

fn executar(codigo: &str, quadros: u32) -> (Transform, Vec<String>) {
    let pasta = std::env::temp_dir();
    let nome = format!(
        "chronos-script-{}-{}.rhai",
        std::process::id(),
        codigo.len()
    );
    std::fs::write(pasta.join(&nome), codigo).unwrap();
    let mut scripts = Scripts::default();
    let mut transform = Transform::default();
    let entrada = Entrada::nova(1.0 / 60.0, 1.0, None, &[]);
    let erros = (0..quadros)
        .filter_map(|_| {
            scripts
                .executar(
                    &pasta,
                    &nome,
                    &mut transform,
                    &mut DoObjeto::default(),
                    1.0 / 60.0,
                    &entrada,
                )
                .err()
        })
        .collect();
    std::fs::remove_file(pasta.join(nome)).unwrap();
    (transform, erros)
}

#[test]
fn o_script_de_exemplo_gira_90_graus_por_segundo() {
    let (transform, erros) = executar(include_str!("../../assets/scripts/girar.rhai"), 60);
    assert!(erros.is_empty(), "{erros:?}");
    let esperado = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    assert!(transform.rotation.angle_between(esperado) < 0.01);
}

/// Roda um script de exemplo por `quadros`, com o mundo na `escala` de tempo.
fn exemplo(
    arquivo: &str,
    inicio: Vec3,
    quadros: u32,
    escala: f32,
    teclas: &[KeyCode],
    objetos: &[(String, Vec3)],
) -> Vec3 {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut teclado = ButtonInput::default();
    teclas.iter().for_each(|t| teclado.press(*t));
    let dt_real = 1.0 / 60.0;
    let entrada = Entrada::nova(dt_real, escala, Some(&teclado), objetos);
    let mut scripts = Scripts::default();
    let mut transform = Transform::from_translation(inicio);
    for _ in 0..quadros {
        scripts
            .executar(
                &raiz,
                arquivo,
                &mut transform,
                &mut DoObjeto::default(),
                dt_real * escala,
                &entrada,
            )
            .unwrap();
    }
    transform.translation
}

#[test]
fn jogador_anda_a_5_por_segundo_mesmo_em_camera_lenta() {
    let w = [KeyCode::KeyW];
    let fim = exemplo("scripts/jogador.rhai", Vec3::ZERO, 60, 0.3, &w, &[]);
    assert!(fim.distance(Vec3::new(0.0, 0.0, -5.0)) < 0.01, "{fim}");
}

#[test]
fn inimigo_persegue_desacelera_e_para_perto() {
    let alvo = [("Jogador".to_string(), Vec3::ZERO)];
    let inicio = Vec3::new(10.0, 0.0, 0.0);
    let script = "scripts/inimigo.rhai";
    let normal = exemplo(script, inicio, 60, 1.0, &[], &alvo);
    let lento = exemplo(script, inicio, 60, 0.3, &[], &alvo);
    assert!((normal.x - 7.5).abs() < 0.01, "{normal}");
    assert!((lento.x - 9.25).abs() < 0.01, "{lento}");
    let perto = Vec3::new(1.5, 0.0, 0.0);
    let parado = exemplo(script, perto, 60, 1.0, &[], &alvo);
    assert!((parado.x - 1.5).abs() < 0.2, "{parado}");
}

#[test]
fn laco_infinito_vira_um_erro_so() {
    let (_, erros) = executar("fn atualizar(obj, dt) { loop {} }", 5);
    assert_eq!(erros.len(), 1);
}

#[test]
fn o_script_pede_para_tocar_e_parar_o_som() {
    let pasta = std::env::temp_dir();
    let pedido = |codigo: &str, nome: &str| {
        let nome = format!("chronos-som-{}-{nome}.rhai", std::process::id());
        std::fs::write(pasta.join(&nome), codigo).unwrap();
        let mut objeto = DoObjeto::default();
        Scripts::default()
            .executar(
                &pasta,
                &nome,
                &mut Transform::default(),
                &mut objeto,
                0.1,
                &Entrada::nova(0.1, 1.0, None, &[]),
            )
            .unwrap();
        std::fs::remove_file(pasta.join(nome)).unwrap();
        objeto.som
    };
    let tocar = "fn atualizar(obj, dt) { obj.tocar_som = true; obj }";
    assert_eq!(pedido(tocar, "tocar"), Some(true));
    let parar = "fn atualizar(obj, dt) { obj.parar_som = true; obj }";
    assert_eq!(pedido(parar, "parar"), Some(false));
    assert_eq!(pedido("fn atualizar(obj, dt) { obj }", "nada"), None);
}

#[test]
fn um_script_pela_metade_nao_troca_o_que_ja_rodava() {
    let pasta = std::env::temp_dir();
    let nome = format!("chronos-reler-{}.rhai", std::process::id());
    let caminho = pasta.join(&nome);
    std::fs::write(&caminho, "fn atualizar(obj, dt) { obj.x = 1.0; obj }").unwrap();
    let mut scripts = Scripts::default();
    let x = |scripts: &mut Scripts| {
        let mut transform = Transform::default();
        scripts
            .executar(
                &pasta,
                &nome,
                &mut transform,
                &mut DoObjeto::default(),
                0.1,
                &Entrada::nova(0.1, 1.0, None, &[]),
            )
            .unwrap();
        transform.translation.x
    };
    assert_eq!(x(&mut scripts), 1.0);
    std::fs::write(&caminho, "fn atualizar(obj, dt) { obj.x =").unwrap();
    assert!(scripts.reler(&pasta, &nome).is_err());
    assert_eq!(x(&mut scripts), 1.0);
    std::fs::write(&caminho, "fn atualizar(obj, dt) { obj.x = 2.0; obj }").unwrap();
    scripts.reler(&pasta, &nome).unwrap();
    assert_eq!(x(&mut scripts), 2.0);
    std::fs::remove_file(caminho).unwrap();
}

#[test]
fn travar_mouse_vira_um_pedido() {
    let pasta = std::env::temp_dir();
    let nome = format!("chronos-trava-{}.rhai", std::process::id());
    std::fs::write(
        pasta.join(&nome),
        "fn atualizar(obj, dt) { travar_mouse(true); obj }",
    )
    .unwrap();
    let mut scripts = Scripts::default();
    scripts
        .executar(
            &pasta,
            &nome,
            &mut Transform::default(),
            &mut DoObjeto::default(),
            0.1,
            &Entrada::nova(0.1, 1.0, None, &[]),
        )
        .unwrap();
    assert_eq!(scripts.pedido_de_trava(), Some(true));
    assert_eq!(scripts.pedido_de_trava(), None);
    std::fs::remove_file(pasta.join(nome)).unwrap();
}

#[test]
fn mapa_de_leitura_expoe_consulta_e_alterna_para_depurador() {
    let pasta = std::env::temp_dir();
    let nome = format!("chronos-leitura-{}.rhai", std::process::id());
    std::fs::write(
        pasta.join(&nome),
        "fn atualizar(obj, dt, jogo) {\n\
                let tem = jogo.objetos.contains(\"Alvo\");\n\
                let qtd = jogo.objetos.len();\n\
                if tem && qtd == 1 && !jogo.controle.conectado {\n\
                    obj.x = jogo.objetos[\"Alvo\"].x + 1.0;\n\
                }\n\
                jogo.global.visto = true;\n\
                obj\n\
            }",
    )
    .unwrap();
    let mut scripts = Scripts::default();
    let mut transform = Transform::default();
    let entrada = Entrada::nova(
        1.0 / 60.0,
        1.0,
        None,
        &[("Alvo".to_string(), Vec3::new(3.0, 0.0, 0.0))],
    );
    // Sem pontos de parada: usa o motor otimizado.
    scripts
        .executar(
            &pasta,
            &nome,
            &mut transform,
            &mut DoObjeto::default(),
            1.0 / 60.0,
            &entrada,
        )
        .unwrap();
    assert_eq!(transform.translation.x, 4.0);
    assert_eq!(scripts.global("visto"), "true");
    assert!(!scripts.parou());

    // Com ponto de parada: alterna para o motor depurador e grava a parada.
    let mut pontos = HashMap::new();
    pontos.insert(nome.clone(), BTreeSet::from([2]));
    scripts.definir_pontos(pontos);
    scripts
        .executar(
            &pasta,
            &nome,
            &mut transform,
            &mut DoObjeto::default(),
            1.0 / 60.0,
            &entrada,
        )
        .unwrap();
    assert!(scripts.parou());
    assert_eq!(scripts.parada().unwrap().passos[0].linha, 2);

    // Limpar pontos volta ao motor rápido.
    scripts.continuar();
    scripts.definir_pontos(HashMap::new());
    scripts
        .executar(
            &pasta,
            &nome,
            &mut transform,
            &mut DoObjeto::default(),
            1.0 / 60.0,
            &entrada,
        )
        .unwrap();
    assert!(!scripts.parou());
    std::fs::remove_file(pasta.join(nome)).unwrap();
}

#[test]
fn as_traducoes_continuam_num_play_novo() {
    let mut scripts = Scripts::default();
    scripts.definir_traducoes(BTreeMap::from([("oi".into(), "Olá".into())]));
    scripts.reiniciar();
    let texto = scripts
        .anfitriao
        .read()
        .unwrap()
        .traducoes
        .get("oi")
        .cloned();
    assert_eq!(texto.as_deref(), Some("Olá"));
}

fn camera_para_teste(
    mut projecao: Projection,
    transform: Transform,
    canto: Vec2,
    tamanho: Vec2,
    mouse: Option<Vec2>,
) -> CameraDaVista {
    use bevy::camera::{RenderTargetInfo, Viewport};
    projecao.update(tamanho.x, tamanho.y);
    let mut camera = Camera {
        viewport: (canto != Vec2::ZERO).then(|| Viewport {
            physical_position: canto.as_uvec2(),
            physical_size: tamanho.as_uvec2(),
            ..default()
        }),
        ..default()
    };
    camera.computed.target_info = Some(RenderTargetInfo {
        physical_size: if canto != Vec2::ZERO {
            (canto + tamanho).as_uvec2() + UVec2::new(120, 80)
        } else {
            tamanho.as_uvec2()
        },
        scale_factor: 1.0,
    });
    camera.computed.clip_from_view = projecao.get_clip_from_view();
    CameraDaVista {
        camera,
        transform: GlobalTransform::from(transform),
        canto,
        mouse,
        layout_resolucao: None,
    }
}

#[test]
fn mira_no_mouse_funciona_em_perspectiva_ortografica_e_viewport_deslocada() {
    let pasta = std::env::temp_dir();
    let nome = format!("chronos-mira-{}.rhai", std::process::id());
    std::fs::write(
        pasta.join(&nome),
        "fn atualizar(obj, dt, jogo) {\n\
            let chao = mouse_no_chao(2.0);\n\
            if chao != () {\n\
                obj.x = chao.x;\n\
                obj.y = chao.y;\n\
                obj.z = chao.z;\n\
            } else {\n\
                obj.x = -99.0;\n\
            }\n\
            let r = raio_do_mouse();\n\
            obj.tem_raio = r != ();\n\
            let r2 = raio_da_tela(jogo.vista.largura / 2.0, jogo.vista.altura / 2.0);\n\
            obj.centro_ok = r2 != ();\n\
            let p2d = mouse_2d(0.0);\n\
            if p2d != () {\n\
                obj.p2d_x = p2d.x;\n\
                obj.p2d_y = p2d.y;\n\
            }\n\
            obj\n\
        }",
    )
    .unwrap();

    // 1. Perspectiva com viewport deslocada (como na aba Jogo do editor): olhando direto para (0, 2, 0).
    let cam_persp = camera_para_teste(
        Projection::Perspective(PerspectiveProjection::default()),
        Transform::from_xyz(0.0, 12.0, 10.0).looking_at(Vec3::new(0.0, 2.0, 0.0), Vec3::Y),
        Vec2::new(240.0, 90.0),
        Vec2::new(800.0, 600.0),
        Some(Vec2::new(400.0, 300.0)), // centro exato da vista deslocada
    );
    let mut scripts = Scripts::default();
    scripts.definir_camera(Some(cam_persp));
    let mut entrada = Entrada::nova(1.0 / 60.0, 1.0, None, &[]);
    entrada.com_vista(Vec2::new(800.0, 600.0));
    let mut transform = Transform::default();
    let mut estado = DoObjeto::default();
    scripts
        .executar(
            &pasta,
            &nome,
            &mut transform,
            &mut estado,
            1.0 / 60.0,
            &entrada,
        )
        .unwrap();
    assert!(
        transform.translation.x.abs() < 1e-3,
        "x = {}",
        transform.translation.x
    );
    assert!(
        (transform.translation.y - 2.0).abs() < 1e-3,
        "y = {}",
        transform.translation.y
    );
    assert!(
        transform.translation.z.abs() < 1e-3,
        "z = {}",
        transform.translation.z
    );
    assert_eq!(
        estado
            .variaveis
            .get("tem_raio")
            .and_then(|v| v.as_bool().ok()),
        Some(true)
    );
    assert_eq!(
        estado
            .variaveis
            .get("centro_ok")
            .and_then(|v| v.as_bool().ok()),
        Some(true)
    );

    // 2. Câmera ortográfica em janela própria (canto 0,0), cursor à direita do centro (+25% largura).
    // Altura visível = 10, largura = 20 (aspect 2:1) => x em 3/4 da largura = +5.0, y no meio = 0.0.
    let cam_orto = camera_para_teste(
        crate::visual::projecao_ortografica(10.0),
        Transform::from_xyz(0.0, 0.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
        Vec2::ZERO,
        Vec2::new(1000.0, 500.0),
        Some(Vec2::new(750.0, 250.0)),
    );
    scripts.definir_camera(Some(cam_orto));
    entrada.com_vista(Vec2::new(1000.0, 500.0));
    estado = DoObjeto::default();
    scripts
        .executar(
            &pasta,
            &nome,
            &mut transform,
            &mut estado,
            1.0 / 60.0,
            &entrada,
        )
        .unwrap();
    let p2d_x = estado.variaveis.get("p2d_x").unwrap().as_float().unwrap();
    let p2d_y = estado.variaveis.get("p2d_y").unwrap().as_float().unwrap();
    assert!((p2d_x - 5.0).abs() < 1e-3, "p2d_x = {p2d_x}");
    assert!(p2d_y.abs() < 1e-3, "p2d_y = {p2d_y}");

    // 3. Cursor fora da vista: mouse_no_chao() e raio_do_mouse() retornam (), mas raio_da_tela() segue funcionando.
    let cam_sem_mouse = camera_para_teste(
        Projection::Perspective(PerspectiveProjection::default()),
        Transform::from_xyz(0.0, 10.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
        Vec2::ZERO,
        Vec2::new(800.0, 600.0),
        None,
    );
    scripts.definir_camera(Some(cam_sem_mouse));
    estado = DoObjeto::default();
    scripts
        .executar(
            &pasta,
            &nome,
            &mut transform,
            &mut estado,
            1.0 / 60.0,
            &entrada,
        )
        .unwrap();
    assert_eq!(transform.translation.x, -99.0);
    assert_eq!(
        estado
            .variaveis
            .get("tem_raio")
            .and_then(|v| v.as_bool().ok()),
        Some(false)
    );
    assert_eq!(
        estado
            .variaveis
            .get("centro_ok")
            .and_then(|v| v.as_bool().ok()),
        Some(true)
    );

    std::fs::remove_file(pasta.join(nome)).unwrap();
}

#[test]
fn scripts_salvam_e_leem_dados_globais_entre_espacos() {
    let pasta_dados =
        std::env::temp_dir().join(format!("chronos-scripts-globais-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta_dados);
    let pasta_scripts = std::env::temp_dir();
    let nome = format!("chronos-global-api-{}.rhai", std::process::id());
    std::fs::write(
        pasta_scripts.join(&nome),
        "fn atualizar(obj, dt, jogo) {\n\
            obj.antes = ler_global(\"bau\", \"vazio\");\n\
            salvar_global(\"bau\", \"ouro\");\n\
            salvar_global(\"temp\", 99);\n\
            obj.depois = ler_global(\"bau\");\n\
            apagar_global(\"temp\");\n\
            obj.temp_existe = ler_global(\"temp\") != ();\n\
            obj\n\
        }",
    )
    .unwrap();

    let mut scripts = Scripts::default();
    scripts
        .progresso
        .write()
        .unwrap()
        .comecar(Some(pasta_dados.clone()))
        .unwrap();
    let mut transform = Transform::default();
    let mut estado = DoObjeto::default();
    let entrada = Entrada::nova(1.0 / 60.0, 1.0, None, &[]);
    scripts
        .executar(
            &pasta_scripts,
            &nome,
            &mut transform,
            &mut estado,
            1.0 / 60.0,
            &entrada,
        )
        .unwrap();
    scripts.progresso.write().unwrap().gravar_valores().unwrap();
    assert_eq!(
        estado
            .variaveis
            .get("antes")
            .unwrap()
            .clone()
            .into_string()
            .unwrap(),
        "vazio"
    );
    assert_eq!(
        estado
            .variaveis
            .get("depois")
            .unwrap()
            .clone()
            .into_string()
            .unwrap(),
        "ouro"
    );
    assert_eq!(
        estado.variaveis.get("temp_existe").unwrap().as_bool(),
        Ok(false)
    );

    // Em outro espaço, o dado global continua lá.
    scripts.progresso.write().unwrap().usar(2).unwrap();
    let lido = scripts
        .progresso
        .read()
        .unwrap()
        .ler_global("bau")
        .unwrap()
        .into_string()
        .unwrap();
    assert_eq!(lido, "ouro");

    std::fs::remove_file(pasta_scripts.join(nome)).unwrap();
    std::fs::remove_dir_all(pasta_dados).unwrap();
}

#[test]
fn medir_raio_com_muitos_colisores() {
    use avian3d::prelude::Collider;
    let mut brutos = Vec::with_capacity(500);
    // 500 colisores espalhados numa grade 25x20 (cápsulas, caixas e esferas).
    for i in 0..500 {
        let x = (i % 25) as f32 * 4.0;
        let z = (i / 25) as f32 * 4.0;
        let forma = match i % 3 {
            0 => Collider::capsule(0.4, 1.2),
            1 => Collider::cuboid(1.0, 2.0, 1.0),
            _ => Collider::sphere(0.6),
        };
        brutos.push(Alvo {
            nome: format!("Inimigo_{i}"),
            forma,
            posicao: Vec3::new(x, 1.0, z),
            rotacao: Quat::from_rotation_y((i as f32) * 0.1),
        });
    }
    let indice = super::entrada::AlvosDoRaio::de(
        brutos
            .iter()
            .map(|a| Alvo {
                nome: a.nome.clone(),
                forma: a.forma.clone(),
                posicao: a.posicao,
                rotacao: a.rotacao,
            })
            .collect(),
    );

    // Referência força-bruta para comparar tempo e garantir equivalência exata.
    let inicio_bruto = std::time::Instant::now();
    let mut esperados = Vec::with_capacity(1000);
    for r in 0..1000 {
        let z = (r % 20) as f32 * 4.0;
        let origem = Vec3::new(-5.0, 1.0, z);
        let dir = Vec3::new(1.0, 0.0, ((r % 7) as f32 - 3.0) * 0.05)
            .try_normalize()
            .unwrap();
        let hit = brutos
            .iter()
            .filter_map(|alvo| {
                alvo.forma
                    .cast_ray(alvo.posicao, alvo.rotacao, origem, dir, 120.0, true)
                    .filter(|(d, _)| *d > 1e-4)
                    .map(|(d, n)| (d, n, alvo.nome.as_str()))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        esperados.push(hit.map(|(d, n, nome)| (d, n, nome.to_string())));
    }
    let tempo_bruto = inicio_bruto.elapsed();

    let inicio_otim = std::time::Instant::now();
    let mut acertos = 0usize;
    for (r, esperado) in esperados.iter().enumerate() {
        let z = (r % 20) as f32 * 4.0;
        let origem = Vec3::new(-5.0, 1.0, z);
        let dir = Vec3::new(1.0, 0.0, ((r % 7) as f32 - 3.0) * 0.05);
        let hit = super::entrada::lancar_raio(&indice, origem, dir, 120.0);
        match esperado {
            Some((d, n, nome)) => {
                acertos += 1;
                let mapa = hit.cast::<rhai::Map>();
                assert_eq!(mapa.get("nome").unwrap().to_string(), *nome);
                let dist = mapa.get("distancia").unwrap().as_float().unwrap() as f32;
                assert!((dist - *d).abs() < 1e-4);
                let nx = mapa.get("nx").unwrap().as_float().unwrap() as f32;
                assert!((nx - n.x).abs() < 1e-4);
            }
            None => assert!(hit.is_unit()),
        }
    }
    let tempo_otim = inicio_otim.elapsed();
    eprintln!(
        "[bench raio] 1000 raios x 500 colisores | bruto: {:?} ({:.2} us/raio) | AABB: {:?} ({:.2} us/raio) | ganho: {:.2}x ({} acertos)",
        tempo_bruto,
        tempo_bruto.as_secs_f64() * 1e6 / 1000.0,
        tempo_otim,
        tempo_otim.as_secs_f64() * 1e6 / 1000.0,
        tempo_bruto.as_secs_f64() / tempo_otim.as_secs_f64().max(1e-9),
        acertos
    );
    assert!(acertos > 0);
}

#[test]
fn limite_de_operacoes_e_configuravel_avisa_claro_e_nunca_desliga() {
    let pasta = std::env::temp_dir();
    let nome = format!("chronos-limite-{}.rhai", std::process::id());
    // Laço de 30.000 iterações (~90.000 a 150.000 ops): falha com 20.000 e passa com 500.000.
    std::fs::write(
        pasta.join(&nome),
        "fn atualizar(obj, dt) {\n\
            let s = 0;\n\
            for i in 0..30000 { s += 1; }\n\
            obj.soma = s;\n\
            obj\n\
        }",
    )
    .unwrap();

    let mut scripts = Scripts::default();
    let entrada = Entrada::nova(1.0 / 60.0, 1.0, None, &[]);
    // Tentar 0 (desligar) não desliga: cai no mínimo (10.000) e estoura com mensagem clara.
    scripts.definir_limite_de_operacoes(0);
    let erro = scripts
        .executar(
            &pasta,
            &nome,
            &mut Transform::default(),
            &mut DoObjeto::default(),
            1.0 / 60.0,
            &entrada,
        )
        .unwrap_err();
    assert!(
        erro.contains("limite de operações atingido (10000)"),
        "erro: {erro}"
    );
    assert!(erro.contains("Configurações do projeto"), "erro: {erro}");

    // Aumentando o limite, o mesmo script roda normalmente.
    scripts.limpar();
    scripts.definir_limite_de_operacoes(500_000);
    let mut estado = DoObjeto::default();
    scripts
        .executar(
            &pasta,
            &nome,
            &mut Transform::default(),
            &mut estado,
            1.0 / 60.0,
            &entrada,
        )
        .unwrap();
    assert_eq!(
        estado.variaveis.get("soma").and_then(|v| v.as_int().ok()),
        Some(30_000)
    );

    std::fs::remove_file(pasta.join(nome)).unwrap();
}
