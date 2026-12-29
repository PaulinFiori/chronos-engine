//! `jogar`, `pausar`, `avancar` e `parar`, com os scripts rodando de verdade.

use std::{
    collections::{BTreeSet, HashMap},
    sync::mpsc,
    time::Instant,
};

use bevy::prelude::*;
use serde_json::{Value, json};

use super::{
    Teste,
    escrita::{cena_atual, desfazer, editando, gravar, passos},
};
use crate::{
    console::Console,
    jogo::{Jogo, Modo, preparar_passo_de_teste},
    mcp::{Mcp, mundo::Retorno, play},
    scripts::Scripts,
};

/// Anda 1 em x por quadro.
const ANDA: &str = "fn atualizar(obj, dt) {\n    obj.x += 60.0 * dt;\n    obj\n}\n";

const COMANDOS: [&str; 4] = ["jogar", "pausar", "avancar", "parar"];

fn jogavel() -> Teste {
    let mut t = editando();
    preparar_passo_de_teste(&mut t.mundo);
    gravar(&t, "scripts/anda.rhai", ANDA);
    t
}

fn x(t: &mut Teste) -> f64 {
    t.dados("ler_objeto", json!({ "id": 0 }))["posicao"][0]
        .as_f64()
        .unwrap()
}

fn mensagens(resposta: &Value) -> String {
    resposta["mensagens"].to_string()
}

fn modo(t: &Teste) -> Modo {
    t.mundo.resource::<Jogo>().modo
}

#[test]
fn jogar_roda_os_scripts_e_leva_os_erros_na_resposta() {
    let mut t = jogavel();
    gravar(
        &t,
        "scripts/anda.rhai",
        "fn ao_iniciar(obj) { print(\"comecei\"); nada(); obj }",
    );
    t.mundo.resource_mut::<Console>().escrever("antiga");

    let r = t.dados("jogar", json!({}));
    assert_eq!(r["modo"], "jogando");
    let texto = mensagens(&r);
    assert!(texto.contains("IA: deu Play"), "{texto}");
    assert!(
        texto.contains("Erro no script scripts/anda.rhai"),
        "{texto}"
    );
    assert!(!texto.contains("antiga"), "{texto}");
    assert_eq!(t.mundo.resource::<Mcp>().para_o_editor.play, Some(true));

    // A seguinte só traz o que veio depois.
    let r = t.dados("pausar", json!({}));
    assert_eq!(r["modo"], "pausado");
    assert!(!mensagens(&r).contains("Erro no script"), "{r}");
    assert!(t.recusa("jogar", json!({})).contains("já está no Play"));
}

#[test]
fn pausado_o_jogo_so_anda_os_quadros_pedidos() {
    let mut t = jogavel();
    let r = t.dados("jogar", json!({ "pausado": true }));
    assert_eq!(r["modo"], "pausado");
    assert_eq!(x(&mut t), 1.0);

    let r = t.dados("avancar", json!({ "quadros": 10 }));
    assert_eq!(
        (&r["modo"], &r["quadros_avancados"]),
        (&json!("pausado"), &json!(10))
    );
    assert_eq!(x(&mut t), 11.0);
    let r = t.dados("avancar", json!({}));
    assert_eq!(r["quadros_avancados"], 1);
    assert_eq!(x(&mut t), 12.0);
    let r = t.dados("avancar", json!({ "quadros": 120 }));
    assert_eq!(r["quadros_avancados"], 120);
    assert_eq!(x(&mut t), 132.0);

    for quadros in [json!(0), json!(121), json!(-1), json!(1.5), json!("2")] {
        let erro = t.recusa("avancar", json!({ "quadros": quadros }));
        assert!(erro.contains("1 a 120"), "{erro}");
    }
    t.recusa("avancar", json!({ "outro": 1 }));
    assert_eq!(x(&mut t), 132.0);
}

