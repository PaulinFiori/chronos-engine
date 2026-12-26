//! Controle do Play: `jogar`, `pausar`, `avancar` e `parar`. Não alteram o
//! projeto nem entram no desfazer. Alguns só respondem alguns quadros depois.

use std::{sync::mpsc, time::Instant};

use bevy::{ecs::system::RunSystemOnce, prelude::*};
use serde_json::{Map, Value, json};

use super::{
    Mcp,
    mundo::{Retorno, nome_do_modo, retrato},
};
use crate::{
    cena::{self, DadosDaCena, Instantaneo},
    console::Console,
    fisica::Mundo,
    jogo::{Jogo, Modo},
    parentesco,
    scripts::Scripts,
};

const MAIS_QUADROS: u64 = 120;

type Resposta = mpsc::SyncSender<Result<Retorno, String>>;

/// O que falta para responder.
#[derive(Clone, Copy)]
enum Ate {
    Ja,
    /// O primeiro quadro simulado depois deste, ou o jogo sair de "jogando".
    PrimeiroQuadro(u64),
    /// O fim do avanço pedido quando o jogo estava neste quadro.
    Avanco(u64),
    /// Um update inteiro, para a física e o som do Play serem desmontados.
    ProximoUpdate,
}

pub struct Espera {
    ate: Ate,
    /// As mensagens do Console da resposta são as escritas depois desta marca.
    marca: u64,
    prazo: Instant,
    resposta: Resposta,
}

pub fn executar(
    world: &mut World,
    nome: &str,
    argumentos: &Value,
    resposta: Resposta,
    prazo: Instant,
) {
    let marca = if nome == "jogar" {
        world.resource::<Console>().escritas()
    } else {
        world.resource::<Mcp>().console_lido
    };
    match comandar(world, nome, argumentos) {
        Ok(ate) => {
            let espera = Espera {
                ate,
                marca,
                prazo,
                resposta,
            };
            if matches!(ate, Ate::Ja) {
                responder(world, espera, false);
            } else {
                world.resource_mut::<Mcp>().esperas.push(espera);
            }
        }
        // Quem pediu pode já ter desistido.
        Err(erro) => drop(resposta.send(Err(erro))),
    }
}

/// Atende os comandos que esperavam quadros.
pub fn responder_esperas(world: &mut World) {
    let esperas = std::mem::take(&mut world.resource_mut::<Mcp>().esperas);
    for espera in esperas {
        let jogo = world.resource::<Jogo>();
        let pronto = match espera.ate {
            Ate::Ja | Ate::ProximoUpdate => true,
            Ate::PrimeiroQuadro(antes) => jogo.passos() > antes || jogo.modo != Modo::Jogando,
            Ate::Avanco(_) => !jogo.avancando(),
        };
        if pronto {
            responder(world, espera, false);
        } else if Instant::now() > espera.prazo {
            responder(world, espera, true);
        } else {
            world.resource_mut::<Mcp>().esperas.push(espera);
        }
    }
}

/// Onde o depurador pausou o jogo, se pausou.
pub fn ponto_de_parada(world: &World) -> Option<Value> {
    if !world.resource::<Jogo>().rodando() {
        return None;
    }
    let parada = world.resource::<Scripts>().parada()?;
    Some(json!({
        "arquivo": parada.arquivo,
        "linha": parada.passos.first()?.linha,
        "objeto": parada.objeto,
    }))
}

fn responder(world: &mut World, espera: Espera, atrasou: bool) {
    let mut saida = json!({});
    if let Ate::Avanco(antes) = espera.ate {
        let mut jogo = world.resource_mut::<Jogo>();
        // Quem passou do prazo não deixa quadros para depois.
        if atrasou && jogo.modo == Modo::Pausado {
            jogo.avancar(0);
        }
        saida["quadros_avancados"] = json!(jogo.passos().saturating_sub(antes));
    }
    if atrasou {
        saida["aviso"] = json!("o editor está lento ou minimizado e não terminou a tempo");
    }
    saida["modo"] = json!(nome_do_modo(world.resource::<Jogo>().modo));
    if let Some(parada) = ponto_de_parada(world) {
        saida["ponto_de_parada"] = parada;
    }
    let console = world.resource::<Console>();
    saida["mensagens"] = json!(console.desde(espera.marca));
    let lido = console.escritas();
    world.resource_mut::<Mcp>().console_lido = lido;
    let _ = espera.resposta.send(Ok(Retorno::Json(saida)));
}

fn avisar(world: &mut World, mensagem: impl std::fmt::Display) {
    world
        .resource_mut::<Console>()
        .escrever(format!("IA: {mensagem}"));
}

fn booleano(argumentos: &Map<String, Value>, nome: &str) -> Result<Option<bool>, String> {
    match argumentos.get(nome) {
        None | Some(Value::Null) => Ok(None),
        Some(valor) => valor
            .as_bool()
            .map(Some)
            .ok_or_else(|| format!("\"{nome}\" precisa ser true ou false")),
    }
}

