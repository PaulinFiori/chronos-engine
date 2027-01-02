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

use super::{
    Mcp,
    escrita::{self, objetos::ossos},
    play,
};
use crate::{
    animacao::{Clipes, quadros_de},
    audio::{Grupo, Mesa, Som},
    cena::{ArquivoDaCena, DadosDaCena, Instantaneo, Limites, Objeto, Tipo, capturar, posicionar},
    config::ConfigDoProjeto,
    console::Console,
    editor::{
        eventos,
        vista::{self, Aba, AreaDaVista, CameraDoEditor},
    },
    fisica::Mundo,
    jogo::{Jogo, Modo},
    luz::Luz,
    projeto::Projeto,
    scripts::Scripts,
};

pub enum Consulta {
    Estado,
    MetricasGraficas,
    Objetos,
    Objeto {
        id: Option<u32>,
        nome: Option<String>,
    },
    /// As últimas mensagens do Console.
    Console(usize),
    Vista(Olhar),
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

/// O que mostrar só durante a captura; vazio é a vista como está.
#[derive(Default)]
pub struct Olhar {
    pub aba: Option<Aba>,
    pub foco: Option<u32>,
    pub distancia: Option<f32>,
    /// Graus.
    pub giro: Option<f32>,
    pub inclinacao: Option<f32>,
}

impl Olhar {
    fn muda_a_camera(&self) -> bool {
        self.foco.is_some()
            || self.distancia.is_some()
            || self.giro.is_some()
            || self.inclinacao.is_some()
    }
}

/// Uma captura que espera a vista pedida aparecer, e o que devolver depois.
pub struct Captura {
    aba: Aba,
    camera: Option<CameraDoEditor>,
    /// `None` depois de pedida a imagem: falta só devolver a vista.
    resposta: Option<mpsc::SyncSender<Result<Retorno, String>>>,
    quadros: u8,
}

/// Quadros até a câmera, a interface e os efeitos da vista pedida aparecerem.
const QUADROS_ATE_A_VISTA: u8 = 6;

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
        Consulta::Vista(olhar) => match olhar_e_capturar(world, olhar, resposta.clone()) {
            Ok(()) => return,
            Err(erro) => Err(erro),
        },
        Consulta::Estado => Ok(estado(world)),
        Consulta::MetricasGraficas => Ok(metricas_graficas(world)),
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

/// Sem nada a mudar, captura já. Com aba ou foco, muda a vista, espera alguns
/// quadros e a devolve depois.
fn olhar_e_capturar(
    world: &mut World,
    olhar: Olhar,
    resposta: mpsc::SyncSender<Result<Retorno, String>>,
) -> Result<(), String> {
    if world.resource::<Mcp>().captura.is_some() {
        return Err("há outra captura em andamento; tente de novo".into());
    }
    if olhar.aba.is_none() && !olhar.muda_a_camera() {
        return pedir_captura(world, resposta);
    }
    if olhar.muda_a_camera() && olhar.aba == Some(Aba::Jogo) {
        return Err("foco, distancia, giro e inclinacao são da aba cena".into());
    }
    if let Some(motivo) = world.resource::<Mcp>().ocupado {
        return Err(format!("{motivo}; tente de novo depois"));
    }
    if world
        .get_resource::<AreaDaVista>()
        .is_none_or(|a| a.0.is_none())
    {
        return Err("a vista não está à mostra no editor".into());
    }
    let alvo = match olhar.foco {
        Some(id) => Some(caixa_de(world, id)?),
        None => None,
    };
    let mut camera_antes = None;
    if olhar.muda_a_camera() {
        let mut cameras = world.query::<(&mut CameraDoEditor, &mut Transform)>();
        let (mut camera, mut transform) = cameras
            .single_mut(world)
            .map_err(|_| "sem a câmera do editor".to_string())?;
        camera_antes = Some(camera.clone());
        camera.olhar(alvo, olhar.distancia, olhar.giro, olhar.inclinacao);
        *transform = camera.transform();
    }
    let mut aba = world.resource_mut::<Aba>();
    let aba_antes = *aba;
    *aba = olhar.aba.unwrap_or(Aba::Cena);
    // A vista da pessoa muda por um instante: o Console diz por quê.
    if (aba_antes != *aba || camera_antes.is_some())
        && let Some(mut console) = world.get_resource_mut::<Console>()
    {
        console.escrever("IA: capturou a vista (ela muda por um instante)");
    }
    world.resource_mut::<Mcp>().captura = Some(Captura {
        aba: aba_antes,
        camera: camera_antes,
        resposta: Some(resposta),
        quadros: QUADROS_ATE_A_VISTA,
    });
    Ok(())
}

/// Centro e tamanho (a diagonal) de um objeto no mundo.
fn caixa_de(world: &mut World, id: u32) -> Result<(Vec3, f32), String> {
    let mut objetos = world.query::<(&crate::cena::NaCena, &Transform, &Tipo, Option<&Limites>)>();
    let (_, transform, tipo, limites) = objetos
        .iter(world)
        .find(|o| o.0.0 == id)
        .ok_or_else(|| format!("não há objeto com id {id}"))?;
    let (centro, meia) = vista::caixa(tipo, limites).unwrap_or((Vec3::ZERO, Vec3::splat(0.5)));
    Ok((
        transform.transform_point(centro),
        (meia * 2.0 * transform.scale).length(),
    ))
}

/// Um update por vez: espera a vista, pede a imagem e devolve tudo.
pub fn continuar_captura(world: &mut World) {
    let Some(mut captura) = world.resource_mut::<Mcp>().captura.take() else {
        return;
    };
    captura.quadros = captura.quadros.saturating_sub(1);
    if captura.quadros > 0 {
        world.resource_mut::<Mcp>().captura = Some(captura);
        return;
    }
    if let Some(resposta) = captura.resposta.take() {
        match pedir_captura(world, resposta.clone()) {
            Ok(()) => {
                // A imagem é tirada no desenho deste quadro.
                captura.quadros = 2;
                world.resource_mut::<Mcp>().captura = Some(captura);
                return;
            }
            Err(erro) => drop(resposta.send(Err(erro))),
        }
    }
    *world.resource_mut::<Aba>() = captura.aba;
    if let Some(antes) = captura.camera {
        let mut cameras = world.query::<(&mut CameraDoEditor, &mut Transform)>();
        if let Ok((mut camera, mut transform)) = cameras.single_mut(world) {
            *transform = antes.transform();
            *camera = antes;
        }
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
        "pastas_liberadas": world
            .get_resource::<Mcp>()
            .map(|m| m.pastas_liberadas.iter().map(|p| p.display().to_string()).collect::<Vec<_>>())
            .unwrap_or_default(),
        "projeto": world.resource::<ConfigDoProjeto>().nome,
        "cena": projeto.relativo(&arquivo.caminho),
        "cena_salva": !editada.difere_de(arquivo.salvo.as_ref()),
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
            "avisos": luz.avisos,
        });
    }
    if let Some(d) = world.get_resource::<crate::registro::Desempenho>() {
        saida["desempenho"] = json!({
            "fps": d.fps,
            "fps_1_low": d.fps_1_low,
            "quadro_ms": d.ultimo_ms,
            "media_ms": d.media_ms,
            "p95_ms": d.p95_ms,
            "p99_ms": d.p99_ms,
            "pior_ms": d.pior_ms,
            "gpu_ms": d.gpu_ms,
            "scripts_ms": d.scripts_ms,
            "objetos": d.objetos,
            "entidades": d.entidades,
            "malhas": d.malhas,
            "materiais": d.materiais,
            "materiais_shader": d.materiais_shader,
            "imagens": d.imagens,
            "triangulos_visiveis": d.triangulos_visiveis,
            "draw_calls_estimados": d.draw_calls_estimados,
            "vram_texturas_estimada_mb": d.vram_texturas_estimada_mb,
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
                    if let Some((_, baixado, total)) = build.download_em_andamento() {
                        info["baixando_modelo"] = json!({ "bytes": baixado, "total": total });
                    }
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

fn metricas_graficas(world: &mut World) -> Value {
    let diag_modo = world
        .get_resource::<crate::editor::diagnostico::DiagnosticoVisual>()
        .map_or("Normal", |d| d.modo.nome());
    let Some(d) = world.get_resource::<crate::registro::Desempenho>() else {
        return json!({
            "disponivel": false,
            "modo_diagnostico": diag_modo,
        });
    };
    json!({
        "disponivel": true,
        "modo_diagnostico": diag_modo,
        "tempos_medidos": {
            "fps": d.fps,
            "fps_1_low": d.fps_1_low,
            "quadro_ms": d.ultimo_ms,
            "media_ms": d.media_ms,
            "p95_ms": d.p95_ms,
            "p99_ms": d.p99_ms,
            "pior_ms": d.pior_ms,
            "scripts_cpu_ms": d.scripts_ms,
            "render_cpu_ms": d.render_cpu_ms,
            "gpu_timestamp_ms": d.gpu_ms,
            "sombras_gpu_ms": d.sombras_gpu_ms,
            "pos_gpu_ms": d.pos_gpu_ms,
        },
        "geometria": {
            "objetos_visiveis": d.objetos_visiveis,
            "objetos_descartados": d.objetos_descartados,
            "triangulos_visiveis": d.triangulos_visiveis,
            "vertices_visiveis": d.vertices_visiveis,
            "draw_calls_estimados": d.draw_calls_estimados,
        },
        "recursos": {
            "objetos_cena": d.objetos,
            "entidades": d.entidades,
            "malhas": d.malhas,
            "materiais_pbr": d.materiais,
            "materiais_shader": d.materiais_shader,
            "imagens": d.imagens,
            "vram_texturas_estimada_mb": d.vram_texturas_estimada_mb,
            "memoria_gpu_total_mb": d.memoria_gpu_mb,
            "memoria_processo_mb": d.memoria_mb,
        },
        "cena": {
            "luzes_ativas": d.luzes_ativas,
            "luzes_com_sombra": d.luzes_com_sombra,
            "emissores_ativos": d.emissores_ativos,
            "particulas_vivas": d.particulas_vivas,
            "particulas_cpu": d.particulas_cpu,
            "particulas_gpu": d.particulas_gpu,
            "efeitos_pos_ativos": d.efeitos_pos_ativos,
        },
        "origem": {
            "gpu_timestamp_ms": if d.gpu_ms.is_some() { "medido_gpu" } else { "indisponivel_neste_driver" },
            "draw_calls_estimados": "estimativa_pre_batching",
            "vram_texturas_estimada_mb": "estimativa_cpu_imagens",
            "memoria_gpu_total_mb": "indisponivel_wgpu",
        },
    })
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
                "objeto": som.dono.and_then(|d| world.get::<Name>(d)).map(|n| n.to_string()),
                "avulso": som.dono.is_none(),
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

/// "Caixa", "LuzPontual": como o tipo se chama no arquivo.
pub(super) fn nome_do_tipo(tipo: &Tipo) -> String {
    let tipo = format!("{tipo:?}");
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
        ("navegacao", o.navegacao.is_some()),
        ("no_osso", o.no_osso.is_some()),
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
                "tipo": nome_do_tipo(&o.tipo),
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
    saida["tipo_nome"] = json!(nome_do_tipo(&objeto.tipo));
    if let Some(pai) = objeto.pai {
        saida["pai_nome"] = json!(cena.0.iter().find(|o| o.0 == pai).map(|o| &o.1.nome));
    }
    if let Tipo::Modelo { arquivo } = &objeto.tipo {
        // O arquivo carrega aos poucos: sem ele não há nomes a mostrar.
        let animacoes = world
            .get_resource::<Clipes>()
            .and_then(|c| c.0.get(arquivo).cloned());
        let ossos = ossos(world, entidade);
        saida["modelo"] = json!({
            "carregado": ossos.is_some(),
            "animacoes": animacoes.iter().flat_map(|a| a.iter())
                .map(|a| json!({ "nome": a.nome, "quadros": quadros_de(a.duracao) }))
                .collect::<Vec<_>>(),
            "ossos": ossos.unwrap_or_default(),
        });
    }
    if let Some(limites) = world.get::<Limites>(entidade) {
        saida["caixa"] = json!({
            "centro": limites.centro.to_array(),
            "tamanho": (limites.meia * 2.0).to_array(),
        });
    }
    let fontes = eventos::Fontes {
        tipo: &objeto.tipo,
        scripts: &objeto.scripts,
        animacao: objeto.animacao.as_ref(),
        agente: objeto
            .navegacao
            .as_ref()
            .is_some_and(|n| n.agente.is_some()),
        som: objeto.audio.is_some(),
        logica: objeto.logica.as_ref(),
        rede: objeto.rede.is_some(),
    };
    let raiz = &world.resource::<Projeto>().raiz;
    let disponiveis = eventos::disponiveis(&fontes, raiz, world.resource::<ConfigDoProjeto>());
    saida["eventos_disponiveis"] = disponiveis.into_iter().map(|e| e.0).collect();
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
