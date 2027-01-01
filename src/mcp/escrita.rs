//! As ferramentas que alteram o projeto. Rodam no mundo, no fim do quadro, e
//! cada chamada vira um passo do desfazer. Tudo é conferido antes de mudar
//! qualquer coisa.

mod cenario;
mod cenas;
mod itens;
pub(super) mod objetos;

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    mem::discriminant,
    path::{Path, PathBuf},
};

use bevy::{ecs::system::RunSystemOnce, prelude::*};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::{
    Mcp, arquivos,
    mundo::{nome_do_tipo, retrato},
};
use crate::{
    acoes::AcaoPronta,
    animacao::Animacao,
    audio::{Audio, Grupo},
    cena::{
        self, ArquivoDaCena, Cena, DadosDaCena, DoPrefab, Instantaneo, Tipo, UsaMaterial,
        UsaScripts, VersaoDosMateriais,
    },
    config::{ARQUIVO_DO_PROJETO, ConfigDoProjeto},
    console::Console,
    editor::{
        Objetos,
        hierarquia::{self, Acao},
        historico::{self, Historico, Troca},
        prefab,
        selecao::Selecionado,
    },
    fisica::{Fisica, Forma},
    jogo::Jogo,
    logica::Logica,
    navegacao::Destino,
    parentesco::{self, Pai, descende},
    particulas::Particulas,
    projeto::{Item, Material, Projeto},
    scripts::Scripts,
    visual::{Fundo, Visual, shader},
};

type Argumentos = Map<String, Value>;

pub fn executar(world: &mut World, nome: &str, argumentos: &Value) -> Result<Value, String> {
    let mcp = world.resource::<Mcp>();
    if !mcp.permitir_alteracoes {
        return Err("alterações não permitidas: peça para a pessoa marcar \
                    \"Permitir alterações\" em Editar > Acesso para IAs (MCP)"
            .into());
    }
    if world.resource::<Jogo>().rodando() {
        return Err("o editor está no Play; pare o jogo antes de alterar".into());
    }
    if let Some(motivo) = mcp.ocupado {
        return Err(format!("{motivo}; tente de novo depois"));
    }
    let vazio = Map::new();
    let argumentos = match argumentos {
        Value::Null => &vazio,
        Value::Object(mapa) => mapa,
        _ => return Err("os argumentos precisam ser um objeto".into()),
    };
    // Fecha a edição que a pessoa fez e ainda não entrou no desfazer, para ela
    // não se misturar com a da IA.
    let antes = retrato(world)?.0;
    world.resource_mut::<Historico>().observar(antes);
    // Os filhos anotam onde o pai está, para acompanharem o que mudar agora.
    seguir(world)?;

    match nome {
        "criar_objeto" => objetos::criar_objeto(world, argumentos),
        "mudar_objeto" => objetos::mudar_objeto(world, argumentos),
        "excluir_objetos" => objetos::excluir_objetos(world, argumentos),
        "criar_prefab" => objetos::criar_prefab(world, argumentos),
        "escrever_arquivo" => escrever_arquivo(world, argumentos),
        "editar_arquivo" => editar_arquivo(world, argumentos),
        "importar_arquivo" => itens::importar_arquivo(world, argumentos),
        "excluir_arquivo" => itens::excluir_arquivo(world, argumentos),
        "abrir_cena" => cenas::abrir_cena(world, argumentos),
        "salvar_cena" => cenas::salvar_cena(world, argumentos),
        "desfazer" => cenas::desfazer(world, argumentos),
        "configurar_projeto" => configurar_projeto(world, argumentos),
        "editar_terreno" => cenario::editar_terreno(world, argumentos),
        "editar_vegetacao" => cenario::editar_vegetacao(world, argumentos),
        "editar_mapa" => cenario::editar_mapa(world, argumentos),
        "calcular_luz" => cenario::calcular_luz(world, argumentos),
        "executar_extensao" => executar_extensao(world, argumentos),
        "exportar_jogo" => exportar_jogo(world, argumentos),
        _ => Err(format!("ferramenta desconhecida: {nome}")),
    }
}

