//! Abrir, criar e salvar cenas, e desfazer o que a IA fez.

use super::*;
use crate::{cena::PedidoDeCena, projeto::cena_nova};

pub fn abrir_cena(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["caminho", "criar"])?;
    let projeto = world.resource::<Projeto>().clone();
    let caminho = arquivos::normalizar(texto(argumentos, "caminho")?)?;
    let destino = arquivos::destino(&projeto.raiz, &caminho)?;
    let criar = match argumentos.get("criar") {
        None | Some(Value::Null) => false,
        Some(valor) => valor
            .as_bool()
            .ok_or("\"criar\" precisa ser true ou false")?,
    };
    let (atual, entidades) = retrato(world)?;
    if atual.difere_de(world.resource::<ArquivoDaCena>().salvo.as_ref()) {
        return Err("a cena aberta tem mudanças não salvas; salve ou desfaça antes".into());
    }
    if criar {
        conferir_nova(&caminho, &destino)?;
        let modo_2d = world.resource::<ConfigDoProjeto>().modo_2d;
        let trocas = vec![Troca {
            caminho: caminho.clone(),
            depois: Some(cena_nova(modo_2d).as_bytes().to_vec()),
            ..default()
        }];
        gravar_trocas(world, &trocas)?;
        concluir(world, trocas, format!("criou a cena {caminho}"))?;
    }
    let cena = cena::ler(&destino).map_err(|e| format!("{caminho}: {e}"))?;
    for entidade in entidades.values() {
        world.despawn(*entidade);
    }
    for (ordem, objeto) in cena.objetos.iter().enumerate() {
        cena::criar(&mut world.commands(), ordem as u32, objeto.clone());
    }
    world.flush();
    let mut arquivo = world.resource_mut::<ArquivoDaCena>();
    arquivo.caminho = destino;
    arquivo.salvo = Some(cena);
    arquivo.pode_salvar = true;
    arquivo.conhecer_o_disco();
    arquivo.aviso = "Cena carregada".into();
    world.resource_mut::<Historico>().trocar_de_cena();
    world.resource_mut::<Mcp>().para_o_editor.cena_trocada = true;
    avisar(world, format_args!("abriu a cena {caminho}"));
    Ok(json!({ "cena": caminho, "criada": criar }))
}

/// Uma cena nova fica em `cenas/` e nunca substitui outra.
fn conferir_nova(caminho: &str, destino: &Path) -> Result<(), String> {
    if !caminho.starts_with("cenas/") || !caminho.ends_with(".ron") {
        return Err("cenas novas ficam em cenas/*.ron".into());
    }
    if destino.exists() {
        return Err(format!("já existe: {caminho}"));
    }
    Ok(())
}

pub fn salvar_cena(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["como", "prefabs"])?;
    let projeto = world.resource::<Projeto>().clone();
    let prefabs = match argumentos.get("prefabs") {
        None | Some(Value::Null) => "perguntar",
        Some(valor) => valor
            .as_str()
            .filter(|v| ["perguntar", "todas", "so_esta"].contains(v))
            .ok_or("\"prefabs\" é \"perguntar\", \"todas\" ou \"so_esta\"")?,
    };
    let como = match argumentos.get("como") {
        None | Some(Value::Null) => None,
        Some(_) => {
            let caminho = arquivos::normalizar(texto(argumentos, "como")?)?;
            let destino = arquivos::destino(&projeto.raiz, &caminho)?;
            conferir_nova(&caminho, &destino)?;
            Some((caminho, destino))
        }
    };
    let arquivo = world.resource::<ArquivoDaCena>();
    if !arquivo.pode_salvar && como.is_none() {
        return Err("a cena não foi lida do disco: salvar apagaria o arquivo com erro".into());
    }
    let salvo = arquivo.salvo.clone();
    let (caminho, destino) = match como {
        Some(nova) => nova,
        None => {
            let caminho = projeto.relativo(&arquivo.caminho);
            let destino = arquivos::destino(&projeto.raiz, &caminho)?;
            if arquivo.mudou_no_disco() {
                return Err(world.resource_mut::<ArquivoDaCena>().recusar());
            }
            (caminho, destino)
        }
    };
    let (mut atual, _) = retrato(world)?;
    // Como no Ctrl+S: alguém decide se as outras cópias mudam.
    let ja = &world.resource::<Mcp>().propagadas;
    let mut perguntas = prefab::alteradas(&projeto, &atual.0, salvo.as_ref(), ja);
    let mut propagados = Vec::new();
    match prefabs {
        "so_esta" => perguntas.clear(),
        "todas" if !perguntas.is_empty() => {
            propagados = propagar(world, &projeto, std::mem::take(&mut perguntas))?;
            atual = retrato(world)?.0;
        }
        _ => {}
    }
    let mut cena = atual.cena();
    if let Some(salva) = &salvo {
        cena.conservar(salva);
    }
    arquivos::gravar(&destino, cena::texto(&cena)?.as_bytes())?;
    let mut arquivo = world.resource_mut::<ArquivoDaCena>();
    arquivo.caminho = destino;
    arquivo.salvo = Some(cena);
    arquivo.pode_salvar = true;
    arquivo.conhecer_o_disco();
    arquivo.aviso = "Cena salva".into();
    let perguntando = !perguntas.is_empty();
    let mut mcp = world.resource_mut::<Mcp>();
    mcp.para_o_editor.salvar_scripts = true;
    mcp.para_o_editor.perguntas = Some(perguntas);
    if perguntando {
        mcp.ocupado = Some("há uma janela aberta no editor");
    }
    avisar(world, format_args!("salvou a cena {caminho}"));
    let mut saida = json!({ "cena": caminho });
    if !propagados.is_empty() {
        saida["prefabs_atualizados"] = json!(propagados);
    }
    if perguntando {
        saida["aviso"] = json!(
            "o editor está perguntando à pessoa se as outras cópias do prefab alterado mudam \
             também; para decidir por aqui, passe \"prefabs\""
        );
    }
    Ok(saida)
}

