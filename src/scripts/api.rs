//! Registro da API Rhai (`obj`, `jogo`, declarações e depurador).

use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
    sync::{Arc, RwLock},
};

use bevy::prelude::*;
use rhai::{AST, ASTNode, Array, Dynamic, Engine, Map, Scope, debugger::DebuggerCommand};

use super::{
    Anfitriao, MAXIMO_DE_PASSOS,
    entrada::{Espera, Globais, Pedido, no_plano},
};
use crate::{
    animacao::Comando,
    audio::{AjusteDoSom, Grupo, SomAvulso, TOM},
    logica::{Ligacao, Valor},
    navegacao::Destino,
    opcoes::Ajuste,
    particulas::Rajada,
    salvar::ProgressoPartilhado,
    vibracao::Vibracao,
    visual::Ajuste as Visual,
};

/// Campos do `obj` que a engine controla; os outros são variáveis do script.
pub(super) const DA_ENGINE: [&str; 26] = [
    "x",
    "y",
    "z",
    "rot_x",
    "rot_y",
    "rot_z",
    "vx",
    "vy",
    "vz",
    "forca_x",
    "forca_y",
    "forca_z",
    "impulso_x",
    "impulso_y",
    "impulso_z",
    "torque_x",
    "torque_y",
    "torque_z",
    "no_chao",
    "teleportar",
    "tocar_som",
    "parar_som",
    "destruir",
    "nome",
    "animacao",
    "quadro_da_animacao",
];

/// Uma linha executada, com o que as variáveis valiam antes dela.
#[derive(Debug, Clone, PartialEq)]
pub struct Instrucao {
    pub linha: usize,
    pub nivel: usize,
    pub variaveis: Vec<(String, String)>,
}

/// O que rodou a partir de um ponto de parada.
#[derive(Debug, Clone)]
pub struct Parada {
    pub arquivo: String,
    pub objeto: String,
    pub passos: Vec<Instrucao>,
}

#[derive(Default)]
pub(super) struct Depuracao {
    /// Linhas com ponto de parada, por arquivo.
    pub(super) pontos: HashMap<String, BTreeSet<usize>>,
    pub(super) gravando: Vec<Instrucao>,
    pub(super) parada: Option<Parada>,
}

/// Aceita `2` onde se espera `2.0`.
pub(super) fn real(valor: &Dynamic) -> f64 {
    valor
        .as_float()
        .or_else(|_| valor.as_int().map(|n| n as f64))
        .unwrap_or(0.0)
}

pub(super) fn criar_prefab(h: &mut Anfitriao, arquivo: &str, posicao: Vec3) -> String {
    let base = Path::new(arquivo)
        .file_stem()
        .map_or_else(|| "Objeto".into(), |n| n.to_string_lossy().into_owned());
    // O nome já é conhecido na hora, para o script guardar.
    let mut nome = base.clone();
    let mut n = 1;
    while !h.nomes.insert(nome.clone()) {
        n += 1;
        nome = format!("{base} {n}");
    }
    h.pedidos.push(Pedido::Criar {
        arquivo: arquivo.to_string(),
        posicao,
        nome: nome.clone(),
    });
    nome
}