fn seguir(world: &mut World) -> Result<(), String> {
    world
        .run_system_once(parentesco::seguir_pais)
        .map_err(|e| e.to_string())
}

/// Fecha a chamada: um passo no desfazer e uma linha no Console.
fn concluir(world: &mut World, trocas: Vec<Troca>, mensagem: String) -> Result<(), String> {
    seguir(world)?;
    let depois = retrato(world)?.0;
    world
        .resource_mut::<Historico>()
        .registrar_da_ia(depois, trocas);
    avisar(world, mensagem);
    Ok(())
}

fn avisar(world: &mut World, mensagem: impl std::fmt::Display) {
    world
        .resource_mut::<Console>()
        .escrever(format!("IA: {mensagem}"));
}

/// Grava as trocas: todas, ou nenhuma.
fn gravar_trocas(world: &mut World, trocas: &[Troca]) -> Result<(), String> {
    let projeto = world.resource::<Projeto>().clone();
    let (mudados, avisos) = historico::trocar_arquivos(&projeto, trocas, false, |_| None);
    if !avisos.is_empty() {
        historico::trocar_arquivos(&projeto, trocas, true, |_| None);
        return Err(format!("não foi possível gravar: {}", avisos.join("; ")));
    }
    depois_de_trocar(world, &mudados);
    Ok(())
}

/// O editor relê o que mudou no disco.
fn depois_de_trocar(world: &mut World, mudados: &[String]) {
    if mudados.iter().any(|c| c.ends_with(".rhai")) {
        world.resource_mut::<Scripts>().limpar();
    }
    if !mudados.is_empty() {
        world.resource_mut::<VersaoDosMateriais>().0 += 1;
    }
    if mudados.iter().any(|c| c == ARQUIVO_DO_PROJETO) {
        let config = ConfigDoProjeto::carregar(world.resource::<Projeto>());
        world.insert_resource(config);
    }
}

/// Põe a cena de um retrato na tela, sem recriar o que continua igual.
fn por_na_tela(world: &mut World, cena: Instantaneo) -> Result<(), String> {
    world
        .run_system_once_with(
            |In(cena): In<Instantaneo>, mut commands: Commands, objetos: DadosDaCena| {
                cena::restaurar(&mut commands, &objetos, &cena);
            },
            cena,
        )
        .map_err(|e| e.to_string())
}

// ---- Argumentos ----

fn so_estes(argumentos: &Argumentos, nomes: &[&str]) -> Result<(), String> {
    match argumentos.keys().find(|k| !nomes.contains(&k.as_str())) {
        Some(sobra) => Err(format!("argumento desconhecido: \"{sobra}\"")),
        None => Ok(()),
    }
}

fn texto<'a>(argumentos: &'a Argumentos, nome: &str) -> Result<&'a str, String> {
    argumentos
        .get(nome)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("passe \"{nome}\", um texto"))
}

fn numero(valor: &Value) -> Option<u32> {
    valor.as_u64().and_then(|n| u32::try_from(n).ok())
}

fn de_json<T: DeserializeOwned>(valor: &Value, nome: &str) -> Result<T, String> {
    serde_json::from_value(valor.clone()).map_err(|e| format!("\"{nome}\" inválido: {e}"))
}

fn vetor(argumentos: &Argumentos, nome: &str) -> Result<Option<Vec3>, String> {
    let Some(valor) = argumentos.get(nome) else {
        return Ok(None);
    };
    let [x, y, z]: [f32; 3] = de_json(valor, nome)?;
    let v = Vec3::new(x, y, z);
    if !v.is_finite() {
        return Err(format!("\"{nome}\" tem um número grande demais"));
    }
    Ok(Some(v))
}

