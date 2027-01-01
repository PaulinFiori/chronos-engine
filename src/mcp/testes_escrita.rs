//! As ferramentas que alteram, o desfazer delas e as recusas.

use std::{fs, path::Path};

use bevy::{ecs::system::RunSystemOnce, prelude::*};
use serde_json::{Value, json};

use super::{Teste, retrato_dos_arquivos};
use crate::{
    cena::{self, ArquivoDaCena, DadosDaCena, Instantaneo, VersaoDosMateriais, capturar},
    config::ConfigDoProjeto,
    console::Console,
    editor::historico::{self, Historico},
    jogo::{Jogo, Modo},
    mcp::Mcp,
    parentesco,
    projeto::Projeto,
};

/// Um prefab de duas peças, na origem.
const TORRE: &str = r#"(objetos: [
    (nome: "Torre", tipo: Caixa(tamanho: (1.0, 1.0, 1.0), cor: (9, 9, 9)),
     prefab: Some((arquivo: "prefabs/torre.ron", parte: 0))),
    (nome: "Topo", pai: Some(0), posicao: (0.0, 1.0, 0.0), tipo: Vazio,
     prefab: Some((arquivo: "prefabs/torre.ron", parte: 1))),
])"#;

pub(super) fn editando() -> Teste {
    let mut t = Teste::novo();
    t.mundo.resource_mut::<Mcp>().permitir_alteracoes = true;
    t
}

pub(super) fn cena_atual(t: &mut Teste) -> Instantaneo {
    t.mundo
        .run_system_once(|objetos: DadosDaCena| capturar(&objetos))
        .unwrap()
}

pub(super) fn gravar(t: &Teste, caminho: &str, texto: &str) {
    let destino = t.pasta.assets().join(caminho);
    fs::create_dir_all(destino.parent().unwrap()).unwrap();
    fs::write(destino, texto).unwrap();
}

fn ler(t: &Teste, caminho: &str) -> String {
    fs::read_to_string(t.pasta.assets().join(caminho)).unwrap()
}

fn existe(t: &Teste, caminho: &str) -> bool {
    t.pasta.assets().join(caminho).exists()
}

/// O que o Ctrl+Z e o Ctrl+Y do editor fazem. Devolve os avisos.
fn voltar(t: &mut Teste, desfazendo: bool) -> Vec<String> {
    let atual = cena_atual(t);
    let mut historico = t.mundo.resource_mut::<Historico>();
    historico.observar(atual);
    let volta = if desfazendo {
        historico.desfazer()
    } else {
        historico.refazer()
    }
    .expect("há o que voltar");
    if let Some(cena) = volta.cena {
        t.mundo
            .run_system_once_with(
                |In(cena): In<Instantaneo>, mut commands: Commands, objetos: DadosDaCena| {
                    cena::restaurar(&mut commands, &objetos, &cena);
                },
                cena,
            )
            .unwrap();
    }
    t.mundo.run_system_once(parentesco::seguir_pais).unwrap();
    let projeto = t.mundo.resource::<Projeto>().clone();
    historico::trocar_arquivos(&projeto, &volta.arquivos, desfazendo, |_| None).1
}

pub(super) fn desfazer(t: &mut Teste) {
    assert_eq!(voltar(t, true), Vec::<String>::new());
}

fn refazer(t: &mut Teste) {
    assert_eq!(voltar(t, false), Vec::<String>::new());
}

fn objeto(t: &mut Teste, id: u64) -> Value {
    t.dados("ler_objeto", json!({ "id": id }))
}

pub(super) fn passos(t: &Teste) -> bool {
    t.mundo.resource::<Historico>().pode_desfazer()
}

/// Uma chamada de cada ferramenta que altera.
pub(super) fn todas() -> Vec<(&'static str, Value)> {
    vec![
        ("criar_objeto", json!({ "tipo": "Caixa" })),
        ("mudar_objeto", json!({ "id": 0, "nome": "Outra" })),
        ("editar_terreno", json!({ "id": 0 })),
        ("editar_vegetacao", json!({ "id": 0 })),
        ("editar_mapa", json!({ "id": 0 })),
        ("calcular_luz", json!({})),
        ("exportar_jogo", json!({ "plataforma": "windows" })),
        ("excluir_objetos", json!({ "ids": [0] })),
        ("criar_prefab", json!({ "id": 0 })),
        (
            "escrever_arquivo",
            json!({ "caminho": "scripts/novo.rhai", "conteudo": "" }),
        ),
        (
            "editar_arquivo",
            json!({ "caminho": "scripts/anda.rhai", "antigo": "obj\n", "novo": "" }),
        ),
        ("excluir_arquivo", json!({ "caminho": "scripts/anda.rhai" })),
        ("abrir_cena", json!({ "caminho": "cenas/principal.ron" })),
        ("salvar_cena", json!({})),
        ("desfazer", json!({})),
        ("importar_arquivo", json!({ "origem": "/tmp/x.png" })),
        ("configurar_projeto", json!({ "nome": "Outro" })),
    ]
}

#[test]
fn sem_permissao_no_play_ou_com_o_editor_ocupado_nada_muda() {
    let mut t = Teste::novo();
    gravar(&t, "cenas/principal.ron", super::CENA);
    let arquivos = retrato_dos_arquivos(&t.pasta.assets());
    let cena = cena_atual(&mut t);
    let recusadas = |t: &mut Teste, motivo: &str| {
        for (nome, argumentos) in todas() {
            let erro = t.recusa(nome, argumentos);
            assert!(erro.contains(motivo), "{nome}: {erro}");
        }
    };
    assert_eq!(t.dados("estado", json!({}))["alteracoes_permitidas"], false);
    recusadas(&mut t, "Permitir alterações");

    t.mundo.resource_mut::<Mcp>().permitir_alteracoes = true;
    for modo in [Modo::Jogando, Modo::Pausado] {
        t.mundo.resource_mut::<Jogo>().modo = modo;
        recusadas(&mut t, "Play");
    }
    t.mundo.resource_mut::<Jogo>().modo = Modo::Editando;

    t.mundo.resource_mut::<Mcp>().ocupado = Some("há uma janela aberta no editor");
    recusadas(&mut t, "janela aberta");
    t.mundo.resource_mut::<Mcp>().ocupado = None;

    assert_eq!(retrato_dos_arquivos(&t.pasta.assets()), arquivos);
    assert_eq!(cena_atual(&mut t), cena);
    assert!(!passos(&t));

    // Desligar o servidor tira a permissão.
    t.mundo.resource_mut::<Mcp>().desligar();
    assert!(!t.mundo.resource::<Mcp>().permitir_alteracoes);
}

/// Um modelo com uma malha em cada nó: um tampo e um pé deslocado.
fn mesa(t: &Teste) {
    let destino = t.pasta.assets().join("modelos/ponte.gltf");
    fs::create_dir_all(destino.parent().unwrap()).unwrap();
    let origem = Path::new(env!("CARGO_MANIFEST_DIR"));
    fs::copy(
        origem.join("testes/colisor/assets/modelos/ponte.gltf"),
        destino,
    )
    .unwrap();
}

#[test]
fn nenhum_campo_do_objeto_fica_fora_do_mcp() {
    use crate::mcp::{ferramentas, formatos};
    let propriedades = |nome: &str| {
        let lista = ferramentas::lista();
        let f = lista.into_iter().find(|f| f["name"] == nome).unwrap();
        f["inputSchema"]["properties"].clone()
    };
    let (criar, mudar) = (propriedades("criar_objeto"), propriedades("mudar_objeto"));
    for campo in formatos::nomes::<cena::Objeto>() {
        // Os dois primeiros são do formato antigo; a ligação com o prefab se
        // muda por `prefab` (criar) e `desligar_do_prefab`.
        if ["script", "papel", "prefab"].contains(&campo.as_str()) {
            continue;
        }
        assert!(criar.get(&campo).is_some(), "criar_objeto não tem {campo}");
        assert!(mudar.get(&campo).is_some(), "mudar_objeto não tem {campo}");
    }
    for campo in formatos::nomes::<ConfigDoProjeto>() {
        let tem = propriedades("configurar_projeto").get(&campo).is_some();
        assert!(tem || campo == "versao_do_editor", "falta {campo}");
    }
    let t = editando();
    let mut t = t;
    let f = t.dados("formato_dos_componentes", json!({ "nome": "navegacao" }));
    assert!(f["campos"]["agente"].to_string().contains("patrulha"));
    let f = t.dados("formato_dos_componentes", json!({}));
    assert_eq!(f["formatos"].as_array().unwrap().len(), 16);
    assert!(
        t.recusa("formato_dos_componentes", json!({ "nome": "teleporte" }))
            .contains("não é um formato")
    );
}

#[test]
fn o_componente_rede_entra_recusa_dono_errado_e_se_desfaz() {
    let mut t = editando();
    let antes = cena_atual(&mut t);
    let pedido = |dono: u8| json!({ "tipo": "Capsula", "nome": "Jogador 2", "rede": { "dono": dono, "prever": true } });
    assert!(t.recusa("criar_objeto", pedido(33)).contains("dono"));
    assert_eq!(cena_atual(&mut t), antes);
    t.dados("criar_objeto", pedido(2));
    let rede = cena_atual(&mut t)
        .0
        .iter()
        .find_map(|o| o.1.rede.clone())
        .unwrap();
    assert_eq!((rede.dono, rede.prever, rede.posicao), (2, true, true));
    desfazer(&mut t);
    assert_eq!(cena_atual(&mut t), antes);
}

#[test]
fn a_configuracao_da_rede_tem_limites_e_se_grava() {
    let mut t = editando();
    let recusa = t.recusa("configurar_projeto", json!({ "rede": { "taxa": 200 } }));
    assert!(recusa.contains("taxa"), "{recusa}");
    t.dados(
        "configurar_projeto",
        json!({ "rede": { "max_jogadores": 8 } }),
    );
    let texto = fs::read_to_string(t.pasta.assets().join("projeto.ron")).unwrap();
    assert!(texto.contains("max_jogadores: 8"), "{texto}");
}