/// Eventos, grupos, timers, criar e destruir.
pub(super) fn registrar_objetos(motor: &mut Engine, anfitriao: &Arc<RwLock<Anfitriao>>) {
    macro_rules! registrar {
        ($nome:literal, |$h:ident $(, $arg:ident: $tipo:ty)*| $corpo:expr) => {{
            let anfitriao = anfitriao.clone();
            motor.register_fn($nome, move |$($arg: $tipo),*| {
                #[allow(unused_mut)]
                let mut $h = anfitriao.write().unwrap_or_else(|e| e.into_inner());
                $corpo
            });
        }};
    }
    fn emitir(h: &mut Anfitriao, evento: &str, args: Vec<Dynamic>) {
        let origem = h.nome.clone();
        h.pedidos.push(Pedido::Emitir {
            outro: origem.clone(),
            origem,
            evento: evento.to_string(),
            args,
        });
    }
    registrar!("emitir", |h, evento: &str| emitir(
        &mut h,
        evento,
        Vec::new()
    ));
    registrar!("emitir", |h, evento: &str, valor: Dynamic| emitir(
        &mut h,
        evento,
        vec![valor]
    ));
    // Parâmetros nomeados de shader em `obj`: `obj.definir_parametro(nome, valor)` e `obj.ler_parametro(nome)`.
    motor.register_fn(
        "definir_parametro",
        |obj: &mut Map, nome: &str, valor: Dynamic| {
            let mut mapa = obj
                .get("__parametros__")
                .and_then(|v| v.clone().try_cast::<Map>())
                .unwrap_or_default();
            mapa.insert(nome.into(), valor);
            obj.insert("__parametros__".into(), Dynamic::from(mapa));
        },
    );
    motor.register_fn("ler_parametro", |obj: &mut Map, nome: &str| -> Dynamic {
        obj.get("__parametros__")
            .and_then(|v| v.clone().try_cast::<Map>())
            .and_then(|m| m.get(nome).cloned())
            .unwrap_or(Dynamic::UNIT)
    });
    let ligacao = |evento: &str, alvo: &str, funcao: &str| Ligacao {
        evento: evento.to_string(),
        alvo: alvo.to_string(),
        funcao: funcao.to_string(),
        args: Vec::new(),
        ..Default::default()
    };
    registrar!("ligar", |h,
                         de: &str,
                         evento: &str,
                         alvo: &str,
                         funcao: &str| {
        h.pedidos
            .push(Pedido::Ligar(de.to_string(), ligacao(evento, alvo, funcao)))
    });
    registrar!("desligar", |h,
                            de: &str,
                            evento: &str,
                            alvo: &str,
                            funcao: &str| {
        h.pedidos.push(Pedido::Desligar(
            de.to_string(),
            ligacao(evento, alvo, funcao),
        ))
    });
    registrar!("grupo", |h, nome: &str| h
        .grupos
        .get(nome)
        .into_iter()
        .flatten()
        .map(|n| Dynamic::from(n.clone()))
        .collect::<Array>());
    registrar!("avisar_grupo", |h, grupo: &str, funcao: &str| {
        let pedido = Pedido::Avisar {
            grupo: grupo.to_string(),
            funcao: funcao.to_string(),
            origem: h.nome.clone(),
        };
        h.pedidos.push(pedido)
    });
    fn esperar(h: &mut Anfitriao, segundos: f64, funcao: &str, repetir: bool) {
        let Some(objeto) = h.objeto else {
            return;
        };
        let arquivo = h.arquivo.clone();
        // Pedir de novo recomeça a contagem, em vez de juntar várias.
        h.esperas
            .retain(|e| e.objeto != objeto || e.funcao != funcao || e.arquivo != arquivo);
        let segundos = (segundos as f32).max(0.001);
        h.esperas.push(Espera {
            objeto,
            arquivo,
            funcao: funcao.to_string(),
            falta: segundos,
            intervalo: repetir.then_some(segundos),
        });
    }
    registrar!("depois", |h, segundos: Dynamic, funcao: &str| esperar(
        &mut h,
        real(&segundos),
        funcao,
        false
    ));
    registrar!("a_cada", |h, segundos: Dynamic, funcao: &str| esperar(
        &mut h,
        real(&segundos),
        funcao,
        true
    ));
    registrar!("cancelar", |h, funcao: &str| {
        let objeto = h.objeto;
        h.esperas
            .retain(|e| Some(e.objeto) != objeto || e.funcao != funcao)
    });
    fn criar(h: &mut Anfitriao, arquivo: &str, posicao: [Dynamic; 3]) -> String {
        let [x, y, z] = posicao.map(|v| real(&v) as f32);
        criar_prefab(h, arquivo, Vec3::new(x, y, z))
    }
    registrar!("criar", |h,
                         arquivo: &str,
                         x: Dynamic,
                         y: Dynamic,
                         z: Dynamic| criar(
        &mut h,
        arquivo,
        [x, y, z]
    ));
    fn criar_decal_interno(
        h: &mut Anfitriao,
        textura: &str,
        posicao: Vec3,
        rotacao_graus: Vec3,
        escala: f32,
        tempo_de_vida: f32,
    ) -> String {
        let mut nome = "Decal".to_string();
        let mut n = 1;
        while !h.nomes.insert(nome.clone()) {
            n += 1;
            nome = format!("Decal {n}");
        }
        let s = escala.clamp(0.05, 100.0);
        let altura = (s * 0.5).max(0.25);
        h.pedidos.push(Pedido::CriarDecal {
            nome: nome.clone(),
            textura: textura.to_string(),
            posicao,
            rotacao_graus,
            escala: Vec3::new(s, altura, s),
            tempo_de_vida: tempo_de_vida.max(0.0),
        });
        nome
    }
    registrar!(
        "criar_decal",
        |h,
         textura: &str,
         x: Dynamic,
         y: Dynamic,
         z: Dynamic,
         escala: Dynamic,
         tempo_vida: Dynamic| {
            criar_decal_interno(
                &mut h,
                textura,
                Vec3::new(real(&x) as f32, real(&y) as f32, real(&z) as f32),
                Vec3::ZERO,
                real(&escala) as f32,
                real(&tempo_vida) as f32,
            )
        }
    );
    registrar!(
        "criar_decal",
        |h,
         textura: &str,
         x: Dynamic,
         y: Dynamic,
         z: Dynamic,
         rx: Dynamic,
         ry: Dynamic,
         rz: Dynamic,
         escala: Dynamic,
         tempo_vida: Dynamic| {
            criar_decal_interno(
                &mut h,
                textura,
                Vec3::new(real(&x) as f32, real(&y) as f32, real(&z) as f32),
                Vec3::new(real(&rx) as f32, real(&ry) as f32, real(&rz) as f32),
                real(&escala) as f32,
                real(&tempo_vida) as f32,
            )
        }
    );
    registrar!("destruir", |h, nome: &str| h
        .pedidos
        .push(Pedido::Destruir(nome.to_string())));
    fn rajada(h: &mut Anfitriao, quantas: Option<i64>, ate: Option<Vec3>) {
        rajada_no(h, None, quantas, ate);
    }
    fn rajada_no(h: &mut Anfitriao, nome: Option<&str>, quantas: Option<i64>, ate: Option<Vec3>) {
        if let Some(objeto) = h.objeto {
            let quantas = quantas.map(|n| n.clamp(0, u32::MAX as i64) as u32);
            let emissor = nome.map(crate::particulas::chave_do_nome);
            let pedida = Rajada {
                quantas,
                ate,
                emissor,
            };
            h.pedidos.push(Pedido::Particulas(objeto, pedida));
        }
    }
    let ponto = |v: [Dynamic; 3]| {
        let [x, y, z] = v.map(|v| real(&v) as f32);
        Some(Vec3::new(x, y, z)).filter(|p| p.is_finite())
    };
    fn andar(h: &mut Anfitriao, destino: Destino) {
        if let Some(objeto) = h.objeto {
            h.pedidos.push(Pedido::Agente(objeto, destino));
        }
    }
    registrar!("ir_ate", |h, nome: &str| andar(
        &mut h,
        Destino::Objeto(nome.to_string())
    ));
    registrar!("ir_para", |h, x: Dynamic, y: Dynamic, z: Dynamic| {
        if let Some(p) = ponto([x, y, z]) {
            andar(&mut h, Destino::Ponto(p.into()))
        }
    });
    registrar!("patrulhar", |h| andar(&mut h, Destino::Patrulha));
    registrar!("parar_de_andar", |h| andar(&mut h, Destino::Parado));
    registrar!("rajada", |h| rajada(&mut h, None, None));
    registrar!("rajada", |h, quantas: i64| rajada(
        &mut h,
        Some(quantas),
        None
    ));
    registrar!("rajada_de", |h, nome: &str| rajada_no(
        &mut h,
        Some(nome),
        None,
        None
    ));
    registrar!("rajada_de", |h, nome: &str, quantas: i64| rajada_no(
        &mut h,
        Some(nome),
        Some(quantas),
        None
    ));
    registrar!("rajada_ate", |h, x: Dynamic, y: Dynamic, z: Dynamic| {
        if let Some(alvo) = ponto([x, y, z]) {
            rajada(&mut h, None, Some(alvo))
        }
    });
    registrar!("rajada_ate", |h,
                              x: Dynamic,
                              y: Dynamic,
                              z: Dynamic,
                              quantas: i64| {
        if let Some(alvo) = ponto([x, y, z]) {
            rajada(&mut h, Some(quantas), Some(alvo))
        }
    });
    fn caminho(h: &mut Anfitriao, pontos: [Dynamic; 6]) -> Dynamic {
        let [x, y, z, tx, ty, tz] = pontos.map(|v| real(&v) as f32);
        let (de, ate) = (Vec3::new(x, y, z), Vec3::new(tx, ty, tz));
        let achado = h
            .mapa
            .as_ref()
            .filter(|_| de.is_finite() && ate.is_finite())
            .and_then(|m| m.caminho(de, ate));
        if let Some(objeto) = h.objeto {
            h.caminhos.remove(&objeto);
            if let Some(pontos) = &achado {
                let desenho = std::iter::once(de).chain(pontos.iter().copied());
                h.caminhos.insert(objeto, desenho.collect());
            }
        }
        let Some(pontos) = achado else {
            return Dynamic::UNIT;
        };
        let mut distancia = 0.0;
        let mut anterior = de;
        let lista: Vec<Dynamic> = pontos
            .into_iter()
            .map(|p| {
                distancia += anterior.distance(p);
                anterior = p;
                let mut ponto = Map::new();
                for (chave, valor) in [("x", p.x), ("y", p.y), ("z", p.z)] {
                    ponto.insert(chave.into(), Dynamic::from_float(valor as f64));
                }
                ponto.into()
            })
            .collect();
        let mut saida = Map::new();
        saida.insert("pontos".into(), lista.into());
        saida.insert("distancia".into(), Dynamic::from_float(distancia as f64));
        saida.into()
    }
    registrar!("caminho", |h,
                           x: Dynamic,
                           y: Dynamic,
                           z: Dynamic,
                           tx: Dynamic,
                           ty: Dynamic,
                           tz: Dynamic| caminho(
        &mut h,
        [x, y, z, tx, ty, tz]
    ));
    registrar!("trocar_cena", |h, arquivo: &str| h
        .pedidos
        .push(Pedido::TrocarCena(arquivo.to_string())));
    fn animar(h: &mut Anfitriao, nome: &str, reiniciar: bool, opcoes: &Map) {
        let Some(objeto) = h.objeto else {
            return;
        };
        let numero = |chave: &str| opcoes.get(chave).map(|v| real(v) as f32);
        let comando = Comando::Animar {
            nome: nome.to_string(),
            reiniciar,
            transicao: numero("transicao"),
            velocidade: numero("velocidade"),
            repetir: opcoes.get("repetir").and_then(|v| v.as_bool().ok()),
        };
        h.animacoes.push((objeto, comando));
    }
    registrar!("animar", |h, nome: &str| animar(
        &mut h,
        nome,
        false,
        &Map::new()
    ));
    registrar!("animar", |h, nome: &str, opcoes: Map| animar(
        &mut h, nome, false, &opcoes
    ));
    registrar!("reiniciar_animacao", |h, nome: &str| animar(
        &mut h,
        nome,
        true,
        &Map::new()
    ));
    registrar!("reiniciar_animacao", |h, nome: &str, opcoes: Map| animar(
        &mut h, nome, true, &opcoes
    ));
    registrar!("parar_animacao", |h| if let Some(objeto) = h.objeto {
        h.animacoes.push((objeto, Comando::Parar))
    });
    fn na_camada(h: &mut Anfitriao, camada: &str, comando: Comando) {
        if let Some(objeto) = h.objeto {
            let comando = Comando::Camada(camada.to_string(), Box::new(comando));
            h.animacoes.push((objeto, comando));
        }
    }
    registrar!("animar_camada", |h, camada: &str, nome: &str| na_camada(
        &mut h,
        camada,
        Comando::Animar {
            nome: nome.to_string(),
            reiniciar: true,
            transicao: None,
            velocidade: None,
            repetir: None,
        }
    ));
    registrar!("parar_camada", |h, camada: &str| na_camada(
        &mut h,
        camada,
        Comando::Parar
    ));
    fn vibrar(h: &mut Anfitriao, jogador: Option<i64>, forca: &Dynamic, segundos: &Dynamic) {
        // Sem dizer qual, vale o jogador do objeto, ou todos.
        let dele = h.objeto.and_then(|o| h.jogadores.get(&o).copied());
        let jogador = jogador.map_or(dele.unwrap_or(0), |j| j.clamp(0, 4) as u8);
        h.pedidos.push(Pedido::Vibrar(Vibracao {
            jogador,
            forca: real(forca) as f32,
            segundos: real(segundos) as f32,
        }));
    }
    registrar!("vibrar", |h, forca: Dynamic, segundos: Dynamic| vibrar(
        &mut h, None, &forca, &segundos
    ));
    registrar!(
        "vibrar_jogador",
        |h, jogador: i64, forca: Dynamic, segundos: Dynamic| vibrar(
            &mut h,
            Some(jogador),
            &forca,
            &segundos
        )
    );
    registrar!("parar_vibracao", |h| h.pedidos.push(Pedido::PararVibracao));
    fn no_som(h: &mut Anfitriao, ajuste: AjusteDoSom) {
        if let Some(objeto) = h.objeto {
            h.pedidos.push(Pedido::Som(objeto, ajuste));
        }
    }
    registrar!("volume_do_som", |h, v: Dynamic| no_som(
        &mut h,
        AjusteDoSom::Volume(real(&v) as f32, 0.0)
    ));
    registrar!("volume_do_som", |h, v: Dynamic, s: Dynamic| no_som(
        &mut h,
        AjusteDoSom::Volume(real(&v) as f32, real(&s) as f32)
    ));
    registrar!("tom_do_som", |h, v: Dynamic| no_som(
        &mut h,
        AjusteDoSom::Tom(real(&v) as f32, 0.0)
    ));
    registrar!("tom_do_som", |h, v: Dynamic, s: Dynamic| no_som(
        &mut h,
        AjusteDoSom::Tom(real(&v) as f32, real(&s) as f32)
    ));
    fn tocar_em(h: &mut Anfitriao, tocar: bool, segundos: &Dynamic) {
        if let Some(objeto) = h.objeto {
            let segundos = real(segundos) as f32;
            h.pedidos.push(Pedido::TocarSom(objeto, tocar, segundos));
        }
    }
    registrar!("tocar_som_em", |h, s: Dynamic| tocar_em(&mut h, true, &s));
    registrar!("parar_som_em", |h, s: Dynamic| tocar_em(&mut h, false, &s));
    fn no_mixer(h: &mut Anfitriao, grupo: &str, volume: &Dynamic, segundos: f32) {
        match Grupo::da_chave(grupo) {
            Some(grupo) => h
                .pedidos
                .push(Pedido::Mixer(grupo, real(volume) as f32, segundos)),
            None => h.mensagens.push(grupo_desconhecido(grupo)),
        }
    }
    registrar!("volume_do_grupo", |h, g: &str, v: Dynamic| no_mixer(
        &mut h, g, &v, 0.0
    ));
    registrar!("volume_do_grupo", |h, g: &str, v: Dynamic, s: Dynamic| {
        no_mixer(&mut h, g, &v, real(&s) as f32)
    });
    fn tocar_audio(h: &mut Anfitriao, arquivo: &str, opcoes: &Map) {
        if arquivo.is_empty() {
            h.mensagens.push("tocar_audio: falta o arquivo".into());
            return;
        }
        let mut som = SomAvulso::novo(arquivo);
        for (chave, valor) in opcoes {
            let numero = valor
                .as_float()
                .or_else(|_| valor.as_int().map(|n| n as f64))
                .ok()
                .map(|n| n as f32)
                .filter(|n| n.is_finite());
            let sim = valor.as_bool().ok();
            let entendeu = match chave.as_str() {
                "volume" => numero.map(|n| som.volume = n.clamp(0.0, 2.0)),
                "tom" => numero.map(|n| som.tom = n.clamp(*TOM.start(), *TOM.end())),
                "grupo" => valor
                    .clone()
                    .into_string()
                    .ok()
                    .map(|g| match Grupo::da_chave(&g) {
                        Some(grupo) => som.grupo = grupo,
                        None => h.mensagens.push(grupo_desconhecido(&g)),
                    }),
                "na_pausa" => sim.map(|v| som.na_pausa = v),
                "manter_na_troca" => sim.map(|v| som.manter_na_troca = v),
                _ => None,
            };
            if entendeu.is_none() {
                h.mensagens.push(format!(
                    "tocar_audio: opção \"{chave}\" desconhecida ou com valor do tipo errado"
                ));
            }
        }
        h.pedidos.push(Pedido::SomAvulso(som));
    }
    registrar!("tocar_audio", |h, arquivo: &str| tocar_audio(
        &mut h,
        arquivo,
        &Map::new()
    ));
    registrar!("tocar_audio", |h, arquivo: &str, opcoes: Map| tocar_audio(
        &mut h, arquivo, &opcoes
    ));
    fn no_visual(h: &mut Anfitriao, ajuste: Visual) {
        h.pedidos.push(Pedido::Visual(ajuste));
    }
    let n = |v: &Dynamic| real(v) as f32;
    registrar!("neblina", |h, i: Dynamic, f: Dynamic| no_visual(
        &mut h,
        Visual::Neblina(n(&i), n(&f))
    ));
    registrar!("densidade_da_neblina", |h, d: Dynamic| no_visual(
        &mut h,
        Visual::Densidade(n(&d))
    ));
    registrar!("cor_da_neblina", |h, r: i64, g: i64, b: i64| {
        let c = |v: i64| v.clamp(0, 255) as u8;
        no_visual(&mut h, Visual::CorDaNeblina(c(r), c(g), c(b)))
    });
    registrar!("sem_neblina", |h| no_visual(&mut h, Visual::SemNeblina));
    registrar!("exposicao", |h, v: Dynamic| no_visual(
        &mut h,
        Visual::Exposicao(n(&v))
    ));
    registrar!("saturacao", |h, v: Dynamic| no_visual(
        &mut h,
        Visual::Saturacao(n(&v))
    ));
    registrar!("brilho_do_ceu", |h, v: Dynamic| no_visual(
        &mut h,
        Visual::BrilhoDoCeu(n(&v))
    ));
    registrar!("giro_do_ceu", |h, v: Dynamic| no_visual(
        &mut h,
        Visual::GiroDoCeu(n(&v))
    ));
    registrar!("camera_2d", |h, altura: Dynamic| no_visual(
        &mut h,
        Visual::Ortografica(n(&altura))
    ));
    registrar!("bloom", |h, intensidade: Dynamic, limiar: Dynamic| {
        no_visual(&mut h, Visual::Bloom(n(&intensidade), n(&limiar)))
    });
    registrar!("ativar_efeito_pos", |h, alvo: &str, ativo: bool| {
        no_visual(&mut h, Visual::AtivarEfeitoPos(alvo.to_string(), ativo))
    });
    registrar!(
        "parametro_pos",
        |h, alvo: &str, nome: &str, valor: Dynamic| {
            if let Some(v) = crate::visual::shader_params::ValorDeParametro::de_rhai_livre(&valor) {
                no_visual(
                    &mut h,
                    Visual::ParametroPos(alvo.to_string(), nome.to_string(), v),
                );
            }
        }
    );
    registrar!("escala_resolucao", |h, fator: Dynamic| no_visual(
        &mut h,
        Visual::ResolucaoEscala(n(&fator))
    ));
    registrar!("resolucao_interna", |h, largura: i64, altura: i64| {
        no_visual(
            &mut h,
            Visual::ResolucaoFixa(largura.max(0) as u32, altura.max(0) as u32),
        )
    });
    registrar!("vento", |h, dx: Dynamic, dz: Dynamic, forca: Dynamic| {
        no_visual(
            &mut h,
            Visual::Vento {
                dx: n(&dx),
                dz: n(&dz),
                forca: n(&forca),
                rajadas: None,
                turbulencia: None,
            },
        )
    });
    registrar!("vento", |h,
                         dx: Dynamic,
                         dz: Dynamic,
                         forca: Dynamic,
                         rajadas: Dynamic,
                         turbulencia: Dynamic| {
        no_visual(
            &mut h,
            Visual::Vento {
                dx: n(&dx),
                dz: n(&dz),
                forca: n(&forca),
                rajadas: Some(n(&rajadas)),
                turbulencia: Some(n(&turbulencia)),
            },
        )
    });
    registrar!("hora_do_dia", |h, hora: Dynamic| no_visual(
        &mut h,
        Visual::HoraDoDia(n(&hora))
    ));
    registrar!("velocidade_do_dia", |h, vel: Dynamic| no_visual(
        &mut h,
        Visual::VelocidadeDoDia(n(&vel))
    ));
    registrar!("clima", |h, nome: &str| {
        if let Some(p) = crate::visual::PresetDeClima::de_nome(nome) {
            no_visual(&mut h, Visual::Clima(p, None));
        } else {
            h.mensagens.push(format!(
                "Erro: clima \"{nome}\" desconhecido (limpo, nublado, nebuloso, chuva, tempestade ou noite)"
            ));
        }
    });
    registrar!("clima", |h, nome: &str, intensidade: Dynamic| {
        if let Some(p) = crate::visual::PresetDeClima::de_nome(nome) {
            no_visual(&mut h, Visual::Clima(p, Some(n(&intensidade))));
        } else {
            h.mensagens.push(format!(
                "Erro: clima \"{nome}\" desconhecido (limpo, nublado, nebuloso, chuva, tempestade ou noite)"
            ));
        }
    });
    registrar!("altura_da_agua", |h, x: Dynamic, z: Dynamic| {
        h.aguas
            .altura_em(n(&x), n(&z))
            .map_or(Dynamic::UNIT, |y| Dynamic::from_float(f64::from(y)))
    });
    fn mapa_do_raio(raio: Ray3d) -> Dynamic {
        let mut m = Map::new();
        for (chave, valor) in [
            ("ox", raio.origin.x),
            ("oy", raio.origin.y),
            ("oz", raio.origin.z),
            ("dx", raio.direction.x),
            ("dy", raio.direction.y),
            ("dz", raio.direction.z),
        ] {
            m.insert(chave.into(), Dynamic::from_float(f64::from(valor)));
        }
        m.into()
    }
    fn mapa_do_ponto(ponto: Vec3) -> Dynamic {
        let mut m = Map::new();
        for (chave, valor) in [("x", ponto.x), ("y", ponto.y), ("z", ponto.z)] {
            m.insert(chave.into(), Dynamic::from_float(f64::from(valor)));
        }
        m.into()
    }
    registrar!("raio_do_mouse", |h| {
        h.raio_do_mouse().map_or(Dynamic::UNIT, mapa_do_raio)
    });
    registrar!("raio_da_tela", |h, x: Dynamic, y: Dynamic| {
        // A tela de outra máquina não é conhecida aqui.
        h.camera
            .as_ref()
            .filter(|_| h.mira_de_fora.is_none())
            .and_then(|c| c.raio_em(Vec2::new(n(&x), n(&y))))
            .map_or(Dynamic::UNIT, mapa_do_raio)
    });
    registrar!("mouse_no_chao", |h| {
        h.raio_do_mouse()
            .and_then(|r| no_plano(r, Vec3::Y, 0.0))
            .map_or(Dynamic::UNIT, mapa_do_ponto)
    });
    registrar!("mouse_no_chao", |h, altura: Dynamic| {
        h.raio_do_mouse()
            .and_then(|r| no_plano(r, Vec3::Y, n(&altura)))
            .map_or(Dynamic::UNIT, mapa_do_ponto)
    });
    registrar!("mouse_2d", |h| {
        h.raio_do_mouse()
            .and_then(|r| no_plano(r, Vec3::Z, 0.0))
            .map_or(Dynamic::UNIT, mapa_do_ponto)
    });
    registrar!("mouse_2d", |h, z: Dynamic| {
        h.raio_do_mouse()
            .and_then(|r| no_plano(r, Vec3::Z, n(&z)))
            .map_or(Dynamic::UNIT, mapa_do_ponto)
    });
    registrar!("bloco_em", |h, nome: &str, x: Dynamic, y: Dynamic| {
        let Some((transform, mapa)) = h.mapas_2d.get(nome) else {
            return 0i64;
        };
        let local = transform
            .compute_affine()
            .inverse()
            .transform_point3(Vec3::new(n(&x), n(&y), transform.translation.z));
        mapa.celula_em(Vec2::new(local.x, local.y))
            .map_or(0i64, |(cx, cy)| i64::from(mapa.obter(cx, cy)))
    });
    registrar!("mudar_bloco", |h,
                               nome: &str,
                               x: Dynamic,
                               y: Dynamic,
                               valor: i64| {
        let (px, py) = (n(&x), n(&y));
        let val = valor.clamp(0, i64::from(u16::MAX)) as u16;
        if let Some((transform, mapa)) = h.mapas_2d.get_mut(nome) {
            let local = transform
                .compute_affine()
                .inverse()
                .transform_point3(Vec3::new(px, py, transform.translation.z));
            if let Some((cx, cy)) = mapa.celula_em(Vec2::new(local.x, local.y)) {
                mapa.definir(cx, cy, val);
            }
        }
        h.pedidos.push(Pedido::MudarBloco {
            mapa: nome.into(),
            x: px,
            y: py,
            valor: val,
        });
    });
    let mensagens = anfitriao.clone();
    motor.on_print(move |texto| {
        if let Ok(mut h) = mensagens.write() {
            let nome = h.nome.clone();
            h.mensagens.push(format!("{nome}: {texto}"));
        }
    });
}

