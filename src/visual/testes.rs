use super::{shader::conferir, *};
use crate::{
    cena::{self, Cena, VersaoDosMateriais},
    projeto::Material,
};
use bevy::{light::Skybox, pbr::DistanceFog};

#[test]
fn o_visual_fica_no_arquivo_da_cena_so_quando_usado() {
    let texto = "(objetos: [(nome: \"C\", tipo: Camera, visual: Some((
        ceu: Some((fundo: Degrade(alto: (1, 2, 3), horizonte: (4, 5, 6), chao: (7, 8, 9)))),
        neblina: Some((queda: Densidade(0.1))),
        pos: Some((tom: Aces, saturacao: 0.5)),
    )))])";
    let cena: Cena = cena::interpretar(texto).unwrap();
    let visual = cena.objetos[0].visual.clone().unwrap();
    assert_eq!(visual.pos.as_ref().unwrap().contraste, 1.0);
    let gravado = cena::texto(&cena).unwrap();
    assert!(!gravado.contains("sombra") && !gravado.contains("ambiente"));
    assert_eq!(cena::interpretar(&gravado).unwrap(), cena);
    let antiga = cena::interpretar("(objetos: [(nome: \"C\", tipo: Camera)])").unwrap();
    assert!(!cena::texto(&antiga).unwrap().contains("visual"));
}

#[test]
fn confere_a_faixa_e_o_objeto() {
    let sombra = Visual {
        sombra: Some(Sombra::default()),
        ..default()
    };
    assert!(
        sombra
            .conferir(&Tipo::Sol {
                lux: 1.0,
                cor: (255, 255, 255),
                ligada: true,
            })
            .is_ok()
    );
    assert!(sombra.conferir(&Tipo::Camera).is_err());
    let neblina = |inicio, fim| Visual {
        neblina: Some(Neblina {
            queda: QuedaDaNeblina::Linear { inicio, fim },
            ..default()
        }),
        ..default()
    };
    assert!(neblina(1.0, 5.0).conferir(&Tipo::Camera).is_ok());
    assert!(neblina(5.0, 1.0).conferir(&Tipo::Camera).is_err());
    assert!(neblina(1.0, 5.0).conferir(&Tipo::Vazio).is_err());
    let qualidade = Visual {
        qualidade: Some(Qualidade {
            resolucao: 1000,
            suave: true,
            ..default()
        }),
        ..default()
    };
    assert!(qualidade.conferir(&Tipo::Camera).is_err());
    let bloom_ok = Visual {
        bloom: Some(ConfigBloom::default()),
        resolucao_interna: Some(ResolucaoInterna {
            modo: ModoDeResolucao::Fixa {
                largura: 640,
                altura: 360,
            },
            ..default()
        }),
        ..default()
    };
    assert!(bloom_ok.conferir(&Tipo::Camera).is_ok());
    assert!(bloom_ok.conferir(&Tipo::Vazio).is_err());
}

#[test]
fn os_ajustes_dos_scripts_ficam_na_faixa() {
    let mut visual = Visual::default();
    Ajuste::Neblina(9.0, 2.0).aplicar(&mut visual);
    assert!(visual.conferir(&Tipo::Camera).is_ok(), "{visual:?}");
    Ajuste::Exposicao(f32::NAN).aplicar(&mut visual);
    Ajuste::Saturacao(100.0).aplicar(&mut visual);
    assert!(visual.conferir(&Tipo::Camera).is_ok(), "{visual:?}");
    Ajuste::SemNeblina.aplicar(&mut visual);
    assert!(visual.neblina.is_none());
}

#[test]
fn o_ceu_aponta_para_os_lados_certos() {
    // O meio de cada face olha para um eixo; o Z do cubo é invertido.
    let meio: Vec<Vec3> = (0..6).map(|f| ceu::direcao(f, 0.0, 0.0)).collect();
    assert_eq!(
        meio,
        [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, -Vec3::Z, Vec3::Z]
    );
    let cubo = ceu::cubo(&Fundo::default(), &Projeto { raiz: ".".into() }).unwrap();
    assert_eq!(cubo.texture_descriptor.size.depth_or_array_layers, 6);
}

#[test]
fn o_material_antigo_continua_igual() {
    let antigo = "(\n    cor: (200, 200, 200),\n    metalico: 0.0,\n    rugosidade: 0.5,\n)";
    let m: Material = ron::from_str(antigo).unwrap();
    let gravado = ron::ser::to_string_pretty(&m, ron::ser::PrettyConfig::default()).unwrap();
    // No Windows o `ron` grava `\r\n`.
    assert_eq!(gravado.replace("\r\n", "\n").trim(), antigo);
}

