//! "Cena modificada" sem edição nenhuma: abrir, jogar, parar e trocar de cena.

use std::fs;

use serde_json::json;

use super::{
    Teste,
    escrita::{cena_atual, editando, gravar, passos},
};
use crate::jogo::preparar_passo_de_teste;

/// Números que a tela não guarda como estão escritos: casas demais, -180, voltas
/// inteiras, o polo do Euler, pai e filho, material em modelo e campos vazios.
const PRECISA: &str = r##"(objetos: [
    (nome: "Camera", posicao: (8.12007, 3.000049, -2.999951), rotacao: (-20.000049, 180.0, 0.0),
     tipo: Camera),
    (nome: "Volta", posicao: (1234.56789, 0.00001, -0.00001), rotacao: (0.0, -180.0, 0.0),
     escala: (1.234567, 1.0, 0.333333), tipo: Vazio, logica: Some(())),
    (nome: "Polo", rotacao: (10.0, 90.0, 20.0), tipo: Vazio, fisica: Some(())),
    (nome: "OutroPolo", rotacao: (33.333333, -90.0, 45.0), tipo: Vazio),
    (nome: "Giro", rotacao: (270.0, 360.0, -540.0), tipo: Vazio, visual: Some(())),
    (nome: "Filho", pai: Some(1), posicao: (0.123456, 1.0, 2.0), rotacao: (45.00001, 100.0, -170.0),
     tipo: Modelo(arquivo: "modelos/nada.glb"), material: Some("materiais/nada.ron"),
     visual: Some((materiais_do_modelo: {
         "pele": (material: Some("materiais/pele.ron")), "#1": (material: Some("materiais/b.ron"))}))),
])"##;

const VAZIA: &str = "(objetos: [(nome: \"C2\", tipo: Camera)])";

fn preparado() -> Teste {
    let mut t = editando();
    preparar_passo_de_teste(&mut t.mundo);
    gravar(&t, "cenas/precisa.ron", PRECISA);
    gravar(&t, "cenas/vazia.ron", VAZIA);
    t
}

fn abrir(t: &mut Teste, cena: &str) {
    t.dados(
        "abrir_cena",
        json!({ "caminho": format!("cenas/{cena}.ron") }),
    );
}

fn salva(t: &mut Teste) -> bool {
    t.dados("estado", json!({}))["cena_salva"] == true
}

fn disco(t: &Teste) -> String {
    fs::read_to_string(t.pasta.assets().join("cenas/precisa.ron")).unwrap()
}

#[test]
fn abrir_jogar_e_trocar_varias_vezes_nao_conta_como_edicao() {
    let mut t = preparado();
    for volta in 0..4 {
        abrir(&mut t, "precisa");
        assert!(salva(&mut t), "depois de abrir, volta {volta}");
        abrir(&mut t, "vazia");
        abrir(&mut t, "precisa");
        t.dados("jogar", json!({ "pausado": true }));
        t.dados("avancar", json!({ "quadros": 3 }));
        t.dados("parar", json!({}));
        assert!(salva(&mut t), "depois do Play, volta {volta}");
        abrir(&mut t, "vazia");
    }
    assert_eq!(disco(&t), PRECISA);
}

#[test]
fn salvar_sem_editar_guarda_os_numeros_do_arquivo() {
    let mut t = preparado();
    abrir(&mut t, "precisa");
    t.dados("salvar_cena", json!({}));
    let texto = disco(&t);
    for numero in ["8.12007", "-180.0", "270.0", "1.234567", "-540.0"] {
        assert!(texto.contains(numero), "{numero} sumiu:\n{texto}");
    }
    assert!(salva(&mut t));
}

#[test]
fn edicao_de_verdade_continua_sendo_avisada() {
    let mut t = preparado();
    abrir(&mut t, "precisa");
    let mudancas = [
        json!({ "id": 0, "posicao": [8.121, 3.000049, -2.999951] }),
        json!({ "id": 2, "rotacao": [10.0, 90.0, 20.1] }),
        json!({ "id": 1, "escala": [1.235, 1.0, 0.333333] }),
        json!({ "id": 5, "nome": "Outro" }),
    ];
    for mudanca in mudancas {
        t.dados("mudar_objeto", mudanca.clone());
        assert!(!salva(&mut t), "{mudanca}");
        assert!(
            t.recusa("abrir_cena", json!({ "caminho": "cenas/vazia.ron" }))
                .contains("não salvas")
        );
        t.dados("desfazer", json!({}));
        assert!(salva(&mut t), "desfazer de {mudanca}");
        t.dados("desfazer", json!({ "refazer": true }));
        assert!(!salva(&mut t), "refazer de {mudanca}");
        t.dados("desfazer", json!({}));
    }
    assert_eq!(disco(&t), PRECISA);
    assert_eq!(cena_atual(&mut t).0.len(), 6);
}

#[test]
fn pedir_o_mesmo_giro_escrito_de_outro_jeito_nao_cria_passo() {
    let mut t = preparado();
    abrir(&mut t, "precisa");
    let antes = passos(&t);
    t.dados(
        "mudar_objeto",
        json!({ "id": 4, "rotacao": [-90.0, 0.0, 180.0] }),
    );
    assert!(salva(&mut t));
    assert_eq!(passos(&t), antes);
}

#[test]
fn o_sol_girado_pelo_clima_nao_conta_como_edicao() {
    let mut t = preparado();
    gravar(
        &t,
        "cenas/clima.ron",
        "(objetos: [(nome: \"C\", tipo: Camera, visual: Some((clima: Some(())))), \
         (nome: \"Sol\", rotacao: (-50.0, 30.0, 0.0), tipo: Sol(lux: 5000.0))])",
    );
    abrir(&mut t, "clima");
    // O que o sistema do clima faz a cada quadro no editor.
    let mut sois = t
        .mundo
        .query::<(&crate::cena::Tipo, &mut bevy::prelude::Transform)>();
    for (tipo, mut transform) in sois.iter_mut(&mut t.mundo) {
        if matches!(tipo, crate::cena::Tipo::Sol { .. }) {
            transform.rotation = bevy::prelude::Quat::from_rotation_x(-1.2);
        }
    }
    assert!(salva(&mut t));
}