fn grupo_desconhecido(grupo: &str) -> String {
    format!("Erro: não há o grupo de som \"{grupo}\" (musica, efeitos ou voz)")
}

/// Pausa, saída, salvamento e opções do jogador.
pub(super) fn registrar_jogo(
    motor: &mut Engine,
    anfitriao: &Arc<RwLock<Anfitriao>>,
    progresso: &ProgressoPartilhado,
) {
    fn pedir(anfitriao: &Arc<RwLock<Anfitriao>>, pedido: Pedido) {
        if let Ok(mut h) = anfitriao.write() {
            h.pedidos.push(pedido);
        }
    }
    macro_rules! pedido {
        ($nome:literal, || $pedido:expr) => {{
            let anfitriao = anfitriao.clone();
            motor.register_fn($nome, move || pedir(&anfitriao, $pedido));
        }};
        ($nome:literal, |$($arg:ident: $tipo:ty),*| $pedido:expr) => {{
            let anfitriao = anfitriao.clone();
            motor.register_fn($nome, move |$($arg: $tipo),*| pedir(&anfitriao, $pedido));
        }};
    }
    let espaco = |n: i64| n.clamp(0, i64::from(u32::MAX)) as u32;
    pedido!("pausar_jogo", || Pedido::Pausar(Some(true)));
    pedido!("continuar_jogo", || Pedido::Pausar(Some(false)));
    pedido!("alternar_pausa", || Pedido::Pausar(None));
    pedido!("focar", |nome: &str| Pedido::Focar(nome.into()));
    pedido!("carregar_trecho", |nome: &str| Pedido::Trecho(
        nome.into(),
        true
    ));
    pedido!("descarregar_trecho", |nome: &str| Pedido::Trecho(
        nome.into(),
        false
    ));
    pedido!("sair_do_jogo", || Pedido::Sair);
    pedido!("salvar_jogo", || Pedido::SalvarJogo(0));
    pedido!("salvar_jogo", |n: i64| Pedido::SalvarJogo(espaco(n)));
    pedido!("carregar_jogo", || Pedido::CarregarJogo(0));
    pedido!("carregar_jogo", |n: i64| Pedido::CarregarJogo(espaco(n)));
    pedido!("apagar_salvamento", || Pedido::ApagarSalvamento(0));
    pedido!("apagar_salvamento", |n: i64| Pedido::ApagarSalvamento(
        espaco(n)
    ));
    pedido!("volume", |v: Dynamic| Pedido::Ajuste(Ajuste::Volume(
        real(&v) as f32
    )));
    let falhas = anfitriao.clone();
    motor.register_fn("volume", move |grupo: &str, v: Dynamic| {
        let Ok(mut h) = falhas.write() else {
            return;
        };
        match Grupo::da_chave(grupo) {
            Some(grupo) => {
                let ajuste = Ajuste::VolumeDoGrupo(grupo, real(&v) as f32);
                h.pedidos.push(Pedido::Ajuste(ajuste));
            }
            None => h.mensagens.push(grupo_desconhecido(grupo)),
        }
    });
    pedido!("tela_cheia", |v: bool| Pedido::Ajuste(Ajuste::TelaCheia(v)));
    pedido!("sincronizacao_vertical", |v: bool| Pedido::Ajuste(
        Ajuste::Sincronizacao(v)
    ));
    pedido!("resolucao", |l: i64, a: i64| Pedido::Ajuste(
        Ajuste::Resolucao(espaco(l), espaco(a))
    ));
    pedido!("idioma", |codigo: &str| Pedido::Ajuste(Ajuste::Idioma(
        codigo.to_string()
    )));
    pedido!("restaurar_opcoes", || Pedido::Ajuste(Ajuste::Restaurar));

    let trad = anfitriao.clone();
    motor.register_fn("traduzir", move |chave: &str| -> String {
        trad.read()
            .ok()
            .and_then(|h| h.traducoes.get(chave).cloned())
            .unwrap_or_else(|| chave.to_string())
    });
    let trad = anfitriao.clone();
    motor.register_fn("traduzir_com", move |chave: &str, args: Array| -> String {
        let base = trad
            .read()
            .ok()
            .and_then(|h| h.traducoes.get(chave).cloned())
            .unwrap_or_else(|| chave.to_string());
        let valores: Vec<String> = args.iter().map(|v| v.to_string()).collect();
        crate::idioma::interpolar(&base, &valores)
    });

    let com = progresso.clone();
    motor.register_fn("salvar_valor", move |chave: &str, valor: Dynamic| {
        if let Ok(mut p) = com.write() {
            p.salvar_valor(chave, &valor);
        }
    });
    let com = progresso.clone();
    motor.register_fn("ler_valor", move |chave: &str| {
        let valor = com.read().ok().and_then(|p| p.ler_valor(chave));
        valor.unwrap_or(Dynamic::UNIT)
    });
    let com = progresso.clone();
    motor.register_fn("ler_valor", move |chave: &str, padrao: Dynamic| {
        let valor = com.read().ok().and_then(|p| p.ler_valor(chave));
        valor.unwrap_or(padrao)
    });
    let com = progresso.clone();
    motor.register_fn("apagar_valor", move |chave: &str| {
        if let Ok(mut p) = com.write() {
            p.apagar_valor(chave);
        }
    });
    let com = progresso.clone();
    motor.register_fn("salvar_global", move |chave: &str, valor: Dynamic| {
        if let Ok(mut p) = com.write() {
            p.salvar_global(chave, &valor);
        }
    });
    let com = progresso.clone();
    motor.register_fn("ler_global", move |chave: &str| {
        let valor = com.read().ok().and_then(|p| p.ler_global(chave));
        valor.unwrap_or(Dynamic::UNIT)
    });
    let com = progresso.clone();
    motor.register_fn("ler_global", move |chave: &str, padrao: Dynamic| {
        let valor = com.read().ok().and_then(|p| p.ler_global(chave));
        valor.unwrap_or(padrao)
    });
    let com = progresso.clone();
    motor.register_fn("apagar_global", move |chave: &str| {
        if let Ok(mut p) = com.write() {
            p.apagar_global(chave);
        }
    });
    let com = progresso.clone();
    motor.register_fn("limpar_globais", move || {
        if let Ok(mut p) = com.write() {
            p.limpar_globais();
        }
    });
    let com = progresso.clone();
    let falhas = anfitriao.clone();
    motor.register_fn("usar_espaco", move |n: i64| {
        let erro = com.write().ok().and_then(|mut p| p.usar(espaco(n)).err());
        if let (Some(erro), Ok(mut h)) = (erro, falhas.write()) {
            h.mensagens.push(format!("Erro no salvamento: {erro}"));
        }
    });
    let com = progresso.clone();
    motor.register_fn("existe_salvamento", move |n: i64| {
        com.read().is_ok_and(|p| {
            p.pasta
                .as_ref()
                .is_some_and(|pasta| crate::salvar::existe(pasta, p.do_espaco(espaco(n))))
        })
    });
}