/// "Alterar todas", num passo do desfazer com os arquivos que mudarem.
fn propagar(
    world: &mut World,
    projeto: &Projeto,
    perguntas: Vec<(u32, String)>,
) -> Result<Vec<String>, String> {
    let aberta = world.resource::<ArquivoDaCena>().caminho.clone();
    // Tudo o que pode ser regravado precisa estar mesmo no projeto.
    let mut antes: HashMap<String, Vec<u8>> = HashMap::new();
    for (_, arquivo) in &perguntas {
        let outros = prefab::outras_cenas(projeto, &aberta)
            .into_iter()
            .chain(prefab::outros_prefabs(projeto, arquivo))
            .map(|c| projeto.relativo(&c))
            .chain([arquivo.clone()]);
        for nome in outros {
            let destino = arquivos::destino(&projeto.raiz, &nome)?;
            antes.insert(nome, fs::read(destino).map_err(|e| e.to_string())?);
        }
    }
    let (mut atual, _) = retrato(world)?;
    let mut erro = None;
    let mut feitos: Vec<String> = Vec::new();
    for (raiz, arquivo) in perguntas {
        if let Err(e) = prefab::propagar(projeto, &aberta, &mut atual.0, raiz, &arquivo) {
            erro = Some(format!("{arquivo}: {e}"));
            break;
        }
        feitos.push(arquivo);
    }
    let mut trocas = Vec::new();
    for (nome, bytes) in antes {
        let depois = fs::read(projeto.raiz.join(&nome)).ok();
        if depois.as_ref() != Some(&bytes) {
            trocas.push(Troca {
                caminho: nome,
                antes: Some(bytes),
                depois,
                ..default()
            });
        }
    }
    if let Some(erro) = erro {
        // Nada fica pela metade.
        historico::trocar_arquivos(projeto, &trocas, true, |_| None);
        return Err(format!("os prefabs não foram atualizados: {erro}"));
    }
    trocas.sort_by(|a, b| a.caminho.cmp(&b.caminho));
    let mudados: Vec<String> = trocas.iter().map(|t| t.caminho.clone()).collect();
    depois_de_trocar(world, &mudados);
    por_na_tela(world, atual)?;
    concluir(
        world,
        trocas,
        format!("atualizou as cópias de {}", feitos.join(", ")),
    )?;
    Ok(feitos)
}

pub fn desfazer(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["refazer"])?;
    let refazendo = match argumentos.get("refazer") {
        None | Some(Value::Null) => false,
        Some(valor) => valor
            .as_bool()
            .ok_or("\"refazer\" precisa ser true ou false")?,
    };
    let (atual, _) = retrato(world)?;
    let mut historico = world.resource_mut::<Historico>();
    match historico.proximo_e_da_ia(refazendo) {
        None => return Err("não há o que desfazer ou refazer".into()),
        Some(false) => {
            return Err("o último passo é da pessoa: só ela pode desfazê-lo (Ctrl+Z)".into());
        }
        Some(true) => {}
    }
    let volta = if refazendo {
        historico.refazer()
    } else {
        historico.desfazer()
    }
    .ok_or("não há o que desfazer ou refazer")?;
    let projeto = world.resource::<Projeto>().clone();
    let arquivo = world.resource::<ArquivoDaCena>();
    let aberta = projeto.relativo(&arquivo.caminho);
    let alterada = atual.difere_de(arquivo.salvo.as_ref());
    if let Some(cena) = volta.cena {
        por_na_tela(world, cena)?;
        seguir(world)?;
        // Já é a cena de agora: a próxima mudança conta como edição nova.
        let agora = retrato(world)?.0;
        world.resource_mut::<Historico>().observar(agora);
    }
    let (mudados, avisos) = historico::trocar_arquivos(
        &projeto,
        &volta.arquivos,
        !refazendo,
        historico::proteger_a_aberta(&aberta, alterada, &volta.arquivos, !refazendo),
    );
    depois_de_trocar(world, &mudados);
    if mudados.contains(&aberta) {
        world.write_message(PedidoDeCena::Carregar);
        world.resource_mut::<Historico>().reler();
    }
    let verbo = if refazendo { "refez" } else { "desfez" };
    avisar(world, format_args!("{verbo} o último passo dela"));
    for aviso in &avisos {
        avisar(world, aviso);
    }
    Ok(json!({ "arquivos": mudados, "avisos": avisos }))
}
