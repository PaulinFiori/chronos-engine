//! O servidor por HTTP de verdade, com um mundo sem janela por trás.

use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use bevy::prelude::*;
use serde_json::{Value, json};

use super::{Acesso, Mcp, arquivos, atender};

#[path = "testes_escrita.rs"]
mod escrita;
#[path = "testes_play.rs"]
mod play;
#[path = "testes_salva.rs"]
mod salva;
use crate::{
    animacao::NoOsso,
    cena::{self, ArquivoDaCena, Cena, VersaoDosMateriais},
    config::ConfigDoProjeto,
    console::Console,
    editor::historico::Historico,
    fisica::Mundo,
    jogo::Jogo,
    projeto::Projeto,
    scripts::Scripts,
};

const CENA: &str = r#"(objetos: [
    (nome: "Caixa", tipo: Caixa(tamanho: (1.0, 1.0, 1.0), cor: (200, 0, 0)),
     scripts: ["scripts/anda.rhai"], posicao: (1.0, 2.0, 3.0)),
    (nome: "Camera", tipo: Camera),
    (nome: "Caixa", tipo: Vazio, pai: Some(0)),
])"#;

/// Uma pasta própria, com um projeto em `assets/` e um segredo ao lado.
struct Pasta(PathBuf);

impl Pasta {
    fn nova() -> Self {
        static QUAL: AtomicUsize = AtomicUsize::new(0);
        let qual = QUAL.fetch_add(1, Ordering::SeqCst);
        let pasta = std::env::temp_dir().join(format!("chronos-mcp-{}-{qual}", std::process::id()));
        let _ = fs::remove_dir_all(&pasta);
        for sub in ["assets/cenas", "assets/scripts"] {
            fs::create_dir_all(pasta.join(sub)).unwrap();
        }
        let gravar = |nome: &str, texto: &str| fs::write(pasta.join(nome), texto).unwrap();
        gravar("segredo.txt", "SEGREDO");
        gravar("assets/.env", "SEGREDO");
        gravar("assets/cenas/principal.ron", CENA);
        gravar("assets/projeto.ron", "(nome: \"Teste\")");
        gravar(
            "assets/scripts/anda.rhai",
            "fn atualizar(obj, dt) {\n    obj\n}\n",
        );
        gravar(
            "assets/scripts/ruim.rhai",
            "fn atualizar(obj) {\n    let = 1;\n}\n",
        );
        Self(pasta)
    }