#[test]
fn os_shaders_de_exemplo_compilam_e_o_erro_diz_a_linha() {
    for (nome, codigo) in shader::EXEMPLOS {
        conferir(codigo).unwrap_or_else(|e| panic!("{nome}: {e}"));
    }
    let errado = "fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    saida.cor = nada;
    return saida;
}";
    let erro = conferir(errado).unwrap_err();
    assert!(erro.starts_with("linha 3:"), "{erro}");
    assert!(conferir("").unwrap_err().contains("superficie"));
    assert!(conferir("fn chronos_x() {}").is_err());
    let com_tipo_errado = errado.replace("nada", "1.0");
    assert!(conferir(&com_tipo_errado).is_err());
}

#[test]
fn o_visual_da_camera_vai_para_todas_as_cameras_e_sai_delas() {
    let mut app = App::new();
    app.init_resource::<Assets<Image>>()
        .insert_resource(Projeto { raiz: ".".into() })
        .init_resource::<VersaoDosMateriais>()
        .init_resource::<DirectionalLightShadowMap>()
        .init_resource::<VisualNoPlay>()
        .add_systems(Update, aplicar_nas_cameras);
    let visual = Visual {
        ceu: Some(Ceu::default()),
        neblina: Some(Neblina::default()),
        qualidade: Some(Qualidade {
            resolucao: 1024,
            suave: false,
            ..default()
        }),
        ..default()
    };
    let cena = app
        .world_mut()
        .spawn((NaCena(0), Tipo::Camera, Camera3d::default(), visual))
        .id();
    // A câmera do editor não é da cena, mas mostra o mesmo.
    let editor = app.world_mut().spawn(Camera3d::default()).id();
    app.update();
    app.update();
    for camera in [cena, editor] {
        assert!(app.world().get::<Skybox>(camera).is_some());
        assert!(app.world().get::<DistanceFog>(camera).is_some());
    }
    assert_eq!(
        app.world().resource::<DirectionalLightShadowMap>().size,
        1024
    );
    app.world_mut().entity_mut(cena).remove::<Visual>();
    app.update();
    for camera in [cena, editor] {
        assert!(app.world().get::<Skybox>(camera).is_none());
        assert!(app.world().get::<DistanceFog>(camera).is_none());
    }
}

#[test]
fn analisa_uso_de_tempo_em_shaders_e_congela_ibl_gerado() {
    let estatico = "fn superficie(e: Entrada, s: Superficie) -> Superficie {
    // e.tempo em comentario nao conta
    return s;
}";
    let animado = "fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var out = s;
    out.cor.r = sin(e.tempo);
    return out;
}";
    assert!(!shader::analisar(estatico).unwrap().usa_tempo);
    assert!(shader::analisar(animado).unwrap().usa_tempo);

    // Verifica que `congelar_ambiente_gerado` só remove `GeneratedEnvironmentMapLight`
    // após `EnvironmentMapLight` existir e os quadros de filtragem GPU concluírem.
    let filtro = FiltroAmbienteGpu::default();
    let mut app = App::new();
    app.insert_resource(filtro.clone())
        .add_systems(Update, congelar_ambiente_gerado);
    let cam = app
        .world_mut()
        .spawn(GeneratedEnvironmentMapLight {
            environment_map: Handle::default(),
            intensity: 100.0,
            rotation: Quat::IDENTITY,
            affects_lightmapped_mesh_diffuse: false,
        })
        .id();
    filtro
        .quadros_prontos
        .store(QUADROS_FILTRO_IBL, Ordering::Release);
    app.update();
    // Ainda sem `EnvironmentMapLight`: não deve remover.
    assert!(
        app.world()
            .get::<GeneratedEnvironmentMapLight>(cam)
            .is_some()
    );
    app.world_mut()
        .entity_mut(cam)
        .insert(EnvironmentMapLight::default());
    filtro
        .quadros_prontos
        .store(QUADROS_FILTRO_IBL, Ordering::Release);
    app.update();
    assert!(
        app.world()
            .get::<GeneratedEnvironmentMapLight>(cam)
            .is_none()
    );
    assert!(app.world().get::<EnvironmentMapLight>(cam).is_some());
}