fn imagem_de_fundo(projeto: &Projeto, arquivo: &str) -> Result<(), String> {
    match arquivo.is_empty() {
        true => Ok(()),
        false => existente(projeto, arquivo, Item::Imagem).map(drop),
    }
}

/// Um arquivo do projeto que existe e é do tipo esperado.
fn existente(projeto: &Projeto, caminho: &str, item: Item) -> Result<PathBuf, String> {
    let real = arquivos::resolver(&projeto.raiz, caminho)?;
    if !real.is_file() || Item::de(&real) != Some(item) {
        return Err(format!(
            "\"{caminho}\" não é um arquivo do tipo {}",
            item.nome()
        ));
    }
    Ok(real)
}

// ---- Arquivos ----

/// O caminho de um arquivo que a IA quer mudar, se ela pode.
fn alteravel(world: &World, caminho: &str) -> Result<(String, PathBuf), String> {
    let projeto = world.resource::<Projeto>();
    let caminho = arquivos::normalizar(caminho)?;
    let destino = arquivos::destino(&projeto.raiz, &caminho)?;
    if mesmo_arquivo(&destino, &world.resource::<ArquivoDaCena>().caminho) {
        return Err("esta é a cena aberta: mude os objetos e use salvar_cena".into());
    }
    let pendente = world
        .resource::<Mcp>()
        .nao_salvos
        .read()
        .is_ok_and(|t| t.contains_key(&caminho));
    if pendente {
        return Err(format!(
            "{caminho} tem mudanças não salvas no painel Script; peça para a pessoa salvar antes"
        ));
    }
    Ok((caminho, destino))
}

fn mesmo_arquivo(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (dunce::canonicalize(a), dunce::canonicalize(b)),
            (Ok(a), Ok(b)) if a == b
        )
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Conteudo {
    Projeto,
    Material,
    Idioma,
    Cena,
    Prefab,
    Script,
    Shader,
    Grafo,
}

/// O que é um `.ron`, se for válido.
fn classificar(caminho: &str, conteudo: &str) -> Result<Conteudo, String> {
    if caminho == ARQUIVO_DO_PROJETO {
        ron::from_str::<ConfigDoProjeto>(conteudo).map_err(|e| e.to_string())?;
        return Ok(Conteudo::Projeto);
    }
    if caminho.starts_with("idiomas/") {
        crate::idioma::Idioma::interpretar(conteudo)?;
        return Ok(Conteudo::Idioma);
    }
    if Material::interpretar_texto(conteudo).is_ok() {
        return Ok(Conteudo::Material);
    }
    let cena = cena::interpretar(conteudo).map_err(|erro| {
        // Na pasta dos materiais, o erro que ajuda é o do material.
        match ron::from_str::<Material>(conteudo) {
            Err(do_material) if caminho.starts_with("materiais/") => do_material.to_string(),
            _ => erro,
        }
    })?;
    match cena
        .objetos
        .iter()
        .filter(|o| o.tipo == Tipo::Camera)
        .count()
    {
        1 => Ok(Conteudo::Cena),
        0 => {
            conferir_prefab(caminho, &cena)?;
            Ok(Conteudo::Prefab)
        }
        n => Err(format!("a cena precisa de 1 câmera, mas tem {n}")),
    }
}

