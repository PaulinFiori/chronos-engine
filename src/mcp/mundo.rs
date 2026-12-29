//! O que as ferramentas pedem ao mundo do Bevy, no fim do quadro. Aqui só se
//! lê; o que altera está em `escrita.rs`.

use std::{collections::HashMap, sync::mpsc, time::Instant};

use bevy::{
    ecs::system::RunSystemOnce,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::PrimaryWindow,
};
use image::DynamicImage;
use rhai::Dynamic;
use serde_json::{Map, Value, json};

use super::{Mcp, escrita, play};
use crate::{
    audio::{Grupo, Mesa, Som},
    cena::{ArquivoDaCena, DadosDaCena, Instantaneo, Objeto, capturar, posicionar},
    config::ConfigDoProjeto,
    console::Console,
    editor::vista::AreaDaVista,
    fisica::Mundo,
    jogo::{Jogo, Modo},
    luz::Luz,
    projeto::Projeto,
    scripts::Scripts,
};

pub enum Consulta {
    Estado,
    Objetos,
    Objeto {
        id: Option<u32>,
        nome: Option<String>,
    },
    /// As últimas mensagens do Console.
    Console(usize),
    Vista,
    /// A sessão de rede do Play.
    Rede,
    /// Uma ferramenta que altera o projeto.
    Alterar {
        ferramenta: String,
        argumentos: Value,
    },
    /// Uma ferramenta que controla o Play.
    Play {
        ferramenta: String,
        argumentos: Value,
    },
}

pub struct Vista {
    /// A janela inteira.
    pub imagem: DynamicImage,
    /// Onde está a vista: x, y, largura e altura em pixels.
    pub area: [u32; 4],
    pub modo: String,
}

pub enum Retorno {
    Json(Value),
    Vista(Box<Vista>),
}

pub struct Pedido {
    pub consulta: Consulta,
    pub resposta: mpsc::SyncSender<Result<Retorno, String>>,
    /// Depois disso, quem pediu já desistiu: não se altera mais nada.
    pub prazo: Instant,
}

pub fn atender(world: &mut World, pedido: Pedido) {
    let Pedido {
        consulta,
        resposta,
        prazo,
    } = pedido;
    let resultado = match consulta {
        // A imagem só chega daqui a alguns quadros.
        Consulta::Vista => match pedir_captura(world, resposta.clone()) {
            Ok(()) => return,
            Err(erro) => Err(erro),
        },
        Consulta::Estado => Ok(estado(world)),
        Consulta::Objetos => objetos(world),
        Consulta::Rede => Ok(rede(world)),
        Consulta::Objeto { id, nome } => objeto(world, id, nome.as_deref()),
        Consulta::Console(ultimas) => Ok(console(world, ultimas)),
        Consulta::Alterar {
            ferramenta,
            argumentos,
        } => {
            if Instant::now() > prazo {
                return;
            }
            escrita::executar(world, &ferramenta, &argumentos)
        }
        Consulta::Play {
            ferramenta,
            argumentos,
        } => {
            if Instant::now() <= prazo {
                play::executar(world, &ferramenta, &argumentos, resposta, prazo);
            }
            return;
        }
    };
    // Quem pediu pode já ter desistido.
    let _ = resposta.send(resultado.map(Retorno::Json));
}

pub(super) fn nome_do_modo(modo: Modo) -> &'static str {
    match modo {
        Modo::Editando => "editando",
        Modo::Jogando => "jogando",
        Modo::Pausado => "pausado",
    }
}

fn pedir_captura(
    world: &mut World,
    resposta: mpsc::SyncSender<Result<Retorno, String>>,
) -> Result<(), String> {
    let area = world
        .get_resource::<AreaDaVista>()
        .and_then(|a| a.0)
        .ok_or("a vista não está à mostra no editor")?;
    let mut janelas = world.query_filtered::<&Window, With<PrimaryWindow>>();
    let escala = janelas
        .single(world)
        .map_err(|_| "sem janela".to_string())?
        .scale_factor();
    let de = (Vec2::new(area.min.x, area.min.y) * escala).as_uvec2();
    let ate = (Vec2::new(area.max.x, area.max.y) * escala).as_uvec2();
    let medida = ate.saturating_sub(de);
    let area = [de.x, de.y, medida.x, medida.y];
    let modo = nome_do_modo(world.resource::<Jogo>().modo).to_string();
    world
        .spawn(Screenshot::primary_window())
        .observe(move |capturada: On<ScreenshotCaptured>| {
            let vista = capturada
                .image
                .clone()
                .try_into_dynamic()
                .map(|imagem| {
                    Retorno::Vista(Box::new(Vista {
                        imagem,
                        area,
                        modo: modo.clone(),
                    }))
                })
                .map_err(|e| e.to_string());
            let _ = resposta.send(vista);
        });
    Ok(())
}

