use std::sync::atomic::AtomicUsize;

use bevy::prelude::*;

use super::{assar::*, *};

/// Um quadrado de 4 m virado para cima, na altura `y`.
fn quadrado(y: f32, lados: u32) -> Superficie {
    let canto = |x: f32, z: f32| Vec3::new(x * 4.0 - 2.0, y, z * 4.0 - 2.0);
    let uvs = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
    Superficie {
        vertices: uvs.iter().map(|u| canto(u.x, u.y)).collect(),
        normais: vec![Vec3::Y; 4],
        uvs: uvs.to_vec(),
        indices: vec![[0, 2, 1], [0, 3, 2]],
        cores: vec![Vec3::splat(0.5); 2],
        emissao: Vec3::ZERO,
        lados: UVec2::splat(lados),
    }
}

fn medio(atlas: &Atlas, lado_do_objeto: u32) -> f32 {
    let canto = atlas.cantos[0];
    let meio = canto + UVec2::splat(lado_do_objeto / 2);
    atlas.pontos[(meio.y * atlas.lado + meio.x) as usize].x
}

#[test]
fn o_ceu_ilumina_o_que_esta_aberto_e_o_teto_faz_sombra() {
    let ceu = |d: Vec3| {
        if d.y > 0.0 {
            Vec3::splat(100.0)
        } else {
            Vec3::ZERO
        }
    };
    let ajustes = Ajustes {
        amostras: 128,
        rebotes: 1,
    };
    let contar = (AtomicUsize::new(0), AtomicUsize::new(0));
    let aberto = [quadrado(0.0, 16)];
    let atlas = calcular(&aberto, &[], &ceu, ajustes, &contar.0, &contar.1).unwrap();
    // Sem nada em volta, o chão recebe o céu inteiro.
    assert!(
        (medio(&atlas, 16) - 100.0).abs() < 2.0,
        "{}",
        medio(&atlas, 16)
    );

    let coberto = [quadrado(0.0, 16), quadrado(0.3, 0)];
    let atlas = calcular(&coberto, &[], &ceu, ajustes, &contar.0, &contar.1).unwrap();
    assert!(medio(&atlas, 16) < 20.0, "{}", medio(&atlas, 16));
}

#[test]
fn a_luz_do_sol_rebate_nas_superficies() {
    let escuro = |_: Vec3| Vec3::ZERO;
    let sol = [Lampada::Sol {
        direcao: Vec3::NEG_Y,
        forca: Vec3::splat(10_000.0),
    }];
    let ajustes = Ajustes {
        amostras: 128,
        rebotes: 1,
    };
    let contar = (AtomicUsize::new(0), AtomicUsize::new(0));
    // Um teto virado para baixo, ao lado: recebe o que o chão rebate.
    let mut teto = quadrado(1.0, 16);
    teto.normais = vec![Vec3::NEG_Y; 4];
    teto.indices = vec![[0, 1, 2], [0, 2, 3]];
    for v in &mut teto.vertices {
        v.x += 4.0;
    }
    let cena = [teto, quadrado(0.0, 0)];
    let atlas = calcular(&cena, &sol, &escuro, ajustes, &contar.0, &contar.1).unwrap();
    let canto = atlas.cantos[0];
    let borda = canto + UVec2::new(1, 8);
    let luz = atlas.pontos[(borda.y * atlas.lado + borda.x) as usize].x;
    assert!(luz > 50.0, "{luz}");
}

#[test]
fn os_retangulos_nao_se_sobrepoem() {
    let lados = [
        UVec2::new(60, 40),
        UVec2::new(60, 60),
        UVec2::ZERO,
        UVec2::splat(50),
    ];
    let cantos = empacotar(&lados, 128).unwrap();
    for (i, a) in cantos.iter().enumerate() {
        for (j, b) in cantos.iter().enumerate().skip(i + 1) {
            if lados[i] == UVec2::ZERO || lados[j] == UVec2::ZERO {
                continue;
            }
            let longe = (a.x + lados[i].x < b.x || b.x + lados[j].x < a.x)
                || (a.y + lados[i].y < b.y || b.y + lados[j].y < a.y);
            assert!(longe, "{i} e {j}");
        }
    }
    assert!(empacotar(&[UVec2::splat(200)], 128).is_none());
}

#[test]
fn mover_o_objeto_invalida_a_luz_dele() {
    let tipo = Tipo::Vazio;
    let a = Transform::from_xyz(1.0, 0.0, 0.0);
    let mut b = a;
    b.translation.x += 0.00001;
    assert_eq!(chave(&tipo, &a, None), chave(&tipo, &b, None));
    b.translation.x = 2.0;
    assert_ne!(chave(&tipo, &a, None), chave(&tipo, &b, None));
}

#[test]
fn valida_uv2_de_modelos_glb_para_lightmap() {
    use bevy::{
        asset::RenderAssetUsages,
        mesh::{Indices, PrimitiveTopology},
    };

    let criar = |uv2: Option<Vec<[f32; 2]>>| {
        let mut m = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        m.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
        );
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4]);
        m.insert_attribute(
            Mesh::ATTRIBUTE_UV_0,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        );
        if let Some(u) = uv2 {
            m.insert_attribute(Mesh::ATTRIBUTE_UV_1, u);
        }
        m.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
        m
    };

    assert_eq!(validar_uv2(&criar(None)), ValidacaoUv2::Ausente);
    assert_eq!(
        validar_uv2(&criar(Some(vec![
            [0.0, 0.0],
            [0.9, 0.0],
            [0.9, 0.9],
            [0.0, 0.9]
        ]))),
        ValidacaoUv2::Valido
    );
    assert_eq!(
        validar_uv2(&criar(Some(vec![
            [0.0, 0.0],
            [1.5, 0.0],
            [1.5, 1.0],
            [0.0, 1.0]
        ]))),
        ValidacaoUv2::ForaDaFaixa
    );
    assert_eq!(
        validar_uv2(&criar(Some(vec![[0.5, 0.5]; 4]))),
        ValidacaoUv2::Degenerado
    );

    // Dois triângulos idênticos ocupando exatamente o mesmo espaço UV2 => sobreposto!
    let mut m_sobre = criar(Some(vec![[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.1]]));
    m_sobre.insert_indices(Indices::U32(vec![0, 1, 2, 0, 1, 2]));
    assert!(matches!(validar_uv2(&m_sobre), ValidacaoUv2::Sobreposto(_)));
}