#[test]
fn criar_ja_com_os_componentes_e_um_passo_so() {
    let mut t = editando();
    let antes = cena_atual(&mut t);
    let r = t.dados(
        "criar_objeto",
        json!({
            "tipo": "Capsula", "nome": "Guarda", "posicao": [3, 1, 0],
            "scripts": ["scripts/anda.rhai"],
            "fisica": { "personagem": { "altura": 1.6 } },
            "navegacao": { "agente": { "destino": "Patrulha", "patrulha": ["Caixa", "Sumiu"] } },
            "logica": { "grupos": ["inimigos"], "eventos": [
                { "evento": "ao_chegar", "acao": { "Criar": "prefabs/nada.ron" } }] },
        }),
    );
    let avisos = r["avisos"].to_string();
    assert!(avisos.contains("Sumiu"), "{avisos}");
    assert!(avisos.contains("prefabs/nada.ron"), "{avisos}");
    let id = r["id"].as_u64().unwrap();
    let o = objeto(&mut t, id);
    assert_eq!(o["fisica"]["personagem"]["altura"], json!(1.6_f32));
    // O colisor que a forma ganharia não fica junto com o pedido.
    assert!(o["fisica"].get("colisores").is_none());
    assert_eq!(o["navegacao"]["agente"]["patrulha"][0], "Caixa");
    assert_eq!(o["scripts"], json!(["scripts/anda.rhai"]));
    let eventos = o["eventos_disponiveis"].to_string();
    for evento in ["ao_chegar", "ao_colidir", "ao_apertar:pular"] {
        assert!(eventos.contains(evento), "{eventos}");
    }
    let lista = t.dados("listar_objetos", json!({}));
    let componentes = lista["objetos"][3]["componentes"].to_string();
    assert!(componentes.contains("navegacao"), "{componentes}");
    desfazer(&mut t);
    assert_eq!(cena_atual(&mut t), antes);
    refazer(&mut t);
    assert_eq!(objeto(&mut t, id)["nome"], "Guarda");

    // Um componente errado não cria nada.
    let antes = cena_atual(&mut t);
    for (argumentos, motivo) in [
        (
            json!({ "tipo": "Caixa", "navegacao": { "agente": { "raio": 99 } } }),
            "0.05",
        ),
        (
            json!({ "tipo": "Caixa", "navegacao": { "voa": true } }),
            "formato_dos_componentes",
        ),
        (
            json!({ "tipo": "Caixa", "scripts": ["scripts/nada.rhai"] }),
            "não encontrado",
        ),
        (
            json!({ "tipo": "Caixa", "gerar_colisores": "Malha" }),
            "só vale para um Modelo",
        ),
        (
            json!({ "tipo": "Vazio", "pai": 0, "no_osso": { "osso": "mao" } }),
            "dentro (\"pai\") de um Modelo",
        ),
        (
            json!({ "tipo": "Caixa", "particulas": { "maximo": 90000 } }),
            "5000",
        ),
        (json!({ "tipo": "Caixa", "copia_de": 0 }), "passe um só"),
        (json!({ "copia_de": 1 }), "só pode ter uma"),
    ] {
        let erro = t.recusa("criar_objeto", argumentos);
        assert!(erro.contains(motivo), "{erro}");
    }
    assert_eq!(cena_atual(&mut t), antes);
}

#[test]
fn copiar_leva_os_filhos_e_mudar_varios_e_um_passo() {
    let mut t = editando();
    let r = t.dados(
        "criar_objeto",
        json!({ "copia_de": 0, "nome": "Bau", "posicao": [9, 0, 0] }),
    );
    assert_eq!(r["ids_criados"].as_array().unwrap().len(), 2);
    let (bau, dentro) = (r["id"].as_u64().unwrap(), r["ids_criados"][1].clone());
    assert_eq!(objeto(&mut t, bau)["posicao"], json!([9.0, 0.0, 0.0]));
    // O filho foi junto, à mesma distância.
    let filho = objeto(&mut t, dentro.as_u64().unwrap());
    assert_eq!(filho["pai"], bau);
    assert_eq!(filho["posicao"], json!([8.0, -2.0, -3.0]));

    let antes = cena_atual(&mut t);
    let r = t.dados(
        "mudar_objeto",
        json!({ "ids": [0, bau], "logica": { "grupos": ["baus"] }, "escala": [2, 2, 2] }),
    );
    assert_eq!(r["ids"], json!([0, bau]));
    for id in [0, bau] {
        let o = objeto(&mut t, id);
        assert_eq!(o["logica"]["grupos"], json!(["baus"]));
        assert_eq!(o["escala"], json!([2.0, 2.0, 2.0]));
    }
    desfazer(&mut t);
    assert_eq!(cena_atual(&mut t), antes);

    for (argumentos, motivo) in [
        (json!({ "ids": [0, bau], "nome": "X" }), "de um objeto só"),
        (
            json!({ "ids": [bau, dentro], "posicao": [0, 0, 0] }),
            "o filho vai junto",
        ),
        (json!({ "ids": [], "escala": [1, 1, 1] }), "ao menos um"),
        (json!({ "id": 0, "ids": [1], "nome": "X" }), "não os dois"),
        // Um dos objetos não existe: nenhum muda.
        (json!({ "ids": [0, 77], "escala": [3, 3, 3] }), "id 77"),
        (json!({ "id": 0, "desligar_do_prefab": true }), "prefab"),
    ] {
        let erro = t.recusa("mudar_objeto", argumentos);
        assert!(erro.contains(motivo), "{erro}");
    }
    assert_eq!(cena_atual(&mut t), antes);
}

#[test]
fn os_colisores_do_modelo_saem_do_arquivo_e_o_osso_e_conferido() {
    use bevy::animation::AnimationTargetId;
    let mut t = editando();
    mesa(&t);
    let r = t.dados(
        "criar_objeto",
        json!({ "modelo": "modelos/ponte.gltf", "gerar_colisores": "CaixaPorParte" }),
    );
    let id = r["id"].as_u64().unwrap();
    let o = objeto(&mut t, id);
    assert_eq!(o["fisica"]["colisores"].as_array().unwrap().len(), 3, "{o}");
    assert_eq!(o["modelo"]["carregado"], false);

    // Os gatilhos ficam, e só os sólidos são trocados.
    let gatilho = json!({ "forma": { "Esfera": { "raio": 2 } }, "gatilho": true });
    t.dados(
        "mudar_objeto",
        json!({ "id": id, "fisica": { "colisores": [gatilho] }, "gerar_colisores": "Malha" }),
    );
    let colisores = objeto(&mut t, id)["fisica"]["colisores"].clone();
    assert_eq!(colisores.as_array().unwrap().len(), 2);
    assert_eq!(colisores[1]["forma"]["Malha"]["convexa"], false);

    // Com o modelo na tela, o nome do osso precisa existir.
    let modelo = {
        let (_, entidades) = crate::mcp::mundo::retrato(&mut t.mundo).unwrap();
        entidades[&(id as u32)]
    };
    t.mundo.spawn((
        Name::new("mao_d"),
        AnimationTargetId::from_name(&Name::new("mao_d")),
        ChildOf(modelo),
    ));
    assert_eq!(objeto(&mut t, id)["modelo"]["ossos"], json!(["mao_d"]));
    let caixa = |osso: &str| {
        json!({ "tipo": "Vazio", "pai": id, "no_osso": { "osso": osso },
                "fisica": { "colisores": [{ "forma": "Decomposta", "gatilho": true }] } })
    };
    assert!(
        t.recusa("criar_objeto", caixa("pe"))
            .contains("não tem o osso")
    );
    let preso = t.dados("criar_objeto", caixa("mao_d"))["id"]
        .as_u64()
        .unwrap();
    assert_eq!(objeto(&mut t, preso)["no_osso"]["osso"], "mao_d");
    desfazer(&mut t);

    // A escolha feita ao importar vale para as cópias novas.
    t.dados(
        "configurar_projeto",
        json!({ "colisores_de_modelos": { "modelos/ponte.gltf": "Caixa" } }),
    );
    let r = t.dados(
        "criar_objeto",
        json!({ "modelo": "modelos/ponte.gltf", "nome": "Outra" }),
    );
    let o = objeto(&mut t, r["id"].as_u64().unwrap());
    assert_eq!(o["fisica"]["colisores"].as_array().unwrap().len(), 1);
}

#[test]
fn desligar_do_prefab_solta_a_copia_inteira() {
    let mut t = editando();
    gravar(&t, "prefabs/torre.ron", TORRE);
    let r = t.dados("criar_objeto", json!({ "prefab": "prefabs/torre.ron" }));
    let ids = r["ids_criados"].clone();
    let antes = cena_atual(&mut t);
    t.dados(
        "mudar_objeto",
        json!({ "id": r["id"], "desligar_do_prefab": true }),
    );
    for id in ids.as_array().unwrap() {
        let o = objeto(&mut t, id.as_u64().unwrap());
        assert!(o.get("prefab").is_none(), "{o}");
    }
    desfazer(&mut t);
    assert_eq!(cena_atual(&mut t), antes);
}