pub(super) fn retrato(world: &mut World) -> Result<(Instantaneo, HashMap<u32, Entity>), String> {
    world
        .run_system_once(|objetos: DadosDaCena| {
            let entidades = objetos.iter().map(|o| (o.1.0, o.0)).collect();
            (capturar(&objetos), entidades)
        })
        .map_err(|e| e.to_string())
}

/// O retrato não guarda a posição de quem segue um osso, para a cena não ficar
/// sempre "não salva". Para ler, vale onde o objeto está agora.
fn onde_esta(world: &World, entidade: Entity, objeto: &Objeto) -> Objeto {
    let mut objeto = objeto.clone();
    if objeto.no_osso.is_some()
        && let Some(transform) = world.get::<Transform>(entidade)
    {
        posicionar(&mut objeto, transform);
    }
    objeto
}

/// Um valor de script em JSON.
fn de_dynamic(valor: &Dynamic) -> Value {
    if let Ok(b) = valor.as_bool() {
        json!(b)
    } else if let Ok(n) = valor.as_int() {
        json!(n)
    } else if let Ok(n) = valor.as_float() {
        json!(n)
    } else if valor.is_string() {
        json!(valor.to_string())
    } else if valor.is_unit() {
        Value::Null
    } else if let Some(lista) = valor.read_lock::<rhai::Array>() {
        lista.iter().map(de_dynamic).collect()
    } else if let Some(mapa) = valor.read_lock::<rhai::Map>() {
        mapa_de(&mapa)
    } else {
        json!(format!("{valor:?}"))
    }
}

fn mapa_de(mapa: &rhai::Map) -> Value {
    let itens: Map<String, Value> = mapa
        .iter()
        .map(|(chave, valor)| (chave.to_string(), de_dynamic(valor)))
        .collect();
    Value::Object(itens)
}

/// Sessão, jogadores, estado compartilhado e tráfego. Dos segredos saem só as
/// chaves de cada jogador, não os valores.
fn rede(world: &mut World) -> Value {
    let (condicao, trafego) = world
        .get_resource::<crate::rede::Rede>()
        .map(|r| r.controle.ler())
        .unwrap_or_default();
    let Some(scripts) = world.get_resource::<Scripts>() else {
        return json!({ "ativa": false });
    };
    scripts.rede(|r| {
        let jogadores: Vec<Value> = r
            .jogadores
            .iter()
            .map(|j| {
                json!({
                    "id": j.id, "nome": j.nome, "pronto": j.pronto, "bot": j.bot,
                    "conectado": j.conectado, "ping_ms": j.ping_ms,
                })
            })
            .collect();
        let estado: serde_json::Map<String, Value> = r
            .estado
            .iter()
            .map(|(chave, valor)| (chave.clone(), valor_em_json(valor)))
            .collect();
        let privados: serde_json::Map<String, Value> = r
            .privados
            .iter()
            .map(|(j, chaves)| {
                let chaves: Vec<&String> = chaves.keys().collect();
                (j.to_string(), json!(chaves))
            })
            .collect();
        json!({
            "ativa": r.ativa,
            "modo": r.modo,
            "conectado": r.conectado,
            "eu": r.eu,
            "iniciada": r.iniciada,
            "sala": r.nome_da_sala,
            "codigo": r.codigo,
            "erro": r.erro,
            "ping_ms": r.ping,
            "jogadores": jogadores,
            "estado": estado,
            "chaves_privadas": privados,
            "trafego": {
                "bytes_enviados": trafego.enviados,
                "bytes_recebidos": trafego.recebidos,
                "pacotes_enviados": trafego.pacotes_enviados,
                "pacotes_recebidos": trafego.pacotes_recebidos,
            },
            "simulacao": {
                "atraso_ms": condicao.atraso_ms,
                "variacao_ms": condicao.variacao_ms,
                "perda": condicao.perda,
            },
        })
    })
}

fn valor_em_json(valor: &chronos_rede::Valor) -> Value {
    use chronos_rede::Valor as V;
    match valor {
        V::Nada => Value::Null,
        V::Logico(b) => json!(b),
        V::Inteiro(n) => json!(n),
        V::Real(n) => json!(n),
        V::Texto(t) => json!(t),
        V::Lista(itens) => itens.iter().map(valor_em_json).collect(),
        V::Mapa(mapa) => Value::Object(
            mapa.iter()
                .map(|(c, v)| (c.clone(), valor_em_json(v)))
                .collect(),
        ),
    }
}

