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
