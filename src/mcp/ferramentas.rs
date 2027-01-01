//! As ferramentas: o que cada uma recebe e devolve. As de arquivo rodam na
//! thread do servidor; as da cena pedem ao editor.

use std::{
    io::Cursor,
    path::{Path, PathBuf},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use super::{
    NaoSalvos, arquivos, formatos, importacao,
    mundo::{Consulta, Olhar, Retorno, Vista},
};
use crate::{
    editor::{janelas::api_dos_scripts, vista::Aba},
    fisica::GerarColisor,
    projeto::Item,
};

/// Linhas e caracteres de um `ler_arquivo`, para caber na resposta.
const LINHAS: usize = 800;
const CARACTERES: usize = 40_000;
/// Uma imagem lida: o maior arquivo e o maior lado mostrado.
const MAIOR_IMAGEM: u64 = 64 * 1024 * 1024;
const LADO_DA_IMAGEM: u32 = 1024;

pub struct Contexto<'a> {
    pub raiz: &'a Path,
    pub nao_salvos: &'a NaoSalvos,
    pub mundo: &'a dyn Fn(Consulta) -> Result<Retorno, String>,
}

/// As que alteram, e se excluem ou substituem algo.
const QUE_ALTERAM: [(&str, bool); 22] = [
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
    ("importar_arquivo", false),
    ("excluir_arquivo", true),
    ("abrir_cena", false),
    ("salvar_cena", true),
    ("desfazer", true),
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
    // Os componentes são os mesmos ao criar e ao mudar.
    let com_componentes = |mut propriedades: Value| {
        let componentes = json!({
            "material": ou_nulo("string", "arquivo de material, em formas e modelos (sobrescreve os materiais do glTF)."),
            "scripts": ou_nulo("array", "lista de scripts, em ordem."),
            "fisica": ou_nulo("object", "corpo, colisores, personagem, juntas e forca. Um jogador: {\"personagem\": {}}. Um gatilho: {\"colisores\": [{\"forma\": {\"Caixa\": {\"tamanho\": [1,1,1]}}, \"gatilho\": true}]}."),
            "gerar_colisores": { "type": "string", "enum": formatos::nomes::<GerarColisor>(), "description": "num Modelo: tira os colisores da malha. Caixa em volta de tudo, CaixaPorParte, Malha exata (cenário), Convexo ou Partes convexas (corpo dinâmico). Os gatilhos ficam." },
            "audio": ou_nulo("object", "arquivo, volume, repetir, ao_iniciar, grupo, tom, entrada, saida e o som 3D (espacial e distâncias)."),
            "logica": ou_nulo("object", "variaveis {nome: {\"Numero\": 2.0}}, grupos, jogador, oculto, na_pausa, mouse (Padrao, Bloqueia ou Passa, na interface), salva e eventos [{evento, alvo, acao ou funcao, atraso}], como {\"evento\": \"ao_clicar\", \"acao\": {\"TrocarCena\": \"cenas/fase1.ron\"}}. Todas as ações: formato acoes."),
            "animacao": ou_nulo("object", "inicial, transicao, clipes e eventos por quadro; proprias (quadros-chave); quadros (folha de um Sprite); misturas, transicoes e camadas do Animador; movimento_da_raiz."),
            "particulas": ou_nulo("object", "emissão, movimento, aparência, textura, curvas, rastro, colisao e outros emissores."),
            "visual": ou_nulo("object", "na Camera: ortografica, ceu, ambiente, neblina (com altura/volumetrica), pos, bloom, efeitos_pos, resolucao_interna e qualidade; em luzes: sombra; em Modelo 3D: amostragem, materiais_do_modelo; em objetos: parametros_material, projetar_sombras, receber_sombras, bloom_explicito, rastro e volume_de_neblina."),
            "navegacao": ou_nulo("object", "agente (anda até o destino ou patrulha), obstaculo, salto e area."),
            "no_osso": ou_nulo("object", "preso a um osso do Modelo que é o pai: osso, posicao, giro."),
            "rede": ou_nulo("object", "multiplayer: dono, posicao, animacao, prever, so_com_jogador e variaveis."),
        });
        if let (Value::Object(todas), Value::Object(novas)) = (&mut propriedades, componentes) {
            todas.extend(novas);
        }
        propriedades
    };
    vec![
        ferramenta(
            "estado",
            "Projeto, cena aberta (e se está salva), modo (editando, jogando ou pausado), \
             escala do tempo, valores globais dos scripts e scripts não salvos.",
            json!({}),
        ),
        ferramenta(
            "metricas_graficas",
            "Métricas detalhadas de desempenho e renderização do quadro atual (FPS, percentis P95/P99/1% low, \
             GPU real via timestamp quando disponível, scripts CPU, visíveis/culled, triângulos, vértices, \
             draw calls estimados, VRAM de texturas estimada, luzes, partículas e efeitos de pós-processamento), \
             diferenciando medições reais de estimativas.",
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
            "Todos os componentes de um objeto, os eventos que se podem ligar nele e, num Modelo, \
             as animações e os ossos do arquivo. No Play, também velocidade, no_chao e as \
             variáveis atuais. Passe id ou nome (nomes podem se repetir).",
            json!({ "id": inteiro("id de listar_objetos"), "nome": texto("nome exato") }),
        ),
        ferramenta(
            "listar_arquivos",
            "Arquivos do projeto (assets/): cenas, scripts, materiais, prefabs, modelos, \
             áudios e projeto.ron. Com importaveis, as imagens, sons e modelos das pastas de \
             fora que a pessoa liberou, para o importar_arquivo.",
            json!({
                "pasta": texto("relativa a assets/, por exemplo scripts"),
                "importaveis": booleano("lista as pastas liberadas em vez do projeto"),
            }),
        ),
        ferramenta(
            "ler_arquivo",
            "Texto de um arquivo do projeto, com a versao dele, ou a figura, se for uma imagem. Um script com mudanças não salvas vem como está \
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
            "Imagem PNG da vista como está na tela. Com aba ou foco, mostra só durante a captura \
             o que se pediu e devolve a vista como a pessoa a deixou. A interface do jogo só \
             aparece na aba jogo.",
            json!({
                "largura_max": inteiro("largura máxima em pixels; o padrão é 1280"),
                "aba": { "type": "string", "enum": ["cena", "jogo"],
                         "description": "cena: câmera do editor; jogo: câmera da cena" },
                "foco": inteiro("id do objeto a olhar de perto, na aba cena"),
                "distancia": { "type": "number", "exclusiveMinimum": 0,
                               "description": "metros até o foco (em 2D, a altura visível)" },
                "giro": { "type": "number", "description": "graus em volta do foco; 0 olha de frente (+Z)" },
                "inclinacao": { "type": "number", "minimum": -89, "maximum": 89,
                                "description": "graus; negativo olha de cima" },
            }),
        ),
        ferramenta(
            "api_dos_scripts",
            "A API dos scripts Rhai da engine.",
            json!({}),
        ),
        ferramenta(
            "formato_dos_componentes",
            "O formato exato de cada componente e arquivo: campos aceitos, padrões, um exemplo \
             completo e notas. Consulte antes de passar um componente que ainda não usou. Sem \
             nome, lista os formatos.",
            json!({ "nome": { "type": "string", "enum": formatos::FORMATOS.map(|f| f.0) } }),
        ),
        ferramenta(
            "criar_objeto",
            "Cria um objeto na cena aberta, já com os componentes. Passe um só: tipo, modelo, \
             prefab ou copia_de. Formas nascem com colisor (fisica substitui, null tira).",
            com_componentes(json!({
                "tipo": {
                    "description": "Caixa, Capsula, Plano, Esfera, Sprite, Mapa de blocos, Sol, Luz pontual, \
                                    Holofote, Vazio, Terreno, Vegetacao, Trecho, Canvas, Imagem, Texto, \
                                    Botao, Barra, Caixa de marcar, Lista ou Grupo; ou o tipo completo: \
                                    {\"Caixa\": {\"tamanho\": [1,2,1], \"cor\": [200,40,40]}} ou \
                                    {\"Botao\": {\"texto\": \"Jogar\", \"tamanho\": [240,52]}}. A interface vai num \
                                    Canvas (pai); sem ele, um é criado.",
                },
                "modelo": texto("modelo .glb ou .gltf, por exemplo modelos/casa.glb"),
                "prefab": texto("cria uma cópia, por exemplo prefabs/bala.ron"),
                "copia_de": inteiro("id de um objeto: duplica com o que está dentro, como o Ctrl+D (sem posicao, 1 m ao lado)"),
                "nome": texto("se já houver, ganha um número"),
                "pai": inteiro("id do objeto em que fica dentro"),
                "posicao": posicao(),
                "rotacao": rotacao(),
                "escala": escala(),
            })),
        ),
        ferramenta(
            "mudar_objeto",
            "Muda um objeto, ou vários de uma vez com ids. Só o que for passado muda; cada \
             componente é substituído inteiro, no formato que ler_objeto devolve. Mover o pai \
             leva os filhos. Os avisos da resposta dizem o que aponta para algo que não existe.",
            com_componentes(json!({
                "id": inteiro("id de listar_objetos"),
                "ids": { "type": "array", "items": { "type": "integer" }, "description": "no lugar de id: a mesma mudança em todos (nome não vale)" },
                "nome": texto("novo nome"),
                "pai": ou_nulo("integer", "id do novo pai."),
                "posicao": posicao(),
                "rotacao": rotacao(),
                "escala": escala(),
                "tipo": { "type": "object", "description": "o tipo inteiro, da mesma espécie, como no ler_objeto: muda texto, tamanho, cor, âncora, aparência, opcao e o arranjo do Grupo" },
                "desligar_do_prefab": booleano("true: deixa de acompanhar o prefab (na raiz, a cópia inteira)"),
            })),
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
            "importar_arquivo",
            "Copia para o projeto uma imagem, um som, uma fonte (.ttf/.otf) ou um modelo 3D (com \
             as texturas dele) de uma pasta que a pessoa liberou na janela do MCP. Vai para \
             imagens/, audios/, fontes/ ou modelos/, sem substituir nada; .obj vira .glb. listar_arquivos com importaveis \
             mostra o que há.",
            json!({
                "origem": texto("caminho completo do arquivo"),
                "colisor": { "type": "string", "enum": formatos::nomes::<GerarColisor>(), "description": "num modelo: o colisor que ele ganha ao ir para a cena" },
            }),
        ),
        ferramenta(
            "excluir_arquivo",
            "Manda qualquer arquivo ou pasta do projeto para a .lixeira, ao lado de assets/. A \
             resposta diz quem ainda o usa.",
            json!({ "caminho": texto("relativo a assets/") }),
        ),
        ferramenta(
            "abrir_cena",
            "Abre outra cena no editor, ou cria uma nova. Recusa se a atual tiver mudanças não \
             salvas.",
            json!({
                "caminho": texto("por exemplo cenas/fase2.ron"),
                "criar": booleano("cria a cena (câmera, chão e sol; em 2D, só a câmera) e a abre"),
            }),
        ),
        ferramenta(
            "salvar_cena",
            "O mesmo que o Ctrl+S: salva a cena aberta e os scripts abertos no editor.",
            json!({
                "como": texto("salva numa cena nova, que passa a ser a aberta, por exemplo cenas/fase2.ron"),
                "prefabs": { "type": "string", "enum": ["perguntar", "todas", "so_esta"], "description": "se uma cópia de prefab foi mudada: perguntar à pessoa (o padrão), mudar o prefab e todas as cópias, ou deixar só esta diferente" },
            }),
        ),
        ferramenta(
            "desfazer",
            "Desfaz o último passo, se foi de uma destas ferramentas; o que a pessoa fez, só ela \
             desfaz.",
            json!({ "refazer": booleano("refaz o último desfeito") }),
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
                "tipografia_padrao": texto("fonte padrão da interface do jogo, ex.: fontes/Titulo.ttf; vazio é a Noto Sans da engine"),
                "comprimir_texturas": {"type": "boolean", "description": "comprime as texturas suaves (BC1/BC3) onde a placa aceita"},
                "envio_por_quadro_mb": inteiro("MB de malhas e texturas mandados à placa por quadro (0 = sem limite)"),
                "limite_de_operacoes": inteiro("máximo de operações Rhai por chamada de script (10000 a 5000000; padrão 100000)"),
                "mixer": { "type": "object", "description": "volume de cada grupo de som, de 0 a 1: {musica, efeitos, voz}" },
                "scripts_globais": { "type": "array", "items": { "type": "string" } },
                "eventos": { "type": "array", "items": { "type": "string" } },
                "rede": { "type": "object", "description": "multiplayer: {porta, max_jogadores (1 a 32), taxa (1 a 60), atraso_ms, encontro, entrar_no_meio, reconexao, iniciar_quando_prontos}; o que não vier volta ao padrão" },
                "carregamento": { "type": "object", "description": "tela entre cenas: {ligada, cor: [r,g,b], imagem, texto, minimo}" },
                "navegacao": { "type": "object", "description": "medidas de quem anda na área navegável: {celula, raio, altura, degrau, inclinacao}" },
                "colisores_de_modelos": { "type": "object", "description": "o colisor que cada modelo ganha ao ir para a cena: {\"modelos/casa.glb\": \"Malha\"} (as opções de gerar_colisores)" },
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
             erros em `estado`, no campo build. Não entra no desfazer. Num editor instalado, \
             Windows, web e Android precisam do modelo da versão: baixar_modelo o busca na \
             publicação oficial, confere o SHA-256 e segue com o build.",
            json!({
                "plataforma": texto("\"nativo\" (padrão), \"windows\", \"web\" ou \"android\""),
                "pasta": texto("nome simples da subpasta dentro de build/ (opcional)"),
                "servidor": booleano("servidor dedicado sem janela (só nativo ou windows)"),
                "baixar_modelo": booleano("baixa o modelo desta versão se ele ainda não estiver instalado"),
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
             quadros_avancados. Um ponto de parada interrompe antes. Também joga: segura ações \
             ou entradas e clica na interface, sem tocar no teclado nem no mouse da pessoa. O que \
             se segura fica segurado até o avancar seguinte, que solta o que não repetir; para \
             apertar de novo, avance um quadro sem ele.",
            json!({
                "quadros": { "type": "integer", "minimum": 1, "maximum": 120,
                             "description": "o padrão é 1" },
                "segurar": { "type": "array", "items": { "type": "string" },
                             "description": "ações do projeto ou entradas: [\"frente\", \"pular\"], \
                                             [\"espaco\"], [\"mouse_esquerdo\"], [\"lstick_cima\"]" },
                "clicar": texto("nome de um Botao, Barra, Caixa de marcar ou Lista à mostra e não \
                                 coberto; o clique acontece no primeiro quadro. Para \
                                 arrastar, use mouse e segure mouse_esquerdo"),
                "mouse": { "type": "object",
                           "description": "o que os scripts leem em jogo.mouse: x e y na vista, dx, dy \
                                           e rolagem por quadro",
                           "properties": {
                               "x": { "type": "number" }, "y": { "type": "number" },
                               "dx": { "type": "number" }, "dy": { "type": "number" },
                               "rolagem": { "type": "number" } },
                           "additionalProperties": false },
            }),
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
        "metricas_graficas" => consultar(contexto, Consulta::MetricasGraficas),
        "estado_da_rede" => consultar(contexto, Consulta::Rede),
        "listar_objetos" => consultar(contexto, Consulta::Objetos),
        "ler_objeto" => ler_objeto(argumentos, contexto),
        "listar_arquivos" if argumentos["importaveis"] == true => listar_importaveis(contexto),
        "listar_arquivos" => listar_arquivos(argumentos, contexto),
        "ler_arquivo" => ler_arquivo(argumentos, contexto),
        "ler_console" => inteiro(argumentos, "ultimas")
            .and_then(|n| consultar(contexto, Consulta::Console(n.unwrap_or(100)))),
        "erros_dos_scripts" => erros_dos_scripts(contexto),
        "capturar_vista" => return Some(capturar_vista(argumentos, contexto).unwrap_or_else(erro)),
        "formato_dos_componentes" => cadeia(argumentos, "nome").and_then(|nome| {
            let resposta = match nome {
                Some(nome) => formatos::formato(nome)?,
                None => json!({ "formatos": formatos::FORMATOS
                    .map(|(nome, o_que)| json!({ "nome": nome, "o_que": o_que })) }),
            };
            Ok(em_json(&resposta))
        }),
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

/// As pastas são lidas aqui, na thread do servidor, para não parar o editor.
fn listar_importaveis(contexto: &Contexto) -> Result<Value, String> {
    let Retorno::Json(estado) = (contexto.mundo)(Consulta::Estado)? else {
        return Err("resposta inesperada".into());
    };
    let liberadas: Vec<PathBuf> = estado["pastas_liberadas"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p.as_str().map(PathBuf::from))
        .collect();
    let (achados, cortada) = importacao::listar(&liberadas);
    let itens: Vec<Value> = achados
        .into_iter()
        .map(|(caminho, bytes)| {
            json!({
                "origem": caminho.display().to_string(),
                "tipo": Item::de(&caminho).map(Item::nome),
                "bytes": bytes,
            })
        })
        .collect();
    let mut saida = json!({ "pastas_liberadas": liberadas, "arquivos": itens });
    if cortada {
        saida["aviso"] = json!("há mais arquivos; peça para a pessoa liberar uma pasta menor");
    }
    Ok(em_json(&saida))
}

/// A figura reduzida, para caber na resposta, e o tamanho de verdade.
fn ler_imagem(caminho: &str, real: &Path) -> Result<Value, String> {
    let bytes = std::fs::metadata(real).map_err(|e| e.to_string())?.len();
    if bytes > MAIOR_IMAGEM {
        return Err(format!("imagem grande demais: {caminho}"));
    }
    let mut leitor = image::ImageReader::open(real)
        .and_then(image::ImageReader::with_guessed_format)
        .map_err(|e| e.to_string())?;
    leitor.limits(image::Limits::default());
    let imagem = leitor.decode().map_err(|e| format!("{caminho}: {e}"))?;
    let (largura, altura) = (imagem.width(), imagem.height());
    let mostrada = match largura.max(altura) > LADO_DA_IMAGEM {
        true => imagem.thumbnail(LADO_DA_IMAGEM, LADO_DA_IMAGEM),
        false => imagem,
    };
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(mostrada.to_rgba8())
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(json!({
        "content": [
            { "type": "image", "data": STANDARD.encode(png.into_inner()), "mimeType": "image/png" },
            { "type": "text", "text": json!({
                "caminho": caminho, "largura": largura, "altura": altura, "bytes": bytes,
            }).to_string() },
        ],
        "isError": false,
    }))
}

fn ler_arquivo(argumentos: &Value, contexto: &Contexto) -> Result<Value, String> {
    let caminho = cadeia(argumentos, "caminho")?.ok_or("passe o caminho")?;
    let caminho = arquivos::normalizar(caminho)?;
    if !arquivos::e_de_texto(&caminho)
        && let Ok(real) = arquivos::resolver(contexto.raiz, &caminho)
        && Item::de(&real) == Some(Item::Imagem)
    {
        return ler_imagem(&caminho, &real);
    }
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
    let numero = |nome: &str| match argumentos.get(nome) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .map(|n| Some(n as f32))
            .ok_or_else(|| format!("\"{nome}\" precisa ser um número")),
    };
    let olhar = Olhar {
        aba: match cadeia(argumentos, "aba")? {
            None => None,
            Some("cena") => Some(Aba::Cena),
            Some("jogo") => Some(Aba::Jogo),
            Some(outra) => return Err(format!("\"aba\" é cena ou jogo, não \"{outra}\"")),
        },
        foco: inteiro(argumentos, "foco")?.map(|id| id as u32),
        distancia: numero("distancia")?,
        giro: numero("giro")?,
        inclinacao: numero("inclinacao")?,
    };
    let Retorno::Vista(vista) = (contexto.mundo)(Consulta::Vista(olhar))? else {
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