#[test]
fn pausar_alterna_ou_faz_o_que_for_pedido() {
    let mut t = jogavel();
    t.dados("jogar", json!({}));
    assert!(t.recusa("avancar", json!({})).contains("pause"));
    assert_eq!(t.dados("pausar", json!({}))["modo"], "pausado");
    assert_eq!(
        t.dados("pausar", json!({ "pausado": true }))["modo"],
        "pausado"
    );
    let antes = x(&mut t);
    assert_eq!(x(&mut t), antes);
    assert_eq!(t.dados("pausar", json!({}))["modo"], "jogando");
    assert!(x(&mut t) > antes);
    assert_eq!(
        t.dados("pausar", json!({ "pausado": false }))["modo"],
        "jogando"
    );
    t.recusa("pausar", json!({ "pausado": "sim" }));
}

#[test]
fn parar_devolve_a_cena_e_a_alteracao_seguinte_cai_nela() {
    let mut t = jogavel();
    gravar(
        &t,
        "scripts/anda.rhai",
        "fn atualizar(obj, dt) { obj.x += 1.0; obj.destruir = obj.x > 3.0; obj }",
    );
    let antes = cena_atual(&mut t);
    t.dados("jogar", json!({ "pausado": true }));
    t.dados("avancar", json!({ "quadros": 5 }));
    // O Play destruiu o objeto.
    assert_eq!(t.mundo.resource::<Jogo>().modo, Modo::Pausado);
    t.recusa("ler_objeto", json!({ "id": 0 }));

    let r = t.dados("parar", json!({}));
    assert_eq!(r["modo"], "editando");
    assert!(mensagens(&r).contains("IA: parou o jogo"), "{r}");
    assert_eq!(t.mundo.resource::<Mcp>().para_o_editor.play, Some(false));
    assert_eq!(cena_atual(&mut t), antes);
    // Controlar o Play não é um passo do Ctrl+Z.
    assert!(!passos(&t));

    t.dados("mudar_objeto", json!({ "id": 0, "posicao": [7, 0, 0] }));
    assert_eq!(x(&mut t), 7.0);
    desfazer(&mut t);
    assert_eq!(cena_atual(&mut t), antes);
}

#[test]
fn um_ponto_de_parada_interrompe_e_e_informado() {
    let mut t = jogavel();
    let pontos = HashMap::from([("scripts/anda.rhai".to_string(), BTreeSet::from([2]))]);
    t.mundo.resource::<Scripts>().definir_pontos(pontos);

    let r = t.dados("jogar", json!({}));
    assert_eq!(r["modo"], "pausado", "{r}");
    assert_eq!(r["ponto_de_parada"]["arquivo"], "scripts/anda.rhai");
    assert_eq!(r["ponto_de_parada"]["linha"], 2);
    assert_eq!(t.dados("estado", json!({}))["ponto_de_parada"]["linha"], 2);

    let r = t.dados("avancar", json!({ "quadros": 30 }));
    assert_eq!(r["quadros_avancados"], 1, "{r}");
    assert_eq!(r["ponto_de_parada"]["linha"], 2);

    // Continuando, para de novo no mesmo ponto.
    let r = t.dados("pausar", json!({ "pausado": false }));
    assert_eq!(r["modo"], "pausado");
    assert_eq!(r["ponto_de_parada"]["linha"], 2);

    let r = t.dados("parar", json!({}));
    assert!(r["ponto_de_parada"].is_null(), "{r}");
    t.mundo.resource::<Scripts>().definir_pontos(HashMap::new());
    let r = t.dados("jogar", json!({ "pausado": true }));
    assert!(r["ponto_de_parada"].is_null(), "{r}");
}