/// As funções usadas dentro de `variaveis()` para pedir um campo especial.
pub(super) fn registrar_declaracoes(motor: &mut Engine) {
    fn marcado(tipo: &str, campos: &[(&str, Dynamic)]) -> Map {
        let mut mapa = Map::new();
        mapa.insert("__tipo".into(), tipo.to_string().into());
        for (chave, valor) in campos {
            mapa.insert((*chave).into(), valor.clone());
        }
        mapa
    }
    motor.register_fn("faixa", |v: Dynamic, minimo: Dynamic, maximo: Dynamic| {
        marcado("faixa", &[("valor", v), ("min", minimo), ("max", maximo)])
    });
    motor.register_fn("opcoes", |v: &str, lista: Array| {
        marcado(
            "opcoes",
            &[("valor", v.to_string().into()), ("lista", lista.into())],
        )
    });
    motor.register_fn("cor", |r: i64, g: i64, b: i64| {
        marcado("cor", &[("r", r.into()), ("g", g.into()), ("b", b.into())])
    });
    motor.register_fn("objeto", |nome: &str| {
        marcado("objeto", &[("valor", nome.to_string().into())])
    });
    motor.register_fn("arquivo", |nome: &str| {
        marcado("arquivo", &[("valor", nome.to_string().into())])
    });
}

