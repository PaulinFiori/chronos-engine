//! Terreno, vegetação e luz pré-calculada pelo MCP: o que na tela se faz com
//! o pincel e o botão. As coordenadas `x` e `z` são as do mundo.

use serde::Deserialize;

use super::{objetos::procurar, *};
use crate::{
    guardados::{Dados, Guardados},
    luz::{Luz, PedidoDeLuz, Qualidade},
    mapa::MapaDeBlocos,
    terreno::{Camada, Pincel, Relevo},
    vegetacao::{Especie, Plantio},
};

/// Pinceladas por chamada.
const MAXIMO: usize = 500;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Gerar {
    #[serde(default)]
    semente: u32,
    altura: f32,
    largura: f32,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Modo {
    Elevar,
    Baixar,
    Suavizar,
    Nivelar,
    Pintar,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pincelada {
    modo: Modo,
    x: f32,
    z: f32,
    raio: f32,
    /// Metros no meio (elevar e baixar) ou de 0 a 1 (os outros).
    forca: Option<f32>,
    altura: Option<f32>,
    camada: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plantar {
    x: f32,
    z: f32,
    raio: f32,
    /// Mudas por metro quadrado.
    densidade: f32,
    especies: Option<Vec<usize>>,
    #[serde(default)]
    semente: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Circulo {
    x: f32,
    z: f32,
    raio: f32,
}

fn lista<T: DeserializeOwned>(argumentos: &Argumentos, nome: &str) -> Result<Vec<T>, String> {
    let Some(valor) = argumentos.get(nome) else {
        return Ok(Vec::new());
    };
    let lista: Vec<T> = de_json(valor, nome)?;
    if lista.len() > MAXIMO {
        return Err(format!("\"{nome}\" aceita até {MAXIMO} por chamada"));
    }
    Ok(lista)
}

fn id(argumentos: &Argumentos) -> Result<u32, String> {
    argumentos
        .get("id")
        .and_then(numero)
        .ok_or_else(|| "passe \"id\", o do objeto".into())
}

/// O primeiro nome livre da pasta.
fn arquivo_novo(projeto: &Projeto, pasta: &str, nome: &str) -> String {
    (1..)
        .map(|n| match n {
            1 => format!("{pasta}/{nome}.ron"),
            n => format!("{pasta}/{nome} {n}.ron"),
        })
        .find(|c| !projeto.raiz.join(c).exists())
        .unwrap_or_default()
}

/// Os dados de um arquivo, lidos do disco: é o que vale para quem não está
/// com o pincel na mão.
fn carregar<T: Dados>(world: &mut World, arquivo: &str) -> Result<T, String> {
    let projeto = world.resource::<Projeto>().clone();
    world.get_resource_or_init::<Guardados<T>>();
    let caminho = arquivos::resolver(&projeto.raiz, arquivo)?;
    T::ler(&caminho).map_err(|e| format!("{arquivo}: {e}"))
}

/// Grava os dados novos e, se for o caso, liga o arquivo ao objeto.
fn guardar<T: Dados>(
    world: &mut World,
    id: u32,
    arquivo: &str,
    dados: T,
    tipo: Option<Tipo>,
    mensagem: String,
) -> Result<(), String> {
    dados.conferir()?;
    let projeto = world.resource::<Projeto>().clone();
    let caminho = projeto.raiz.join(arquivo);
    let antes = fs::read(&caminho).ok();
    let depois = dados.texto()?.into_bytes();
    // Pela memória, para o desenho não precisar ler o arquivo de novo.
    world
        .get_resource_or_init::<Guardados<T>>()
        .definir(arquivo, dados);
    world
        .resource::<Guardados<T>>()
        .gravar(&projeto.raiz, arquivo)?;
    if let Some(tipo) = tipo {
        let entidade = retrato(world)?.1[&id];
        world.entity_mut(entidade).insert(tipo);
    }
    let troca = Troca {
        caminho: arquivo.to_string(),
        antes,
        depois: Some(depois),
        ..default()
    };
    concluir(world, vec![troca], mensagem)
}

pub(super) fn editar_terreno(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(
        argumentos,
        &[
            "id",
            "tamanho",
            "resolucao",
            "camadas",
            "gerar",
            "pinceladas",
            "medir",
        ],
    )?;
    let id = id(argumentos)?;
    let cena = retrato(world)?.0;
    let objeto = procurar(&cena, id)?;
    let Tipo::Terreno { arquivo } = &objeto.tipo else {
        return Err(format!("o objeto {id} não é um Terreno"));
    };
    let transform = cena::transform_de(objeto);
    let projeto = world.resource::<Projeto>().clone();
    let novo_arquivo = arquivo.is_empty();
    let arquivo = match novo_arquivo {
        true => arquivo_novo(&projeto, "terrenos", "terreno"),
        false => arquivo.clone(),
    };
    let antes: Relevo = match novo_arquivo {
        true => Relevo::novo(64.0, 129),
        false => carregar(world, &arquivo)?,
    };
    let mut relevo = antes.clone();
    if let Some(valor) = argumentos.get("tamanho") {
        relevo.tamanho = de_json(valor, "tamanho")?;
    }
    if let Some(valor) = argumentos.get("resolucao") {
        let resolucao = de_json(valor, "resolucao")?;
        if !crate::terreno::RESOLUCOES.contains(&resolucao) {
            return Err(format!(
                "a resolução é uma de {:?}",
                crate::terreno::RESOLUCOES
            ));
        }
        relevo.redimensionar(resolucao);
    }
    if let Some(valor) = argumentos.get("camadas") {
        let camadas: Vec<Camada> = de_json(valor, "camadas")?;
        for camada in &camadas {
            imagem_de_fundo(&projeto, &camada.textura)?;
        }
        relevo.camadas = camadas;
    }
    relevo.conferir()?;
    if let Some(valor) = argumentos.get("gerar") {
        let g: Gerar = de_json(valor, "gerar")?;
        relevo.gerar(g.semente, g.altura, g.largura);
    }
    let inverso = transform.compute_affine().inverse();
    let local = |x: f32, z: f32| {
        let p = inverso.transform_point3(Vec3::new(x, transform.translation.y, z));
        Vec2::new(p.x, p.z)
    };
    let escala = transform.scale.x.abs().max(0.001);
    for p in lista::<Pincelada>(argumentos, "pinceladas")? {
        if p.raio.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return Err("o raio de uma pincelada é maior que zero".into());
        }
        let pincel = match p.modo {
            Modo::Elevar => Pincel::Elevar,
            Modo::Baixar => Pincel::Baixar,
            Modo::Suavizar => Pincel::Suavizar,
            Modo::Nivelar => Pincel::Nivelar(p.altura.ok_or("\"nivelar\" pede \"altura\"")?),
            Modo::Pintar => Pincel::Pintar(
                p.camada
                    .filter(|&c| c < relevo.camadas.len())
                    .ok_or("\"pintar\" pede \"camada\", de 0 ao número de camadas menos um")?,
            ),
        };
        relevo.pincelar(
            pincel,
            local(p.x, p.z),
            p.raio / escala,
            p.forca.unwrap_or(1.0),
        );
    }
    let medir: Vec<[f32; 2]> = lista(argumentos, "medir")?;
    let medidas: Vec<Value> = medir
        .iter()
        .map(|&[x, z]| {
            let p = local(x, z);
            let altura = relevo
                .altura_em(p.x, p.y)
                .map(|y| transform.transform_point(Vec3::new(p.x, y, p.y)).y);
            json!({ "x": x, "z": z, "altura": altura })
        })
        .collect();
    let extremo = |f: fn(f32, f32) -> f32| relevo.alturas.iter().copied().reduce(f);
    let resposta = json!({
        "arquivo": arquivo,
        "tamanho": relevo.tamanho,
        "resolucao": relevo.resolucao,
        "camadas": relevo.camadas.len(),
        "altura_minima": extremo(f32::min),
        "altura_maxima": extremo(f32::max),
        "medidas": medidas,
    });
    if novo_arquivo || relevo != antes {
        let tipo = novo_arquivo.then(|| Tipo::Terreno {
            arquivo: arquivo.clone(),
        });
        let mensagem = format!("terreno {arquivo} mudado.");
        guardar(world, id, &arquivo, relevo, tipo, mensagem)?;
    }
    Ok(resposta)
}

/// A altura do terreno mais alto da cena em `(x, z)` do mundo.
fn chao(terrenos: &[(Transform, Relevo)], x: f32, z: f32) -> Option<f32> {
    terrenos
        .iter()
        .filter_map(|(t, relevo)| {
            let inverso = t.compute_affine().inverse();
            let toque = relevo.atingir(
                inverso.transform_point3(Vec3::new(x, 10_000.0, z)),
                inverso.transform_vector3(Vec3::NEG_Y),
            )?;
            Some(t.transform_point(toque).y)
        })
        .reduce(f32::max)
}

pub(super) fn editar_vegetacao(
    world: &mut World,
    argumentos: &Argumentos,
) -> Result<Value, String> {
    so_estes(
        argumentos,
        &["id", "especies", "limpar", "arrancar", "plantar"],
    )?;
    let id = id(argumentos)?;
    let cena = retrato(world)?.0;
    let objeto = procurar(&cena, id)?;
    let Tipo::Vegetacao { arquivo } = &objeto.tipo else {
        return Err(format!("o objeto {id} não é uma Vegetação"));
    };
    let transform = cena::transform_de(objeto);
    let projeto = world.resource::<Projeto>().clone();
    let novo_arquivo = arquivo.is_empty();
    let arquivo = match novo_arquivo {
        true => arquivo_novo(&projeto, "vegetacao", "vegetacao"),
        false => arquivo.clone(),
    };
    let antes: Plantio = match novo_arquivo {
        true => Plantio {
            especies: vec![Especie::default()],
            mudas: Vec::new(),
        },
        false => carregar(world, &arquivo)?,
    };
    let mut plantio = antes.clone();
    if let Some(valor) = argumentos.get("especies") {
        let especies: Vec<Especie> = de_json(valor, "especies")?;
        for especie in &especies {
            if !especie.modelo.is_empty() {
                existente(&projeto, &especie.modelo, Item::Modelo)?;
            }
            if !especie.material.is_empty() {
                existente(&projeto, &especie.material, Item::Material)?;
            }
        }
        let total = especies.len();
        plantio.especies = especies;
        plantio.mudas.retain(|m| (m.0 as usize) < total);
    }
    plantio.conferir()?;
    if argumentos.get("limpar").and_then(Value::as_bool) == Some(true) {
        plantio.mudas.clear();
    }
    let inverso = transform.compute_affine().inverse();
    let local = |x: f32, z: f32| {
        let p = inverso.transform_point3(Vec3::new(x, transform.translation.y, z));
        Vec2::new(p.x, p.z)
    };
    let escala = transform.scale.x.abs().max(0.001);
    let mut arrancadas = 0;
    for c in lista::<Circulo>(argumentos, "arrancar")? {
        arrancadas += plantio.arrancar(local(c.x, c.z), c.raio / escala);
    }
    let pedidos: Vec<Plantar> = lista(argumentos, "plantar")?;
    let mut terrenos = Vec::new();
    if !pedidos.is_empty() {
        for (_, o) in &cena.0 {
            if let Tipo::Terreno { arquivo } = &o.tipo
                && !arquivo.is_empty()
            {
                terrenos.push((cena::transform_de(o), carregar::<Relevo>(world, arquivo)?));
            }
        }
    }
    let mut plantadas = 0;
    for p in pedidos {
        if !(p.raio > 0.0 && p.raio <= 500.0 && p.densidade > 0.0 && p.densidade <= 50.0) {
            return Err("\"raio\" vai até 500 e \"densidade\" até 50, ambos maiores que 0".into());
        }
        let especies = p
            .especies
            .unwrap_or_else(|| (0..plantio.especies.len()).collect());
        plantadas += plantio.plantar(
            &especies,
            local(p.x, p.z),
            p.raio / escala,
            p.densidade,
            p.semente,
            |ponto| {
                let mundo = transform.transform_point(Vec3::new(ponto.x, 0.0, ponto.y));
                let y = chao(&terrenos, mundo.x, mundo.z).unwrap_or(transform.translation.y);
                Some(inverso.transform_point3(mundo.with_y(y)).y)
            },
        );
    }
    let resposta = json!({
        "arquivo": arquivo,
        "especies": plantio.especies.iter().map(|e| e.nome.clone()).collect::<Vec<_>>(),
        "mudas": plantio.mudas.len(),
        "plantadas": plantadas,
        "arrancadas": arrancadas,
    });
    if novo_arquivo || plantio != antes {
        let tipo = novo_arquivo.then(|| Tipo::Vegetacao {
            arquivo: arquivo.clone(),
        });
        let mensagem = format!("vegetação {arquivo} mudada.");
        guardar(world, id, &arquivo, plantio, tipo, mensagem)?;
    }
    Ok(resposta)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Celula {
    x: u32,
    y: u32,
    valor: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RetanguloDeBlocos {
    x: u32,
    y: u32,
    largura: u32,
    altura: u32,
    valor: u16,
}

pub(super) fn editar_mapa(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(
        argumentos,
        &[
            "id",
            "largura",
            "altura",
            "tamanho",
            "imagem",
            "folha",
            "pixelado",
            "cores",
            "solidos",
            "limpar",
            "blocos",
            "retangulos",
            "preencher",
        ],
    )?;
    let id = id(argumentos)?;
    let cena = retrato(world)?.0;
    let objeto = procurar(&cena, id)?;
    let Tipo::MapaDeBlocos {
        arquivo,
        camada,
        ordem,
    } = &objeto.tipo
    else {
        return Err(format!("o objeto {id} não é um Mapa de blocos"));
    };
    let projeto = world.resource::<Projeto>().clone();
    let novo_arquivo = arquivo.is_empty();
    let arquivo = match novo_arquivo {
        true => arquivo_novo(&projeto, "mapas", "mapa"),
        false => arquivo.clone(),
    };
    let antes: MapaDeBlocos = match novo_arquivo {
        true => MapaDeBlocos::novo(16, 10),
        false => carregar(world, &arquivo)?,
    };
    let mut mapa = antes.clone();
    let nova_l = match argumentos.get("largura") {
        Some(v) => de_json(v, "largura")?,
        None => mapa.largura,
    };
    let nova_a = match argumentos.get("altura") {
        Some(v) => de_json(v, "altura")?,
        None => mapa.altura,
    };
    if !(1..=crate::mapa::LADO_MAXIMO).contains(&nova_l)
        || !(1..=crate::mapa::LADO_MAXIMO).contains(&nova_a)
    {
        return Err(format!(
            "largura e altura vão de 1 a {}",
            crate::mapa::LADO_MAXIMO
        ));
    }
    mapa.redimensionar(nova_l, nova_a);
    if let Some(v) = argumentos.get("tamanho") {
        mapa.tamanho = de_json(v, "tamanho")?;
    }
    if let Some(v) = argumentos.get("imagem") {
        let img: String = de_json(v, "imagem")?;
        if !img.is_empty() {
            existente(&projeto, &img, Item::Imagem)?;
        }
        mapa.imagem = img;
    }
    if let Some(v) = argumentos.get("folha") {
        mapa.folha = de_json(v, "folha")?;
    }
    if let Some(v) = argumentos.get("pixelado") {
        mapa.pixelado = de_json(v, "pixelado")?;
    }
    if let Some(v) = argumentos.get("cores") {
        mapa.cores = de_json(v, "cores")?;
    }
    if let Some(v) = argumentos.get("solidos") {
        mapa.solidos = de_json(v, "solidos")?;
    }
    mapa.conferir()?;
    if argumentos.get("limpar").and_then(Value::as_bool) == Some(true) {
        mapa.blocos.fill(0);
    }
    for r in lista::<RetanguloDeBlocos>(argumentos, "retangulos")? {
        mapa.retangulo(r.x, r.y, r.largura, r.altura, r.valor);
    }
    for c in lista::<Celula>(argumentos, "blocos")? {
        if c.x >= mapa.largura || c.y >= mapa.altura {
            return Err(format!(
                "célula ({}, {}) fora do mapa {}x{}",
                c.x, c.y, mapa.largura, mapa.altura
            ));
        }
        mapa.definir(c.x, c.y, c.valor);
    }
    for p in lista::<Celula>(argumentos, "preencher")? {
        if p.x >= mapa.largura || p.y >= mapa.altura {
            return Err(format!(
                "célula ({}, {}) fora do mapa {}x{}",
                p.x, p.y, mapa.largura, mapa.altura
            ));
        }
        mapa.preencher(p.x, p.y, p.valor);
    }
    let preenchidos = mapa.blocos.iter().filter(|&&b| b > 0).count();
    let retangulos_solidos = mapa.retangulos_solidos().len();
    let resposta = json!({
        "arquivo": arquivo,
        "largura": mapa.largura,
        "altura": mapa.altura,
        "tamanho": mapa.tamanho,
        "preenchidos": preenchidos,
        "retangulos_solidos": retangulos_solidos,
    });
    if novo_arquivo || mapa != antes {
        let tipo = novo_arquivo.then(|| Tipo::MapaDeBlocos {
            arquivo: arquivo.clone(),
            camada: *camada,
            ordem: *ordem,
        });
        let mensagem = format!("mapa {arquivo} mudado.");
        guardar(world, id, &arquivo, mapa, tipo, mensagem)?;
    }
    Ok(resposta)
}

/// Pede o cálculo, que segue em outra thread; o andamento sai em `estado`.
pub(super) fn calcular_luz(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(
        argumentos,
        &["apagar", "pontos_por_metro", "amostras", "rebotes"],
    )?;
    let apagar = argumentos.get("apagar").and_then(Value::as_bool) == Some(true);
    let mut luz = world
        .get_resource_mut::<Luz>()
        .ok_or("este editor não calcula luz")?;
    if luz.andamento().is_some() {
        return Err("já há um cálculo em andamento; veja em `estado`".into());
    }
    let mut q: Qualidade = luz.qualidade;
    if let Some(valor) = argumentos.get("pontos_por_metro") {
        q.pontos_por_metro = de_json(valor, "pontos_por_metro")?;
    }
    if let Some(valor) = argumentos.get("amostras") {
        q.amostras = de_json(valor, "amostras")?;
    }
    if let Some(valor) = argumentos.get("rebotes") {
        q.rebotes = de_json(valor, "rebotes")?;
    }
    q.conferir()?;
    luz.qualidade = q;
    luz.pedido = Some(if apagar {
        PedidoDeLuz::Apagar
    } else {
        PedidoDeLuz::Calcular
    });
    let oque = if apagar { "apagar" } else { "calcular" };
    avisar(world, format!("pediu para {oque} a luz da cena."));
    Ok(json!({ "pedido": oque }))
}