fn conferir_prefab(caminho: &str, cena: &Cena) -> Result<(), String> {
    let raiz = cena
        .objetos
        .first()
        .and_then(|o| o.prefab.as_ref())
        .is_some_and(|p| p.arquivo == caminho && p.parte == 0);
    let mut partes = BTreeSet::new();
    let resto = cena.objetos.iter().enumerate().all(|(i, o)| {
        let Some(p) = &o.prefab else {
            return false;
        };
        if i == 0 {
            return partes.insert(p.parte);
        }
        let Some(pai_idx) = o.pai else {
            return false;
        };
        if p.arquivo == caminho {
            partes.insert(p.parte)
        } else if p.parte == 0 {
            // Raiz de um prefab aninhado: se pendurada diretamente neste prefab,
            // ocupa a parte `no_pai` dele.
            let pai_e_deste = cena
                .objetos
                .get(pai_idx as usize)
                .and_then(|pai| pai.prefab.as_ref())
                .is_some_and(|pp| pp.arquivo == caminho);
            if pai_e_deste {
                p.no_pai.is_some_and(|np| partes.insert(np))
            } else {
                true
            }
        } else {
            // Parte interna de um prefab aninhado: precisa existir a raiz dele na cena.
            cena.objetos.iter().any(|r| {
                r.prefab
                    .as_ref()
                    .is_some_and(|rp| rp.arquivo == p.arquivo && rp.parte == 0)
            })
        }
    });
    if raiz && resto {
        Ok(())
    } else {
        Err(format!(
            "sem câmera, só vale como prefab: a raiz primeiro, os outros dentro dela, e cada \
             objeto com prefab: Some((arquivo: \"{caminho}\", parte: N)), a raiz na parte 0 \
             (ou um prefab aninhado com parte: 0 e no_pai: Some(N))"
        ))
    }
}

fn validar(caminho: &str, conteudo: &str, antigo: Option<&[u8]>) -> Result<Conteudo, String> {
    if caminho.ends_with(".rhai") {
        return Ok(Conteudo::Script);
    }
    if caminho.ends_with(".wgsl") {
        return Ok(Conteudo::Shader);
    }
    if caminho.ends_with(crate::visual::grafo::SUFIXO) {
        crate::visual::grafo::Grafo::interpretar(conteudo)
            .map_err(|e| format!("{caminho} inválido: {e}"))?;
        return Ok(Conteudo::Grafo);
    }
    let novo = classificar(caminho, conteudo).map_err(|e| format!("{caminho} inválido: {e}"))?;
    let da_pasta = match caminho.split('/').next() {
        Some("cenas") => Some(Conteudo::Cena),
        Some("materiais") => Some(Conteudo::Material),
        Some("prefabs") => Some(Conteudo::Prefab),
        Some("idiomas") => Some(Conteudo::Idioma),
        _ => None,
    };
    // Um arquivo que já existe e é válido continua sendo o que era.
    let era = antigo
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .and_then(|texto| classificar(caminho, texto).ok());
    match era.or(da_pasta) {
        Some(esperado) if esperado != novo => Err(format!(
            "{caminho} precisa ser um arquivo do tipo {esperado:?}, não {novo:?}"
        )),
        _ => Ok(novo),
    }
}

fn escrever_arquivo(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["caminho", "conteudo", "versao"])?;
    let (caminho, destino) = alteravel(world, texto(argumentos, "caminho")?)?;
    let conteudo = texto(argumentos, "conteudo")?;
    let antigo = fs::read(&destino).ok();
    let versao = argumentos.get("versao").and_then(Value::as_str);
    match (&antigo, versao) {
        (Some(_), None) => {
            return Err(format!(
                "{caminho} já existe: para substituir, passe a \"versao\" que o ler_arquivo deu"
            ));
        }
        (Some(antigo), Some(versao)) if arquivos::versao(antigo) != versao => {
            return Err(format!(
                "{caminho} mudou desde que foi lido: leia de novo com ler_arquivo"
            ));
        }
        (None, Some(_)) => {
            return Err(format!("{caminho} não existe mais: crie sem \"versao\""));
        }
        _ => {}
    }
    gravar_arquivo(world, caminho, antigo, conteudo)
}

fn editar_arquivo(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["caminho", "antigo", "novo"])?;
    let (caminho, _) = alteravel(world, texto(argumentos, "caminho")?)?;
    let procurado = texto(argumentos, "antigo")?;
    let novo = texto(argumentos, "novo")?;
    if procurado.is_empty() {
        return Err("\"antigo\" não pode ser vazio".into());
    }
    let atual = arquivos::ler_texto(&world.resource::<Projeto>().raiz, &caminho)?;
    match atual.matches(procurado).count() {
        1 => {}
        0 => return Err("o trecho não está no arquivo".into()),
        n => {
            return Err(format!(
                "o trecho aparece {n} vezes; passe um que seja único"
            ));
        }
    }
    let conteudo = atual.replacen(procurado, novo, 1);
    gravar_arquivo(world, caminho, Some(atual.into_bytes()), &conteudo)
}