fn estado(world: &mut World) -> Value {
    let cena_atual = retrato(world).map(|r| r.0).unwrap_or_default();
    let projeto = world.resource::<Projeto>();
    let arquivo = world.resource::<ArquivoDaCena>();
    let jogo = world.resource::<Jogo>();
    // No Play, o que se salva é a cena de antes dele.
    let editada = jogo.cena_antes_do_play().unwrap_or(&cena_atual);
    let nao_salvos: Vec<String> = world
        .get_resource::<Mcp>()
        .and_then(|m| m.nao_salvos.read().ok())
        .map(|t| t.keys().cloned().collect())
        .unwrap_or_default();
    let mut saida = json!({
        "alteracoes_permitidas": world
            .get_resource::<Mcp>()
            .is_some_and(|m| m.permitir_alteracoes),
        "projeto": world.resource::<ConfigDoProjeto>().nome,
        "cena": projeto.relativo(&arquivo.caminho),
        "cena_salva": arquivo.salvo.as_ref() == Some(&editada.cena()),
        "cena_do_play": jogo.cena_do_play,
        "modo": nome_do_modo(jogo.modo),
        "escala_do_tempo": jogo.escala_do_tempo,
        "globais": mapa_de(&world.resource::<Scripts>().globais.ler()),
        "scripts_nao_salvos": nao_salvos,
    });
    if world.resource::<Jogo>().rodando() {
        saida["sons"] = sons(world);
    }
    if let Some(parada) = play::ponto_de_parada(world) {
        saida["ponto_de_parada"] = parada;
    }
    if let Some(luz) = world.get_resource::<Luz>() {
        saida["luz"] = json!({
            "calculada": luz.tem_atlas(),
            "calculando": luz.andamento(),
            "objetos_mudados_desde_o_calculo": luz.velhos,
        });
    }
    if let Some(d) = world.get_resource::<crate::registro::Desempenho>() {
        saida["desempenho"] = json!({
            "fps": d.fps,
            "quadro_ms": d.ultimo_ms,
            "media_ms": d.media_ms,
            "pior_ms": d.pior_ms,
            "scripts_ms": d.scripts_ms,
            "objetos": d.objetos,
            "entidades": d.entidades,
            "malhas": d.malhas,
            "materiais": d.materiais,
            "imagens": d.imagens,
            "memoria_mb": d.memoria_mb,
        });
    }
    let exts = crate::editor::extensoes::listar(&world.resource::<Projeto>().raiz);
    if !exts.is_empty() {
        saida["extensoes"] = json!(exts
            .into_iter()
            .map(|e| json!({
                "arquivo": e.arquivo,
                "nome": e.nome,
                "descricao": e.descricao,
                "acoes": e.acoes.into_iter().map(|a| json!({ "id": a.id, "titulo": a.titulo })).collect::<Vec<_>>(),
                "erro": e.erro,
            }))
            .collect::<Vec<_>>());
    }
    if let Some(mut build) = world.get_resource_mut::<crate::exportar::EstadoDoBuild>() {
        build.atualizar();
        if let Some(reg) = build.ultimo() {
            let mut info = json!({
                "plataforma": reg.plataforma.chave(),
                "destino": reg.destino_exibicao,
            });
            match &reg.situacao {
                crate::exportar::SituacaoDoBuild::EmAndamento => {
                    info["estado"] = json!("em_andamento");
                }
                crate::exportar::SituacaoDoBuild::Concluido(exe) => {
                    info["estado"] = json!("concluido");
                    if let Some(nome) = exe.file_name().and_then(|n| n.to_str()) {
                        info["executavel"] = json!(format!("{}/{nome}", reg.destino_exibicao));
                    }
                }
                crate::exportar::SituacaoDoBuild::Erro(erro) => {
                    info["estado"] = json!("erro");
                    info["erro"] = json!(erro);
                }
            }
            saida["build"] = info;
        }
    }
    saida
}