fn comandar(world: &mut World, nome: &str, argumentos: &Value) -> Result<Ate, String> {
    if !world.resource::<Mcp>().permitir_alteracoes {
        return Err("controle do Play não permitido: peça para a pessoa marcar \
                    \"Permitir alterações\" em Editar > Acesso para IAs (MCP)"
            .into());
    }
    let vazio = Map::new();
    let argumentos = match argumentos {
        Value::Null => &vazio,
        Value::Object(mapa) => mapa,
        _ => return Err("os argumentos precisam ser um objeto".into()),
    };
    let aceito = match nome {
        "jogar" | "pausar" => Some("pausado"),
        "avancar" => Some("quadros"),
        _ => None,
    };
    if let Some(sobra) = argumentos.keys().find(|k| Some(k.as_str()) != aceito) {
        return Err(format!("argumento desconhecido: \"{sobra}\""));
    }
    if nome == "jogar" {
        return jogar(world, booleano(argumentos, "pausado")?.unwrap_or(false));
    }
    if !world.resource::<Jogo>().rodando() {
        return Err("o jogo não está no Play; use jogar antes".into());
    }
    match nome {
        "pausar" => pausar(world, booleano(argumentos, "pausado")?),
        "avancar" => avancar(world, argumentos.get("quadros")),
        "parar" => parar(world),
        _ => Err(format!("ferramenta desconhecida: {nome}")),
    }
}

/// O mesmo que o botão de Play, sem salvar os scripts da pessoa.
fn jogar(world: &mut World, pausado: bool) -> Result<Ate, String> {
    let mcp = world.resource::<Mcp>();
    if world.resource::<Jogo>().rodando() {
        return Err("o jogo já está no Play".into());
    }
    if let Some(motivo) = mcp.ocupado {
        return Err(format!("{motivo}; tente de novo depois"));
    }
    let pendentes: Vec<String> = mcp
        .nao_salvos
        .read()
        .map(|t| t.keys().cloned().collect())
        .unwrap_or_default();
    if !pendentes.is_empty() {
        return Err(format!(
            "há scripts não salvos ({}); peça para a pessoa salvar antes",
            pendentes.join(", ")
        ));
    }
    let cena = retrato(world)?.0;
    // Nada do Play anterior passa para este, mesmo que o editor ainda não tenha
    // desenhado um quadro depois do Parar.
    world
        .run_system_once(|mut commands: Commands, mut mundo: ResMut<Mundo>| {
            mundo.recomecar(&mut commands);
        })
        .map_err(|e| e.to_string())?;
    world.resource_mut::<Scripts>().reiniciar();
    let mut jogo = world.resource_mut::<Jogo>();
    jogo.iniciar(cena);
    if pausado {
        jogo.alternar_pausa();
    }
    world.resource_mut::<Mcp>().para_o_editor.play = Some(true);
    avisar(
        world,
        if pausado {
            "deu Play, pausado"
        } else {
            "deu Play"
        },
    );
    Ok(if pausado {
        Ate::Ja
    } else {
        Ate::PrimeiroQuadro(0)
    })
}

fn pausar(world: &mut World, pedido: Option<bool>) -> Result<Ate, String> {
    let mut jogo = world.resource_mut::<Jogo>();
    let pausado = jogo.modo == Modo::Pausado;
    let pausar = pedido.unwrap_or(!pausado);
    // Interrompe um avanço em andamento.
    jogo.avancar(0);
    if pausar != pausado {
        jogo.alternar_pausa();
    }
    let passos = jogo.passos();
    if pausar {
        avisar(world, "pausou o jogo");
        Ok(Ate::Ja)
    } else {
        world.resource::<Scripts>().continuar();
        avisar(world, "continuou o jogo");
        Ok(Ate::PrimeiroQuadro(passos))
    }
}

fn avancar(world: &mut World, quadros: Option<&Value>) -> Result<Ate, String> {
    let quadros = match quadros {
        None | Some(Value::Null) => 1,
        Some(valor) => valor
            .as_u64()
            .filter(|n| (1..=MAIS_QUADROS).contains(n))
            .ok_or_else(|| format!("\"quadros\" vai de 1 a {MAIS_QUADROS}"))?,
    };
    let jogo = world.resource::<Jogo>();
    if jogo.modo != Modo::Pausado {
        return Err("pause o jogo antes de avançar quadros".into());
    }
    if jogo.avancando() {
        return Err("já há um avanço em andamento".into());
    }
    let passos = jogo.passos();
    world.resource::<Scripts>().continuar();
    world.resource_mut::<Jogo>().avancar(quadros as u32);
    // O número do quadro evita que o Console junte dois avanços iguais.
    avisar(
        world,
        format_args!("avançando {quadros} quadro(s) a partir do {passos}"),
    );
    Ok(Ate::Avanco(passos))
}

/// Restaura aqui mesmo: o que vier depois já encontra a cena de antes.
fn parar(world: &mut World) -> Result<Ate, String> {
    if let Some(cena) = world.resource_mut::<Jogo>().encerrar() {
        world
            .run_system_once_with(
                |In(cena): In<Instantaneo>, mut commands: Commands, objetos: DadosDaCena| {
                    cena::restaurar(&mut commands, &objetos, &cena);
                },
                cena,
            )
            .map_err(|e| e.to_string())?;
        world
            .run_system_once(parentesco::seguir_pais)
            .map_err(|e| e.to_string())?;
    }
    world.resource_mut::<Mcp>().para_o_editor.play = Some(false);
    avisar(world, "parou o jogo");
    Ok(Ate::ProximoUpdate)
}