    fn assets(&self) -> PathBuf {
        self.0.join("assets")
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Teste {
    mundo: World,
    porta: u16,
    token: String,
    pasta: Pasta,
}

impl Teste {
    fn novo() -> Self {
        let pasta = Pasta::nova();
        let projeto = Projeto {
            raiz: pasta.assets(),
        };
        let caminho = projeto.raiz.join("cenas/principal.ron");
        let cena: Cena = cena::ler(&caminho).unwrap();
        let mut mundo = World::new();
        for (ordem, objeto) in cena.objetos.iter().enumerate() {
            cena::criar(&mut mundo.commands(), ordem as u32, objeto.clone());
        }
        mundo.flush();
        let mut arquivo = ArquivoDaCena::novo(caminho);
        arquivo.salvo = Some(cena);
        arquivo.pode_salvar = true;
        arquivo.conhecer_o_disco();
        mundo.insert_resource(arquivo);
        mundo.insert_resource(ConfigDoProjeto::carregar(&projeto));
        mundo.init_resource::<Jogo>();
        mundo.init_resource::<Mundo>();
        mundo.init_resource::<Scripts>();
        mundo.init_resource::<Console>();
        mundo.init_resource::<Historico>();
        mundo.init_resource::<VersaoDosMateriais>();
        mundo.init_resource::<crate::exportar::EstadoDoBuild>();
        let mut mcp = Mcp::novo(None);
        mcp.acesso.porta = 0;
        mcp.ligar(&projeto);
        assert_eq!(mcp.erro, None);
        let porta = mcp.servidor.as_ref().unwrap().porta;
        let token = mcp.acesso.token.clone();
        mundo.insert_resource(projeto);
        mundo.insert_resource(mcp);
        Self {
            mundo,
            porta,
            token,
            pasta,
        }
    }

    /// Manda o texto cru, atendendo o mundo enquanto a resposta não chega.
    fn enviar(&mut self, pedido: String) -> (u16, String) {
        let porta = self.porta;
        let cliente = std::thread::spawn(move || {
            let mut conexao = TcpStream::connect(("127.0.0.1", porta)).unwrap();
            conexao.write_all(pedido.as_bytes()).unwrap();
            let mut resposta = String::new();
            conexao.read_to_string(&mut resposta).unwrap();
            resposta
        });
        while !cliente.is_finished() {
            // Só os testes do Play têm o que simular a cada volta.
            if let Some(mut tempo) = self.mundo.get_resource_mut::<Time>() {
                tempo.advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
                let _ = self.mundo.try_run_schedule(FixedUpdate);
            }
            atender(&mut self.mundo);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let resposta = cliente.join().unwrap();
        let status = resposta.split(' ').nth(1).unwrap().parse().unwrap();
        let corpo = resposta.split_once("\r\n\r\n").map_or("", |p| p.1);
        (status, corpo.to_string())
    }

    fn cabecalhos(&self) -> Vec<(&'static str, String)> {
        vec![
            ("Host", format!("127.0.0.1:{}", self.porta)),
            ("Authorization", format!("Bearer {}", self.token)),
            ("Content-Type", "application/json".into()),
        ]
    }

    fn http(&mut self, linha: &str, cabecalhos: &[(&str, String)], corpo: &str) -> (u16, String) {
        let mut pedido = format!("{linha} HTTP/1.1\r\nConnection: close\r\n");
        for (nome, valor) in cabecalhos {
            pedido += &format!("{nome}: {valor}\r\n");
        }
        pedido += &format!("Content-Length: {}\r\n\r\n{corpo}", corpo.len());
        self.enviar(pedido)
    }

    /// Um pedido como o de um cliente da revisão 2026-07-28.
    fn rpc(&mut self, metodo: &str, mut params: Value) -> (u16, Value) {
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": {},
        });
        let mut cabecalhos = self.cabecalhos();
        cabecalhos.push(("MCP-Protocol-Version", "2026-07-28".into()));
        cabecalhos.push(("Mcp-Method", metodo.into()));
        if let Some(nome) = params["name"].as_str() {
            cabecalhos.push(("Mcp-Name", nome.into()));
        }
        let corpo = json!({ "jsonrpc": "2.0", "id": 1, "method": metodo, "params": params });
        let (status, texto) = self.http("POST /mcp", &cabecalhos, &corpo.to_string());
        (status, serde_json::from_str(&texto).unwrap_or(Value::Null))
    }

    fn ferramenta(&mut self, nome: &str, argumentos: Value) -> Value {
        let (status, resposta) = self.rpc(
            "tools/call",
            json!({ "name": nome, "arguments": argumentos }),
        );
        assert_eq!(status, 200, "{resposta}");
        resposta["result"].clone()
    }

    /// O primeiro bloco de texto, como JSON.
    fn dados(&mut self, nome: &str, argumentos: Value) -> Value {
        let resultado = self.ferramenta(nome, argumentos);
        assert_eq!(resultado["isError"], false, "{resultado}");
        serde_json::from_str(resultado["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    fn recusa(&mut self, nome: &str, argumentos: Value) -> String {
        let resultado = self.ferramenta(nome, argumentos);
        assert_eq!(resultado["isError"], true, "{resultado}");
        resultado["content"][0]["text"].as_str().unwrap().into()
    }
}

/// Os arquivos do projeto e o que têm.
fn retrato_dos_arquivos(raiz: &Path) -> Vec<(String, Vec<u8>)> {
    arquivos::listar(raiz, "")
        .unwrap()
        .into_iter()
        .map(|a| (a.caminho, fs::read(a.real).unwrap()))
        .collect()
}

#[test]
fn a_protecao_recusa_o_que_nao_e_deste_computador_com_o_token() {
    let mut t = Teste::novo();
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let certos = t.cabecalhos();
    let trocando = |nome: &str, valor: Option<&str>| {
        let mut c: Vec<_> = certos.iter().filter(|c| c.0 != nome).cloned().collect();
        if let Some(valor) = valor {
            let nome = ["Host", "Authorization", "Content-Type", "Origin"]
                .into_iter()
                .find(|n| *n == nome)
                .unwrap();
            c.push((nome, valor.to_string()));
        }
        c
    };
    let porta = t.porta;
    let mut status = |linha: &str, cabecalhos: Vec<(&str, String)>, corpo: &str| {
        t.http(linha, &cabecalhos, corpo).0
    };
    assert_eq!(status("POST /mcp", certos.clone(), ping), 200);
    let localhost = format!("localhost:{porta}");
    assert_eq!(
        status("POST /mcp", trocando("Host", Some(&localhost)), ping),
        200
    );
    // Uma página no navegador manda `Origin`, mesmo sendo do próprio computador.
    for origem in ["https://exemplo.com", "null", "http://localhost:3000"] {
        assert_eq!(
            status("POST /mcp", trocando("Origin", Some(origem)), ping),
            403
        );
    }
    // DNS rebinding chega com o nome da página no `Host`.
    let outro = format!("exemplo.com:{porta}");
    assert_eq!(
        status("POST /mcp", trocando("Host", Some(&outro)), ping),
        403
    );
    assert_eq!(status("POST /mcp", trocando("Host", None), ping), 403);
    let mut dois = certos.clone();
    dois.push(("Host", outro));
    assert_eq!(status("POST /mcp", dois, ping), 403);
    assert_eq!(
        status("POST /mcp", trocando("Authorization", None), ping),
        401
    );
    let errado = format!("Bearer {}", "0".repeat(64));
    assert_eq!(
        status("POST /mcp", trocando("Authorization", Some(&errado)), ping),
        401
    );
    assert_eq!(
        status(
            "OPTIONS /mcp",
            trocando("Origin", Some("https://exemplo.com")),
            ""
        ),
        403
    );
    assert_eq!(status("GET /mcp", certos.clone(), ""), 405);
    assert_eq!(status("DELETE /mcp", certos.clone(), ""), 405);
    assert_eq!(status("POST /outro", certos.clone(), ping), 404);
    let formulario = trocando("Content-Type", Some("text/plain"));
    assert_eq!(status("POST /mcp", formulario, ping), 415);
    let grande = " ".repeat(70_000);
    assert_eq!(status("POST /mcp", certos.clone(), &grande), 413);
}

#[test]
fn desligar_fecha_a_porta_e_o_token_se_mantem() {
    let mut t = Teste::novo();
    let porta = t.porta;
    let token = t.token.clone();
    t.mundo.resource_mut::<Mcp>().desligar();
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(TcpStream::connect(("127.0.0.1", porta)).is_err());
    let projeto = t.mundo.resource::<Projeto>().clone();
    let mut mcp = t.mundo.resource_mut::<Mcp>();
    mcp.acesso.porta = porta;
    mcp.ligar(&projeto);
    assert_eq!(
        (mcp.ativo(), mcp.acesso.token.clone()),
        (true, token.clone())
    );
    // A porta ocupada vira um aviso, não um erro fatal.
    let mut segundo = Mcp::novo(None);
    segundo.acesso.porta = porta;
    segundo.ligar(&projeto);
    assert!(!segundo.ativo() && segundo.erro.is_some());
    mcp.trocar_token();
    assert_ne!(mcp.acesso.token, token);
    assert!(mcp.comando().contains(&mcp.acesso.token));
    let json: Value = serde_json::from_str(&mcp.configuracao_json()).unwrap();
    assert_eq!(json["mcpServers"]["chronos"]["url"], mcp.endereco());
}

#[test]
fn o_acesso_e_gravado_so_para_o_usuario() {
    let pasta = Pasta::nova();
    let caminho = pasta.0.join("preferencias/mcp.ron");
    let acesso = Acesso {
        porta: 5000,
        token: "abc".into(),
    };
    acesso.gravar(&caminho).unwrap();
    assert_eq!(Acesso::ler(&caminho), acesso);
    assert_eq!(Acesso::ler(&pasta.0.join("nao-existe")), Acesso::default());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let modo = fs::metadata(&caminho).unwrap().permissions().mode();
        assert_eq!(modo & 0o777, 0o600);
    }
}

#[test]
fn nada_fora_de_assets_e_lido() {
    let mut t = Teste::novo();
    let absoluto = t.pasta.0.join("segredo.txt").to_string_lossy().into_owned();
    for caminho in [
        "../segredo.txt",
        "scripts/../../segredo.txt",
        absoluto.as_str(),
        ".env",
        "./.env",
    ] {
        let erro = t.recusa("ler_arquivo", json!({ "caminho": caminho }));
        assert!(!erro.contains("SEGREDO"), "{erro}");
        t.recusa("listar_arquivos", json!({ "pasta": caminho }));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let assets = t.pasta.assets();
        symlink(t.pasta.0.join("segredo.txt"), assets.join("atalho.rhai")).unwrap();
        symlink(&t.pasta.0, assets.join("fora")).unwrap();
        for caminho in ["atalho.rhai", "fora/segredo.txt"] {
            let erro = t.recusa("ler_arquivo", json!({ "caminho": caminho }));
            assert!(erro.contains("fora do projeto"), "{erro}");
        }
        t.recusa("listar_arquivos", json!({ "pasta": "fora" }));
        let lista = t.dados("listar_arquivos", json!({})).to_string();
        assert!(
            !lista.contains("atalho") && !lista.contains("segredo"),
            "{lista}"
        );
        let erros = t.dados("erros_dos_scripts", json!({})).to_string();
        assert!(!erros.contains("atalho"), "{erros}");
    }
}

#[test]
fn o_protocolo_atende_a_revisao_atual_e_a_antiga() {
    let mut t = Teste::novo();
    let (status, r) = t.rpc("server/discover", json!({}));
    assert_eq!(status, 200, "{r}");
    assert_eq!(r["result"]["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(r["result"]["resultType"], "complete");
    let (_, r) = t.rpc("tools/list", json!({}));
    let nomes: Vec<&str> = r["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(nomes.len(), 34);
    for ferramenta in r["result"]["tools"].as_array().unwrap() {
        let nome = ferramenta["name"].as_str().unwrap();
        let anotacoes = &ferramenta["annotations"];
        let le = anotacoes["readOnlyHint"] == true;
        let destroi = anotacoes["destructiveHint"] == true;
        let altera = [
            "criar_objeto",
            "importar_arquivo",
            "criar_prefab",
            "abrir_cena",
            "jogar",
            "pausar",
            "avancar",
            "mudar_objeto",
            "excluir_objetos",
            "escrever_arquivo",
            "editar_arquivo",
            "excluir_arquivo",
            "salvar_cena",
            "configurar_projeto",
            "editar_terreno",
            "editar_vegetacao",
            "editar_mapa",
            "calcular_luz",
            "executar_extensao",
            "exportar_jogo",
            "desfazer",
            "parar",
        ];
        assert_eq!(le, !altera.contains(&nome), "{nome}");
        let destrutivas = &altera[7..];
        assert_eq!(destroi, destrutivas.contains(&nome), "{nome}");
    }
    assert!(r["result"]["ttlMs"].is_number() && r["result"]["cacheScope"] == "private");
    let (status, r) = t.rpc("resources/list", json!({}));
    assert_eq!((status, &r["error"]["code"]), (404, &json!(-32601)));
    let (status, r) = t.rpc("tools/call", json!({ "name": "apagar_tudo" }));
    assert_eq!((status, &r["error"]["code"]), (200, &json!(-32602)));

    // Cliente antigo: `initialize`, aviso sem resposta e chamadas sem `_meta`.
    let cabecalhos = t.cabecalhos();
    let mut antigo = |corpo: Value, versao: Option<&str>| {
        let mut c = cabecalhos.clone();
        if let Some(versao) = versao {
            c.push(("MCP-Protocol-Version", versao.to_string()));
        }
        let (status, texto) = t.http("POST /mcp", &c, &corpo.to_string());
        let json: Value = serde_json::from_str(&texto).unwrap_or(Value::Null);
        (status, json)
    };
    let initialize = |versao: &str| {
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": { "protocolVersion": versao, "capabilities": {} } })
    };
    let (_, r) = antigo(initialize("2025-06-18"), None);
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    let (_, r) = antigo(initialize("1999-01-01"), None);
    assert_eq!(r["result"]["protocolVersion"], "2025-11-25");
    let aviso = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    assert_eq!(antigo(aviso, Some("2025-06-18")).0, 202);
    let lista = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" });
    let (status, r) = antigo(lista.clone(), Some("2025-11-25"));
    assert_eq!(status, 200);
    assert!(r["result"]["resultType"].is_null() && r["result"]["tools"].is_array());
    let (status, r) = antigo(lista.clone(), Some("1999-01-01"));
    assert_eq!((status, &r["error"]["code"]), (400, &json!(-32022)));
    // Cabeçalho da revisão atual sem `_meta`, e que não bate com o corpo.
    let (status, r) = antigo(lista, Some("2026-07-28"));
    assert_eq!((status, &r["error"]["code"]), (400, &json!(-32602)));
    let outra = json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": { "_meta": {
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {} } } });
    let (status, r) = antigo(outra, Some("2025-11-25"));
    assert_eq!((status, &r["error"]["code"]), (400, &json!(-32020)));
}

#[test]
fn cada_ferramenta_le_o_editor_sem_mudar_nada() {
    let mut t = Teste::novo();
    let antes = retrato_dos_arquivos(&t.pasta.assets());

    let estado = t.dados("estado", json!({}));
    assert_eq!(estado["projeto"], "Teste");
    assert_eq!(estado["cena"], "cenas/principal.ron");
    assert_eq!(
        (&estado["cena_salva"], &estado["modo"]),
        (&json!(true), &json!("editando"))
    );

    let objetos = t.dados("listar_objetos", json!({}));
    assert_eq!(objetos["objetos"].as_array().unwrap().len(), 3);
    assert_eq!(objetos["objetos"][0]["tipo"], "Caixa");
    assert_eq!(objetos["objetos"][0]["componentes"], json!(["scripts"]));
    assert_eq!(objetos["objetos"][2]["pai"], 0);

    let um = t.dados("ler_objeto", json!({ "id": 0 }));
    assert_eq!(um["posicao"], json!([1.0, 2.0, 3.0]));
    assert_eq!(um["scripts"], json!(["scripts/anda.rhai"]));
    assert_eq!(t.dados("ler_objeto", json!({ "nome": "Camera" }))["id"], 1);
    assert_eq!(
        t.dados("ler_objeto", json!({ "id": 2 }))["pai_nome"],
        "Caixa"
    );
    assert!(
        t.recusa("ler_objeto", json!({ "nome": "Caixa" }))
            .contains("[0, 2]")
    );
    t.recusa("ler_objeto", json!({ "nome": "Nada" }));
    t.recusa("ler_objeto", json!({}));
    t.recusa("ler_objeto", json!({ "id": "0" }));

    let lista = t.dados("listar_arquivos", json!({}));
    let caminhos: Vec<&str> = lista["arquivos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["caminho"].as_str().unwrap())
        .collect();
    assert_eq!(
        caminhos,
        [
            "cenas/principal.ron",
            "projeto.ron",
            "scripts/anda.rhai",
            "scripts/ruim.rhai"
        ]
    );
    assert_eq!(lista["arquivos"][1]["tipo"], "Projeto");

    let lido = t.ferramenta(
        "ler_arquivo",
        json!({ "caminho": "scripts/anda.rhai", "linha_inicial": 2, "linhas": 1 }),
    );
    assert_eq!(lido["content"][1]["text"], "    obj\n");

    t.mundo.resource_mut::<Console>().escrever("primeira");
    t.mundo
        .resource_mut::<Console>()
        .escrever("Erro no script scripts/anda.rhai: falhou (line 2, position 5)");
    let console = t.dados("ler_console", json!({ "ultimas": 1 }));
    assert_eq!(console["total"], 2);
    assert_eq!(console["mensagens"].as_array().unwrap().len(), 1);

    let erros = t.dados("erros_dos_scripts", json!({}));
    assert_eq!(erros["scripts_conferidos"], 2);
    let erros = erros["erros"].as_array().unwrap();
    assert_eq!(erros[0]["arquivo"], "scripts/ruim.rhai");
    assert_eq!(
        (&erros[0]["origem"], &erros[0]["linha"]),
        (&json!("sintaxe"), &json!(2))
    );
    assert_eq!(erros[1]["origem"], "execução");
    assert_eq!(erros[1]["arquivo"], "scripts/anda.rhai");
    assert_eq!(erros[1]["linha"], 2);

    // Sem editor desenhando, não há vista.
    assert!(t.recusa("capturar_vista", json!({})).contains("vista"));
    let api = t.ferramenta("api_dos_scripts", json!({}));
    assert!(
        api["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("fn atualizar")
    );

    assert_eq!(retrato_dos_arquivos(&t.pasta.assets()), antes);
    assert_eq!(t.dados("estado", json!({}))["cena_salva"], true);
}

#[test]
fn o_texto_nao_salvo_vale_mais_que_o_do_disco() {
    let mut t = Teste::novo();
    let textos = [("scripts/anda.rhai".to_string(), "fn (".to_string())];
    t.mundo
        .resource::<Mcp>()
        .publicar_nao_salvos(textos.into_iter().collect());
    let lido = t.ferramenta("ler_arquivo", json!({ "caminho": "scripts/anda.rhai" }));
    assert_eq!(lido["content"][1]["text"], "fn (");
    let info = lido["content"][0]["text"].as_str().unwrap();
    assert!(info.contains("\"nao_salvo\":true") && info.contains("aviso"));
    let estado = t.dados("estado", json!({}));
    assert_eq!(estado["scripts_nao_salvos"], json!(["scripts/anda.rhai"]));
    let erros = t.dados("erros_dos_scripts", json!({}))["erros"].to_string();
    assert!(erros.contains("scripts/anda.rhai"), "{erros}");
}

#[test]
fn quem_segue_um_osso_e_lido_onde_esta() {
    let mut t = Teste::novo();
    let entidade = t
        .mundo
        .query::<(Entity, &cena::NaCena)>()
        .iter(&t.mundo)
        .find(|o| o.1.0 == 2)
        .map(|o| o.0)
        .unwrap();
    t.mundo
        .entity_mut(entidade)
        .insert((NoOsso::default(), Transform::from_xyz(4.0, 5.0, 6.0)));

    let um = t.dados("ler_objeto", json!({ "id": 2 }));
    assert_eq!(um["posicao"], json!([4.0, 5.0, 6.0]));
    let lista = t.dados("listar_objetos", json!({}));
    assert_eq!(lista["objetos"][2]["posicao"], json!([4.0, 5.0, 6.0]));
}

#[test]
fn durante_o_play_os_valores_sao_os_de_agora() {
    let mut t = Teste::novo();
    let antes = t
        .mundo
        .run_system_cached(|o: cena::DadosDaCena| cena::capturar(&o))
        .unwrap();
    t.mundo.resource_mut::<Jogo>().iniciar(antes);
    let (entidade, mut transform) = t
        .mundo
        .query::<(Entity, &mut Transform, &cena::NaCena)>()
        .iter_mut(&mut t.mundo)
        .find(|o| o.2.0 == 0)
        .map(|o| (o.0, o.1))
        .unwrap();
    transform.translation.x = 9.0;
    let mut mundo = t.mundo.resource_mut::<Mundo>();
    let estado = mundo.estados.entry(entidade).or_default();
    estado.variaveis.insert("vida".into(), 7_i64.into());
    estado.no_chao = true;

    let um = t.dados("ler_objeto", json!({ "id": 0 }));
    assert_eq!(um["posicao"][0], 9.0);
    assert_eq!(um["modo"], "jogando");
    assert_eq!(um["play"]["variaveis"]["vida"], 7);
    assert_eq!(um["play"]["no_chao"], true);
    t.mundo
        .spawn(crate::audio::Som::avulso_de_teste("audios/critico.wav"));
    let som = t.dados("estado", json!({}))["sons"]["tocando"][0].clone();
    assert_eq!(som["objeto"], Value::Null);
    assert_eq!(som["avulso"], true);
    assert_eq!(som["arquivo"], "audios/critico.wav");
    // A cena continua "salva": o que mudou no Play é desfeito ao parar.
    assert_eq!(t.dados("estado", json!({}))["cena_salva"], true);
}

#[test]
fn a_captura_fica_so_com_a_vista() {
    let imagem = image::DynamicImage::ImageRgba8(image::RgbaImage::new(400, 300));
    let t = Teste::novo();
    let vista = super::mundo::Vista {
        imagem,
        area: [100, 50, 200, 100],
        modo: "editando".into(),
    };
    let mundo = move |_| Ok(super::mundo::Retorno::Vista(Box::new(vista_copia(&vista))));
    let contexto = super::ferramentas::Contexto {
        raiz: &t.pasta.assets(),
        nao_salvos: &Default::default(),
        mundo: &mundo,
    };
    let r = super::ferramentas::chamar("capturar_vista", &json!({ "largura_max": 100 }), &contexto)
        .unwrap();
    assert_eq!(r["content"][0]["mimeType"], "image/png");
    assert!(
        r["content"][0]["data"]
            .as_str()
            .unwrap()
            .starts_with("iVBOR")
    );
    let info = r["content"][1]["text"].as_str().unwrap();
    assert!(
        info.contains("\"largura\":100") && info.contains("\"altura\":50"),
        "{info}"
    );
}

/// Sem janela não sai imagem, mas a vista muda, espera e volta.
#[test]
fn a_captura_com_foco_devolve_a_vista() {
    use crate::editor::vista::{Aba, AreaDaVista, CameraDoEditor};
    let mut t = Teste::novo();
    let camera = CameraDoEditor::nova(false);
    t.mundo.insert_resource(Aba::Jogo);
    t.mundo
        .insert_resource(AreaDaVista(Some(bevy_egui::egui::Rect::EVERYTHING)));
    let editor = t.mundo.spawn((camera.transform(), camera.clone())).id();
    for (pedido, motivo) in [
        (json!({ "foco": 999 }), "999"),
        (json!({ "aba": "jogo", "foco": 0 }), "aba cena"),
        (json!({ "aba": "console" }), "cena ou jogo"),
    ] {
        let erro = t.recusa("capturar_vista", pedido);
        assert!(erro.contains(motivo), "{erro}");
    }
    let erro = t.recusa("capturar_vista", json!({ "foco": 0, "giro": 90 }));
    assert!(erro.contains("sem janela"), "{erro}");
    assert!(*t.mundo.resource::<Aba>() == Aba::Jogo);
    assert_eq!(*t.mundo.get::<CameraDoEditor>(editor).unwrap(), camera);
    assert_eq!(
        *t.mundo.get::<Transform>(editor).unwrap(),
        camera.transform()
    );
}

fn vista_copia(v: &super::mundo::Vista) -> super::mundo::Vista {
    super::mundo::Vista {
        imagem: v.imagem.clone(),
        area: v.area,
        modo: v.modo.clone(),
    }
}

#[test]
fn estado_da_rede_nao_entrega_o_conteudo_dos_segredos() {
    let mut t = Teste::novo();
    t.mundo.resource::<crate::scripts::Scripts>().rede(|r| {
        r.ativa = true;
        r.modo = "anfitriao";
        r.privados.entry(2).or_default().insert(
            "mao".into(),
            chronos_rede::Valor::Texto("as de copas".into()),
        );
    });
    let rede = t.dados("estado_da_rede", json!({}));
    assert_eq!(rede["modo"], "anfitriao");
    assert_eq!(rede["chaves_privadas"]["2"][0], "mao");
    assert!(!rede.to_string().contains("copas"));
}
