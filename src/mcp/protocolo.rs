//! O protocolo MCP, só com ferramentas, escrito à mão. Atende a revisão
//! 2026-07-28 (sem sessão: tudo vai em cada pedido) e, para clientes antigos,
//! o `initialize`, também sem sessão.

use serde_json::{Value, json};

use super::ferramentas::{self, Contexto};

const ATUAL: &str = "2026-07-28";
/// Revisões com `initialize`, a mais nova primeiro.
const ANTIGAS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const INSTRUCOES: &str = "Editor da Chronos Engine aberto. As ferramentas que alteram só \
    funcionam se a pessoa marcar \"Permitir alterações\" no editor; cada chamada entra no \
    desfazer dela. A cena não é salva sozinha: use salvar_cena. Para testar, use \
    jogar, pausar, avancar e parar (com a mesma permissão); no Play nada se altera. Os caminhos são relativos a assets/.";

const METADADO: &str = "io.modelcontextprotocol/";

/// Os cabeçalhos que o protocolo confere.
#[derive(Default)]
pub struct Cabecalhos {
    pub versao: Option<String>,
    pub metodo: Option<String>,
    pub nome: Option<String>,
}

struct Falha {
    status: u16,
    codigo: i64,
    mensagem: String,
    dados: Option<Value>,
}

fn falha(status: u16, codigo: i64, mensagem: impl Into<String>) -> Falha {
    Falha {
        status,
        codigo,
        mensagem: mensagem.into(),
        dados: None,
    }
}

fn servidor() -> Value {
    json!({ "name": "chronos-engine", "version": env!("CARGO_PKG_VERSION") })
}

/// Devolve o status HTTP e o corpo; notificações não têm corpo.
pub fn responder(
    cabecalhos: &Cabecalhos,
    corpo: &[u8],
    contexto: &Contexto,
) -> (u16, Option<Value>) {
    let erro = |id: Value, f: Falha| {
        let mut erro = json!({ "code": f.codigo, "message": f.mensagem });
        if let Some(dados) = f.dados {
            erro["data"] = dados;
        }
        (
            f.status,
            Some(json!({ "jsonrpc": "2.0", "id": id, "error": erro })),
        )
    };
    let Ok(pedido) = serde_json::from_slice::<Value>(corpo) else {
        return erro(Value::Null, falha(400, -32700, "JSON inválido"));
    };
    if !pedido.is_object() || pedido["jsonrpc"] != "2.0" {
        return erro(
            Value::Null,
            falha(400, -32600, "não é uma mensagem JSON-RPC"),
        );
    }
    let (Some(metodo), Some(id)) = (pedido["method"].as_str(), pedido.get("id")) else {
        // Notificações e respostas não pedem nada.
        return (202, None);
    };
    match atender(cabecalhos, metodo, &pedido["params"], contexto) {
        Ok(resultado) => (
            200,
            Some(json!({ "jsonrpc": "2.0", "id": id, "result": resultado })),
        ),
        Err(f) => erro(id.clone(), f),
    }
}

fn atender(
    cabecalhos: &Cabecalhos,
    metodo: &str,
    params: &Value,
    contexto: &Contexto,
) -> Result<Value, Falha> {
    let meta = &params["_meta"];
    let versao = meta[format!("{METADADO}protocolVersion")].as_str();
    let moderno =
        metodo != "initialize" && (versao.is_some() || cabecalhos.versao.as_deref() == Some(ATUAL));
    if moderno {
        conferir(cabecalhos, metodo, params, versao)?;
    } else if let Some(antiga) = cabecalhos.versao.as_deref()
        && !ANTIGAS.contains(&antiga)
    {
        return Err(nao_suportada(antiga));
    }

    let mut resultado = match metodo {
        "initialize" if !moderno => {
            let pedida = params["protocolVersion"].as_str().unwrap_or_default();
            let escolhida = ANTIGAS
                .iter()
                .find(|v| **v == pedida)
                .unwrap_or(&ANTIGAS[0]);
            json!({
                "protocolVersion": escolhida,
                "capabilities": { "tools": {} },
                "serverInfo": servidor(),
                "instructions": INSTRUCOES,
            })
        }
        "ping" if !moderno => json!({}),
        "server/discover" if moderno => json!({
            "supportedVersions": [ATUAL],
            "capabilities": { "tools": {} },
            "instructions": INSTRUCOES,
            "ttlMs": 3_600_000,
            "cacheScope": "private",
        }),
        "tools/list" => {
            let mut lista = json!({ "tools": ferramentas::lista() });
            if moderno {
                lista["ttlMs"] = json!(3_600_000);
                lista["cacheScope"] = json!("private");
            }
            lista
        }
        "tools/call" => {
            let nome = params["name"].as_str().unwrap_or_default();
            ferramentas::chamar(nome, &params["arguments"], contexto)
                .ok_or_else(|| falha(200, -32602, format!("ferramenta desconhecida: {nome}")))?
        }
        _ => {
            let status = if moderno { 404 } else { 200 };
            return Err(falha(
                status,
                -32601,
                format!("método desconhecido: {metodo}"),
            ));
        }
    };
    if moderno {
        resultado["resultType"] = json!("complete");
        resultado["_meta"][format!("{METADADO}serverInfo")] = servidor();
    }
    Ok(resultado)
}

fn nao_suportada(pedida: &str) -> Falha {
    let mut f = falha(400, -32022, "versão do protocolo não suportada");
    let suportadas: Vec<&str> = std::iter::once(ATUAL).chain(ANTIGAS).collect();
    f.dados = Some(json!({ "supported": suportadas, "requested": pedida }));
    f
}

/// O que a revisão atual exige: `_meta` e cabeçalhos que batem com o corpo.
fn conferir(
    cabecalhos: &Cabecalhos,
    metodo: &str,
    params: &Value,
    versao: Option<&str>,
) -> Result<(), Falha> {
    let divergente = |nome: &str| falha(400, -32020, format!("cabeçalho {nome} não confere"));
    let versao = versao.ok_or_else(|| falha(400, -32602, "falta a versão em _meta"))?;
    if cabecalhos.versao.as_deref() != Some(versao) {
        return Err(divergente("MCP-Protocol-Version"));
    }
    if versao != ATUAL {
        return Err(nao_suportada(versao));
    }
    if !params["_meta"][format!("{METADADO}clientCapabilities")].is_object() {
        return Err(falha(
            400,
            -32602,
            "faltam as capacidades do cliente em _meta",
        ));
    }
    if cabecalhos.metodo.as_deref() != Some(metodo) {
        return Err(divergente("Mcp-Method"));
    }
    if metodo == "tools/call" && cabecalhos.nome.as_deref() != params["name"].as_str() {
        return Err(divergente("Mcp-Name"));
    }
    Ok(())
}
