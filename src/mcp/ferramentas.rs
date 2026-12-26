//! As ferramentas: o que cada uma recebe e devolve. As de arquivo rodam na
//! thread do servidor; as da cena pedem ao editor.

use std::{io::Cursor, path::Path};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use super::{
    NaoSalvos, arquivos,
    mundo::{Consulta, Retorno, Vista},
};
use crate::{editor::janelas::api_dos_scripts, projeto::Item};

/// Linhas e caracteres de um `ler_arquivo`, para caber na resposta.
const LINHAS: usize = 800;
const CARACTERES: usize = 40_000;

pub struct Contexto<'a> {
    pub raiz: &'a Path,
    pub nao_salvos: &'a NaoSalvos,
    pub mundo: &'a dyn Fn(Consulta) -> Result<Retorno, String>,
}

pub fn lista() -> Vec<Value> {
    let ferramenta = |nome: &str, descricao: &str, propriedades: Value| {
        json!({
            "name": nome,
            "description": descricao,
            "inputSchema": {
                "type": "object",
                "properties": propriedades,
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true, "openWorldHint": false },
        })
    };
    let inteiro =
        |descricao: &str| json!({ "type": "integer", "minimum": 0, "description": descricao });
    let texto = |descricao: &str| json!({ "type": "string", "description": descricao });
    vec![
        ferramenta(
            "estado",
            "Projeto, cena aberta (e se está salva), modo (editando, jogando ou pausado), \
             escala do tempo, valores globais dos scripts e scripts não salvos.",
            json!({}),
        ),
        ferramenta(
            "listar_objetos",
            "Objetos da cena aberta, com id, nome, pai, tipo, posição e componentes. \
             No Play, os valores são os de agora.",
            json!({}),
        ),
        ferramenta(
            "ler_objeto",
            "Todos os componentes de um objeto. No Play, também velocidade, no_chao e as \
             variáveis atuais. Passe id ou nome (nomes podem se repetir).",
            json!({ "id": inteiro("id de listar_objetos"), "nome": texto("nome exato") }),
        ),
        ferramenta(
            "listar_arquivos",
            "Arquivos do projeto (assets/): cenas, scripts, materiais, prefabs, modelos, \
             áudios e projeto.ron.",
            json!({ "pasta": texto("relativa a assets/, por exemplo scripts") }),
        ),
        ferramenta(
            "ler_arquivo",
            "Texto de um arquivo do projeto. Um script com mudanças não salvas vem como está \
             no editor, com nao_salvo: true.",
            json!({
                "caminho": texto("relativo a assets/, por exemplo scripts/girar.rhai"),
                "linha_inicial": inteiro("a partir de 1"),
                "linhas": inteiro("quantas linhas"),
            }),
        ),
        ferramenta(
            "ler_console",
            "Mensagens do Console do editor, as mais novas no fim.",
            json!({ "ultimas": inteiro("quantas mensagens; o padrão é 100") }),
        ),
        ferramenta(
            "erros_dos_scripts",
            "Erros de sintaxe de todos os scripts (conferidos agora, sem executar, incluindo \
             o texto não salvo) e erros de execução que estão no Console, que podem ser antigos.",
            json!({}),
        ),
        ferramenta(
            "capturar_vista",
            "Imagem PNG da vista 3D como está na tela (aba Cena ou Jogo).",
            json!({ "largura_max": inteiro("largura máxima em pixels; o padrão é 1280") }),
        ),
        ferramenta(
            "api_dos_scripts",
            "A API dos scripts Rhai da engine.",
            json!({}),
        ),
    ]
}

/// O resultado de um `tools/call`; `None` se a ferramenta não existe.
pub fn chamar(nome: &str, argumentos: &Value, contexto: &Contexto) -> Option<Value> {
    let resultado = match nome {
        "estado" => consultar(contexto, Consulta::Estado),
        "listar_objetos" => consultar(contexto, Consulta::Objetos),
        "ler_objeto" => ler_objeto(argumentos, contexto),
        "listar_arquivos" => listar_arquivos(argumentos, contexto),
        "ler_arquivo" => ler_arquivo(argumentos, contexto),
        "ler_console" => inteiro(argumentos, "ultimas")
            .and_then(|n| consultar(contexto, Consulta::Console(n.unwrap_or(100)))),
        "erros_dos_scripts" => erros_dos_scripts(contexto),
        "capturar_vista" => return Some(capturar_vista(argumentos, contexto).unwrap_or_else(erro)),
        "api_dos_scripts" => Ok(texto(api_dos_scripts().to_string())),
        _ => return None,
    };
    Some(resultado.unwrap_or_else(erro))
}