fn gravar_arquivo(
    world: &mut World,
    caminho: String,
    antigo: Option<Vec<u8>>,
    conteudo: &str,
) -> Result<Value, String> {
    let tipo = validar(&caminho, conteudo, antigo.as_deref())?;
    let projeto = world.resource::<Projeto>().clone();
    let criado = antigo.is_none();
    let mut trocas = vec![Troca {
        caminho: caminho.clone(),
        antes: antigo.clone(),
        depois: Some(conteudo.as_bytes().to_vec()),
        ..default()
    }];
    let mut avisos = Vec::new();
    // O grafo leva o `.wgsl` junto, no mesmo passo do desfazer.
    if tipo == Conteudo::Grafo {
        use crate::visual::grafo::{CABECALHO, Grafo, SUFIXO};
        let shader = format!("{}.wgsl", caminho.trim_end_matches(SUFIXO));
        match Grafo::interpretar(conteudo)?.compilar() {
            Ok(codigo) => {
                let destino = arquivos::destino(&projeto.raiz, &shader)?;
                let antes = fs::read(destino).ok();
                if antes
                    .as_ref()
                    .is_some_and(|a| !a.starts_with(CABECALHO.as_bytes()))
                {
                    avisos.push(format!("{shader} foi escrito à mão e ficou como estava"));
                } else {
                    trocas.push(Troca {
                        caminho: shader,
                        antes,
                        depois: Some(codigo.into_bytes()),
                        ..default()
                    });
                }
            }
            Err(erro) => avisos.push(format!("o grafo não compila: {erro}")),
        }
    }
    // Um material pode ser escrito antes do que ele aponta, mas é bom avisar.
    if tipo == Conteudo::Material
        && let Ok(m) = ron::from_str::<Material>(conteudo)
    {
        if let Some(ref pai) = m.pai {
            Material::conferir_ciclo_proposto(&projeto.raiz, &caminho, pai)?;
            if !pai.is_empty() && !projeto.raiz.join(pai).is_file() {
                avisos.push(format!(
                    "{caminho} aponta para material mestre ausente: {pai}"
                ));
            }
        }
        for arquivo in [
            &m.textura,
            &m.normal,
            &m.textura_de_metal,
            &m.oclusao,
            &m.textura_emissiva,
            &m.shader,
        ] {
            if !arquivo.is_empty() && !projeto.raiz.join(arquivo).is_file() {
                avisos.push(format!("o material aponta para {arquivo}, que não existe"));
            }
        }
    }
    let mut na_aberta = None;
    let mut cenas = Vec::new();
    // Valida que um prefab gravado não cria ciclo (A contém B que contém A).
    if tipo == Conteudo::Prefab
        && let Ok((modelo_novo, _)) = prefab::de_cena(&cena::interpretar(conteudo)?)
    {
        prefab::validar_sem_ciclo(&projeto, &caminho, &modelo_novo)?;
    }
    // Um prefab que muda leva as cópias junto, como o "Alterar todas",
    // tanto nas cenas quanto em outros prefabs que o contenham aninhado.
    let modelo_antigo = (tipo == Conteudo::Prefab && !criado)
        .then(|| prefab::ler(&projeto.raiz.join(&caminho)).ok())
        .flatten();
    if let Some((modelo_antigo, _)) = modelo_antigo {
        let (modelo_novo, _) = prefab::de_cena(&cena::interpretar(conteudo)?)?;
        let aberta = world.resource::<ArquivoDaCena>().caminho.clone();
        let (atual, _) = retrato(world)?;
        let mut lista = atual.0.clone();
        prefab::atualizar(&mut lista, &caminho, &modelo_antigo, &modelo_novo, None);
        if lista != atual.0 {
            na_aberta = Some(Instantaneo(lista));
        }
        let destinos = prefab::outras_cenas(&projeto, &aberta)
            .into_iter()
            .chain(prefab::outros_prefabs(&projeto, &caminho));
        for outra in destinos {
            let nome = projeto.relativo(&outra);
            let lida = arquivos::destino(&projeto.raiz, &nome).and_then(|destino| {
                let bytes = fs::read(&destino).map_err(|e| e.to_string())?;
                Ok((bytes, cena::ler_objetos(&destino)?))
            });
            let (bytes, outra) = match lida {
                Ok(lida) => lida,
                Err(erro) => {
                    avisos.push(format!("{nome} ficou como estava: {erro}"));
                    continue;
                }
            };
            let mut objetos = prefab::lista_de(&outra);
            let antes = objetos.clone();
            prefab::atualizar(&mut objetos, &caminho, &modelo_antigo, &modelo_novo, None);
            if objetos != antes {
                trocas.push(Troca {
                    caminho: nome.clone(),
                    antes: Some(bytes),
                    depois: Some(cena::texto(&Instantaneo(objetos).cena())?.into_bytes()),
                    ..default()
                });
                cenas.push(nome);
            }
        }
    }
    trocas.retain(|t| t.antes != t.depois);
    gravar_trocas(world, &trocas)?;
    let aberta_mudou = na_aberta.is_some();
    if let Some(cena) = na_aberta {
        por_na_tela(world, cena)?;
        // Já propagadas: salvar não pergunta de novo sobre elas.
        let (atual, _) = retrato(world)?;
        let copias = prefab::copias(&atual.0, &caminho);
        world.resource_mut::<Mcp>().propagadas = copias;
    }
    let verbo = if criado { "criou" } else { "alterou" };
    let mut mensagem = format!("{verbo} o arquivo {caminho}");
    if aberta_mudou || !cenas.is_empty() {
        mensagem += " e atualizou as cópias do prefab";
    }
    concluir(world, trocas, mensagem)?;
    for aviso in &avisos {
        avisar(world, aviso);
    }
    let mut saida = json!({
        "caminho": caminho,
        "versao": arquivos::versao(conteudo.as_bytes()),
        "criado": criado,
    });
    if aberta_mudou {
        saida["cena_aberta"] = json!("cópias atualizadas; ainda não salvas");
    }
    if !cenas.is_empty() {
        saida["cenas_alteradas"] = json!(cenas);
    }
    if !avisos.is_empty() {
        saida["avisos"] = json!(avisos);
    }
    if tipo == Conteudo::Script
        && let Err(erro) = rhai::Engine::new().compile(conteudo)
    {
        // Gravado mesmo assim: quem escreve precisa saber.
        saida["erro_de_sintaxe"] = json!({
            "linha": erro.position().line(),
            "mensagem": erro.to_string(),
        });
    }
    if tipo == Conteudo::Shader
        && let Err(erro) = shader::conferir(conteudo)
    {
        saida["erro_de_sintaxe"] = json!({ "mensagem": erro });
    }
    Ok(saida)
}

