# Chronos Engine: guia para agentes de IA

Leia este arquivo antes de explorar o código. Ele diz onde cada coisa está, para
você abrir só o que a tarefa pede. **Atualize-o quando mudar a estrutura, um
formato de arquivo ou a API dos scripts.**

## O projeto

Engine própria em Rust sobre o Bevy 0.20, física com avian3d 0.8 e editor no estilo da Unity
(bevy_egui 0.43, painéis com egui_dock 0.21). Primeiro serve ao jogo Chronos Edge, depois a outros.
O usuário fala português: código, comentários, interface e respostas em português.

O GDD do jogo fica fora deste repositório, no projeto Unreal:
`~/Documentos/Unreal Projects/ChronosEdge/Docs/gdd_chronos_edge.md`.

Features planejadas (C#, Hub, eventos, MCP para IAs e 2D) estão em
`docs/novas_features.md`. Só implemente quando o usuário pedir.

## Comandos

```sh
cargo run                       # abre o editor nos assets/ do repositório
cargo build --workspace         # editor e Hub
cargo run -p chronos_hub        # abre o Hub (compile o editor antes)
cargo test --workspace          # testes, sem janela
cargo fmt --all                 # antes de terminar
```

Linha de comando do editor (`src/inicio.rs`): `--projeto <pasta>`, `--versao`,
`--novo-projeto <pasta> [--nome X]` e `--instalar <pasta>` (copia o próprio
executável para `<pasta>/<versão>/` com um `editor.ron`; use um build release).

## Mapa do código

| Arquivo | Responsabilidade |
|---|---|
| `src/main.rs` | Linha de comando, monta o app e a captura de tela automática |
| `src/inicio.rs` | Argumentos da linha de comando e instalação do editor |
| `hub/src/main.rs` | Chronos Hub: telas Projetos e Editores (usa o `tema.rs` do editor) |
| `hub/src/dados.rs` | Listas do Hub e chamadas ao editor, sem interface |
| `hub/src/baixar.rs` | Índice de versões, download, SHA-256 e instalação, sem interface |
| `hub/src/versoes.rs` | Tela "Baixar versões", na aba Editores |
| `src/cena.rs` | Formato da cena (`Objeto`, `Tipo`), ler, gravar, restaurar; cria malha, material e modelo a partir dos componentes |
| `src/ui.rs` | Interface do jogo (Canvas, Imagem, Texto) desenhada com `bevy_ui` |
| `src/parentesco.rs` | `Pai`: objeto dentro de objeto; o filho segue o pai |
| `src/audio.rs` | `Audio` (Fonte de áudio) e os sons do Play |
| `src/config.rs` | Configurações do projeto e preferências do editor |
| `src/exportar.rs` | Build do jogo (release + assets) |
| `src/jogo.rs` | Play, pausa, velocidade do tempo e scripts em 60 Hz |
| `src/scripts.rs` | Motor Rhai, o que os scripts enxergam, timers e gravação do depurador |
| `src/logica.rs` | `Logica`: variáveis do Inspetor, grupos e ligações de eventos |
| `src/entrada.rs` | Teclas, botões do mouse e o mapa de entrada |
| `src/cursor.rs` | Cursor preso no Play (`travar_mouse`) |
| `src/vigia.rs` | Vigia de `assets/`: avisa o que mudou fora do editor |
| `src/editor/recarregar.rs` | Recarrega o que mudou fora |
| `src/registro.rs` | Registro em arquivo (panics, quadros lentos) e medição |
| `src/fisica/mod.rs` | Componente `Fisica` (Rigidbody, colisores, personagem, juntas, força) |
| `src/fisica/simulacao.rs` | Corpos do Avian no Play, personagem, colisões e gatilhos |
| `src/fisica/testes.rs` | Simulação sem janela |
| `src/projeto.rs` | Arquivos de `assets/`: criar, listar, excluir; `Material` |
| `src/console.rs` | Mensagens da aba Console |
| `src/mcp/mod.rs` | Servidor MCP: ligar, desligar, token e o sistema que atende |
| `src/mcp/servidor.rs` | HTTP em `127.0.0.1`, proteção e threads |
| `src/mcp/protocolo.rs` | JSON-RPC e as revisões do MCP |
| `src/mcp/ferramentas.rs` | Lista das ferramentas e as de leitura de arquivo |
| `src/mcp/mundo.rs` | O que as ferramentas leem do mundo |
| `src/mcp/escrita.rs` | Ferramentas que alteram: permissão, recusas, validação e desfazer |
| `src/mcp/play.rs` | `jogar`, `pausar`, `avancar` e `parar` |
| `src/mcp/arquivos.rs` | Leitura e escrita presas à pasta `assets/` |
| `src/editor/mod.rs` | Conteúdo dos painéis, atalhos e comandos |
| `src/editor/paineis.rs` | Painéis encaixáveis: arranjo inicial, abrir, fechar e gravar |
| `src/editor/menu.rs` | Barra de menus: desenha e devolve um `Pedido` |
| `src/editor/janelas.rs` | Janelas dos menus (abrir, salvar como, importar, ajuda) |
| `src/editor/seletor.rs` | Campo de caminho com o seletor do sistema (Editor e Hub) |
| `src/editor/barra.rs` | Barra de cima, ícones e destaque do Play |
| `src/editor/hierarquia.rs` | Lista de objetos; criar, duplicar, excluir |
| `src/editor/inspetor.rs` | Propriedades do objeto selecionado |
| `src/editor/inspetor_varios.rs` | O mesmo para vários objetos: o que têm em comum |
| `src/editor/inspetor_fisica.rs` | Componentes de física e "Adicionar componente" |
| `src/editor/arquivos.rs` | Painel Projeto, janelas de criar/excluir, inspetor de arquivos |
| `src/editor/vista.rs` | Câmera do editor, grade, contornos e clique na vista |
| `src/editor/alcas.rs` | Ferramentas: desenho e arrasto das alças (mover, girar, escalar) |
| `src/editor/orientacao.rs` | Gizmo de eixos no canto da vista |
| `src/editor/interface.rs` | Selecionar, mover e redimensionar a interface na aba Jogo |
| `src/editor/icones.rs` | Ícones clicáveis de câmera, luzes e objeto vazio |
| `src/editor/selecao.rs` | `Selecionado` (vários; o último é o principal) |
| `src/editor/inspetor_logica.rs` | Variáveis dos scripts e grupos, no Inspetor |
| `src/editor/eventos.rs` | Aba Eventos: ligar eventos a funções |
| `src/editor/script.rs` | Painel Script: editor de código, busca, substituir e depurador |
| `src/editor/completar.rs` | Sugestões do autocompletar |
| `src/editor/ajuda.rs` | F1: trechos da API sobre a função sob o cursor |
| `src/editor/dobras.rs` | Blocos entre chaves e o texto diagramado com eles dobrados |
| `src/editor/realce.rs` | Cores do código Rhai |
| `src/editor/externo.rs` | Abre scripts no editor externo, como alternativa |
| `src/editor/arrastar.rs` | Arrastar arquivos do Projeto para a vista e o Inspetor |
| `src/editor/prefab.rs` | Prefabs: criar, comparar cópias e propagar mudanças |
| `src/editor/historico.rs` | Desfazer e refazer, da cena e dos arquivos mudados pela IA |
| `src/editor/tema.rs` | Temas claro e escuro (`Paleta`), fontes, cartões e botões segmentados |
| `fontes/` | Noto Sans e Noto Sans Mono (OFL), embutidas no editor |

## Dados

Um projeto é uma pasta com `assets/` (e, ao lado, `build/` e `.lixeira/`). O
repositório também vale como projeto.

```
assets/cenas/*.ron        cenas (a inicial é principal.ron)
assets/materiais/*.ron    cor, metalico, rugosidade
assets/scripts/*.rhai     comportamento dos objetos
assets/audios/*.ogg       sons das Fontes de áudio
assets/imagens/*.png      imagens da interface
assets/prefabs/*.ron      prefabs (formato da cena, sem câmera, raiz primeiro)
assets/modelos/           modelos .glb/.gltf; com dependências, um por pasta
assets/projeto.ron        nome, cena inicial, gravidade, janela, mapa de entrada,
                          scripts globais e versão do editor
build/                    saída do build (fora do Git)
testes/cena.ron           cena fixa dos testes (no formato antigo, de propósito)
.lixeira/                 itens excluídos pelo editor (fora do Git)
```

`assets/` é conteúdo do usuário, editado pelo editor. Não sobrescreva sem
necessidade, e não use esses arquivos como base de testes.

## Versões para baixar

O Hub lê um índice (`https://`, `file://` ou caminho) gravado no `hub.ron`, junto
com a pasta de instalação (padrão `~/Chronos`):

```ron
(versoes: [
    (versao: "0.2.0", plataforma: "linux-x86_64",
     url: "chronos-0.2.0-linux-x86_64.tar.gz",  // completo ou relativo ao índice
     tamanho: 12345, sha256: "..."),
])
```

O pacote é um `.tar.gz` do que o `--instalar` cria (`editor.ron` e executável, na
raiz ou numa pasta). Para gerar um, com um build release:

```sh
target/release/chronos_engine --instalar /tmp/pacote
tar -czf chronos-0.1.0-linux-x86_64.tar.gz -C /tmp/pacote/0.1.0 .
sha256sum chronos-0.1.0-linux-x86_64.tar.gz
```

O download vai para `<pasta>/.baixando/`; a pasta `<versão>` só aparece depois de
conferidos tamanho, SHA-256 e versão. Sem índice no `hub.ron`, vale o da última
publicação no GitHub (`versoes::INDICE_PADRAO`; o repositório precisa ser
público).

### Publicar uma versão

`.github/workflows/versao.yml` testa e empacota para Linux e Windows. Mude a
`version` em `Cargo.toml` e `hub/Cargo.toml`, faça o commit e envie a etiqueta:

```sh
git tag v0.2.0
git push origin v0.2.0
```

Saem os pacotes `chronos-hub-*` (só o Hub, para baixar à mão; sem editor nenhum,
ele instala o mais novo do índice ao abrir),
`chronos-editor-*` e o `versoes.ron` (`ferramentas/indice.py`). Enviar o `main`
ou o ramo `ci-versao` só testa e empacota, sem publicar (mudanças só em
documentação não rodam). A execução do `main` guarda as dependências compiladas
em cache, que a etiqueta reaproveita: envie a etiqueta depois que ela terminar.

## Regras da arquitetura

- **Comportamento vem de scripts.** Não crie "papéis" ou tipos de ator fixos em
  Rust; a engine só fornece tempo, entrada e física.
- **Mecânicas do jogo não entram na engine.** O Chronos do GDD (barra, tecla,
  câmera lenta) é o usuário quem monta, com scripts; não o recoloque em Rust.
- O editor altera componentes (`Tipo`, `UsaMaterial`, `UsaScripts`, `Transform`,
  `Fisica`, `Logica`, `Name`). Quem cria malha, material e luz é `aplicar_tipo`, em `cena.rs`.
- `NaCena(n)` marca o que pertence à cena e guarda a ordem.
- Arquivos `.ron` são alterados por pedidos (`PedidoDeCena`), atendidos em `Last`.
- Uma cena tem exatamente uma câmera.
- O que age sobre a seleção vale para todos. Pai e filho selecionados juntos:
  mover, girar, copiar e excluir usam só os de fora (`selecao::raizes` e
  `Alvo::de_fora`), porque o filho segue o pai. A escala vale para todos.
- Painel novo: acrescente em `paineis::Painel` e desenhe no `match` de
  `editor/mod.rs`. A vista 3D é transparente e não pode virar janela solta.
  O arranjo fica em `layout.ron`, na pasta das preferências.
- Item de menu novo: desenhe em `menu.rs` e atenda o `Pedido` em `editor/mod.rs`.
- O painel Script guarda o texto na memória: Ctrl+S, Salvar e o Play gravam e
  o motor relê. Arquivo mudado fora não é sobrescrito sem a pessoa escolher.
  "Buscar nos arquivos" lê o texto não salvo; substituir grava os arquivos sem
  mudanças pendentes e só altera no editor os que as têm.
- Mudança de texto feita por fora do `TextEdit` guarda antes um ponto no
  desfazer dele (`script::ponto_de_desfazer`). Pontos de parada e marcadores
  acompanham as linhas; os marcadores ficam só na memória.
- Dobrar não muda o texto do `TextEdit`: as linhas dobradas são transparentes e
  têm altura zero (`dobras::trabalho`). Setas e cliques pulam o bloco; saltar ou
  editar ali o desdobra. As dobras ficam só na memória.
- O F1 tira a ajuda da seção "API dos scripts" daqui. Um teste exige que cada
  função de `completar::DA_ENGINE` apareça nela.
- Cor de interface vem de `tema::paleta()` (Editor e Hub), nunca fixa no
  código: há tema claro e escuro, trocados em tempo real. O que se desenha
  sobre a vista 3D, escura nos dois, usa `tema::ESCURA`. O código Rhai tem as
  cores em `realce.rs`. O tema fica em `preferencias.ron` e no `hub.ron`.
- Campo que pede caminho usa `seletor::campo`, nunca um `TextEdit` solto.
- No egui, uma `ScrollArea` horizontal engole o pedido de rolagem vertical:
  peça a rolagem do lado de fora dela. Campo sem foco perde a seleção.
- Um build é o próprio executável com o arquivo `chronos_jogo` ao lado: abre sem
  o editor, lê os `assets/` vizinhos e dá Play. Nada do jogo pode depender do
  editor. As preferências ficam em `~/.config/chronos-engine/`.
- O editor instalado não depende do código-fonte: no build ele copia a si mesmo.
  Só o executável dentro de `target/` roda o `cargo build --release`.
- O Hub não usa código da engine: cria projetos e lê versões chamando o editor.
  Abrir com `--projeto` grava `versao_do_editor` no `projeto.ron`. A lista dele
  fica em `~/.config/chronos-engine/hub.ron`.
- `Ajuda > API dos scripts` mostra a seção de mesmo nome deste arquivo.
- O `Transform` é sempre o do mundo, inclusive nos filhos; não use `ChildOf` nos
  objetos da cena. O filho recebe o movimento e o giro do pai (não a escala),
  depois da física e em `Last`. No arquivo, `pai` é a posição dele na lista.
- Campo novo em `Objeto` precisa entrar em: ler, `criar`, `restaurar`,
  `capturar`, copiar e colar (hierarquia), `inspetor_varios`, prefabs (`Parte`,
  `diferem`, `mesclar`, `aplicar`) e no teste do histórico.
- Mudar o formato da cena exige continuar lendo o antigo
  (veja `Objeto::atualizar_formato`).

## Mudanças feitas fora do editor

- `vigia.rs` compara `assets/` (e a cena aberta) a cada 0,5 s e só avisa de um
  arquivo que ficou igual em duas leituras; manda a mensagem `MudouFora`.
- Quem grava ou apaga um arquivo pelo editor chama `vigia::anotar`; sem isso a
  própria gravação parece vinda de fora. Vale para todo código novo que escreve.
- Sem mudanças pendentes, recarrega e avisa no Console. Cena com mudanças: a
  janela pergunta entre "Recarregar do disco" e "Manter a minha". Durante o
  Play, a cena espera o Parar.
- Arquivo pela metade ou inválido não troca o que está carregado: avisa e tenta
  de novo quando ele mudar. Material e prefab usam a última leitura boa.
- A cena não é salva por cima do que mudou fora (Ctrl+S e `salvar_cena`) sem a
  pessoa escolher (`ArquivoDaCena::mudou_no_disco`).
- Prefab mudado fora vale para cópias novas; as da cena não mudam.

## Cursor preso

- O pedido é `CursorGrabMode::Locked`. Wayland e Windows atendem; no X11 o
  winit recusa, o Bevy usa `Confined` e `cursor.rs` devolve o cursor ao centro.
- Com o cursor preso os painéis não recebem entrada (`calar_os_paineis`).

## Registro e medição

- `registro.log`, ao lado das preferências (`CHRONOS_REGISTRO` muda o lugar),
  anota aberturas, fechamentos, panics, quadros acima de 250 ms e o editor sem
  desenhar por mais de 5 s. Vale no editor e no build.
- `CHRONOS_MEDIR=arquivo.csv` grava a cada 5 s tempo de quadro, objetos,
  entidades, malhas, materiais e memória.

## Editar durante o Play

- O Inspetor fica ligado; o Parar desfaz tudo (`restaurar`). O painel Eventos e
  o nome do objeto, não.
- Posição mudada no Inspetor vira teleporte (`Mundo::teleportar`). Física, escala
  ou forma mudada: `desmontar_mudados` refaz o corpo (e os presos por junta).
- As variáveis mostradas são as de `DoObjeto` (`inspetor_logica::do_play`).
- Janela > Colisores no Play (`Preferencias::colisores_no_play`).

## Scripts no Play

- Cada objeto guarda as variáveis no `Mundo`; o Parar descarta. O quadro é:
  `ao_iniciar` de quem é novo, timers, `atualizar`, física e colisões, e então
  `despachar` atende eventos, criar e destruir.
- O que o script pede (`emitir`, `criar`, `destruir`…) vira um `Pedido`; não
  altere o mundo de dentro de uma função registrada no Rhai.
- `trocar_cena` é atendido em `jogo.rs` depois de tudo: some o que tem `NaCena`,
  `Mundo::recomecar` e `Scripts::trocar_de_cena`; os objetos novos usam números
  a partir de `proximo_numero`, para o Parar não confundir com os da cena aberta.
  O `ArquivoDaCena` não muda. `Jogo::cenas_trocadas` avisa o som.
- Scripts globais (`ConfigDoProjeto::scripts_globais`) não têm objeto: o `obj`
  deles é `Globais`, o mesmo que os outros leem em `jogo.global`. Os timers
  deles usam a entidade `scripts::GLOBAL`.
- O fim do som é visto em `audio.rs` (`AudioSink::empty`), que por isso usa
  `PlaybackMode::Once` e descarta o som ele mesmo.
- Ligações e alvos usam o nome do objeto. Instanciar um prefab renomeia e
  ajusta os alvos de dentro.
- O ponto de parada não trava o quadro: grava os passos (linha e variáveis) e o
  jogo pausa no fim dele. Por isso não dá para mudar valores no meio.
- Função registrada nova: acrescente também em `editor/completar.rs`.
- A fonte do editor não tem setas como `→`; use `»`.

## Prefabs

- Cada objeto de uma cópia tem `prefab: Some((arquivo, parte))`. A raiz é a
  parte 0; os de dentro pertencem à raiz mais próxima acima. Não há prefab dentro
  de prefab: ao criar, as ligações de dentro são trocadas.
- Posição e giro da raiz são de cada cópia; nomes não contam como alteração.
- Ao salvar, se uma cópia mudou desde o último salvamento e difere do arquivo, o
  editor pergunta se as outras mudam. "Alterar todas" grava o prefab, mescla
  campo a campo nas outras (o personalizado fica) e regrava as outras cenas.

## Interface 2D

- `Tipo::Canvas` (resolução de referência), `Tipo::Imagem` e `Tipo::Texto`.
  Só aparece o que está dentro de um Canvas (por `pai`).
- `Transform`: X/Y são pixels da referência a partir da âncora (Y para cima), Z
  é a ordem, rotação Z e escala valem. A âncora é a do elemento mais de cima
  dentro do Canvas, para um painel e os filhos medirem do mesmo ponto.
- A escala é a que faz a referência caber na vista, sem distorcer.
- `ui.rs` mantém nós do `bevy_ui` à parte (nunca nos objetos da cena), na
  câmera da cena: aparecem na aba Jogo, no Play e no build, não na aba Cena.
- Sem alças na aba Cena. Na aba Jogo, fora do Play: clicar seleciona, arrastar
  move (Ctrl em passos de 10) e as alças mudam o tamanho (no texto, o da fonte).
  O Canvas só se seleciona pela Hierarquia.

## Modelos 3D

- `Tipo::Modelo` carrega a cena 0 do arquivo, sem as câmeras e luzes dele, como
  filhos (`ChildOf`) do objeto. Esses filhos não têm `NaCena`.
- O `AssetPlugin` aponta para a pasta do projeto.
- `Limites` é a caixa medida das malhas; clique e contorno usam ela.
- Ainda sem animação e sem colisor pela malha.

## Física

- Um campo só na cena, `fisica: Some((...))`, com tudo do objeto.
- Os corpos do Avian são entidades separadas, criadas no Play e descartadas no
  Parar. Nunca ponha componentes do Avian nos objetos da cena.
- O Avian roda no schedule `PassoDaFisica`, chamado em `FixedUpdate`, então
  pausa, "Quadro" e câmera lenta (velocidade relativa) valem para ele.
- Ordem do quadro: montar, scripts, mover (e personagens), física, devolver,
  avisar colisões.
- Colisor sem Rigidbody é estático, ou cinemático se o objeto tem script
  (atravessa paredes; para andar com colisão use Character Controller).
- Character Controller usa `move_and_slide`; não tem subida de degrau.

## MCP (acesso para IAs)

Leitura, edição e controle do Play (fases 1 a 3 de `docs/novas_features.md`). Começa desligado a
cada abertura do editor; liga em **Editar > Acesso para IAs (MCP)**, que mostra o
comando para conectar. As alterações pedem uma segunda chave, **Permitir
alterações**, na mesma janela: ela volta a ficar desligada quando o editor fecha
ou o servidor é desligado. A barra de menus diz "MCP: leitura" ou "MCP: edição".

```sh
claude mcp add --transport http chronos http://127.0.0.1:41737/mcp \
  --header "Authorization: Bearer <token>"
```

Sem o comando `claude`, o botão "Copiar .mcp.json" dá o mesmo para o arquivo de
configuração. A porta e o token ficam em `mcp.ron`, ao lado das preferências, e
não mudam entre sessões.

Leem: `estado`, `listar_objetos`, `ler_objeto`, `listar_arquivos`,
`ler_arquivo`, `ler_console`, `erros_dos_scripts`, `capturar_vista` e
`api_dos_scripts`.

Alteram: `criar_objeto`, `mudar_objeto`, `excluir_objetos`, `criar_prefab`,
`escrever_arquivo`, `editar_arquivo`, `excluir_arquivo`, `abrir_cena` e
`salvar_cena`.

Controlam o Play: `jogar`, `pausar`, `avancar` e `parar`.

### Play

- Usam a permissão **Permitir alterações**, escrevem "IA: ..." no Console e não
  entram no Ctrl+Z.
- `jogar` (`pausado`) é o botão de Play, mas recusa com script não salvo (a IA
  não salva), janela aberta ou arrasto. Os outros três valem também num Play que
  a pessoa iniciou, e não olham o editor ocupado.
- `pausar` alterna, ou segue `pausado`. `avancar` (`quadros`, 1 a 120) só com o
  jogo pausado, um por vez; `quadros_avancados` é menor se algo o interrompeu.
- Respondem com `modo`, `mensagens` (no `jogar`, as dele; nos outros, as novas
  desde a resposta anterior de um comando de Play) e `ponto_de_parada`, se o
  depurador pausou o jogo (`estado` também o traz).
- `jogar` e continuar respondem depois do primeiro quadro, para os erros do
  começo virem juntos. `parar` restaura a cena na própria chamada e responde um
  update depois, com a física já desmontada.
- `avancar` espera até 30 s no servidor (as outras ferramentas, 5 s).

### Edição

- Recusada sem a permissão, durante o Play, com janela aberta, no meio de um
  arrasto, e em script com mudanças não salvas no painel Script.
- Cada chamada é um passo do Ctrl+Z, na mesma pilha da cena. A edição que a
  pessoa tinha em andamento vira um passo antes. `abrir_cena` e `salvar_cena`
  não são passos; abrir outra cena mantém só os passos de arquivos.
- Desfazer um arquivo confere se ele ainda está como a IA deixou; se mudou
  depois, avisa no Console e não sobrescreve.
- A cena nunca é salva sozinha. `salvar_cena` é o Ctrl+S: grava também os
  scripts abertos e pergunta sobre os prefabs.
- Escrita só em `.ron` e `.rhai` dentro de `assets/`. Para substituir, a
  `versao` que o `ler_arquivo` devolve. `.ron` inválido é recusado; script com
  erro de sintaxe é gravado e a resposta traz o erro.
- A cena aberta não se escreve como arquivo (o próximo salvamento apagaria);
  use as ferramentas de objeto. O `projeto.ron` não pode ser excluído.
- Mudar um prefab atualiza as cópias na cena aberta (sem salvar) e nas outras
  cenas, como o "Alterar todas".
- Excluir arquivo manda para a `.lixeira`.
- `mudar_objeto` não muda o `tipo` (tamanho e cor).
- Como o pedido tem até 64 KiB, arquivos maiores só se alteram por
  `editar_arquivo`.

### Por dentro

- Toda ferramenta que altera passa por `escrita::executar`, registra um passo no
  histórico e escreve "IA: ..." no Console. Ferramenta nova entra também em
  `ferramentas::QUE_ALTERAM`, sem `readOnlyHint` (com `destructiveHint` se exclui
  ou substitui), e ganha teste em `mcp/testes_escrita.rs`.
- Comando de Play que depende de quadros fica em `Mcp` como `play::Espera` e é
  respondido em `atender`, antes dos pedidos novos. O "quadro" é um passo de
  60 Hz (`Jogo::avancar`, `Jogo::passos`).
- Proteção (há testes em `mcp/`): só `127.0.0.1`; `Host` local; pedido com
  `Origin` (navegador) é recusado; `Authorization: Bearer`; pedidos de até
  64 KiB; nada fora de `assets/`, nem oculto, nem por `..` ou link.
- As threads do servidor nunca tocam no mundo: mandam uma `Consulta`, atendida
  em `Last`. Alteração que passou do prazo é descartada. O que o editor tem de
  não salvo chega por `Mcp::publicar_nao_salvos`, e o que ele está fazendo, por
  `Mcp::ocupado`.
- O protocolo é escrito à mão (`tiny_http`, sem runtime assíncrono): revisão
  2026-07-28 e o `initialize` das antigas, sem sessão e sem SSE.
- O `McpPlugin` só entra com o editor; o build do jogo não tem servidor.

## API dos scripts

```rhai
fn atualizar(obj, dt, jogo) {   // `atualizar(obj, dt)` também vale
    obj                          // sempre devolva o obj
}
```

- `obj`: `x`, `y`, `z`, `rot_x`, `rot_y`, `rot_z` (graus, ordem YXZ).
- `dt`: tempo do mundo, já multiplicado pela escala do tempo.
- `obj.tocar_som = true` e `obj.parar_som = true`: a Fonte de áudio do objeto
  (não precisa ter física). O som não muda com a escala do tempo.
- `travar_mouse(true)`: prende e esconde o cursor, como na Unity, para
  `jogo.mouse.dx/dy` girar a câmera sem sair da janela; `travar_mouse(false)`
  solta. No editor só vale no Play, na aba Jogo. **Esc** solta, e um clique no
  jogo prende de novo (esse clique não chega ao script). Também solta ao pausar,
  parar, num ponto de parada ou quando a janela perde o foco. Preso, os painéis
  não recebem cliques e `jogo.mouse.x/y` é o centro da vista. No build é igual.
  Pode ser chamado a cada quadro: não desfaz o Esc da pessoa.
- `escala_do_tempo(0.3)`: câmera lenta (0.05 a 5; volta a 1 a cada Play).
  `jogo.escala` lê o valor atual.
- `jogo.dt_real`: tempo real (use no que não deve desacelerar, como o jogador).
- `jogo.tecla.` (segurada) e `jogo.apertou.` (só no quadro do aperto):
  as letras, `0` a `9`, `espaco shift ctrl alt enter tab esc cima baixo
  esquerda direita` (os números em `jogo.tecla["1"]`).
- `jogo.mouse`: `x`, `y` (na vista do jogo), `dx`, `dy`, `rolagem`, `esquerdo`,
  `direito`, `meio`.
- `jogo.acao.pular` (segurada), `jogo.apertou_acao.pular` e
  `jogo.soltou_acao.pular`: ações do mapa de entrada (Arquivo > Configurações do
  projeto).
- O que se põe em `obj` dura até o Parar: `obj.vida = 100`. Vale para todos os
  scripts do objeto. Variáveis soltas (`let`) somem no fim da função.
- `jogo.objetos["Nome"].x` (também `y`, `z`): posições no início do quadro.
- Um objeto pode ter vários scripts; rodam na ordem da lista.

Interface, em `obj` de uma Imagem ou um Texto (dura até o Parar):
`obj.texto = "Vida " + obj.vida`, `obj.preenchimento = 0.5` (0 a 1, barra da
Imagem), `obj.visivel = false` (vale para o que está dentro) e
`obj.cor = [255, 0, 0]`. `obj.x/y` movem em pixels.

Física, também em `obj`: `vx vy vz` (ler ou definir), `forca_x/y/z`,
`impulso_x/y/z`, `torque_x/y/z` (valem só no quadro), `no_chao` (personagem) e
`teleportar = true` (mover o personagem sem colidir). No Character Controller,
mudar `x/y/z` anda com colisão e `vy` pula.

```rhai
fn ao_colidir(obj, outro, jogo) { obj }   // `jogo` é opcional
// também: ao_continuar_colisao, ao_sair_colisao,
// ao_entrar_gatilho, ao_ficar_gatilho, ao_sair_gatilho

let t = raio(x, y, z, dx, dy, dz, alcance);  // () ou t.nome, t.distancia, t.x, t.nx...
```

### Início e variáveis do Inspetor

```rhai
// Cada uma vira um campo no Inspetor e um `obj.nome` no Play.
fn variaveis() {
    #{
        passo: 2.0,                          // número, texto ou verdadeiro/falso
        vida: faixa(100, 0, 100),            // barra: valor, mínimo, máximo
        modo: opcoes("parado", ["parado", "seguindo"]),
        tinta: cor(200, 120, 40),
        alvo: objeto("Jogador"),             // lista dos objetos da cena
        bala: arquivo("prefabs/bala.ron"),
    }
}

fn ao_iniciar(obj) { obj }   // uma vez, antes do primeiro `atualizar`
fn ao_destruir(obj) { obj }  // quando o objeto é destruído
```

### Eventos

Ligue na aba **Eventos** (dois cliques no evento) ou por script. A função que
recebe leva quem emitiu, os argumentos da ligação e o valor do `emitir`:

```rhai
emitir("abriu");            // ou emitir("dano", 10)
ligar("Porta", "abriu", "Luz", "acender");
desligar("Porta", "abriu", "Luz", "acender");
fn acender(obj, outro, jogo) { obj }   // `jogo` é opcional
```

A engine emite sozinha `ao_iniciar`, `ao_destruir`, as colisões e gatilhos,
`ao_apertar:<ação>` e `ao_terminar_som`.

`fn ao_terminar_som(obj)` roda quando o som da Fonte de áudio do objeto chega ao
fim. Não roda se o som foi parado com `parar_som` (nem se ele repete).

### Trocar de cena

```rhai
trocar_cena("cenas/fase2.ron");   // acontece no fim do quadro
```

Timers e variáveis dos objetos são descartados, a escala do tempo continua, e a
cena nova roda o `ao_iniciar`. Parar volta à cena que estava aberta no editor.
Uma cena que não existe vira um erro no Console e o jogo segue.

### Scripts globais

Liste-os em Arquivo > Configurações do projeto. Não pertencem a um objeto, rodam
antes dos scripts dos objetos e sobrevivem à troca de cena. Zeram a cada Play.
O `obj` deles são os valores globais, sem posição:

```rhai
// scripts/placar.rhai, um script global
fn variaveis() { #{ vida: 100, pontos: 0 } }
fn ao_iniciar(obj) {}             // `ao_iniciar`, `atualizar(obj, dt, jogo)` e
fn atualizar(obj, dt) {}          // timers; não precisam devolver o `obj`
```

Qualquer script lê e altera os mesmos valores por `jogo.global`:

```rhai
fn ao_colidir(obj, outro, jogo) { jogo.global.pontos += 1; obj }
```

### Grupos, timers e objetos

```rhai
grupo("inimigos")                  // nomes (os grupos se editam no Inspetor)
avisar_grupo("inimigos", "fugir")  // chama fn fugir(obj, quem) em cada um
depois(2.0, "explodir")            // chama fn explodir(obj) daqui a 2 s
a_cada(0.5, "atirar")              // repete
cancelar("atirar")
let nome = criar("prefabs/bala.ron", obj.x, obj.y, obj.z);
destruir(nome);                    // ou obj.destruir = true
print("vida " + obj.vida);         // vai para o Console
```

Criar, destruir e eventos acontecem no fim do quadro. Os timers seguem o tempo
do mundo (a câmera lenta os atrasa).

### Pontos de parada

No painel Script, clique à esquerda do número da linha. Ao passar por ela o jogo
pausa e mostra o trecho executado: F9 volta, F10 avança, F11 entra na função e
F12 continua. Os valores são só para ver.

## Armadilhas já encontradas

- Câmeras e objetos usam `Transform`: consultas no mesmo sistema precisam de
  filtros disjuntos ou `ParamSet`. Os testes não pegam isso; rode o editor.
- No arquivo da cena a rotação é XYZ; no inspetor e nos scripts é YXZ.
- Na primeira execução os shaders demoram: a captura espera 180 quadros.
- APIs do Bevy e do egui mudam entre versões. Confira no código instalado em
  `~/.cargo/registry/src/*/` antes de supor.

## Conferir na tela

```sh
CHRONOS_SCREENSHOT=/tmp/x.png cargo run     # salva uma imagem e fecha
```

Junto dele: `CHRONOS_SELECIONAR=Inimigo`, `CHRONOS_JOGAR=1`,
`CHRONOS_ARQUIVO=materiais/metal.ron`, `CHRONOS_PAINEL=Eventos`,
`CHRONOS_ABA=jogo`,
`CHRONOS_PONTO=7` (ponto de parada no script aberto), `CHRONOS_MARCADOR=3`,
`CHRONOS_DOBRAR=5` (dobra o bloco da linha), `CHRONOS_BUSCAR=obj` (busca nos arquivos), `CHRONOS_AJUDA=raio` (F1),
`CHRONOS_JANELA=configuracoes` (ou `mcp`), `CHRONOS_MCP=41737` (abre com o MCP
ligado nessa porta), `CHRONOS_FERRAMENTA=escalar` (ou
`mover`, `girar`), `CHRONOS_TEMA=claro` (ou `escuro`; vale também no Hub). `CHRONOS_SELECIONAR` aceita nomes separados por vírgula. Para não tocar nos arquivos do usuário,
aponte `CHRONOS_PROJETO` e `CHRONOS_CENA` para uma cópia de `assets/`, e `CHRONOS_PREFERENCIAS` para outro
arquivo.

O Hub também aceita `CHRONOS_SCREENSHOT`, com `CHRONOS_HUB` (outra lista) e
`CHRONOS_HUB_ABA=editores`, `CHRONOS_HUB_BUSCAR=1` (lê o índice) e
`CHRONOS_HUB_INSTALAR=0.1.0` (instala; use um `hub.ron` com pasta temporária).

## Git

`main` acompanha `origin`. Só faça commit ou push quando o usuário pedir.
