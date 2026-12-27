use super::*;

fn plantio() -> Plantio {
    Plantio {
        especies: vec![
            Especie::default(),
            Especie {
                nome: "Árvore".into(),
                forma: Forma::Cone,
                tamanho: (2.0, 4.0),
                colisor: 0.3,
                ..default()
            },
        ],
        mudas: Vec::new(),
    }
}

#[test]
fn planta_ate_a_densidade_e_arranca() {
    let mut p = plantio();
    let chao = |ponto: Vec2| (ponto.x < 3.0).then_some(1.0);
    let novas = p.plantar(&[0, 1, 9], Vec2::ZERO, 5.0, 0.5, 1, chao);
    assert!(novas > 10 && novas <= 40, "{novas}");
    assert!(p.mudas.iter().all(|m| m.1 < 3.0 && m.2 == 1.0));
    // Pintar de novo no mesmo lugar não amontoa.
    assert!(p.plantar(&[0], Vec2::ZERO, 5.0, 0.5, 2, chao) <= 40 - novas);
    p.conferir().unwrap();
    assert_eq!(Plantio::interpretar(&p.texto().unwrap()).unwrap(), p);

    let com_tronco = p.mudas.iter().filter(|m| m.0 == 1).count();
    assert_eq!(p.triangulos().vertices.len(), com_tronco * 12);
    assert!(p.arrancar(Vec2::ZERO, 100.0) > 0);
    assert!(p.mudas.is_empty() && p.triangulos().indices.is_empty());
}

#[test]
fn recusa_muda_sem_especie() {
    let mut p = plantio();
    p.mudas.push(Muda(7, 0.0, 0.0, 0.0, 0.0, 1.0));
    assert!(p.conferir().is_err());
}