// ---- Cena ----

/// Troca chaves de primeiro nível do `projeto.ron`; o resto fica como está.
fn configurar_projeto(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    if argumentos.is_empty() {
        return Err("diga o que configurar".into());
    }
    if argumentos.contains_key("versao_do_editor") {
        return Err("\"versao_do_editor\" é do editor".into());
    }
    let projeto = world.resource::<Projeto>().clone();
    let destino = arquivos::destino(&projeto.raiz, ARQUIVO_DO_PROJETO)?;
    let antigo = fs::read(&destino).ok();
    let atual = match &antigo {
        Some(_) => ConfigDoProjeto::tentar_ler(&projeto)
            .map_err(|e| format!("o projeto.ron está com problema: {e}"))?,
        None => ConfigDoProjeto::default(),
    };
    let mut mapa = serde_json::to_value(&atual).map_err(|e| e.to_string())?;
    for (chave, valor) in argumentos {
        mapa[chave.as_str()] = valor.clone();
    }
    let nova: ConfigDoProjeto =
        serde_json::from_value(mapa).map_err(|e| format!("configuração inválida: {e}"))?;
    conferir_config(&projeto, &nova)?;
    let trocas = vec![troca_da_config(antigo, &nova)?];
    gravar_trocas(world, &trocas)?;
    let chaves: Vec<&str> = argumentos.keys().map(String::as_str).collect();
    let mensagem = format!("mudou as configurações: {}", chaves.join(", "));
    concluir(world, trocas, mensagem)?;
    Ok(json!({ "alteradas": chaves }))
}