/// O que está tocando: quem, o quê e com que volume em cada ouvido.
fn sons(world: &mut World) -> Value {
    let mesa = world.get_resource::<Mesa>();
    let grupos: serde_json::Map<String, Value> = Grupo::TODOS
        .into_iter()
        .map(|g| {
            let volume = mesa.map_or(1.0, |m| m.volume(g));
            (g.chave().into(), json!(arredondado(volume)))
        })
        .collect();
    let mut consulta = world.query::<&Som>();
    let tocando: Vec<Value> = consulta
        .iter(world)
        .map(|som| {
            let [esquerda, direita] = som.ouvidos();
            json!({
                "objeto": world.get::<Name>(som.dono).map(|n| n.to_string()),
                "arquivo": som.arquivo(),
                "grupo": som.grupo().chave(),
                "volume": arredondado(som.volume),
                "esquerda": arredondado(som.volume * esquerda),
                "direita": arredondado(som.volume * direita),
                "tom": arredondado(som.tom),
                "saindo": som.saindo(),
            })
        })
        .collect();
    json!({ "mixer_do_jogo": grupos, "tocando": tocando })
}

fn arredondado(v: f32) -> f64 {
    (f64::from(v) * 1000.0).round() / 1000.0
}

fn nome_do_tipo(objeto: &Objeto) -> String {
    let tipo = format!("{:?}", objeto.tipo);
    let fim = tipo.find([' ', '(', '{']).unwrap_or(tipo.len());
    tipo[..fim].to_string()
}

fn componentes(o: &Objeto) -> Vec<&'static str> {
    [
        ("material", o.material.is_some()),
        ("scripts", !o.scripts.is_empty()),
        ("fisica", o.fisica.is_some()),
        ("audio", o.audio.is_some()),
        ("animacao", o.animacao.is_some()),
        ("particulas", o.particulas.is_some()),
        ("logica", o.logica.is_some()),
        ("visual", o.visual.is_some()),
        ("prefab", o.prefab.is_some()),
    ]
    .into_iter()
    .filter_map(|(nome, tem)| tem.then_some(nome))
    .collect()
}

fn objetos(world: &mut World) -> Result<Value, String> {
    let (cena, entidades) = retrato(world)?;
    let lista: Vec<Value> = cena
        .0
        .iter()
        .map(|(id, o)| {
            let o = &onde_esta(world, entidades[id], o);
            json!({
                "id": id,
                "nome": o.nome,
                "pai": o.pai,
                "tipo": nome_do_tipo(o),
                "posicao": o.posicao,
                "componentes": componentes(o),
            })
        })
        .collect();
    Ok(json!({
        "modo": nome_do_modo(world.resource::<Jogo>().modo),
        "objetos": lista,
    }))
}

fn objeto(world: &mut World, id: Option<u32>, nome: Option<&str>) -> Result<Value, String> {
    let (cena, entidades) = retrato(world)?;
    let achados: Vec<&(u32, Objeto)> = cena
        .0
        .iter()
        .filter(|(n, o)| id.is_none_or(|id| *n == id) && nome.is_none_or(|nome| o.nome == nome))
        .collect();
    let (id, objeto) = match achados.as_slice() {
        [] => return Err("objeto não encontrado".into()),
        [um] => (um.0, &um.1),
        varios => {
            let ids: Vec<u32> = varios.iter().map(|o| o.0).collect();
            return Err(format!("há vários com esse nome; escolha pelo id: {ids:?}"));
        }
    };
    let entidade = entidades[&id];
    let atual = onde_esta(world, entidade, objeto);
    let mut saida = serde_json::to_value(&atual).map_err(|e| e.to_string())?;
    saida["id"] = json!(id);
    saida["tipo_nome"] = json!(nome_do_tipo(objeto));
    if let Some(pai) = objeto.pai {
        saida["pai_nome"] = json!(cena.0.iter().find(|o| o.0 == pai).map(|o| &o.1.nome));
    }
    if let Some(transform) = world.get::<Transform>(entidade) {
        let (y, x, z) = transform.rotation.to_euler(EulerRot::YXZ);
        // A ordem do Inspetor e dos scripts; `rotacao` é a do arquivo (XYZ).
        saida["rotacao_yxz"] = json!({
            "rot_x": x.to_degrees(), "rot_y": y.to_degrees(), "rot_z": z.to_degrees(),
        });
    }
    let jogo = world.resource::<Jogo>();
    saida["modo"] = json!(nome_do_modo(jogo.modo));
    if jogo.rodando()
        && let Some(estado) = world.resource::<Mundo>().estados.get(&entidade)
    {
        saida["play"] = json!({
            "velocidade": estado.velocidade.to_array(),
            "no_chao": estado.no_chao,
            "variaveis": mapa_de(&estado.variaveis),
        });
    }
    Ok(saida)
}

fn console(world: &mut World, ultimas: usize) -> Value {
    let mensagens = &world.resource::<Console>().0;
    let inicio = mensagens.len().saturating_sub(ultimas);
    json!({ "total": mensagens.len(), "mensagens": &mensagens[inicio..] })
}