#[test]
fn as_recusas_nao_mexem_no_play() {
    let mut t = jogavel();
    let antes = cena_atual(&mut t);

    t.mundo.resource_mut::<Mcp>().permitir_alteracoes = false;
    for nome in COMANDOS {
        let erro = t.recusa(nome, json!({}));
        assert!(erro.contains("Permitir alterações"), "{nome}: {erro}");
    }
    t.mundo.resource_mut::<Mcp>().permitir_alteracoes = true;
    for nome in &COMANDOS[1..] {
        let erro = t.recusa(nome, json!({}));
        assert!(erro.contains("não está no Play"), "{nome}: {erro}");
    }

    for motivo in [
        "há uma janela aberta no editor",
        "há uma edição em andamento no editor (clique ou arrasto)",
    ] {
        t.mundo.resource_mut::<Mcp>().ocupado = Some(motivo);
        assert!(t.recusa("jogar", json!({})).contains(motivo));
    }
    t.mundo.resource_mut::<Mcp>().ocupado = None;

    let textos = [("scripts/anda.rhai".to_string(), "novo".to_string())];
    t.mundo
        .resource::<Mcp>()
        .publicar_nao_salvos(textos.into_iter().collect());
    let erro = t.recusa("jogar", json!({}));
    assert!(erro.contains("não salvos (scripts/anda.rhai)"), "{erro}");
    // Nem salvou o que a pessoa não salvou.
    assert!(!t.mundo.resource::<Mcp>().para_o_editor.salvar_scripts);
    assert_eq!(
        std::fs::read_to_string(t.pasta.assets().join("scripts/anda.rhai")).unwrap(),
        ANDA
    );
    t.mundo
        .resource::<Mcp>()
        .publicar_nao_salvos(Default::default());

    t.recusa("jogar", json!({ "pausado": 1 }));
    t.recusa("jogar", json!({ "quadros": 1 }));
    assert_eq!(modo(&t), Modo::Editando);
    assert_eq!(cena_atual(&mut t), antes);
}

#[test]
fn um_play_da_pessoa_pode_ser_pausado_e_parado_mas_nada_se_edita() {
    let mut t = jogavel();
    let antes = cena_atual(&mut t);
    t.mundo.resource_mut::<Jogo>().iniciar(antes.clone());
    // Só o `jogar` se importa com o que está aberto no editor.
    t.mundo.resource_mut::<Mcp>().ocupado = Some("há uma janela aberta no editor");
    assert_eq!(t.dados("pausar", json!({}))["modo"], "pausado");
    t.dados("avancar", json!({ "quadros": 3 }));
    for (nome, argumentos) in super::escrita::todas() {
        let erro = t.recusa(nome, argumentos);
        assert!(erro.contains("Play"), "{nome}: {erro}");
    }
    assert_eq!(t.dados("parar", json!({}))["modo"], "editando");
    assert_eq!(cena_atual(&mut t), antes);
}

/// Pede sem passar pelo servidor, para mexer no jogo antes da resposta.
fn pedir(t: &mut Teste, nome: &str, argumentos: Value) -> mpsc::Receiver<Result<Retorno, String>> {
    let (envia, recebe) = mpsc::sync_channel(1);
    play::executar(&mut t.mundo, nome, &argumentos, envia, Instant::now());
    recebe
}

fn recebido(canal: &mpsc::Receiver<Result<Retorno, String>>) -> Value {
    match canal.try_recv() {
        Ok(Ok(Retorno::Json(valor))) => valor,
        _ => panic!("sem resposta"),
    }
}

#[test]
fn um_avanco_interrompido_ou_atrasado_responde_com_o_que_andou() {
    let mut t = jogavel();
    t.dados("jogar", json!({ "pausado": true }));

    let canal = pedir(&mut t, "avancar", json!({ "quadros": 60 }));
    assert!(canal.try_recv().is_err());
    assert!(t.mundo.resource::<Jogo>().avancando());
    // Outro avanço espera a vez.
    let outro = pedir(&mut t, "avancar", json!({}));
    assert!(matches!(outro.try_recv(), Ok(Err(e)) if e.contains("em andamento")));
    // A pessoa continuou o jogo pelo botão.
    t.mundo.resource_mut::<Jogo>().alternar_pausa();
    play::responder_esperas(&mut t.mundo);
    let r = recebido(&canal);
    assert_eq!(
        (&r["modo"], &r["quadros_avancados"]),
        (&json!("jogando"), &json!(0))
    );

    // O prazo (já vencido) acaba com o que faltava.
    t.mundo.resource_mut::<Jogo>().alternar_pausa();
    let canal = pedir(&mut t, "avancar", json!({ "quadros": 60 }));
    std::thread::sleep(std::time::Duration::from_millis(2));
    play::responder_esperas(&mut t.mundo);
    let r = recebido(&canal);
    assert!(r["aviso"].is_string(), "{r}");
    assert!(!t.mundo.resource::<Jogo>().avancando());

    // Desligar o servidor solta quem esperava.
    let canal = pedir(&mut t, "avancar", json!({ "quadros": 60 }));
    t.mundo.resource_mut::<Mcp>().desligar();
    assert!(matches!(
        canal.try_recv(),
        Err(mpsc::TryRecvError::Disconnected)
    ));
}