/// O `projeto.ron` com esta configuração.
fn troca_da_config(antes: Option<Vec<u8>>, nova: &ConfigDoProjeto) -> Result<Troca, String> {
    let formato = ron::ser::PrettyConfig::default();
    let texto = ron::ser::to_string_pretty(nova, formato).map_err(|e| e.to_string())? + "\n";
    Ok(Troca {
        caminho: ARQUIVO_DO_PROJETO.into(),
        antes,
        depois: Some(texto.into_bytes()),
        ..default()
    })
}

fn conferir_config(projeto: &Projeto, c: &ConfigDoProjeto) -> Result<(), String> {
    if c.nome.trim().is_empty() {
        return Err("o nome do jogo não pode ficar vazio".into());
    }
    existente(projeto, &c.cena_inicial, Item::Cena)?;
    for script in &c.scripts_globais {
        existente(projeto, script, Item::Script)?;
    }
    imagem_de_fundo(projeto, &c.carregamento.imagem)?;
    crate::fontes::conferir_referencia(&projeto.raiz, &c.tipografia_padrao)?;
    imagem_de_fundo(projeto, &c.icone)?;
    if !(320..=7680).contains(&c.largura) || !(240..=4320).contains(&c.altura) {
        return Err("a janela vai de 320x240 a 7680x4320".into());
    }
    if !(0.0..=100.0).contains(&c.gravidade)
        || !(0.0..=0.9).contains(&c.zona_morta)
        || !(0.0..=1.0).contains(&c.brilho_ao_redor)
        || !(0.0..=10.0).contains(&c.carregamento.minimo)
    {
        return Err("gravidade, zona_morta, brilho_ao_redor ou tempo mínimo fora da faixa".into());
    }
    let fora = |g| !(0.0..=1.0).contains(&c.mixer.de(g));
    if Grupo::TODOS.into_iter().any(fora) {
        return Err("os volumes do mixer vão de 0 a 1".into());
    }
    if c.rede.porta == 0
        || !(1..=crate::rede::comp::JOGADORES_MAXIMOS).contains(&c.rede.max_jogadores)
        || !(1..=60).contains(&c.rede.taxa)
    {
        return Err("rede: porta, max_jogadores (1 a 32) ou taxa (1 a 60) fora da faixa".into());
    }
    if !(crate::config::LIMITE_DE_OPERACOES_MIN..=crate::config::LIMITE_DE_OPERACOES_MAX)
        .contains(&c.limite_de_operacoes)
    {
        return Err(format!(
            "limite_de_operacoes vai de {} a {} (não pode ser desligado)",
            crate::config::LIMITE_DE_OPERACOES_MIN,
            crate::config::LIMITE_DE_OPERACOES_MAX
        ));
    }
    if !c.idioma_padrao.is_empty() {
        let caminho = format!("idiomas/{}.ron", c.idioma_padrao);
        if !projeto.raiz.join(&caminho).is_file() {
            return Err(format!("o idioma padrão {caminho} não existe"));
        }
    }
    Ok(())
}