fn texto(texto: String) -> Value {
    json!({ "content": [{ "type": "text", "text": texto }], "isError": false })
}

fn erro(mensagem: String) -> Value {
    json!({ "content": [{ "type": "text", "text": mensagem }], "isError": true })
}

fn em_json(valor: &Value) -> Value {
    texto(valor.to_string())
}

fn consultar(contexto: &Contexto, consulta: Consulta) -> Result<Value, String> {
    match (contexto.mundo)(consulta)? {
        Retorno::Json(valor) => Ok(em_json(&valor)),
        Retorno::Vista(_) => Err("resposta inesperada".into()),
    }
}

/// Um argumento inteiro opcional.
fn inteiro(argumentos: &Value, nome: &str) -> Result<Option<usize>, String> {
    match &argumentos[nome] {
        Value::Null => Ok(None),
        valor => valor
            .as_u64()
            .map(|n| Some(n.min(u32::MAX.into()) as usize))
            .ok_or_else(|| format!("\"{nome}\" precisa ser um número inteiro positivo")),
    }
}

fn cadeia<'a>(argumentos: &'a Value, nome: &str) -> Result<Option<&'a str>, String> {
    match &argumentos[nome] {
        Value::Null => Ok(None),
        valor => valor
            .as_str()
            .map(Some)
            .ok_or_else(|| format!("\"{nome}\" precisa ser um texto")),
    }
}

fn ler_objeto(argumentos: &Value, contexto: &Contexto) -> Result<Value, String> {
    let id = inteiro(argumentos, "id")?.map(|n| n as u32);
    let nome = cadeia(argumentos, "nome")?.map(str::to_string);
    if id.is_none() && nome.is_none() {
        return Err("passe o id ou o nome do objeto".into());
    }
    consultar(contexto, Consulta::Objeto { id, nome })
}

fn nao_salvos(contexto: &Contexto) -> std::collections::BTreeMap<String, String> {
    contexto
        .nao_salvos
        .read()
        .map(|t| t.clone())
        .unwrap_or_default()
}

fn listar_arquivos(argumentos: &Value, contexto: &Contexto) -> Result<Value, String> {
    let pasta = cadeia(argumentos, "pasta")?.unwrap_or_default();
    let mudados = nao_salvos(contexto);
    let itens: Vec<Value> = arquivos::listar(contexto.raiz, pasta)?
        .into_iter()
        .map(|a| {
            let tipo = if a.caminho == "projeto.ron" {
                "Projeto"
            } else {
                Item::de(&a.real).map_or("Outro", Item::nome)
            };
            json!({
                "caminho": a.caminho,
                "tipo": tipo,
                "bytes": a.bytes,
                "nao_salvo": mudados.contains_key(&a.caminho),
            })
        })
        .collect();
    Ok(em_json(&json!({ "arquivos": itens })))
}

fn ler_arquivo(argumentos: &Value, contexto: &Contexto) -> Result<Value, String> {
    let caminho = cadeia(argumentos, "caminho")?.ok_or("passe o caminho")?;
    let caminho = arquivos::normalizar(caminho)?;
    let inicial = inteiro(argumentos, "linha_inicial")?.unwrap_or(1).max(1);
    let quantas = inteiro(argumentos, "linhas")?.unwrap_or(LINHAS);
    let do_editor = nao_salvos(contexto).remove(&caminho);
    let nao_salvo = do_editor.is_some();
    let completo = match do_editor {
        // Se o arquivo existe, ainda precisa estar dentro do projeto.
        Some(texto) => match arquivos::resolver(contexto.raiz, &caminho) {
            Err(erro) if contexto.raiz.join(&caminho).exists() => return Err(erro),
            _ => texto,
        },
        None => arquivos::ler_texto(contexto.raiz, &caminho)?,
    };
    let total = completo.lines().count();
    let mut trecho = String::new();
    let mut lidas = 0;
    let mut cortado = false;
    for linha in completo
        .split_inclusive('\n')
        .skip(inicial - 1)
        .take(quantas)
    {
        let sobra = CARACTERES - trecho.chars().count();
        if linha.chars().count() > sobra {
            // Uma linha sozinha maior que o limite vai pela metade.
            if lidas == 0 {
                trecho.extend(linha.chars().take(sobra));
                lidas = 1;
                cortado = true;
            }
            break;
        }
        trecho.push_str(linha);
        lidas += 1;
    }
    let mut info = json!({
        "caminho": caminho,
        "linhas_no_total": total,
        "linha_inicial": inicial,
        "linhas_lidas": lidas,
        "nao_salvo": nao_salvo,
    });
    if nao_salvo {
        info["aviso"] = json!("este é o texto do editor, com mudanças ainda não salvas no disco");
    }
    if cortado {
        info["linha_cortada"] = json!(true);
    }
    Ok(json!({
        "content": [
            { "type": "text", "text": info.to_string() },
            { "type": "text", "text": trecho },
        ],
        "isError": false,
    }))
}