/// Conta o que o jogador faz.
const JOGA: &str = "fn ao_iniciar(obj) { obj.apertos = 0; obj.soltas = 0; obj.girou = 0.0; obj }
fn atualizar(obj, dt, jogo) {
    obj.andando = jogo.acao.frente;
    if jogo.apertou_acao.pular { obj.apertos += 1; }
    if jogo.soltou_acao.pular { obj.soltas += 1; }
    obj.girou += jogo.mouse.dx;
    obj.mirando = jogo.mouse.esquerdo;
    obj.ponteiro = jogo.mouse.x;
    obj.eixo = jogo.controle.lx;
    obj
}";

fn variaveis(t: &mut Teste) -> Value {
    t.dados("ler_objeto", json!({ "id": 0 }))["play"]["variaveis"].clone()
}

#[test]
fn a_ia_joga_segurando_acoes_e_entradas() {
    let mut t = jogavel();
    gravar(&t, "scripts/anda.rhai", JOGA);
    t.dados("jogar", json!({ "pausado": true }));
    t.dados("avancar", json!({}));
    let r = t.dados(
        "avancar",
        json!({ "quadros": 5, "segurar": ["frente", "pular", "lstick_direita"],
                "mouse": { "dx": 2, "x": 40 } }),
    );
    assert!(mensagens(&r).contains("segurando"), "{r}");
    let v = variaveis(&mut t);
    assert_eq!(
        (&v["andando"], &v["apertos"], &v["soltas"]),
        (&json!(true), &json!(1), &json!(0)),
        "{v}"
    );
    assert_eq!((&v["girou"], &v["ponteiro"]), (&json!(10.0), &json!(40.0)));
    assert_eq!(v["eixo"], 1.0);

    // O que se repete continua segurado; o resto é solto, e o script vê.
    t.dados(
        "avancar",
        json!({ "quadros": 3, "segurar": ["frente", "pular"] }),
    );
    assert_eq!(variaveis(&mut t)["apertos"], 1);
    t.dados(
        "avancar",
        json!({ "quadros": 2, "segurar": ["mouse_esquerdo"] }),
    );
    let v = variaveis(&mut t);
    assert_eq!(
        (&v["andando"], &v["soltas"], &v["mirando"]),
        (&json!(false), &json!(1), &json!(true)),
        "{v}"
    );
    t.dados("avancar", json!({ "segurar": ["pular"] }));
    assert_eq!(variaveis(&mut t)["apertos"], 2);
    t.dados("avancar", json!({}));
    assert_eq!(variaveis(&mut t)["soltas"], 2);

    // Nada pedido errado anda um quadro sequer.
    let antes = t.mundo.resource::<Jogo>().passos();
    for (pedido, motivo) in [
        (json!({ "segurar": ["voar"] }), "voar"),
        (json!({ "segurar": "frente" }), "lista"),
        (json!({ "mouse": { "z": 1 } }), "z"),
        (json!({ "clicar": "Ninguém" }), "Ninguém"),
    ] {
        let erro = t.recusa("avancar", pedido);
        assert!(erro.contains(motivo), "{erro}");
    }
    assert_eq!(t.mundo.resource::<Jogo>().passos(), antes);

    // Quem continua o jogo joga com os aparelhos dele.
    t.dados("avancar", json!({ "segurar": ["frente"] }));
    t.dados("pausar", json!({ "pausado": false }));
    t.dados("pausar", json!({ "pausado": true }));
    assert_eq!(variaveis(&mut t)["andando"], false);
    let entradas = t.mundo.resource::<crate::entrada::Entradas>();
    assert_eq!(entradas.simulada(), None);
}