fn executar_extensao(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["arquivo", "acao", "ids"])?;
    let projeto = world.resource::<Projeto>().clone();
    let arquivo = arquivos::normalizar(texto(argumentos, "arquivo")?)?;
    if !arquivo.starts_with("extensoes/") || !arquivo.ends_with(".rhai") {
        return Err("extensões ficam em extensoes/*.rhai".into());
    }
    let _ = arquivos::destino(&projeto.raiz, &arquivo)?;
    let acao = texto(argumentos, "acao")?;
    let ids: Vec<u32> = match argumentos.get("ids") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(lista)) => lista
            .iter()
            .map(|v| {
                v.as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or_else(|| "\"ids\" precisa ser uma lista de inteiros".to_string())
            })
            .collect::<Result<Vec<_>, _>>()?,
        _ => return Err("\"ids\" precisa ser uma lista de inteiros".into()),
    };
    let (atual, _) = retrato(world)?;
    let mut lista = atual.0.clone();
    let res = crate::editor::extensoes::executar(&projeto.raiz, &arquivo, acao, &mut lista, &ids)?;
    if res.mudou {
        por_na_tela(world, Instantaneo(lista))?;
    }
    concluir(
        world,
        Vec::new(),
        format!("executou extensão {arquivo} ({acao})"),
    )?;
    Ok(json!({
        "mudou": res.mudou,
        "mensagens": res.mensagens,
    }))
}

fn booleano(argumentos: &Argumentos, nome: &str) -> Result<Option<bool>, String> {
    super::play::booleano(argumentos, nome)
}

fn exportar_jogo(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(
        argumentos,
        &["plataforma", "pasta", "servidor", "baixar_modelo"],
    )?;
    let servidor = match argumentos.get("servidor") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        _ => return Err("\"servidor\" precisa ser verdadeiro ou falso".into()),
    };
    let baixar = booleano(argumentos, "baixar_modelo")?.unwrap_or(false);
    let plataforma = match argumentos.get("plataforma") {
        None | Some(Value::Null) => crate::exportar::Plataforma::EsteSistema,
        Some(Value::String(s)) => crate::exportar::Plataforma::de_chave(s)?,
        _ => {
            return Err(
                "\"plataforma\" precisa ser \"nativo\", \"windows\", \"web\" ou \"android\"".into(),
            );
        }
    };
    let pasta = match argumentos.get("pasta") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.as_str()),
        _ => return Err("\"pasta\" precisa ser um texto simples".into()),
    };
    let cena_atual = retrato(world)?.0;
    if cena_atual.difere_de(world.resource::<ArquivoDaCena>().salvo.as_ref()) {
        return Err("salve a cena antes de exportar (use salvar_cena)".into());
    }
    let projeto = world.resource::<Projeto>().clone();
    let config = world.resource::<ConfigDoProjeto>().clone();
    if !projeto.raiz.join(&config.cena_inicial).is_file() {
        return Err("a cena inicial configurada em projeto.ron não existe".into());
    }
    let (destino, exibicao) =
        crate::exportar::destino_mcp(&projeto.raiz, plataforma, &config.nome, pasta)?;
    {
        let mut build = world
            .get_resource_mut::<crate::exportar::EstadoDoBuild>()
            .ok_or("este editor não tem suporte a build")?;
        let pedido = crate::exportar::BuildPedido {
            assets: projeto.raiz,
            destino,
            destino_exibicao: exibicao.clone(),
            nome: config.nome,
            icone: config.icone,
            orientacao_android: config.orientacao_android,
            plataforma,
            servidor,
        };
        if baixar {
            build.iniciar_baixando(pedido)?;
        } else {
            build.iniciar_pedido(pedido)?;
        }
    }
    avisar(
        world,
        format!("iniciou build ({}) em {exibicao}.", plataforma.rotulo()),
    );
    Ok(json!({
        "estado": "em_andamento",
        "plataforma": plataforma.chave(),
        "destino": exibicao,
    }))
}