/// Uma pasta fora do projeto, com o que se pode e o que não se pode importar.
fn pasta_de_fora(t: &Teste) -> std::path::PathBuf {
    let fora = t.pasta.0.join("fora");
    fs::create_dir_all(fora.join("sub/.oculta")).unwrap();
    fs::create_dir_all(fora.join("tex")).unwrap();
    image::RgbaImage::from_pixel(8, 4, image::Rgba([255, 0, 0, 255]))
        .save(fora.join("sub/moeda.png"))
        .unwrap();
    for (nome, texto) in [
        ("sub/.oculta/chave.png", "SEGREDO"),
        ("notas.txt", "SEGREDO"),
        ("cena.ron", "SEGREDO"),
        ("som.wav", "som"),
        ("tex/pedra.png", "png"),
        ("tex/senha.txt", "SEGREDO"),
        ("casa.gltf", r#"{"images":[{"uri":"tex/pedra.png"}]}"#),
        ("ruim.gltf", r#"{"images":[{"uri":"tex/senha.txt"}]}"#),
        ("placa.obj", "mtllib ../segredo.txt\nv 0 0 0\n"),
    ] {
        fs::write(fora.join(nome), texto).unwrap();
    }
    fora
}

#[test]
fn importar_so_das_pastas_liberadas_e_se_desfaz() {
    let mut t = editando();
    let fora = pasta_de_fora(&t);
    let origem = |nome: &str| json!({ "origem": fora.join(nome).to_str().unwrap() });
    let erro = t.recusa("importar_arquivo", origem("som.wav"));
    assert!(erro.contains("nenhuma pasta liberada"), "{erro}");
    assert_eq!(
        t.dados("listar_arquivos", json!({ "importaveis": true }))["arquivos"],
        json!([])
    );

    let mut mcp = t.mundo.resource_mut::<Mcp>();
    assert!(mcp.liberar_pasta(Path::new("/")).is_err());
    assert!(mcp.liberar_pasta(&fora.join("som.wav")).is_err());
    mcp.liberar_pasta(&fora).unwrap();
    mcp.liberar_pasta(&fora).unwrap();
    assert_eq!(mcp.pastas_liberadas.len(), 1);

    let lista = t.dados("listar_arquivos", json!({ "importaveis": true }));
    let texto = lista.to_string();
    assert!(texto.contains("moeda.png") && texto.contains("som.wav"));
    for proibido in ["oculta", "notas", "cena.ron", "senha"] {
        assert!(!texto.contains(proibido), "{texto}");
    }

    let antes = retrato_dos_arquivos(&t.pasta.assets());
    #[cfg(unix)]
    {
        let segredo = t.pasta.0.join("segredo.png");
        fs::write(&segredo, "SEGREDO").unwrap();
        std::os::unix::fs::symlink(&segredo, fora.join("link.png")).unwrap();
        let erro = t.recusa("importar_arquivo", origem("link.png"));
        assert!(erro.contains("não está nas pastas"), "{erro}");
    }
    for (nome, motivo) in [
        ("../segredo.txt", "não está nas pastas"),
        ("nada.png", "não está nas pastas"),
        ("sub/.oculta/chave.png", "não está nas pastas"),
        ("notas.txt", "só se importa"),
        ("cena.ron", "só se importa"),
        ("ruim.gltf", "senha.txt"),
        ("placa.obj", "segredo.txt"),
    ] {
        let erro = t.recusa("importar_arquivo", origem(nome));
        assert!(erro.contains(motivo), "{nome}: {erro}");
        assert!(!erro.contains("SEGREDO"));
    }
    t.recusa("importar_arquivo", json!({ "origem": "som.wav" }));
    let mut com_colisor = origem("som.wav");
    com_colisor["colisor"] = json!("Malha");
    t.recusa("importar_arquivo", com_colisor);
    assert_eq!(retrato_dos_arquivos(&t.pasta.assets()), antes);
    assert!(!passos(&t));

    let r = t.dados("importar_arquivo", origem("sub/moeda.png"));
    assert_eq!(r["caminho"], "imagens/moeda.png");
    let erro = t.recusa("importar_arquivo", origem("sub/moeda.png"));
    assert!(erro.contains("já existe"), "{erro}");
    // A figura se vê por aqui.
    let r = t.ferramenta("ler_arquivo", json!({ "caminho": "imagens/moeda.png" }));
    assert_eq!(r["content"][0]["mimeType"], "image/png", "{r}");
    assert!(
        r["content"][1]["text"]
            .as_str()
            .unwrap()
            .contains("\"largura\":8")
    );
    desfazer(&mut t);
    assert!(!existe(&t, "imagens/moeda.png"));
    refazer(&mut t);
    assert!(existe(&t, "imagens/moeda.png"));

    // O modelo leva a textura, e o colisor fica lembrado, num passo só.
    let mut casa = origem("casa.gltf");
    casa["colisor"] = json!("Malha");
    let r = t.dados("importar_arquivo", casa);
    assert_eq!(r["caminho"], "modelos/casa/casa.gltf");
    assert!(existe(&t, "modelos/casa/tex/pedra.png"));
    assert!(ler(&t, "projeto.ron").contains("modelos/casa/casa.gltf"));
    desfazer(&mut t);
    assert!(!existe(&t, "modelos/casa"));
    assert!(!ler(&t, "projeto.ron").contains("casa.gltf"));
    // O de fora continua lá.
    assert!(fora.join("casa.gltf").is_file());

    t.mundo.resource_mut::<Mcp>().desligar();
    assert!(t.mundo.resource::<Mcp>().pastas_liberadas.is_empty());
}

#[test]
fn excluir_imagem_ou_pasta_diz_quem_usa_e_volta_inteira() {
    let mut t = editando();
    gravar(&t, "imagens/sub/a.png", "a");
    gravar(&t, "imagens/sub/b.ogg", "b");
    gravar(
        &t,
        "materiais/m.ron",
        "(cor: (1, 1, 1), metalico: 0.0, rugosidade: 0.5, textura: \"imagens/sub/a.png\")",
    );
    let r = t.dados("excluir_arquivo", json!({ "caminho": "imagens/sub/a.png" }));
    assert_eq!(r["ainda_usado_por"], json!(["materiais/m.ron"]));
    assert!(!existe(&t, "imagens/sub/a.png"));
    desfazer(&mut t);
    assert_eq!(ler(&t, "imagens/sub/a.png"), "a");

    let r = t.dados("excluir_arquivo", json!({ "caminho": "imagens/sub" }));
    assert_eq!(r["ainda_usado_por"], json!(["materiais/m.ron"]));
    assert!(!existe(&t, "imagens/sub"));
    desfazer(&mut t);
    assert_eq!(ler(&t, "imagens/sub/b.ogg"), "b");
    // Mudou depois de voltar: refazer não o leva.
    fs::write(t.pasta.assets().join("imagens/sub/b.ogg"), "outro").unwrap();
    let avisos = voltar(&mut t, false);
    assert!(avisos[0].contains("mudou depois"), "{avisos:?}");
    assert_eq!(ler(&t, "imagens/sub/b.ogg"), "outro");

    for (caminho, motivo) in [
        ("cenas", "cena aberta"),
        ("", "dentro de assets"),
        ("projeto.ron", "configurações"),
        ("../fora", "não permitido"),
        ("nada.png", "não encontrado"),
    ] {
        let erro = t.recusa("excluir_arquivo", json!({ "caminho": caminho }));
        assert!(erro.contains(motivo), "{caminho}: {erro}");
    }
}

#[test]
fn criar_salvar_como_e_desfazer_so_o_que_e_da_ia() {
    let mut t = editando();
    t.mundo
        .init_resource::<Messages<crate::cena::PedidoDeCena>>();
    let nova = json!({ "caminho": "cenas/fase2.ron", "criar": true });
    t.dados("abrir_cena", nova.clone());
    assert_eq!(t.dados("estado", json!({}))["cena"], "cenas/fase2.ron");
    assert_eq!(cena_atual(&mut t).0.len(), 3);
    // Desfazer a criação apagaria a cena aberta.
    let r = t.dados("desfazer", json!({}));
    assert!(r["avisos"].to_string().contains("abra outra antes"), "{r}");
    assert!(existe(&t, "cenas/fase2.ron"));
    assert!(t.recusa("abrir_cena", nova).contains("já existe"));
    t.recusa(
        "abrir_cena",
        json!({ "caminho": "scripts/x.ron", "criar": true }),
    );

    t.dados("criar_objeto", json!({ "tipo": "Caixa", "nome": "Muro" }));
    t.dados("salvar_cena", json!({ "como": "cenas/fase3.ron" }));
    assert_eq!(t.dados("estado", json!({}))["cena"], "cenas/fase3.ron");
    assert!(ler(&t, "cenas/fase3.ron").contains("Muro"));
    assert!(!ler(&t, "cenas/fase2.ron").contains("Muro"));
    t.recusa("salvar_cena", json!({ "como": "cenas/fase2.ron" }));

    t.dados("desfazer", json!({}));
    assert_eq!(cena_atual(&mut t).0.len(), 3);
    t.dados("desfazer", json!({ "refazer": true }));
    assert_eq!(cena_atual(&mut t).0.len(), 4);
    // Um passo da pessoa fica por cima: a IA não o desfaz.
    let muro = {
        let (_, entidades) = crate::mcp::mundo::retrato(&mut t.mundo).unwrap();
        entidades[&3]
    };
    t.mundo.get_mut::<Transform>(muro).unwrap().translation.x = 5.0;
    assert!(t.recusa("desfazer", json!({})).contains("da pessoa"));
    assert_eq!(objeto(&mut t, 3)["posicao"][0], 5.0);
}

#[test]
fn salvar_responde_pela_pessoa_se_todas_as_copias_mudam() {
    let mut t = editando();
    gravar(&t, "prefabs/torre.ron", TORRE);
    for x in [0, 10] {
        t.dados(
            "criar_objeto",
            json!({ "prefab": "prefabs/torre.ron", "posicao": [x, 0, 0] }),
        );
    }
    t.dados("salvar_cena", json!({ "prefabs": "so_esta" }));
    let outra = ler(&t, "cenas/principal.ron");
    gravar(&t, "cenas/outra.ron", &outra);
    let caixa = json!({ "Caixa": { "tamanho": [1, 1, 1], "cor": [7, 7, 7] } });
    let torre = t.dados("ler_objeto", json!({ "nome": "Torre" }))["id"].clone();
    let mudar = json!({ "id": torre, "tipo": caixa });

    t.dados("mudar_objeto", mudar);
    let antes = cena_atual(&mut t);
    let r = t.dados("salvar_cena", json!({ "prefabs": "todas" }));
    assert_eq!(r["prefabs_atualizados"], json!(["prefabs/torre.ron"]));
    for nome in [
        "prefabs/torre.ron",
        "cenas/outra.ron",
        "cenas/principal.ron",
    ] {
        assert!(ler(&t, nome).contains("(7, 7, 7)"), "{nome}");
    }
    let segunda = t.dados("ler_objeto", json!({ "nome": "Torre 2" }));
    assert_eq!(segunda["tipo"]["Caixa"]["cor"], json!([7, 7, 7]));
    assert_eq!(segunda["posicao"], json!([10.0, 0.0, 0.0]));
    assert!(t.mundo.resource::<Mcp>().ocupado.is_none());
    desfazer(&mut t);
    assert_eq!(cena_atual(&mut t), antes);
    assert_eq!(ler(&t, "prefabs/torre.ron"), TORRE);
    assert_eq!(ler(&t, "cenas/outra.ron"), outra);
}

#[test]
fn criar_imagem_sem_canvas_cria_os_dois_e_o_nome_vai_para_a_imagem() {
    let mut t = editando();
    let mira = t.dados("criar_objeto", json!({ "tipo": "Imagem", "nome": "Mira" }));
    assert_eq!(mira["nome"], "Mira");
    let lida = objeto(&mut t, mira["id"].as_u64().unwrap());
    let canvas = objeto(&mut t, lida["pai"].as_u64().unwrap());
    assert_eq!(canvas["nome"], "Canvas");
    assert_eq!(lida["posicao"], json!([0.0, 0.0, 0.0]));
}

#[test]
fn criar_objeto_por_tipo_modelo_e_prefab_cada_um_e_um_passo() {
    let mut t = editando();
    gravar(&t, "prefabs/torre.ron", TORRE);
    gravar(&t, "modelos/casa.gltf", "{}");
    let antes = cena_atual(&mut t);

    let caixa = t.dados(
        "criar_objeto",
        json!({ "tipo": "Caixa", "pai": 0, "posicao": [5, 1, 0] }),
    );
    assert_eq!(
        (&caixa["id"], &caixa["nome"]),
        (&json!(3), &json!("Caixa 2"))
    );
    let lido = objeto(&mut t, 3);
    assert_eq!(lido["posicao"], json!([5.0, 1.0, 0.0]));
    assert_eq!(lido["pai"], 0);
    assert!(lido["fisica"]["colisores"].is_array());

    let cor = json!({ "Esfera": { "raio": 2.0, "cor": [1, 2, 3] } });
    let bola = t.dados("criar_objeto", json!({ "tipo": cor, "nome": "Bola" }));
    assert_eq!(objeto(&mut t, bola["id"].as_u64().unwrap())["tipo"], cor);

    let casa = t.dados("criar_objeto", json!({ "modelo": "modelos/casa.gltf" }));
    assert_eq!(casa["nome"], "casa");

    let torre = t.dados(
        "criar_objeto",
        json!({ "prefab": "prefabs/torre.ron", "posicao": [10, 0, 0], "nome": "Guarita" }),
    );
    assert_eq!(torre["ids_criados"].as_array().unwrap().len(), 2);
    let topo = t.dados("ler_objeto", json!({ "nome": "Topo" }));
    // O de dentro acompanha a raiz.
    assert_eq!(topo["posicao"], json!([10.0, 1.0, 0.0]));
    assert_eq!(topo["prefab"]["parte"], 1);

    for _ in 0..4 {
        desfazer(&mut t);
    }
    assert_eq!(cena_atual(&mut t), antes);
    assert!(!passos(&t));
    refazer(&mut t);
    assert_eq!(cena_atual(&mut t).0.len(), antes.0.len() + 1);

    for argumentos in [
        json!({}),
        json!({ "tipo": "Caixa", "modelo": "modelos/casa.gltf" }),
        json!({ "tipo": "Camera" }),
        json!({ "tipo": "Cubo" }),
        json!({ "tipo": { "Esfera": { "raio": -1.0, "cor": [1, 2, 3] } } }),
        json!({ "modelo": "modelos/nada.glb" }),
        json!({ "prefab": "cenas/principal.ron" }),
        json!({ "tipo": "Caixa", "pai": 99 }),
        json!({ "tipo": "Caixa", "cor": 1 }),
    ] {
        t.recusa("criar_objeto", argumentos);
    }
    assert_eq!(cena_atual(&mut t).0.len(), antes.0.len() + 1);
}

#[test]
fn mudar_objeto_poe_e_tira_componentes_e_o_pai_leva_os_filhos() {
    let mut t = editando();
    gravar(
        &t,
        "materiais/metal.ron",
        "(cor: (1, 1, 1), metalico: 1.0, rugosidade: 0.2)",
    );
    gravar(&t, "audios/passo.ogg", "x");
    let antes = cena_atual(&mut t);

    t.dados(
        "mudar_objeto",
        json!({
            "id": 0,
            "nome": "Base",
            "posicao": [11, 2, 3],
            "material": "materiais/metal.ron",
            "scripts": ["scripts/anda.rhai", "scripts/ruim.rhai"],
            "fisica": { "corpo": { "massa": 3.0 } },
            "audio": { "arquivo": "audios/passo.ogg", "volume": 0.5 },
            "logica": { "grupos": ["inimigos"] },
        }),
    );
    let lido = objeto(&mut t, 0);
    assert_eq!(lido["nome"], "Base");
    assert_eq!(lido["material"], "materiais/metal.ron");
    assert_eq!(lido["fisica"]["corpo"]["massa"], 3.0);
    assert_eq!(lido["audio"]["volume"], 0.5);
    assert_eq!(lido["logica"]["grupos"], json!(["inimigos"]));
    // O filho estava na origem e o pai andou 10 em x.
    assert_eq!(objeto(&mut t, 2)["posicao"], json!([10.0, 0.0, 0.0]));

    t.dados(
        "mudar_objeto",
        json!({ "id": 0, "material": null, "scripts": null, "fisica": null,
                "audio": null, "logica": null }),
    );
    let lido = objeto(&mut t, 0);
    for campo in ["material", "scripts", "fisica", "audio", "logica"] {
        assert!(lido[campo].is_null(), "{campo}: {lido}");
    }
    t.dados("mudar_objeto", json!({ "id": 2, "pai": null }));
    assert!(objeto(&mut t, 2)["pai"].is_null());

    desfazer(&mut t);
    assert_eq!(objeto(&mut t, 2)["pai"], 0);
    desfazer(&mut t);
    desfazer(&mut t);
    assert_eq!(cena_atual(&mut t), antes);
    refazer(&mut t);
    assert_eq!(objeto(&mut t, 2)["posicao"], json!([10.0, 0.0, 0.0]));
    desfazer(&mut t);

    // Um argumento ruim recusa a chamada inteira.
    for argumentos in [
        json!({ "id": 0 }),
        json!({ "id": 99, "nome": "x" }),
        json!({ "id": 0, "nome": " " }),
        json!({ "id": 0, "nome": "x", "pai": 2 }),
        json!({ "id": 0, "pai": 0 }),
        json!({ "id": 0, "nome": "x", "material": "materiais/nada.ron" }),
        json!({ "id": 1, "material": "materiais/metal.ron" }),
        json!({ "id": 0, "scripts": ["materiais/metal.ron"] }),
        json!({ "id": 0, "fisica": { "asas": true } }),
        json!({ "id": 0, "escala": [0, 1, 1] }),
        json!({ "id": 0, "posicao": [1, 2] }),
        json!({ "id": 0, "tipo": "Camera" }),
    ] {
        t.recusa("mudar_objeto", argumentos);
    }
    assert_eq!(cena_atual(&mut t), antes);
}

#[test]
fn excluir_leva_os_filhos_e_nunca_a_camera() {
    let mut t = editando();
    let antes = cena_atual(&mut t);
    t.recusa("excluir_objetos", json!({ "ids": [1] }));
    t.recusa("excluir_objetos", json!({ "ids": [0, 1] }));
    t.recusa("excluir_objetos", json!({ "ids": [] }));
    t.recusa("excluir_objetos", json!({ "ids": [99] }));
    assert_eq!(cena_atual(&mut t), antes);

    let r = t.dados("excluir_objetos", json!({ "ids": [0] }));
    assert_eq!(r["excluidos"], json!([0, 2]));
    assert_eq!(cena_atual(&mut t).0.len(), 1);
    assert!(
        t.mundo
            .resource::<Console>()
            .0
            .iter()
            .any(|m| m == "IA: excluiu Caixa")
    );
    desfazer(&mut t);
    assert_eq!(cena_atual(&mut t), antes);
}

#[test]
fn a_edicao_da_pessoa_fica_num_passo_so_dela() {
    let mut t = editando();
    let antes = cena_atual(&mut t);
    t.mundo.resource_mut::<Historico>().observar(antes.clone());
    // A pessoa mexeu e o editor ainda não anotou.
    let mut consulta = t.mundo.query::<(&Name, &mut Transform)>();
    for (nome, mut transform) in consulta.iter_mut(&mut t.mundo) {
        if nome.as_str() == "Camera" {
            transform.translation.x = 7.0;
        }
    }
    let da_pessoa = cena_atual(&mut t);
    t.dados("mudar_objeto", json!({ "id": 0, "nome": "Da IA" }));
    desfazer(&mut t);
    assert_eq!(cena_atual(&mut t), da_pessoa);
    desfazer(&mut t);
    assert_eq!(cena_atual(&mut t), antes);
}

#[test]
fn criar_prefab_grava_o_arquivo_e_o_desfazer_o_leva_para_a_lixeira() {
    let mut t = editando();
    let antes = cena_atual(&mut t);
    let r = t.dados("criar_prefab", json!({ "id": 0 }));
    assert_eq!(r["caminho"], "prefabs/Caixa.ron");
    assert!(ler(&t, "prefabs/Caixa.ron").contains("parte"));
    assert_eq!(objeto(&mut t, 2)["prefab"]["parte"], 1);
    t.recusa("criar_prefab", json!({ "id": 1 }));

    desfazer(&mut t);
    assert_eq!(cena_atual(&mut t), antes);
    assert!(!existe(&t, "prefabs/Caixa.ron"));
    assert!(t.pasta.0.join(".lixeira/1-Caixa.ron").exists());
    refazer(&mut t);
    assert!(existe(&t, "prefabs/Caixa.ron"));
    assert_eq!(objeto(&mut t, 0)["prefab"]["parte"], 0);
}

#[test]
fn escrever_e_editar_conferem_o_conteudo_e_a_versao() {
    let mut t = editando();
    let novo = |caminho: &str, conteudo: &str| json!({ "caminho": caminho, "conteudo": conteudo });
    let r = t.dados(
        "escrever_arquivo",
        novo("scripts/nova/pula.rhai", "fn atualizar(obj) { obj }"),
    );
    assert_eq!(r["criado"], true);
    assert!(r["erro_de_sintaxe"].is_null());

    // Substituir exige a versão lida, e ela precisa ser a de agora.
    let substituir = novo("scripts/anda.rhai", "// novo");
    assert!(t.recusa("escrever_arquivo", substituir).contains("versao"));
    let lido = t.ferramenta("ler_arquivo", json!({ "caminho": "scripts/anda.rhai" }));
    let info: Value = serde_json::from_str(lido["content"][0]["text"].as_str().unwrap()).unwrap();
    let original = ler(&t, "scripts/anda.rhai");
    gravar(&t, "scripts/anda.rhai", "// mexeram");
    let mut pedido = novo("scripts/anda.rhai", "// novo");
    pedido["versao"] = info["versao"].clone();
    assert!(
        t.recusa("escrever_arquivo", pedido.clone())
            .contains("mudou")
    );
    gravar(&t, "scripts/anda.rhai", &original);
    let r = t.dados("escrever_arquivo", pedido.clone());
    assert_eq!(ler(&t, "scripts/anda.rhai"), "// novo");

    // Script com erro é gravado e o erro volta.
    let mut pedido = novo("scripts/anda.rhai", "fn a() {\n let = 1;\n}");
    pedido["versao"] = r["versao"].clone();
    let r = t.dados("escrever_arquivo", pedido);
    assert_eq!(r["erro_de_sintaxe"]["linha"], 2);
    assert!(ler(&t, "scripts/anda.rhai").contains("let = 1"));

    let editar =
        |antigo: &str| json!({ "caminho": "scripts/anda.rhai", "antigo": antigo, "novo": "2" });
    t.recusa("editar_arquivo", editar("nada disso"));
    t.recusa("editar_arquivo", editar("\n"));
    t.recusa("editar_arquivo", editar(""));
    t.dados("editar_arquivo", editar("1"));
    assert!(ler(&t, "scripts/anda.rhai").contains("let = 2"));

    desfazer(&mut t);
    assert!(ler(&t, "scripts/anda.rhai").contains("let = 1"));
    desfazer(&mut t);
    desfazer(&mut t);
    assert_eq!(ler(&t, "scripts/anda.rhai"), original);
    desfazer(&mut t);
    assert!(!existe(&t, "scripts/nova/pula.rhai"));
    refazer(&mut t);
    assert!(existe(&t, "scripts/nova/pula.rhai"));

    for (caminho, conteudo) in [
        ("materiais/ruim.ron", "(cor: (1, 1"),
        (
            "materiais/ruim.ron",
            "(objetos: [(nome: \"c\", tipo: Camera)])",
        ),
        ("cenas/sem.ron", "(objetos: [])"),
        (
            "cenas/duas.ron",
            "(objetos: [(nome: \"a\", tipo: Camera), (nome: \"b\", tipo: Camera)])",
        ),
        (
            "cenas/ciclo.ron",
            "(objetos: [(nome: \"a\", tipo: Camera, pai: Some(0))])",
        ),
        (
            "prefabs/solto.ron",
            "(objetos: [(nome: \"a\", tipo: Vazio)])",
        ),
        ("projeto.ron", "(nome: 1)"),
    ] {
        let mut pedido = novo(caminho, conteudo);
        if existe(&t, caminho) {
            pedido["versao"] = json!(arquivos_versao(&t, caminho));
        }
        t.recusa("escrever_arquivo", pedido);
        assert!(
            !existe(&t, caminho) || caminho == "projeto.ron",
            "{caminho}"
        );
    }
    assert_eq!(ler(&t, "projeto.ron"), "(nome: \"Teste\")");
}

fn arquivos_versao(t: &Teste, caminho: &str) -> String {
    crate::mcp::arquivos::versao(ler(t, caminho).as_bytes())
}

#[test]
fn projeto_e_material_valem_na_hora() {
    let mut t = editando();
    let mut pedido = json!({ "caminho": "projeto.ron", "conteudo": "(nome: \"Outro\")" });
    pedido["versao"] = json!(arquivos_versao(&t, "projeto.ron"));
    t.dados("escrever_arquivo", pedido);
    assert_eq!(t.mundo.resource::<ConfigDoProjeto>().nome, "Outro");

    let versao = t.mundo.resource::<VersaoDosMateriais>().0;
    let material = "(cor: (1, 1, 1), metalico: 0.0, rugosidade: 0.5)";
    t.dados(
        "escrever_arquivo",
        json!({ "caminho": "materiais/a.ron", "conteudo": material }),
    );
    assert!(t.mundo.resource::<VersaoDosMateriais>().0 > versao);
}

#[test]
fn nada_se_escreve_fora_de_assets_nem_em_script_nao_salvo() {
    let mut t = editando();
    let escrever = |caminho: &str| json!({ "caminho": caminho, "conteudo": "// x" });
    let absoluto = t.pasta.0.join("fora.rhai").to_string_lossy().into_owned();
    for caminho in [
        "../fora.rhai",
        "scripts/../../fora.rhai",
        absoluto.as_str(),
        ".oculto.rhai",
        "scripts/a.txt",
        "projeto",
        "",
    ] {
        t.recusa("escrever_arquivo", escrever(caminho));
        t.recusa("excluir_arquivo", json!({ "caminho": caminho }));
    }
    assert!(!t.pasta.0.join("fora.rhai").exists());

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let assets = t.pasta.assets();
        gravar(&t, "dentro.txt", "intacto");
        fs::write(t.pasta.0.join("alvo.rhai"), "SEGREDO").unwrap();
        symlink(t.pasta.0.join("alvo.rhai"), assets.join("atalho.rhai")).unwrap();
        symlink(t.pasta.0.join("nada.rhai"), assets.join("solto.rhai")).unwrap();
        symlink(assets.join("dentro.txt"), assets.join("disfarce.rhai")).unwrap();
        symlink(&t.pasta.0, assets.join("fora")).unwrap();
        for caminho in [
            "atalho.rhai",
            "solto.rhai",
            "disfarce.rhai",
            "fora/alvo.rhai",
            "fora/novo/x.rhai",
        ] {
            t.recusa("escrever_arquivo", escrever(caminho));
            t.recusa("excluir_arquivo", json!({ "caminho": caminho }));
        }
        assert_eq!(ler(&t, "dentro.txt"), "intacto");
        assert_eq!(
            fs::read_to_string(t.pasta.0.join("alvo.rhai")).unwrap(),
            "SEGREDO"
        );
        assert!(!t.pasta.0.join("nada.rhai").exists());
        assert!(!t.pasta.0.join("novo").exists());
        // Um link no lugar do temporário não é seguido.
        symlink(
            t.pasta.0.join("alvo.rhai"),
            assets.join("scripts/.novo.rhai.mcp-tmp"),
        )
        .unwrap();
        t.dados("escrever_arquivo", escrever("scripts/novo.rhai"));
        assert_eq!(
            fs::read_to_string(t.pasta.0.join("alvo.rhai")).unwrap(),
            "SEGREDO"
        );
        // Nem pela pasta dos prefabs sai um arquivo.
        symlink(&t.pasta.0, assets.join("prefabs")).unwrap();
        t.recusa("criar_prefab", json!({ "id": 0 }));
        assert!(!t.pasta.0.join("Caixa.ron").exists());
    }

    // A cena aberta e o projeto.
    let cena = "cenas/principal.ron";
    assert!(
        t.recusa("excluir_arquivo", json!({ "caminho": cena }))
            .contains("cena aberta")
    );
    t.recusa("escrever_arquivo", escrever(cena));
    t.recusa("excluir_arquivo", json!({ "caminho": "projeto.ron" }));

    let textos = [("scripts/anda.rhai".to_string(), "meu".to_string())];
    t.mundo
        .resource::<Mcp>()
        .publicar_nao_salvos(textos.into_iter().collect());
    let antes = ler(&t, "scripts/anda.rhai");
    for (nome, argumentos) in todas() {
        if argumentos["caminho"] == "scripts/anda.rhai" {
            assert!(t.recusa(nome, argumentos).contains("não salvas"), "{nome}");
        }
    }
    assert_eq!(ler(&t, "scripts/anda.rhai"), antes);
}

#[test]
fn excluir_arquivo_vai_para_a_lixeira_e_volta() {
    let mut t = editando();
    let antes = ler(&t, "scripts/anda.rhai");
    t.dados("excluir_arquivo", json!({ "caminho": "scripts/anda.rhai" }));
    assert!(!existe(&t, "scripts/anda.rhai"));
    assert!(t.pasta.0.join(".lixeira/1-anda.rhai").exists());
    t.recusa("excluir_arquivo", json!({ "caminho": "scripts/anda.rhai" }));
    desfazer(&mut t);
    assert_eq!(ler(&t, "scripts/anda.rhai"), antes);
    refazer(&mut t);
    assert!(!existe(&t, "scripts/anda.rhai"));
}

#[test]
fn desfazer_nao_passa_por_cima_do_que_mudou_depois() {
    let mut t = editando();
    t.dados(
        "escrever_arquivo",
        json!({ "caminho": "scripts/a.rhai", "conteudo": "// da IA" }),
    );
    gravar(&t, "scripts/a.rhai", "// meu");
    let avisos = voltar(&mut t, true);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(avisos[0].contains("mudou depois"));
    assert_eq!(ler(&t, "scripts/a.rhai"), "// meu");
    let avisos = voltar(&mut t, false);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert_eq!(ler(&t, "scripts/a.rhai"), "// meu");
}

#[test]
fn abrir_recusa_cena_nao_salva_e_salvar_grava_so_quando_pedem() {
    let mut t = editando();
    gravar(
        &t,
        "cenas/fase2.ron",
        "(objetos: [(nome: \"C2\", tipo: Camera)])",
    );
    gravar(&t, "cenas/ruim.ron", "(objetos: [])");
    let disco = ler(&t, "cenas/principal.ron");

    t.dados("mudar_objeto", json!({ "id": 0, "nome": "Mudei" }));
    assert_eq!(ler(&t, "cenas/principal.ron"), disco);
    let abrir = json!({ "caminho": "cenas/fase2.ron" });
    assert!(t.recusa("abrir_cena", abrir.clone()).contains("não salvas"));

    t.dados("salvar_cena", json!({}));
    assert!(ler(&t, "cenas/principal.ron").contains("Mudei"));
    assert_eq!(t.dados("estado", json!({}))["cena_salva"], true);
    assert!(t.mundo.resource::<Mcp>().para_o_editor.salvar_scripts);

    t.recusa("abrir_cena", json!({ "caminho": "cenas/ruim.ron" }));
    t.recusa("abrir_cena", json!({ "caminho": "../segredo.txt" }));
    t.dados(
        "escrever_arquivo",
        json!({ "caminho": "scripts/a.rhai", "conteudo": "" }),
    );
    t.dados("abrir_cena", abrir);
    assert_eq!(t.dados("estado", json!({}))["cena"], "cenas/fase2.ron");
    assert_eq!(cena_atual(&mut t).0.len(), 1);
    assert!(t.mundo.resource::<Mcp>().para_o_editor.cena_trocada);
    // A cena anterior não volta; o arquivo criado ainda se desfaz.
    desfazer(&mut t);
    assert!(!existe(&t, "scripts/a.rhai"));
    assert!(!passos(&t));
    assert_eq!(cena_atual(&mut t).0.len(), 1);

    t.mundo.resource_mut::<ArquivoDaCena>().pode_salvar = false;
    t.recusa("salvar_cena", json!({}));
}

#[test]
fn mudar_um_prefab_atualiza_as_copias_e_um_desfazer_volta_tudo() {
    let mut t = editando();
    gravar(&t, "prefabs/torre.ron", TORRE);
    for x in [0, 10] {
        t.dados(
            "criar_objeto",
            json!({ "prefab": "prefabs/torre.ron", "posicao": [x, 0, 0] }),
        );
    }
    // A segunda cópia tem a escala dela.
    let segunda = t.dados("ler_objeto", json!({ "nome": "Torre 2" }))["id"].clone();
    t.dados(
        "mudar_objeto",
        json!({ "id": segunda, "escala": [2, 2, 2] }),
    );
    t.dados("salvar_cena", json!({}));
    t.mundo.resource_mut::<Mcp>().ocupado = None;
    // A mesma cópia, também em outra cena.
    let outra = ler(&t, "cenas/principal.ron");
    gravar(&t, "cenas/outra.ron", &outra);
    let cena_antes = cena_atual(&mut t);

    let mudado = TORRE
        .replace("cor: (9, 9, 9)", "cor: (7, 7, 7)")
        .replace("(0.0, 1.0, 0.0)", "(0.0, 3.0, 0.0)");
    let r = t.dados(
        "editar_arquivo",
        json!({ "caminho": "prefabs/torre.ron", "antigo": TORRE, "novo": mudado }),
    );
    assert_eq!(r["cenas_alteradas"], json!(["cenas/outra.ron"]));
    let torre = |t: &mut Teste, nome: &str| t.dados("ler_objeto", json!({ "nome": nome }));
    for nome in ["Torre", "Torre 2"] {
        assert_eq!(
            torre(&mut t, nome)["tipo"]["Caixa"]["cor"],
            json!([7, 7, 7])
        );
    }
    assert_eq!(torre(&mut t, "Torre 2")["escala"], json!([2.0, 2.0, 2.0]));
    assert_eq!(torre(&mut t, "Topo 2")["posicao"], json!([10.0, 3.0, 0.0]));
    assert!(ler(&t, "cenas/outra.ron").contains("(7, 7, 7)"));
    // A aberta não é salva sozinha, e salvar não pergunta do que já foi feito.
    assert_eq!(ler(&t, "cenas/principal.ron"), outra);
    let r = t.dados("salvar_cena", json!({}));
    assert!(r["aviso"].is_null(), "{r}");

    desfazer(&mut t);
    assert_eq!(cena_atual(&mut t), cena_antes);
    assert_eq!(ler(&t, "prefabs/torre.ron"), TORRE);
    assert_eq!(ler(&t, "cenas/outra.ron"), outra);
    refazer(&mut t);
    assert!(ler(&t, "cenas/outra.ron").contains("(7, 7, 7)"));
    assert_eq!(
        torre(&mut t, "Torre")["tipo"]["Caixa"]["cor"],
        json!([7, 7, 7])
    );
}

#[test]
fn a_interface_nova_se_cria_liga_e_muda_por_aqui() {
    let mut t = editando();
    let canvas = t.dados("criar_objeto", json!({ "tipo": "Canvas" }))["id"].clone();
    let grupo = t.dados("criar_objeto", json!({ "tipo": "Grupo", "pai": canvas }))["id"].clone();
    // O nome vale com e sem acento.
    for tipo in ["Botao", "botão", "Barra", "Caixa de marcar", "Lista"] {
        t.dados("criar_objeto", json!({ "tipo": tipo, "pai": grupo }));
    }
    let botao = t.dados(
        "criar_objeto",
        json!({ "tipo": { "Botao": { "texto": "Jogar", "tamanho": [240.0, 52.0] } },
                "nome": "Jogar", "pai": grupo }),
    )["id"]
        .clone();
    t.dados(
        "mudar_objeto",
        json!({ "id": botao,
                "tipo": { "Botao": { "texto": "Começar", "tamanho": [200.0, 40.0] } },
                "logica": { "na_pausa": true, "eventos": [
                    { "evento": "ao_clicar", "acao": "Pausar" },
                    { "evento": "ao_clicar", "acao": { "SalvarJogo": 2 } } ] } }),
    );
    let lido = objeto(&mut t, botao.as_u64().unwrap());
    assert_eq!(lido["tipo"]["Botao"]["texto"], "Começar");
    assert_eq!(lido["logica"]["eventos"][1]["acao"]["SalvarJogo"], 2);
    for (args, motivo) in [
        (
            json!({ "tipo": { "Texto": { "texto": "x", "tamanho": 10.0, "cor": [0, 0, 0] } } }),
            "espécie",
        ),
        (
            json!({ "tipo": { "Botao": { "texto": "x", "tamanho": [0.0, 1.0] } } }),
            "maiores que zero",
        ),
    ] {
        let mut args = args;
        args["id"] = botao.clone();
        let erro = t.recusa("mudar_objeto", args);
        assert!(erro.contains(motivo), "{erro}");
    }
}

#[test]
fn configurar_o_projeto_troca_so_o_pedido_e_se_desfaz() {
    let mut t = editando();
    gravar(
        &t,
        "cenas/menu.ron",
        "(objetos: [(nome: \"C\", tipo: Camera)])",
    );
    gravar(&t, "projeto.ron", "(nome: \"Antes\", gravidade: 3.0)\n");
    t.dados(
        "configurar_projeto",
        json!({ "cena_inicial": "cenas/menu.ron",
                "carregamento": { "texto": "Espere", "cor": [1, 2, 3] } }),
    );
    let config = t.mundo.resource::<ConfigDoProjeto>().clone();
    assert_eq!((config.nome.as_str(), config.gravidade), ("Antes", 3.0));
    assert_eq!(config.cena_inicial, "cenas/menu.ron");
    assert_eq!(config.carregamento.texto, "Espere");
    for args in [
        json!({ "cena_inicial": "cenas/nada.ron" }),
        json!({ "largura": 2 }),
        json!({ "inventada": 1 }),
        json!({ "versao_do_editor": "9" }),
    ] {
        t.recusa("configurar_projeto", args);
    }
    desfazer(&mut t);
    assert_eq!(
        ler(&t, "projeto.ron"),
        "(nome: \"Antes\", gravidade: 3.0)\n"
    );
}

#[test]
fn o_audio_e_o_mixer_se_ajustam_e_o_que_nao_toca_e_recusado() {
    let mut t = editando();
    gravar(&t, "audios/passo.ogg", "x");
    t.dados(
        "mudar_objeto",
        json!({ "id": 0, "audio": { "arquivo": "audios/passo.ogg", "grupo": "Musica",
                "tom": 1.5, "entrada": 2.0, "espacial": true, "distancia_maxima": 30.0 } }),
    );
    let lido = objeto(&mut t, 0);
    assert_eq!(lido["audio"]["grupo"], "Musica");
    assert_eq!(lido["audio"]["espacial"], true);
    assert_eq!(lido["audio"]["distancia_maxima"], 30.0);
    for audio in [
        json!({ "tom": 0.0 }),
        json!({ "volume": 9.0 }),
        json!({ "entrada": -1.0 }),
        json!({ "distancia_minima": 5.0, "distancia_maxima": 2.0 }),
        json!({ "grupo": "Sinos" }),
    ] {
        t.recusa("mudar_objeto", json!({ "id": 0, "audio": audio }));
    }
    t.dados(
        "mudar_objeto",
        json!({ "id": 0, "logica": { "eventos": [{ "evento": "ao_iniciar",
                "acao": { "VolumeDoGrupo": { "grupo": "Voz", "volume": 0.5,
                          "segundos": 1.0 } } }] } }),
    );
    t.dados("configurar_projeto", json!({ "mixer": { "musica": 0.4 } }));
    assert_eq!(t.mundo.resource::<ConfigDoProjeto>().mixer.musica, 0.4);
    t.recusa("configurar_projeto", json!({ "mixer": { "voz": 2.0 } }));
}

#[test]
fn a_ia_muda_o_visual_e_escreve_shaders() {
    let mut t = editando();
    let antes = cena_atual(&mut t);
    let ids = t.dados("listar_objetos", json!({}));
    let camera = ids["objetos"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["tipo"] == "Camera")
        .unwrap()["id"]
        .clone();
    let visual = json!({
        "ceu": { "fundo": { "Cor": [1, 2, 3] } },
        "neblina": { "queda": { "Densidade": 0.1 } },
        "pos": { "tom": "Aces", "vinheta": 0.5 },
    });
    t.dados("mudar_objeto", json!({ "id": camera, "visual": visual }));
    let lido = objeto(&mut t, camera.as_u64().unwrap());
    assert_eq!(lido["visual"]["pos"]["tom"], "Aces");
    for ruim in [
        json!({ "sombra": {} }),
        json!({ "pos": { "saturacao": 99 } }),
        json!({ "ceu": { "fundo": { "Imagem": "imagens/nada.png" } } }),
        json!({ "nuvens": true }),
    ] {
        t.recusa("mudar_objeto", json!({ "id": camera, "visual": ruim }));
    }
    desfazer(&mut t);
    assert_eq!(cena_atual(&mut t), antes);

    let escrever =
        |caminho: &str, conteudo: &str| json!({ "caminho": caminho, "conteudo": conteudo });
    let bom = crate::projeto::SHADER_NOVO;
    let saida = t.dados("escrever_arquivo", escrever("shaders/a.wgsl", bom));
    assert!(saida["erro_de_sintaxe"].is_null(), "{saida}");
    let saida = t.dados("escrever_arquivo", escrever("shaders/b.wgsl", "fn x() {}"));
    assert!(saida["erro_de_sintaxe"]["mensagem"].is_string(), "{saida}");
    let material = "(cor: (1, 1, 1), metalico: 0.0, rugosidade: 0.5, shader: \"shaders/c.wgsl\")";
    let saida = t.dados("escrever_arquivo", escrever("materiais/c.ron", material));
    assert!(saida["avisos"][0].is_string(), "{saida}");
}

#[test]
fn o_terreno_e_a_vegetacao_se_editam_e_se_desfazem() {
    let mut t = editando();
    let terreno = t.dados("criar_objeto", json!({ "tipo": "Terreno" }))["id"].clone();
    let dados = t.dados(
        "editar_terreno",
        json!({
            "id": terreno,
            "camadas": [{ "cor": [80, 120, 60] }, { "cor": [120, 90, 60] }],
            "pinceladas": [
                { "modo": "elevar", "x": 5.0, "z": 5.0, "raio": 6.0, "forca": 3.0 },
                { "modo": "pintar", "x": 5.0, "z": 5.0, "raio": 3.0, "camada": 1 },
            ],
            "medir": [[5.0, 5.0], [-20.0, -20.0]],
        }),
    );
    let arquivo = dados["arquivo"].as_str().unwrap().to_string();
    assert!((dados["medidas"][0]["altura"].as_f64().unwrap() - 3.0).abs() < 0.1);
    assert_eq!(dados["medidas"][1]["altura"], 0.0);
    assert!(ler(&t, &arquivo).contains("alturas"));
    t.recusa(
        "editar_terreno",
        json!({ "id": terreno, "pinceladas": [{ "modo": "pintar", "x": 0, "z": 0, "raio": 1, "camada": 7 }] }),
    );
    t.recusa("editar_terreno", json!({ "id": terreno, "resolucao": 100 }));

    let mato = t.dados("criar_objeto", json!({ "tipo": "Vegetacao" }))["id"].clone();
    let dados = t.dados(
        "editar_vegetacao",
        json!({ "id": mato, "plantar": [{ "x": 5.0, "z": 5.0, "raio": 3.0, "densidade": 1.0 }] }),
    );
    let plantio = dados["arquivo"].as_str().unwrap().to_string();
    let mudas = dados["mudas"].as_u64().unwrap();
    assert!(mudas > 10, "{mudas}");
    // As mudas pousam no terreno.
    assert!(ler(&t, &plantio).contains("mudas"));
    t.recusa("editar_vegetacao", json!({ "id": terreno }));
    let dados = t.dados(
        "editar_vegetacao",
        json!({ "id": mato, "arrancar": [{ "x": 5.0, "z": 5.0, "raio": 30.0 }] }),
    );
    assert_eq!(dados["mudas"], 0);
    let vazio = ler(&t, &plantio);
    desfazer(&mut t);
    assert_ne!(ler(&t, &plantio), vazio);
}

#[test]
fn jogos_2d_pelo_mcp_sprite_camera_mapa_e_desfazer() {
    let mut t = editando();
    // Liga o modo 2D no projeto.
    t.dados("configurar_projeto", json!({ "modo_2d": true }));
    assert!(ler(&t, "projeto.ron").contains("modo_2d: true"));

    // Câmera ortográfica na cena.
    let objetos = t.dados("listar_objetos", json!({}))["objetos"]
        .as_array()
        .unwrap()
        .clone();
    let cam_id = objetos.iter().find(|o| o["nome"] == "Camera").unwrap()["id"].clone();
    t.dados(
        "mudar_objeto",
        json!({ "id": cam_id, "visual": { "ortografica": 12.0 } }),
    );
    let cam = t.dados("ler_objeto", json!({ "id": cam_id }));
    assert_eq!(cam["visual"]["ortografica"], 12.0);
    t.recusa(
        "mudar_objeto",
        json!({ "id": cam_id, "visual": { "ortografica": 0.0 } }),
    );

    // Cria um Sprite com animação de folha.
    let heroi = t.dados(
        "criar_objeto",
        json!({ "nome": "Heroi", "tipo": "Sprite", "posicao": [0.0, 2.0, 0.0] }),
    )["id"]
        .clone();
    t.dados(
        "mudar_objeto",
        json!({
            "id": heroi,
            "tipo": { "Sprite": { "tamanho": [1.0, 1.5], "camada": 2, "ordem": 1, "folha": [4, 2], "pixelado": true } },
            "animacao": {
                "inicial": "correr",
                "quadros": { "correr": { "inicio": 0, "fim": 3, "fps": 10.0 } }
            }
        }),
    );
    let lido = t.dados("ler_objeto", json!({ "id": heroi }));
    assert_eq!(lido["tipo"]["Sprite"]["camada"], 2);
    assert_eq!(lido["animacao"]["quadros"]["correr"]["fim"], 3);

    // Cria e pinta um Mapa de blocos 2D via editar_mapa, depois desfaz.
    let mapa = t.dados("criar_objeto", json!({ "tipo": "Mapa de blocos" }))["id"].clone();
    let dados = t.dados(
        "editar_mapa",
        json!({
            "id": mapa,
            "largura": 12,
            "altura": 6,
            "retangulos": [{ "x": 0, "y": 0, "largura": 12, "altura": 1, "valor": 1 }],
            "blocos": [{ "x": 5, "y": 2, "valor": 2 }],
            "preencher": [{ "x": 0, "y": 5, "valor": 3 }],
        }),
    );
    let arquivo = dados["arquivo"].as_str().unwrap().to_string();
    assert_eq!(dados["largura"], 12);
    assert_eq!(dados["altura"], 6);
    assert_eq!(dados["preenchidos"], 12 * 6);
    assert!(ler(&t, &arquivo).contains("blocos"));

    t.recusa("editar_mapa", json!({ "id": heroi }));
    t.recusa(
        "editar_mapa",
        json!({ "id": mapa, "blocos": [{ "x": 99, "y": 0, "valor": 1 }] }),
    );

    let dados2 = t.dados("editar_mapa", json!({ "id": mapa, "limpar": true }));
    assert_eq!(dados2["preenchidos"], 0);
    let limpo = ler(&t, &arquivo);
    desfazer(&mut t);
    assert_ne!(ler(&t, &arquivo), limpo);
}

#[test]
fn prefab_dentro_de_prefab_pelo_mcp_propaga_e_recusa_ciclo() {
    let mut t = editando();
    gravar(&t, "prefabs/torre.ron", TORRE);
    let forte = t.dados(
        "criar_objeto",
        json!({ "nome": "Forte", "tipo": "Vazio", "posicao": [0, 0, 0] }),
    )["id"]
        .clone();
    t.dados(
        "criar_objeto",
        json!({ "prefab": "prefabs/torre.ron", "posicao": [2, 0, 0], "pai": forte }),
    );
    // Salvar Forte como prefab preserva a ligação aninhada com prefabs/torre.ron.
    let criado = t.dados("criar_prefab", json!({ "id": forte }));
    let arq_forte = criado["caminho"].as_str().unwrap().to_string();
    assert!(ler(&t, &arq_forte).contains("prefabs/torre.ron"));
    assert!(ler(&t, &arq_forte).contains("no_pai"));

    // Instancia uma segunda cópia de Forte.
    t.dados(
        "criar_objeto",
        json!({ "prefab": arq_forte, "posicao": [20, 0, 0] }),
    );

    // Alterar prefabs/torre.ron propaga para as cópias na cena E para prefabs/Forte.ron!
    let torre_mudada = TORRE.replace("cor: (9, 9, 9)", "cor: (12, 34, 56)");
    let r = t.dados(
        "editar_arquivo",
        json!({ "caminho": "prefabs/torre.ron", "antigo": TORRE, "novo": torre_mudada }),
    );
    assert!(
        r["cenas_alteradas"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == &arq_forte),
        "{r}"
    );
    assert!(ler(&t, &arq_forte).contains("(12, 34, 56)"));
    let torre2 = t.dados("ler_objeto", json!({ "nome": "Torre 2" }));
    assert_eq!(torre2["tipo"]["Caixa"]["cor"], json!([12, 34, 56]));

    // Desfazer volta prefabs/torre.ron, prefabs/Forte.ron e a cena!
    desfazer(&mut t);
    assert!(ler(&t, &arq_forte).contains("(9, 9, 9)"));

    // Recusa ciclo: torre.ron não pode conter Forte.ron (que já contém torre.ron).
    let forte_texto = ler(&t, &arq_forte);
    let ciclico = format!(
        "(objetos: [\
         (nome: \"Torre\", tipo: Caixa(tamanho: (1, 1, 1), cor: (9, 9, 9)), \
          prefab: Some((arquivo: \"prefabs/torre.ron\", parte: 0))), \
         (nome: \"Forte\", pai: Some(0), tipo: Vazio, \
          prefab: Some((arquivo: \"{arq_forte}\", parte: 0, no_pai: Some(1))))\
        ])"
    );
    assert!(forte_texto.contains("prefabs/torre.ron"));
    let erro = t.recusa(
        "editar_arquivo",
        json!({ "caminho": "prefabs/torre.ron", "antigo": TORRE, "novo": ciclico }),
    );
    assert!(erro.contains("ciclo"), "{erro}");
}

#[test]
fn idiomas_pelo_mcp_criam_traducoes_configuram_padrao_e_opcao_na_ui() {
    let mut t = editando();
    let pt = "(nome: \"Português\", textos: {\"menu.jogar\": \"Jogar\"})\n";
    let en = "(nome: \"English\", textos: {\"menu.jogar\": \"Play\"})\n";
    t.dados(
        "escrever_arquivo",
        json!({ "caminho": "idiomas/pt-BR.ron", "conteudo": pt }),
    );
    t.dados(
        "escrever_arquivo",
        json!({ "caminho": "idiomas/en.ron", "conteudo": en }),
    );
    t.recusa(
        "escrever_arquivo",
        json!({ "caminho": "idiomas/ruim.ron", "conteudo": "(invalido: 1)" }),
    );
    t.dados("configurar_projeto", json!({ "idioma_padrao": "pt-BR" }));
    assert!(ler(&t, "projeto.ron").contains("idioma_padrao: \"pt-BR\""));
    t.recusa("configurar_projeto", json!({ "idioma_padrao": "fr" }));

    let canvas = t.dados("criar_objeto", json!({ "tipo": "Canvas" }))["id"].clone();
    let lista = t.dados(
        "criar_objeto",
        json!({
            "nome": "SeletorDeIdioma",
            "pai": canvas,
            "tipo": { "Lista": { "opcoes": [], "opcao": "Idioma", "tamanho": [240.0, 44.0] } }
        }),
    )["id"]
        .clone();
    let lido = objeto(&mut t, lista.as_u64().unwrap());
    assert_eq!(lido["tipo"]["Lista"]["opcao"], "Idioma");

    desfazer(&mut t);
    desfazer(&mut t);
    desfazer(&mut t);
    assert!(!ler(&t, "projeto.ron").contains("idioma_padrao"));
}

#[test]
fn extensoes_do_editor_pelo_mcp_executam_e_entram_no_desfazer() {
    let mut t = editando();
    t.dados(
        "escrever_arquivo",
        json!({
            "caminho": "extensoes/grade.rhai",
            "conteudo": crate::editor::extensoes::EXEMPLO,
        }),
    );
    let est = t.dados("estado", json!({}));
    assert_eq!(est["extensoes"][0]["nome"], "Organizar seleção");

    let cubo = t.dados(
        "criar_objeto",
        json!({ "nome": "Bloco", "tipo": "Caixa", "posicao": [1.4, 2.6, -0.3] }),
    )["id"]
        .clone();
    let res = t.dados(
        "executar_extensao",
        json!({
            "arquivo": "extensoes/grade.rhai",
            "acao": "alinhar",
            "ids": [cubo],
        }),
    );
    assert_eq!(res["mudou"], true);
    let lido = objeto(&mut t, cubo.as_u64().unwrap());
    assert_eq!(lido["posicao"], json!([1.0, 3.0, 0.0]));

    desfazer(&mut t);
    let depois = objeto(&mut t, cubo.as_u64().unwrap());
    assert!((depois["posicao"][0].as_f64().unwrap() - 1.4).abs() < 1e-3);

    t.recusa(
        "executar_extensao",
        json!({ "arquivo": "scripts/outro.rhai", "acao": "alinhar" }),
    );
}

#[test]
fn exportar_jogo_pelo_mcp_fica_em_build_usa_modelo_padrao_e_reporta_em_estado() {
    let mut t = editando();

    // Recusa argumentos desconhecidos, caminho fora de build/ e plataforma desconhecida.
    t.recusa(
        "exportar_jogo",
        json!({ "plataforma": "windows", "modelo": "/tmp/x.exe" }),
    );
    t.recusa(
        "exportar_jogo",
        json!({ "plataforma": "windows", "pasta": "../fora" }),
    );
    t.recusa(
        "exportar_jogo",
        json!({ "plataforma": "windows", "pasta": "/tmp/absoluto" }),
    );
    t.recusa("exportar_jogo", json!({ "plataforma": "consoles" }));

    // Com cena alterada e não salva, recusa exportar.
    t.dados("criar_objeto", json!({ "tipo": "Caixa", "nome": "Nova" }));
    assert!(
        t.recusa("exportar_jogo", json!({ "plataforma": "windows" }))
            .contains("salve a cena")
    );
    t.dados("salvar_cena", json!({}));

    // Modelo da versão errada na pasta padrão reporta erro em `estado`.
    let raiz_modelos = t.pasta.0.join("modelos_teste");
    let pasta_modelo = raiz_modelos
        .join(crate::inicio::VERSAO)
        .join(crate::exportar::PACOTE_WINDOWS);
    fs::create_dir_all(&pasta_modelo).unwrap();
    fs::write(pasta_modelo.join("chronos_engine.exe"), b"MZ\x90\x00").unwrap();
    fs::write(
        pasta_modelo.join(crate::inicio::ARQUIVO_DO_EDITOR),
        "(versao: \"0.0.1\", executavel: \"chronos_engine.exe\")\n",
    )
    .unwrap();
    {
        let mut build = t.mundo.resource_mut::<crate::exportar::EstadoDoBuild>();
        build.modelos_raiz = Some(raiz_modelos.clone());
        build.forcar_cruzado = true;
    }

    let inicio_erro = t.dados(
        "exportar_jogo",
        json!({ "plataforma": "windows", "pasta": "win_erro" }),
    );
    assert_eq!(inicio_erro["estado"], "em_andamento");
    assert_eq!(inicio_erro["destino"], "build/win_erro");
    let mut fim_erro = Value::Null;
    for _ in 0..200 {
        let est = t.dados("estado", json!({}));
        if est["build"]["estado"] != "em_andamento" {
            fim_erro = est["build"].clone();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(fim_erro["estado"], "erro");
    assert!(fim_erro["erro"].as_str().unwrap().contains("0.0.1"));

    // Modelo válido da mesma versão gera o build dentro de build/win e reporta concluído.
    fs::write(
        pasta_modelo.join(crate::inicio::ARQUIVO_DO_EDITOR),
        format!(
            "(versao: \"{}\", executavel: \"chronos_engine.exe\")\n",
            crate::inicio::VERSAO
        ),
    )
    .unwrap();
    let iniciado = t.dados(
        "exportar_jogo",
        json!({ "plataforma": "windows", "pasta": "win" }),
    );
    assert_eq!(iniciado["estado"], "em_andamento");
    assert_eq!(iniciado["plataforma"], "windows");
    assert_eq!(iniciado["destino"], "build/win");

    let mut concluido = Value::Null;
    for _ in 0..200 {
        let est = t.dados("estado", json!({}));
        if est["build"]["estado"] != "em_andamento" {
            concluido = est["build"].clone();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(concluido["estado"], "concluido");
    assert_eq!(concluido["executavel"], "build/win/Teste.exe");
    assert!(t.pasta.0.join("build/win/chronos_jogo").is_file());
    assert!(t.pasta.0.join("build/win/Teste.exe").is_file());
    assert!(
        t.pasta
            .0
            .join("build/win/assets/cenas/principal.ron")
            .is_file()
    );

    // Também exporta para Web usando o modelo padrão em build/web.
    let pasta_web = raiz_modelos
        .join(crate::inicio::VERSAO)
        .join(crate::exportar::PACOTE_WEB);
    fs::create_dir_all(&pasta_web).unwrap();
    fs::write(
        pasta_web.join("chronos_jogo.js"),
        "export default async () => {};",
    )
    .unwrap();
    fs::write(
        pasta_web.join("chronos_jogo_bg.wasm"),
        b"\0asm\x01\x00\x00\x00",
    )
    .unwrap();
    fs::write(
        pasta_web.join(crate::inicio::ARQUIVO_DO_EDITOR),
        format!(
            "(versao: \"{}\", executavel: \"chronos_jogo.js\")\n",
            crate::inicio::VERSAO
        ),
    )
    .unwrap();
    let ini_web = t.dados(
        "exportar_jogo",
        json!({ "plataforma": "web", "pasta": "web" }),
    );
    assert_eq!(ini_web["estado"], "em_andamento");
    assert_eq!(ini_web["plataforma"], "web");
    assert_eq!(ini_web["destino"], "build/web");

    let mut fim_web = Value::Null;
    for _ in 0..200 {
        let est = t.dados("estado", json!({}));
        if est["build"]["estado"] != "em_andamento" {
            fim_web = est["build"].clone();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(fim_web["estado"], "concluido");
    assert_eq!(fim_web["executavel"], "build/web/index.html");
    assert!(t.pasta.0.join("build/web/index.html").is_file());
    assert!(t.pasta.0.join("build/web/assets.pak").is_file());
    assert!(t.pasta.0.join("build/web/chronos_jogo_bg.wasm").is_file());

    // Plataforma Android: modelo com versão errada na pasta padrão reporta erro em `estado`.
    let pasta_android = raiz_modelos
        .join(crate::inicio::VERSAO)
        .join(crate::exportar::PACOTE_ANDROID);
    fs::create_dir_all(&pasta_android).unwrap();
    let mut elf_arm64 = [0u8; 20];
    elf_arm64[0..4].copy_from_slice(b"\x7fELF");
    elf_arm64[4] = 2;
    elf_arm64[18..20].copy_from_slice(&183u16.to_le_bytes());
    fs::write(pasta_android.join("libchronos_engine.so"), elf_arm64).unwrap();
    fs::write(
        pasta_android.join(crate::inicio::ARQUIVO_DO_EDITOR),
        "(versao: \"0.0.1\", executavel: \"libchronos_engine.so\")\n",
    )
    .unwrap();
    let ini_android = t.dados(
        "exportar_jogo",
        json!({ "plataforma": "android", "pasta": "apk" }),
    );
    assert_eq!(ini_android["estado"], "em_andamento");
    assert_eq!(ini_android["plataforma"], "android");
    assert_eq!(ini_android["destino"], "build/apk");
    let mut fim_android = Value::Null;
    for _ in 0..200 {
        let est = t.dados("estado", json!({}));
        if est["build"]["estado"] != "em_andamento" {
            fim_android = est["build"].clone();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(fim_android["estado"], "erro");
    assert!(fim_android["erro"].as_str().unwrap().contains("0.0.1"));

    // Configurar ícone e orientação Android pelo MCP.
    gravar(&t, "imagens/icone.png", "png");
    t.dados(
        "configurar_projeto",
        json!({ "icone": "imagens/icone.png", "orientacao_android": "Vertical" }),
    );
    let proj = ler(&t, "projeto.ron");
    assert!(proj.contains("imagens/icone.png"));
    assert!(proj.contains("Vertical"));
    t.recusa(
        "configurar_projeto",
        json!({ "icone": "imagens/nao_existe.png" }),
    );
}

#[test]
fn mcp_aceita_material_em_modelo_e_configura_limite_de_operacoes() {
    let mut t = editando();
    gravar(&t, "modelos/heroi.glb", "glTF");
    gravar(
        &t,
        "materiais/ouro.ron",
        "(cor: (255, 200, 0), metalico: 1.0, rugosidade: 0.2)\n",
    );
    let criado = t.dados(
        "criar_objeto",
        json!({
            "nome": "Heroi",
            "tipo": { "Modelo": { "arquivo": "modelos/heroi.glb" } },
            "material": "materiais/ouro.ron"
        }),
    );
    let id = criado["id"].as_u64().unwrap();
    let lido = t.dados("ler_objeto", json!({ "id": id }));
    assert_eq!(lido["material"], "materiais/ouro.ron");

    t.dados("mudar_objeto", json!({ "id": id, "material": null }));
    let sem_mat = t.dados("ler_objeto", json!({ "id": id }));
    assert!(sem_mat["material"].is_null());

    // Limite de operações: aceita dentro da faixa e recusa 0 (não pode desligar).
    t.dados(
        "configurar_projeto",
        json!({ "limite_de_operacoes": 250_000 }),
    );
    assert!(ler(&t, "projeto.ron").contains("250000"));
    t.recusa("configurar_projeto", json!({ "limite_de_operacoes": 0 }));
    t.recusa(
        "configurar_projeto",
        json!({ "limite_de_operacoes": 9_999_999 }),
    );
}

#[test]
fn a_fonte_se_escolhe_le_confere_e_desfaz_por_aqui() {
    let mut t = editando();
    std::fs::create_dir_all(t.pasta.assets().join("fontes")).unwrap();
    std::fs::write(
        t.pasta.assets().join("fontes/a.ttf"),
        crate::fontes::BYTES_EMBUTIDA,
    )
    .unwrap();
    gravar(&t, "fontes/ruim.ttf", "isto nao e fonte");
    let canvas = t.dados("criar_objeto", json!({ "tipo": "Canvas" }))["id"].clone();
    let texto = |fonte: &str| {
        json!({ "Texto": { "texto": "Ação", "tamanho": 20.0, "cor": [0, 0, 0],
                           "tipografia": fonte } })
    };
    for ruim in ["fontes/falta.ttf", "fontes/ruim.ttf", "../a.ttf"] {
        let erro = t.recusa(
            "criar_objeto",
            json!({ "tipo": texto(ruim), "pai": canvas.clone() }),
        );
        assert!(erro.contains("fonte"), "{erro}");
    }
    let id = t.dados(
        "criar_objeto",
        json!({ "tipo": texto("fontes/a.ttf"), "pai": canvas }),
    )["id"]
        .clone();
    let numero = id.as_u64().unwrap();
    assert_eq!(
        objeto(&mut t, numero)["tipo"]["Texto"]["tipografia"],
        "fontes/a.ttf"
    );

    t.dados(
        "mudar_objeto",
        json!({ "id": id, "tipo": texto("embutida") }),
    );
    assert_eq!(
        objeto(&mut t, numero)["tipo"]["Texto"]["tipografia"],
        "embutida"
    );
    desfazer(&mut t);
    assert_eq!(
        objeto(&mut t, numero)["tipo"]["Texto"]["tipografia"],
        "fontes/a.ttf"
    );
    refazer(&mut t);
    assert_eq!(
        objeto(&mut t, numero)["tipo"]["Texto"]["tipografia"],
        "embutida"
    );

    t.recusa(
        "configurar_projeto",
        json!({ "tipografia_padrao": "fontes/ruim.ttf" }),
    );
    t.dados(
        "configurar_projeto",
        json!({ "tipografia_padrao": "fontes/a.ttf" }),
    );
    assert!(ler(&t, "projeto.ron").contains("tipografia_padrao: \"fontes/a.ttf\""));
    desfazer(&mut t);
    assert!(!ler(&t, "projeto.ron").contains("tipografia_padrao"));
}
