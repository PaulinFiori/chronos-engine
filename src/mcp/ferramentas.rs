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

/// As que alteram, e se excluem ou substituem algo.
const QUE_ALTERAM: [(&str, bool); 20] = [
    ("editar_terreno", true),
    ("editar_vegetacao", true),
    ("editar_mapa", true),
    ("calcular_luz", true),
    ("executar_extensao", true),
    ("exportar_jogo", true),
    ("configurar_projeto", true),
    ("criar_objeto", false),
    ("mudar_objeto", true),
    ("excluir_objetos", true),
    ("criar_prefab", false),
    ("escrever_arquivo", true),
    ("editar_arquivo", true),
    ("excluir_arquivo", true),
    ("abrir_cena", false),
    ("salvar_cena", true),
    ("jogar", false),
    ("pausar", false),
    ("avancar", false),
    // Descarta o que aconteceu no Play.
    ("parar", true),
];

/// Controlam o Play em vez de alterar o projeto.
const DO_PLAY: [&str; 4] = ["jogar", "pausar", "avancar", "parar"];

pub fn lista() -> Vec<Value> {
    let ferramenta = |nome: &str, descricao: &str, propriedades: Value| {
        let anotacoes = match QUE_ALTERAM.iter().find(|f| f.0 == nome) {
            Some((_, destroi)) => json!({ "destructiveHint": destroi, "openWorldHint": false }),
            None => json!({ "readOnlyHint": true, "openWorldHint": false }),
        };
        json!({
            "name": nome,
            "description": descricao,
            "inputSchema": {
                "type": "object",
                "properties": propriedades,
                "additionalProperties": false,
            },
            "annotations": anotacoes,
        })
    };
    let inteiro =
        |descricao: &str| json!({ "type": "integer", "minimum": 0, "description": descricao });
    let texto = |descricao: &str| json!({ "type": "string", "description": descricao });
    let booleano = |descricao: &str| json!({ "type": "boolean", "description": descricao });
    let vetor = |descricao: &str| {
        json!({ "type": "array", "items": { "type": "number" }, "minItems": 3,
                "maxItems": 3, "description": descricao })
    };
    let posicao = || vetor("[x, y, z] no mundo, também nos filhos");
    let rotacao = || vetor("[x, y, z] em graus, ordem XYZ, como no campo rotacao de ler_objeto");
    let escala = || vetor("[x, y, z]");
    let ou_nulo = |tipo: &str, descricao: &str| json!({ "type": [tipo, "null"], "description": format!("{descricao} null remove.") });
    vec![
        ferramenta(
            "estado",
            "Projeto, cena aberta (e se está salva), modo (editando, jogando ou pausado), \
             escala do tempo, valores globais dos scripts e scripts não salvos.",
            json!({}),
        ),
        ferramenta(
            "estado_da_rede",
            "Sessão de multiplayer do Play: modo, sala, código, jogadores e ping, estado \
             compartilhado, chaves privadas de cada jogador (sem os valores) e tráfego.",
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
            "Texto de um arquivo do projeto, com a versao dele. Um script com mudanças não salvas vem como está \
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
        ferramenta(
            "criar_objeto",
            "Cria um objeto na cena aberta. Passe um só: tipo, modelo ou prefab. Formas \
             nascem com colisor.",
            json!({
                "tipo": {
                    "description": "Caixa, Capsula, Plano, Esfera, Sol, Luz pontual, Holofote, \
                                    Vazio, Canvas, Imagem, Texto, Botao, Barra, Caixa de marcar, Lista ou Grupo; \
                                    ou o tipo completo, como no tipo de ler_objeto: \
                                    {\"Caixa\": {\"tamanho\": [1,2,1], \"cor\": [200,40,40]}} ou \
                                    {\"Botao\": {\"texto\": \"Jogar\", \"tamanho\": [240,52]}}. A interface vai num \
                                    Canvas (pai); sem ele, um é criado.",
                },
                "modelo": texto("modelo .glb ou .gltf, por exemplo modelos/casa.glb"),
                "prefab": texto("cria uma cópia, por exemplo prefabs/bala.ron"),
                "nome": texto("se já houver, ganha um número"),
                "pai": inteiro("id do objeto em que fica dentro"),
                "posicao": posicao(),
                "rotacao": rotacao(),
                "escala": escala(),
            }),
        ),
        ferramenta(
            "mudar_objeto",
            "Muda um objeto. Só o que for passado muda; cada componente é substituído inteiro, \
             no formato que ler_objeto devolve. Mover o pai leva os filhos.",
            json!({
                "id": inteiro("id de listar_objetos"),
                "nome": texto("novo nome"),
                "pai": ou_nulo("integer", "id do novo pai."),
                "posicao": posicao(),
                "rotacao": rotacao(),
                "escala": escala(),
                "material": ou_nulo("string", "arquivo de material."),
                "scripts": ou_nulo("array", "lista de scripts, em ordem."),
                "fisica": ou_nulo("object", "corpo, colisores, personagem, juntas e forca."),
                "audio": ou_nulo("object", "arquivo, volume (0 a 2), repetir, ao_iniciar, grupo (\"Efeitos\", \"Musica\" ou \"Voz\"), tom (0.1 a 4), entrada e saida (segundos), espacial (som 3D), distancia_minima, distancia_maxima e queda (\"Natural\" ou \"Linear\")."),
                "logica": ou_nulo("object", "variaveis, grupos, jogador, oculto (começa escondido), na_pausa, salva {posicao, variaveis, visivel} e eventos [{evento, alvo, acao ou funcao, atraso}]. Eventos da interface: ao_clicar e ao_mudar. acao: \"Pausar\", \"Continuar\", \"AlternarPausa\", \"Sair\", {\"SalvarJogo\": 1}, {\"CarregarJogo\": 1}, {\"ApagarSalvamento\": 1}, \"Mostrar\", \"Esconder\", {\"Ativar\": true}, \"RestaurarOpcoes\", {\"TrocarCena\": \"cenas/x.ron\"} e as demais. De som: \"TocarSom\", \"PararSom\", {\"EntrarSom\": 2.0}, {\"SairSom\": 2.0}, {\"VolumeDoSom\": {\"volume\": 0.3, \"segundos\": 1.0}}, {\"TomDoSom\": {\"tom\": 1.5, \"segundos\": 0.5}}, {\"VolumeDoGrupo\": {\"grupo\": \"Musica\", \"volume\": 0.3, \"segundos\": 1.0}}."),
                "tipo": { "type": "object", "description": "o tipo inteiro, da mesma espécie, como no ler_objeto: muda texto, tamanho, cor, âncora, aparência, opcao (\"Volume\", \"TelaCheia\", \"Sincronizacao\", \"Resolucao\", {\"Tecla\": \"pular\"}, {\"Salvamento\": 1}, {\"VolumeDoGrupo\": \"Musica\"}) e o arranjo do Grupo." },
                "animacao": ou_nulo("object", "de um Modelo: inicial, transicao, tempo_real e clipes (nome: repetir, velocidade, eventos [nome, quadro, ate])."),
                "particulas": ou_nulo("object", "emitindo, por_segundo, rajada, ao_iniciar, maximo, destruir_ao_acabar, vida, velocidade, direcao, abertura, raio, centro, gravidade, arrasto, forma (Ponto ou Traco(comprimento)), tamanho, cor, cor_final, brilho, aditivo, no_mundo, tempo_real."),
                "visual": ou_nulo("object", "aparência. Na Camera: ortografica (altura da vista 2D, ou null para perspectiva), ceu {fundo: {\"Cor\": [r,g,b]}, {\"Degrade\": {alto, horizonte, chao}} ou {\"Imagem\": \"imagens/ceu.hdr\"}, brilho, giro, luz (quanto o céu ilumina)}, ambiente {cor, intensidade}, neblina {cor, queda: {\"Linear\": {inicio, fim}} ou {\"Densidade\": 0.03}, cor_do_sol}, pos {tom: \"Padrao\", \"Nenhum\", \"Reinhard\", \"Aces\", \"AgX\", \"Filmico\" ou \"Neutro\"; exposicao, saturacao, contraste, temperatura, matiz, vinheta, aberracao, desfoque {distancia, abertura}, suavizacao: \"Msaa4\", \"Msaa2\", \"Fxaa\" ou \"Nenhuma\"; oclusao} e qualidade {resolucao, suave}. Em Sol, Luz pontual e Holofote: sombra {ligada, distancia, vies}."),
            }),
        ),
        ferramenta(
            "excluir_objetos",
            "Exclui objetos da cena, com o que está dentro deles. A câmera não sai.",
            json!({ "ids": { "type": "array", "items": { "type": "integer" } } }),
        ),
        ferramenta(
            "criar_prefab",
            "Guarda um objeto, com o que está dentro, num prefab novo em prefabs/.",
            json!({ "id": inteiro("id de listar_objetos") }),
        ),
        ferramenta(
            "escrever_arquivo",
            "Cria ou substitui um .ron, .rhai ou .wgsl. .ron inválido é recusado; script ou shader \
             com erro é gravado e a resposta traz o erro. Material (materiais/x.ron): cor, \
             metalico, rugosidade e, opcionais, textura, normal, textura_de_metal, oclusao, \
             cor_emissiva, brilho, textura_emissiva, repeticao, deslocamento, opacidade, \
             recorte, dupla_face, sem_luz, shader, parametros. Shader (shaders/x.wgsl): \
             fn superficie(e: Entrada, s: Superficie) -> Superficie. Mudar um prefab atualiza as cópias dele. A cena \
             aberta não se escreve por aqui.",
            json!({
                "caminho": texto("relativo a assets/"),
                "conteudo": texto("o arquivo inteiro"),
                "versao": texto("obrigatória para substituir: a que ler_arquivo devolveu"),
            }),
        ),
        ferramenta(
            "editar_arquivo",
            "Troca um trecho, que aparece uma só vez, num .ron, .rhai ou .wgsl.",
            json!({
                "caminho": texto("relativo a assets/"),
                "antigo": texto("o trecho como está"),
                "novo": texto("o que entra no lugar"),
            }),
        ),
        ferramenta(
            "excluir_arquivo",
            "Manda um .ron ou .rhai para a pasta .lixeira do projeto.",
            json!({ "caminho": texto("relativo a assets/") }),
        ),
        ferramenta(
            "abrir_cena",
            "Abre outra cena no editor. Recusa se a atual tiver mudanças não salvas.",
            json!({ "caminho": texto("por exemplo cenas/fase2.ron") }),
        ),
        ferramenta(
            "salvar_cena",
            "O mesmo que o Ctrl+S: salva a cena aberta e os scripts abertos no editor.",
            json!({}),
        ),
        ferramenta(
            "configurar_projeto",
            "Muda as configurações do projeto (projeto.ron). Passe só o que muda; cada chave é \
             substituída inteira. Um passo do desfazer.",
            json!({
                "nome": texto("nome do jogo"),
                "icone": texto("caminho da imagem de ícone relativa a assets/ (ex.: imagens/icone.png); vazio usa o padrão"),
                "orientacao_android": texto("orientação da tela no Android: \"Horizontal\" (padrão), \"Vertical\" ou \"Livre\""),
                "modo_2d": booleano("projeto 2D (câmera ortográfica, vista e física no plano XY)"),
                "idioma_padrao": texto("código do idioma padrão em idiomas/<codigo>.ron (ex.: pt-BR)"),
                "cena_inicial": texto("por exemplo cenas/menu.ron"),
                "gravidade": { "type": "number" },
                "largura": inteiro("janela do build"),
                "altura": inteiro("janela do build"),
                "tela_cheia": booleano("o padrão do jogo"),
                "acoes": { "type": "array", "description": "o mapa de entrada inteiro: [{nome, entradas: [\"w\", \"controle_a\"]}]" },
                "zona_morta": { "type": "number" },
                "brilho_ao_redor": { "type": "number" },
                "mixer": { "type": "object", "description": "volume de cada grupo de som, de 0 a 1: {musica, efeitos, voz}" },
                "scripts_globais": { "type": "array", "items": { "type": "string" } },
                "eventos": { "type": "array", "items": { "type": "string" } },
                "carregamento": { "type": "object", "description": "tela entre cenas: {ligada, cor: [r,g,b], imagem, texto, minimo}" },
                "navegacao": { "type": "object", "description": "medidas da área navegável" },
                "colisores_de_modelos": { "type": "object" },
            }),
        ),
        ferramenta(
            "editar_terreno",
            "Esculpe e pinta um objeto Terreno (crie antes com criar_objeto). Sem mudanças, só \
             informa e mede. x e z são do mundo. Um passo do desfazer.",
            json!({
                "id": inteiro("o objeto Terreno"),
                "tamanho": { "type": "number", "description": "lado em metros" },
                "resolucao": inteiro("vértices por lado: 65, 129, 257 ou 513"),
                "camadas": { "type": "array", "description": "a lista inteira, até 4: [{textura, cor: [r,g,b], metros}]" },
                "gerar": { "type": "object", "description": "troca o relevo por morros: {semente, altura, largura}" },
                "pinceladas": { "type": "array", "description": "em ordem: [{modo: elevar|baixar|suavizar|nivelar|pintar, x, z, raio, forca (metros em elevar e baixar; 0 a 1 nos outros), altura (nivelar), camada (pintar, de 0)}]" },
                "medir": { "type": "array", "description": "pontos [[x,z]] cuja altura responder" },
            }),
        ),
        ferramenta(
            "editar_vegetacao",
            "Planta e arranca mudas num objeto Vegetação, sobre o terreno. Um passo do desfazer. \
             Para espalhar prefabs como objetos, use criar_objeto.",
            json!({
                "id": inteiro("o objeto Vegetação"),
                "especies": { "type": "array", "description": "a lista inteira: [{nome, modelo, forma: Placas|Cone|Caixa|Esfera|Cilindro, tamanho: [l,a], cor: [r,g,b], material, escala: [de,ate], colisor, distancia, sombra}]" },
                "limpar": booleano("arranca tudo antes"),
                "arrancar": { "type": "array", "description": "[{x, z, raio}]" },
                "plantar": { "type": "array", "description": "[{x, z, raio, densidade (mudas por m²), especies: [índices], semente}]" },
            }),
        ),
        ferramenta(
            "editar_mapa",
            "Edita e pinta um objeto Mapa de blocos 2D (tilemap). Sem mudanças, só informa. \
             Um passo do desfazer.",
            json!({
                "id": inteiro("o objeto Mapa de blocos"),
                "largura": inteiro("colunas, 1 a 512"),
                "altura": inteiro("linhas, 1 a 512"),
                "tamanho": { "type": "number", "description": "lado de cada bloco no mundo" },
                "imagem": texto("folha de imagens em assets/, vazio usa cores"),
                "folha": { "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2, "description": "[colunas, linhas] da folha" },
                "pixelado": booleano("filtro sem borrado para pixel art"),
                "cores": { "type": "array", "description": "paleta [[r,g,b], ...] para blocos sem textura" },
                "solidos": { "type": "array", "items": { "type": "integer" }, "description": "valores de bloco sólidos (vazio = todos)" },
                "limpar": booleano("apaga todos os blocos antes"),
                "retangulos": { "type": "array", "description": "[{x, y, largura, altura, valor}] (0 apaga)" },
                "blocos": { "type": "array", "description": "[{x, y, valor}] (0 apaga)" },
                "preencher": { "type": "array", "description": "balde de tinta: [{x, y, valor}]" },
            }),
        ),
        ferramenta(
            "calcular_luz",
            "Calcula a luz indireta dos objetos parados da cena aberta (ou apaga). Roda em \
             segundo plano; acompanhe em `estado`, no campo luz. Não entra no desfazer.",
            json!({
                "apagar": booleano("apaga o cálculo em vez de fazer"),
                "pontos_por_metro": { "type": "number" },
                "amostras": inteiro("raios por ponto"),
                "rebotes": inteiro("de 0 a 6"),
            }),
        ),
        ferramenta(
            "executar_extensao",
            "Executa uma ação de uma extensão do editor em assets/extensoes/*.rhai sobre a cena \
             aberta. Um passo do desfazer.",
            json!({
                "arquivo": texto("caminho relativo a assets/, ex.: extensoes/ferramenta.rhai"),
                "acao": texto("id da ação declarada em extensao()"),
                "ids": { "type": "array", "items": { "type": "integer" }, "description": "ids dos objetos passados em cena.selecionados (opcional)" },
            }),
        ),
        ferramenta(
            "exportar_jogo",
            "Gera o build do jogo em segundo plano, sempre dentro de build/ do projeto, usando \
             o modelo padrão da versão (ou compilando pelo código-fonte). Acompanhe o andamento e \
             erros em `estado`, no campo build. Não entra no desfazer.",
            json!({
                "plataforma": texto("\"nativo\" (padrão), \"windows\", \"web\" ou \"android\""),
                "pasta": texto("nome simples da subpasta dentro de build/ (opcional)"),
                "servidor": booleano("servidor dedicado sem janela (só nativo ou windows)"),
            }),
        ),
        ferramenta(
            "jogar",
            "Dá Play na cena aberta. Responde com o modo, as mensagens novas do Console (erros \
             dos scripts inclusive) e o ponto_de_parada, se um pausou o jogo. Recusa com script \
             não salvo.",
            json!({ "pausado": booleano("começar pausado, sem simular nenhum quadro") }),
        ),
        ferramenta(
            "pausar",
            "Pausa ou continua o Play. Responde como jogar, com as mensagens desde o último \
             comando de Play.",
            json!({ "pausado": booleano("true pausa, false continua; sem ele, alterna") }),
        ),
        ferramenta(
            "avancar",
            "Com o jogo pausado, simula quadros de 1/60 s e responde quando terminarem, com \
             quadros_avancados. Um ponto de parada interrompe antes.",
            json!({ "quadros": { "type": "integer", "minimum": 1, "maximum": 120,
                                 "description": "o padrão é 1" } }),
        ),
        ferramenta(
            "parar",
            "Para o Play e devolve a cena como estava antes dele. Só responde com ela restaurada.",
            json!({}),
        ),
    ]
}

/// O resultado de um `tools/call`; `None` se a ferramenta não existe.
pub fn chamar(nome: &str, argumentos: &Value, contexto: &Contexto) -> Option<Value> {
    let resultado = match nome {
        "estado" => consultar(contexto, Consulta::Estado),
        "estado_da_rede" => consultar(contexto, Consulta::Rede),
        "listar_objetos" => consultar(contexto, Consulta::Objetos),
        "ler_objeto" => ler_objeto(argumentos, contexto),
        "listar_arquivos" => listar_arquivos(argumentos, contexto),
        "ler_arquivo" => ler_arquivo(argumentos, contexto),
        "ler_console" => inteiro(argumentos, "ultimas")
            .and_then(|n| consultar(contexto, Consulta::Console(n.unwrap_or(100)))),
        "erros_dos_scripts" => erros_dos_scripts(contexto),
        "capturar_vista" => return Some(capturar_vista(argumentos, contexto).unwrap_or_else(erro)),
        "api_dos_scripts" => Ok(texto(api_dos_scripts().to_string())),
        _ if DO_PLAY.contains(&nome) => consultar(
            contexto,
            Consulta::Play {
                ferramenta: nome.to_string(),
                argumentos: argumentos.clone(),
            },
        ),
        _ if QUE_ALTERAM.iter().any(|f| f.0 == nome) => consultar(
            contexto,
            Consulta::Alterar {
                ferramenta: nome.to_string(),
                argumentos: argumentos.clone(),
            },
        ),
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
    if !nao_salvo {
        // Para o escrever_arquivo saber o que está substituindo.
        info["versao"] = json!(arquivos::versao(completo.as_bytes()));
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
