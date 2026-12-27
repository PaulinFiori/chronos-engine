use super::*;
use crate::guardados::Dados;

#[test]
fn os_pinceis_mudam_so_o_que_alcancam() {
    let mut r = Relevo::novo(64.0, 65);
    r.pincelar(Pincel::Elevar, Vec2::ZERO, 8.0, 2.0);
    assert_eq!(r.altura_em(0.0, 0.0), Some(2.0));
    assert!(r.altura_em(4.0, 0.0).unwrap() > 0.5);
    assert_eq!(r.altura_em(9.0, 0.0), Some(0.0));
    assert_eq!(r.altura_em(40.0, 0.0), None);

    r.pincelar(Pincel::Suavizar, Vec2::ZERO, 8.0, 1.0);
    assert!(r.altura_em(0.0, 0.0).unwrap() < 2.0);
    r.pincelar(Pincel::Nivelar(5.0), Vec2::ZERO, 4.0, 1.0);
    assert_eq!(r.altura_em(0.0, 0.0), Some(5.0));
    r.pincelar(Pincel::Baixar, Vec2::new(-32.0, -32.0), 3.0, 1.0);
    assert_eq!(r.altura_em(-32.0, -32.0), Some(-1.0));

    r.pincelar(Pincel::Pintar(2), Vec2::ZERO, 4.0, 1.0);
    r.conferir().unwrap();
    let meio = r.indice(32, 32);
    assert_eq!(r.pesos[meio], (0, 0, 255, 0));
    assert_eq!(r.pesos[0], (255, 0, 0, 0));
}

#[test]
fn o_raio_acha_o_relevo_e_o_arquivo_volta_igual() {
    let mut r = Relevo::novo(32.0, 65);
    r.gerar(7, 6.0, 12.0);
    assert!(r.alturas.iter().any(|&a| a.abs() > 0.5));
    let alvo = r.altura_em(3.0, -5.0).unwrap();
    let p = r.atingir(Vec3::new(3.0, 50.0, -5.0), Vec3::NEG_Y).unwrap();
    assert!((p.y - alvo).abs() < 0.01, "{p} {alvo}");
    assert!(r.atingir(Vec3::new(3.0, 50.0, -5.0), Vec3::Y).is_none());

    let lido: Relevo = ron::from_str(&r.texto().unwrap()).unwrap();
    assert_eq!(lido, r);
    let malha = r.malha();
    assert_eq!(malha.count_vertices(), 65 * 65);
    assert!(malha.attribute(Mesh::ATTRIBUTE_UV_1).is_some());
    assert!(malha.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());

    let antes = r.altura_em(0.0, 0.0).unwrap();
    r.redimensionar(129);
    r.conferir().unwrap();
    assert!((r.altura_em(0.0, 0.0).unwrap() - antes).abs() < 0.001);
}