/// `(line 3, position 5)` nas mensagens do Rhai.
fn linha_do_erro(mensagem: &str) -> Option<usize> {
    let (_, depois) = mensagem.rsplit_once("(line ")?;
    depois.split([',', ')']).next()?.trim().parse().ok()
}

fn erros_dos_scripts(contexto: &Contexto) -> Result<Value, String> {
    let mudados = nao_salvos(contexto);
    let mut scripts: std::collections::BTreeMap<String, Option<String>> =
        arquivos::listar(contexto.raiz, "")?
            .into_iter()
            .filter(|a| a.caminho.ends_with(".rhai"))
            .map(|a| (a.caminho, None))
            .collect();
    for (caminho, texto) in &mudados {
        scripts.insert(caminho.clone(), Some(texto.clone()));
    }
    let motor = rhai::Engine::new();
    let mut erros = Vec::new();
    for (caminho, do_editor) in &scripts {
        let texto = match do_editor {
            Some(texto) => Ok(texto.clone()),
            None => arquivos::ler_texto(contexto.raiz, caminho),
        };
        let (linha, mensagem) = match texto {
            Ok(texto) => match motor.compile(&texto) {
                Ok(_) => continue,
                Err(erro) => (erro.position().line(), erro.to_string()),
            },
            Err(erro) => (None, erro),
        };
        erros.push(json!({
            "origem": "sintaxe",
            "arquivo": caminho,
            "linha": linha,
            "mensagem": mensagem,
            "nao_salvo": do_editor.is_some(),
        }));
    }
    let Retorno::Json(console) = (contexto.mundo)(Consulta::Console(usize::MAX))? else {
        return Err("resposta inesperada".into());
    };
    for mensagem in console["mensagens"].as_array().into_iter().flatten() {
        let Some(resto) = mensagem
            .as_str()
            .and_then(|m| m.strip_prefix("Erro no script "))
        else {
            continue;
        };
        erros.push(json!({
            "origem": "execução",
            "arquivo": resto.split_once(": ").map(|p| p.0),
            "linha": linha_do_erro(resto),
            "mensagem": resto,
        }));
    }
    Ok(em_json(
        &json!({ "scripts_conferidos": scripts.len(), "erros": erros }),
    ))
}

fn capturar_vista(argumentos: &Value, contexto: &Contexto) -> Result<Value, String> {
    let largura = inteiro(argumentos, "largura_max")?
        .unwrap_or(1280)
        .clamp(64, 2560) as u32;
    let Retorno::Vista(vista) = (contexto.mundo)(Consulta::Vista)? else {
        return Err("resposta inesperada".into());
    };
    let (png, medida) = recortar(*vista, largura)?;
    Ok(json!({
        "content": [
            { "type": "image", "data": STANDARD.encode(png.0), "mimeType": "image/png" },
            { "type": "text", "text": json!({
                "largura": medida.0, "altura": medida.1, "modo": png.1,
            }).to_string() },
        ],
        "isError": false,
    }))
}

type Png = (Vec<u8>, String);

/// Deixa só a vista da captura da janela, reduz e grava em PNG.
fn recortar(vista: Vista, largura_max: u32) -> Result<(Png, (u32, u32)), String> {
    let [x, y, largura, altura] = vista.area;
    let mut imagem = vista.imagem.crop_imm(x, y, largura, altura);
    if imagem.width() == 0 || imagem.height() == 0 {
        return Err("a vista não está à mostra".into());
    }
    if imagem.width() > largura_max {
        imagem = imagem.resize(largura_max, u32::MAX, image::imageops::FilterType::Triangle);
    }
    let mut png = Cursor::new(Vec::new());
    // A janela não tem transparência que interesse.
    image::DynamicImage::ImageRgb8(imagem.to_rgb8())
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    let medida = (imagem.width(), imagem.height());
    Ok(((png.into_inner(), vista.modo), medida))
}
