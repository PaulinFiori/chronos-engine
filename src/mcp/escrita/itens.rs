//! Importar e excluir arquivos e pastas de qualquer tipo.

use super::*;
use crate::{fisica::GerarColisor, mcp::importacao};

/// Quantos arquivos o aviso de "usado por" cita.
const CITADOS: usize = 20;

pub fn importar_arquivo(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["origem", "colisor"])?;
    let origem = texto(argumentos, "origem")?;
    let real = importacao::conferir(origem, &world.resource::<Mcp>().pastas_liberadas)?;
    let modelo = Item::de(&real) == Some(Item::Modelo);
    let colisor: Option<GerarColisor> = match argumentos.get("colisor") {
        None | Some(Value::Null) => None,
        Some(_) if !modelo => return Err("\"colisor\" só vale para um modelo".into()),
        Some(valor) => Some(de_json(valor, "colisor")?),
    };
    let projeto = world.resource::<Projeto>().clone();
    let novo = projeto.importar(&real)?;
    let caminho = projeto.relativo(&novo);
    // Um modelo com texturas ganha uma pasta só dele, que entra inteira.
    let item = match novo.parent() {
        Some(pasta) if modelo && pasta != projeto.raiz.join("modelos") => projeto.relativo(pasta),
        _ => caminho.clone(),
    };
    let mut trocas = vec![Troca::de_item(&projeto, &item, true)?];
    if let Some(colisor) = colisor {
        let com_colisor = lembrar_colisor(world, &projeto, &caminho, colisor);
        match com_colisor {
            Ok(troca) => trocas.push(troca),
            Err(erro) => {
                historico::trocar_arquivos(&projeto, &trocas, true, |_| None);
                return Err(erro);
            }
        }
    }
    depois_de_trocar(world, std::slice::from_ref(&caminho));
    concluir(
        world,
        trocas,
        format!("importou {caminho} de {}", real.display()),
    )?;
    Ok(json!({
        "caminho": caminho,
        "tipo": Item::de(&novo).map(Item::nome),
        "bytes": fs::metadata(&novo).map_or(0, |d| d.len()),
    }))
}

/// O colisor que as cópias do modelo ganham ao ir para a cena.
fn lembrar_colisor(
    world: &mut World,
    projeto: &Projeto,
    modelo: &str,
    colisor: GerarColisor,
) -> Result<Troca, String> {
    let antes = fs::read(arquivos::destino(&projeto.raiz, ARQUIVO_DO_PROJETO)?).ok();
    let mut nova = match &antes {
        Some(_) => ConfigDoProjeto::tentar_ler(projeto)
            .map_err(|e| format!("o projeto.ron está com problema: {e}"))?,
        None => ConfigDoProjeto::default(),
    };
    nova.colisores_de_modelos.insert(modelo.into(), colisor);
    let troca = troca_da_config(antes, &nova)?;
    gravar_trocas(world, std::slice::from_ref(&troca))?;
    Ok(troca)
}

pub fn excluir_arquivo(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["caminho"])?;
    let projeto = world.resource::<Projeto>().clone();
    let caminho = arquivos::normalizar(texto(argumentos, "caminho")?)?;
    if caminho == ARQUIVO_DO_PROJETO {
        return Err("as configurações do projeto não podem ser excluídas".into());
    }
    let real = arquivos::lugar(&projeto.raiz, &caminho)?;
    let dados = fs::symlink_metadata(&real).map_err(|_| format!("não encontrado: {caminho}"))?;
    let e_pasta = dados.is_dir();
    let troca = if !e_pasta && arquivos::e_de_texto(&caminho) {
        let (_, destino) = alteravel(world, &caminho)?;
        Troca {
            caminho: caminho.clone(),
            antes: Some(fs::read(&destino).map_err(|e| e.to_string())?),
            ..default()
        }
    } else {
        if e_pasta {
            conferir_pasta(world, &caminho, &real)?;
        }
        Troca::de_item(&projeto, &caminho, false)?
    };
    let usado_por = quem_usa(world, &projeto, &caminho, e_pasta)?;
    let trocas = vec![troca];
    gravar_trocas(world, &trocas)?;
    let o_que = if e_pasta { "a pasta" } else { "o arquivo" };
    concluir(
        world,
        trocas,
        format!("excluiu {o_que} {caminho} (está na .lixeira)"),
    )?;
    let mut saida = json!({ "excluido": caminho });
    if !usado_por.is_empty() {
        saida["ainda_usado_por"] = json!(usado_por);
    }
    Ok(saida)
}

/// Uma pasta não sai levando a cena aberta nem um script não salvo.
fn conferir_pasta(world: &World, caminho: &str, real: &Path) -> Result<(), String> {
    let aberta = &world.resource::<ArquivoDaCena>().caminho;
    let contem = |arquivo: &Path| match (dunce::canonicalize(arquivo), dunce::canonicalize(real)) {
        (Ok(arquivo), Ok(pasta)) => arquivo.starts_with(pasta),
        _ => arquivo.starts_with(real),
    };
    if contem(aberta) {
        return Err("a cena aberta está nesta pasta: abra outra antes".into());
    }
    let dentro = format!("{caminho}/");
    let nao_salvo = world
        .resource::<Mcp>()
        .nao_salvos
        .read()
        .is_ok_and(|t| t.keys().any(|c| c.starts_with(&dentro)));
    if nao_salvo {
        return Err("há um script com mudanças não salvas nesta pasta".into());
    }
    Ok(())
}

/// Os textos do projeto que citam o caminho, e a cena aberta como está.
fn quem_usa(
    world: &mut World,
    projeto: &Projeto,
    caminho: &str,
    e_pasta: bool,
) -> Result<Vec<String>, String> {
    let fim = if e_pasta { "/" } else { "\"" };
    let citado = format!("\"{caminho}{fim}");
    let aberta = projeto.relativo(&world.resource::<ArquivoDaCena>().caminho);
    let mut usam = Vec::new();
    if cena::texto(&retrato(world)?.0.cena())?.contains(&citado) {
        usam.push(format!("{aberta} (a cena aberta)"));
    }
    for arquivo in arquivos::listar(&projeto.raiz, "")? {
        let nome = arquivo.caminho;
        let e_ele = nome == caminho || (e_pasta && nome.starts_with(&format!("{caminho}/")));
        if usam.len() < CITADOS
            && !e_ele
            && nome != aberta
            && arquivos::e_de_texto(&nome)
            && arquivos::ler_texto(&projeto.raiz, &nome).is_ok_and(|t| t.contains(&citado))
        {
            usam.push(nome);
        }
    }
    Ok(usam)
}