/// Como o Inspetor edita uma variável.
#[derive(Debug, Clone, PartialEq)]
pub enum Campo {
    Simples,
    Faixa(f64, f64),
    Opcoes(Vec<String>),
    Objeto,
    Arquivo,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Declaracao {
    pub nome: String,
    pub padrao: Valor,
    pub campo: Campo,
}

fn declaracao(nome: &str, valor: &Dynamic) -> Option<Declaracao> {
    let mut campo = Campo::Simples;
    let padrao = if let Some(mapa) = valor.read_lock::<Map>() {
        let texto = |chave: &str| mapa.get(chave).map(|v| v.to_string()).unwrap_or_default();
        let inteiro = |chave: &str| mapa.get(chave).map_or(0.0, real).clamp(0.0, 255.0) as u8;
        match texto("__tipo").as_str() {
            "faixa" => {
                let (min, max) = (mapa.get("min")?, mapa.get("max")?);
                campo = Campo::Faixa(real(min), real(max));
                simples(mapa.get("valor")?)?
            }
            "opcoes" => {
                let lista = mapa.get("lista")?.read_lock::<Array>()?;
                campo = Campo::Opcoes(lista.iter().map(|v| v.to_string()).collect());
                Valor::Texto(texto("valor"))
            }
            "cor" => Valor::Cor(inteiro("r"), inteiro("g"), inteiro("b")),
            "objeto" => {
                campo = Campo::Objeto;
                Valor::Texto(texto("valor"))
            }
            "arquivo" => {
                campo = Campo::Arquivo;
                Valor::Texto(texto("valor"))
            }
            _ => return None,
        }
    } else {
        simples(valor)?
    };
    Some(Declaracao {
        nome: nome.to_string(),
        padrao,
        campo,
    })
}

fn simples(valor: &Dynamic) -> Option<Valor> {
    if let Ok(b) = valor.as_bool() {
        Some(Valor::Logico(b))
    } else if let Ok(n) = valor.as_int() {
        Some(Valor::Inteiro(n))
    } else if let Ok(n) = valor.as_float() {
        Some(Valor::Numero(n))
    } else {
        valor.clone().into_string().ok().map(Valor::Texto)
    }
}

/// O valor como o script o recebe. A cor vira `[r, g, b]`.
pub fn para_dynamic(valor: &Valor) -> Dynamic {
    match valor {
        Valor::Numero(n) => Dynamic::from_float(*n),
        Valor::Inteiro(n) => (*n).into(),
        Valor::Logico(b) => (*b).into(),
        Valor::Texto(t) => t.clone().into(),
        Valor::Cor(r, g, b) => [r, g, b]
            .iter()
            .map(|&&c| Dynamic::from(i64::from(c)))
            .collect::<Array>()
            .into(),
    }
}

pub(super) fn declaracoes_de(motor: &Engine, programa: &AST) -> Result<Vec<Declaracao>, String> {
    let existe = programa
        .iter_functions()
        .any(|f| f.name == "variaveis" && f.params.is_empty());
    if !existe {
        return Ok(Vec::new());
    }
    let mapa: Map = motor
        .call_fn(&mut Scope::new(), programa, "variaveis", ())
        .map_err(|e| e.to_string())?;
    Ok(mapa
        .iter()
        .filter_map(|(nome, valor)| declaracao(nome, valor))
        .collect())
}

/// As variáveis que um script declara, para o Inspetor.
pub fn declaracoes(codigo: &str) -> Vec<Declaracao> {
    let mut motor = Engine::new();
    motor.set_max_operations(10_000);
    registrar_declaracoes(&mut motor);
    motor
        .compile(codigo)
        .ok()
        .and_then(|p| declaracoes_de(&motor, &p).ok())
        .unwrap_or_default()
}

pub(super) fn texto_curto(valor: &Dynamic) -> String {
    let texto = format!("{valor:?}");
    match texto.char_indices().nth(80) {
        Some((fim, _)) => format!("{}…", &texto[..fim]),
        None => texto,
    }
}

/// O depurador grava o que roda a partir do ponto de parada, sem travar o
/// editor: os passos são percorridos depois, com o jogo pausado.
pub(super) fn registrar_depurador(motor: &mut Engine, depuracao: &Arc<RwLock<Depuracao>>) {
    let depuracao = depuracao.clone();
    // Sem otimizar, nenhuma linha some do que é executado.
    motor.set_optimization_level(rhai::OptimizationLevel::None);
    #[allow(deprecated)]
    motor.register_debugger(
        |_, depurador| depurador,
        move |contexto, _evento, no, arquivo, posicao| {
            let Ok(mut d) = depuracao.write() else {
                return Ok(DebuggerCommand::Continue);
            };
            if d.pontos.is_empty() || d.parada.is_some() {
                return Ok(DebuggerCommand::Continue);
            }
            let Some(linha) = posicao.line() else {
                return Ok(DebuggerCommand::StepInto);
            };
            let nivel = contexto.call_level();
            let conta = match no {
                // As chaves viram comandos vazios, que não são um passo. O tipo
                // do comando não é público no Rhai, só a descrição.
                ASTNode::Stmt(comando) => !format!("{comando:?}").starts_with("Noop"),
                // A última expressão de uma função (o `obj`) não é um comando:
                // vale a primeira de cada linha.
                _ => d
                    .gravando
                    .last()
                    .is_none_or(|p| (p.linha, p.nivel) != (linha, nivel)),
            };
            if !conta {
                return Ok(DebuggerCommand::StepInto);
            }
            let marcada = arquivo
                .and_then(|a| d.pontos.get(a))
                .is_some_and(|linhas| linhas.contains(&linha));
            if (marcada || !d.gravando.is_empty()) && d.gravando.len() < MAXIMO_DE_PASSOS {
                let mut variaveis = Vec::new();
                for (nome, _, valor) in contexto.scope().iter_raw() {
                    if let Some(globais) = valor.read_lock::<Globais>() {
                        variaveis.extend(
                            globais
                                .ler()
                                .iter()
                                .map(|(c, v)| (format!("{nome}.{c}"), texto_curto(v))),
                        );
                        continue;
                    }
                    match valor.read_lock::<Map>() {
                        // O `obj` aparece aberto; o `jogo` é grande demais.
                        Some(_) if nome == "jogo" => {}
                        Some(mapa) => variaveis.extend(
                            mapa.iter()
                                .map(|(c, v)| (format!("{nome}.{c}"), texto_curto(v))),
                        ),
                        None => variaveis.push((nome.to_string(), texto_curto(valor))),
                    }
                }
                d.gravando.push(Instrucao {
                    linha,
                    nivel,
                    variaveis,
                });
            }
            Ok(DebuggerCommand::StepInto)
        },
    );
}
