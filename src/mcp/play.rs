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
    cena::{self, DadosDaCena, Instantaneo, NaCena, Tipo},
    config::ConfigDoProjeto,
    console::Console,
    entrada::{self, Entradas, MouseSimulado, Simulada},
    fisica::Mundo,
    jogo::{Jogo, Modo},
    opcoes::Opcoes,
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
        let mut entradas = world.resource_mut::<Entradas>();
        if let Some(nome) = entradas.simulada_mut().and_then(|s| s.sem_alvo.take()) {
            saida["clique"] = json!(format!(
                "\"{nome}\" não está à mostra, está desativado ou está coberto: nada foi clicado"
            ));
        }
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

pub(super) fn booleano(
    argumentos: &Map<String, Value>,
    nome: &str,
) -> Result<Option<bool>, String> {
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
    let aceitos: &[&str] = match nome {
        "jogar" | "pausar" => &["pausado"],
        "avancar" => &["quadros", "segurar", "mouse", "clicar"],
        _ => &[],
    };
    if let Some(sobra) = argumentos.keys().find(|k| !aceitos.contains(&k.as_str())) {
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
        "avancar" => avancar(world, argumentos),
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

/// O que segurar: nomes do mapa de entrada ("pular") ou de entradas ("espaco").
fn seguradas(world: &World, pedido: &Value) -> Result<Vec<String>, String> {
    const FORMATO: &str = "\"segurar\" é uma lista de textos, como [\"frente\", \"espaco\"]";
    let trocadas = world.get_resource::<Opcoes>().map(|o| &o.acoes);
    let do_projeto = world.get_resource::<ConfigDoProjeto>().map(|c| &c.acoes);
    let acoes = trocadas
        .filter(|a| !a.is_empty())
        .or(do_projeto)
        .map_or(&[][..], |a| a);
    let mut entradas = Vec::new();
    for nome in pedido.as_array().ok_or(FORMATO)? {
        let nome = nome.as_str().ok_or(FORMATO)?;
        // Uma ação vale pela primeira entrada dela; o nome da ação ganha do da
        // tecla ("esquerda" é as duas coisas).
        if let Some(acao) = acoes.iter().find(|a| a.nome == nome) {
            let entrada = acao
                .entradas
                .first()
                .ok_or_else(|| format!("a ação \"{nome}\" não tem nenhuma entrada"))?;
            entradas.push(entrada.clone());
        } else if entrada::existe(nome) {
            entradas.push(nome.to_string());
        } else {
            let nomes: Vec<&str> = acoes.iter().map(|a| a.nome.as_str()).collect();
            return Err(format!(
                "não há a ação nem a entrada \"{nome}\"; ações do projeto: {}; entradas: \
                 a a z, 0 a 9, espaco, shift, ctrl, enter, esc, cima, baixo, esquerda, direita, \
                 mouse_esquerdo, mouse_direito, controle_a, lstick_cima...",
                nomes.join(", ")
            ));
        }
    }
    Ok(entradas)
}

fn mouse(pedido: &Value) -> Result<MouseSimulado, String> {
    const CAMPOS: [&str; 5] = ["x", "y", "dx", "dy", "rolagem"];
    let mapa = pedido
        .as_object()
        .ok_or("\"mouse\" é um objeto com x, y, dx, dy e rolagem, todos opcionais")?;
    if let Some(sobra) = mapa.keys().find(|k| !CAMPOS.contains(&k.as_str())) {
        return Err(format!("\"mouse\" não tem \"{sobra}\""));
    }
    let mut valores = [0.0; 5];
    for (valor, campo) in valores.iter_mut().zip(CAMPOS) {
        if let Some(pedido) = mapa.get(campo) {
            *valor = pedido
                .as_f64()
                .ok_or_else(|| format!("\"mouse.{campo}\" precisa ser um número"))?
                as f32;
        }
    }
    let [x, y, dx, dy, rolagem] = valores;
    Ok(MouseSimulado {
        posicao: Vec2::new(x, y),
        movimento: Vec2::new(dx, dy),
        rolagem,
    })
}

/// O que o avanço simula; `None` se nada foi pedido.
fn simulada(
    world: &mut World,
    argumentos: &Map<String, Value>,
) -> Result<Option<Simulada>, String> {
    let pedido = |nome: &str| argumentos.get(nome).filter(|v| !v.is_null());
    let (segurar, do_mouse, clicar) = (pedido("segurar"), pedido("mouse"), pedido("clicar"));
    if segurar.is_none() && do_mouse.is_none() && clicar.is_none() {
        // Solta o que o avanço anterior segurava.
        let havia = world.resource::<Entradas>().simulada().is_some();
        return Ok(havia.then(Simulada::default));
    }
    let clicar = match clicar {
        None => None,
        Some(nome) => {
            let nome = nome.as_str().ok_or("\"clicar\" é o nome do elemento")?;
            let mut objetos = world.query_filtered::<(&Name, &Tipo), With<NaCena>>();
            let mut achados = objetos.iter(world).filter(|o| o.0.as_str() == nome);
            match achados.next() {
                None => return Err(format!("não há objeto \"{nome}\"")),
                Some((_, tipo)) if !tipo.e_clicavel() => {
                    return Err(format!(
                        "\"{nome}\" não é Botao, Barra, Caixa de marcar nem Lista; para clicar \
                         no mundo, use mouse e segure mouse_esquerdo"
                    ));
                }
                Some(_) => Some(nome.to_string()),
            }
        }
    };
    Ok(Some(Simulada {
        seguradas: segurar.map_or(Ok(Vec::new()), |s| seguradas(world, s))?,
        mouse: do_mouse.map(mouse).transpose()?,
        clicar,
        sem_alvo: None,
    }))
}

fn avancar(world: &mut World, argumentos: &Map<String, Value>) -> Result<Ate, String> {
    let quadros = match argumentos.get("quadros") {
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
    let simulada = simulada(world, argumentos)?;
    let mut descricao = String::new();
    if let Some(s) = &simulada {
        if !s.seguradas.is_empty() {
            descricao += &format!(", segurando {}", s.seguradas.join(" e "));
        }
        if let Some(nome) = &s.clicar {
            descricao += &format!(", clicando em {nome}");
        }
    }
    world.resource_mut::<Entradas>().simular(simulada);
    world.resource::<Scripts>().continuar();
    world.resource_mut::<Jogo>().avancar(quadros as u32);
    // O número do quadro evita que o Console junte dois avanços iguais.
    avisar(
        world,
        format_args!("avançando {quadros} quadro(s) a partir do {passos}{descricao}"),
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
