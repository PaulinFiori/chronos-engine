# Chronos Engine: guia para agentes de IA

Leia este arquivo antes de explorar o código. Ele diz onde cada coisa está, para
você abrir só o que a tarefa pede. **Atualize-o quando mudar a estrutura, um
formato de arquivo ou a API dos scripts.**

**Sempre que fizer uma atualização, nova feature, mudança visível ou publicar uma
nova versão, atualize também o `README.md`** (número da versão, lista "O que tem",
demonstrações e comandos quando mudarem).

## O projeto

Engine própria em Rust sobre o Bevy 0.20, física com avian3d 0.8 e editor no estilo da Unity
(bevy_egui 0.43, painéis com egui_dock 0.21). Primeiro serve ao jogo Chronos Edge, depois a outros.
O usuário fala português: código, comentários, interface e respostas em português.

O GDD do jogo fica fora deste repositório, no projeto Unreal:
`~/Documentos/Unreal Projects/ChronosEdge/Docs/gdd_chronos_edge.md`.

Features planejadas (C#, Hub, eventos, MCP para IAs, 2D e versionamento com
Git/Plastic SCM) estão em `docs/novas_features.md`. Só implemente quando o
usuário pedir.

## Comandos

```sh
cargo run                       # abre o editor nos assets/ do repositório
cargo build --workspace         # editor e Hub
cargo run -p chronos_hub        # abre o Hub (compile o editor antes)
cargo test --workspace          # testes, sem janela
cargo fmt --all                 # antes de terminar
```

Linha de comando do editor (`src/inicio.rs`): `--projeto <pasta>`, `--versao`,
`--conferir` (valida `projeto.ron`, cenas, prefabs, materiais, shaders, idiomas,
terrenos, vegetação, mapas, fontes, os arquivos que eles citam e a sintaxe dos scripts
sem abrir janela; sai com 0 ou código de erro),
`--novo-projeto <pasta> [--nome X] [--2d | --projeto-modelo <chave>]
[--versionamento nenhum|git|plastic]`, `--projetos-modelo` (lista os modelos, usada
pelo Hub) e `--instalar <pasta>` (copia o próprio
executável para `<pasta>/<versão>/` com um `editor.ron`; use um build release).

Para rede: `--jogo` (abre o projeto como jogo, sem editor), `--hospedar`,
`--servidor` (dedicado, sem janela; o Console sai no terminal), `--entrar
<endereço|código>`, `--apelido`, `--senha`, `--porta` e `--bots N`. O jogo
exportado entende os mesmos, menos `--jogo`.

```sh
cargo run -- --jogo --projeto testes/cartas --hospedar
cargo run -p chronos_rede --bin chronos_encontro -- --porta 41800   # códigos de sala
```

## Mapa do código

| Arquivo | Responsabilidade |
|---|---|
| `src/main.rs` | Executável desktop e ponto de entrada Web (`iniciar_jogo`) |
| `src/lib.rs` | Monta o app (desktop, Web e Android `#[bevy_main]`) e captura de tela automática |
| `src/inicio.rs` | Argumentos da linha de comando e instalação do editor |
| `src/modelos_de_projeto.rs` | Projetos-modelo embutidos no executável (arquivos em `projetos/`) e os testes que os jogam |
| `crates/chronos_ui/src/tema.rs` | Temas claro e escuro (`Paleta`), fontes, cartões, modais, barra sem moldura e `BordaDaJanela::octante()` (compartilhado entre Editor e Hub) |
| `crates/chronos_ui/src/seletor.rs` | Campo de caminho com o seletor de arquivos do sistema (compartilhado entre Editor e Hub) |
| `hub/src/main.rs` | Chronos Hub: telas Projetos e Editores (usa `chronos_ui`) |
| `hub/src/dados.rs` | Listas do Hub e chamadas ao editor, sem interface |
| `hub/src/baixar.rs` | Índice de versões, download, SHA-256 e instalação, sem interface |
| `hub/src/versoes.rs` | Tela "Baixar versões", na aba Editores |
| `src/cena/mod.rs` | `CenaPlugin`, carregamento/gravação, criação/restauração e captura da cena |
| `src/cena/comparar.rs` | Se duas versões da cena são a mesma (cena modificada, desfazer, salvar sem trocar números) |
| `src/cena/formato.rs` | Formato RON da cena (`Cena`, `Objeto`, `Tipo`), leitura, validação e serialização |
| `src/cena/montar.rs` | Criação de malhas, materiais PBR, shaders, luzes e modelos glTF a partir da cena |
| `src/ui.rs` | Interface do jogo (Canvas e elementos) montada em `bevy_ui` |
| `src/fontes.rs` | Fontes da interface do jogo: conferência de `.ttf`/`.otf`, cache de handles, herança, reserva e recarga |
| `src/editor/tipografia.rs` | Seletor de fonte (família e variante) e prévia no Inspetor, nas Configurações e no painel Projeto |
| `src/ui/elementos.rs` | `Aparencia`, `Opcao`, `Direcao` e `Alinhamento` dos elementos |
| `src/ui/interacao.rs` | `Menus`: foco, mouse, teclado, controle, captura de tecla e arrasto |
| `src/ui/ponteiro.rs` | `jogo.ponteiro`, eventos de arrasto e quem fica com o mouse |
| `src/ui/carregamento.rs` | Tela de carregamento na troca de cena |
| `src/opcoes.rs` | Opções do jogador (volume, janela, teclas) e onde ficam |
| `src/salvar.rs` | Salvamentos, pasta de dados e gravação inteira |
| `src/parentesco.rs` | `Pai`: objeto dentro de objeto; o filho segue o pai |
| `src/navegacao.rs` | Área navegável: junta o cenário e atende o `caminho()` |
| `src/navegacao/grade.rs` | Grade de pisos e busca de caminho, só geometria |
| `src/navegacao/agente.rs` | `Nav`: agente, obstáculo, salto e área; o andar dos agentes |
| `src/visual.rs` | `Visual`: céu, luz ambiente, neblina (linear/exp/exp²/atmosférica/altura/volumétrica), bloom avançado, pós-processamento, resolução interna, sombras, rastro, LOD/culling, decals, volumes visuais, sondas, vento/clima, água e luz/efeito 2D; aplica nas câmeras |
| `src/visual/grafo.rs` | Grafo de shader (`*.grafo.ron`): nós, ligações e geração do `.wgsl`; o painel é `src/editor/grafo_shader.rs` |
| `src/visual/compressao.rs` | BC1/BC3 das texturas suaves (`comprimir_texturas`) |
| `src/visual/hlod.rs` | `Visual::hlod`: conjunto parado vira uma malha só ao longe |
| `src/visual/reflexos.rs` | `Visual::reflexos`: SSR da câmera (materiais em *deferred*) |
| `src/visual/ceu.rs` | Panorama, degradê ou cor transformados em cubo |
| `src/visual/texturas.rs` | Imagens dos materiais, modelos e partículas com amostragem configurável (Nearest/Linear/Trilinear/anisotropia/mipmaps/repetição) e cache multi-sampler |
| `src/visual/shader.rs` | Shaders WGSL do projeto: `fn vertice` (pós-skinning + prepass), `fn superficie`, `fn apos_iluminacao` (HDR), `fn superficie_2d` (2D), interpolação affine, `e.vento` e validação com Naga |
| `src/visual/shader_params.rs` | Parser `//@param`, empacotamento std140 (16 slots Vec4 + 4 texturas auxiliares) e ponte Rhai (`definir_parametro`/`ler_parametro`) |
| `src/visual/shader_exemplos.rs` | 18 exemplos funcionais de shaders WGSL da Chronos (13 3D/pós + 5 shaders 2D para sprites/tilemaps) |
| `src/visual/pos_efeitos.rs` | Pós-processamento WGSL ordenável no `Core3d` (Antes/Depois do Tonemapping e Antes da UI) com cor, profundidade e normais |
| `src/visual/resolucao.rs` | Resolução interna independente da janela e da interface (nativa, escala, fixa, proporção, escala inteira, nearest/linear) |
| `src/visual/neblina.rs` | Neblina por altura analítica, volumes locais (caixa/esfera com ruído e movimento) e integração opcional com `VolumetricFog`/`FogVolume` |
| `src/visual/lod.rs` | Sistema de LOD (`ConfigLod`, `ConfigVisibilidade`), `VisibilityRange`, expansão de limites (`Aabb`) e detecção segura de `OcclusionCulling` na GPU |
| `src/visual/decal.rs` | Decals 3D (`ConfigDecal`, `ForwardDecal`) com albedo/normal/emissivo, prioridade e tempo de vida com fade-out suave |
| `src/visual/volume.rs` | Volumes espaciais de pós-processamento e atmosfera por área (`VolumeVisual`, caixa/esfera/global) com interpolação *in-place* |
| `src/visual/sondas.rs` | Light Probes e Reflection Probes (`SondaDeLuz`, `LightProbe`, `ParallaxCorrection`), fallback hemisférico e captura `.hdr` da cena em `assets/sondas/` |
| `src/visual/clima.rs` | Vento global (`VentoGlobal`/`VentoAtivo`), ciclo dia/noite e presets climáticos (`ClimaDinamico`, `PresetDeClima`) com precipitação ligada à câmera |
| `src/visual/agua.rs` | Superfícies de água 3D (`ConfigAgua`, estilos Realista/Estilizado/RetroPsx), ondas acopladas ao vento, espuma via `DepthPrepass` e consulta `altura_da_agua(x, z)` |
| `src/visual/luz_2d.rs` | Iluminação 2D (`Luz2d`: Pontual/Holofote/Ambiente), normal maps, sombras 2D de `MapaDeBlocos`/oclusores e shaders WGSL 2D (`Efeito2d`, `fn superficie_2d`) |
| `src/terreno.rs` | Terreno: relevo, pincéis, camadas, malha; `desenho.rs` mistura as texturas |
| `src/vegetacao.rs` | Vegetação: espécies e mudas; `desenho.rs` desenha |
| `src/sprite.rs` | Sprites 2D (`Tipo::Sprite`): camadas, folha de quadros, animação e variáveis no Play |
| `src/mapa.rs` | Mapa de blocos 2D (`Tipo::MapaDeBlocos`): malha, balde de tinta, retângulos sólidos mesclados |
| `src/guardados.rs` | Arquivos de terreno, vegetação e mapas de blocos na memória |
| `src/trechos.rs` | Fases carregadas aos poucos (`Tipo::Trecho`) |
| `src/luz.rs` | Luz pré-calculada: junta a cena, grava e aplica o atlas |
| `src/luz/assar.rs` | O cálculo na CPU: raios, rebotes e atlas |
| `src/editor/pincel.rs` | Pincéis do terreno, da vegetação, de prefabs e do mapa de blocos |
| `src/mcp/escrita/cenario.rs` | `editar_terreno`, `editar_vegetacao`, `editar_mapa`, `calcular_luz` |
| `src/particulas.rs` | `Particulas`: emissão, relógio, prévia, orientações/billboards, mistura Alfa/Aditivo/Multiplicativo, vento global, rotação e desenho |
| `src/particulas/forma.rs` | Formas de emissão |
| `src/particulas/gpu.rs` | Simulação e desenho de partículas em GPU (compute shader em `RenderGraphSystems::Begin` + vertex pulling em `ShaderBuffer`, fallback automático CPU) |
| `src/particulas/rastro.rs` | `Rastro`: rastros contínuos (trails) independentes para objetos e ossos animados |
| `src/audio.rs` | `Audio` (Fonte de áudio), grupos, mixer, som 3D, transições e os sons do Play |
| `src/audio/faixa.rs` | A fonte que o Bevy toca: volume por ouvido e repetição |
| `src/animacao.rs` | `Animacao`: relógio das animações, eventos, mistura e prévia |
| `src/animacao/maquina.rs` | Misturas por valor, transições, condições e camadas |
| `src/animacao/posar.rs` | Grafos do Bevy com máscaras, pose, `NoOsso` |
| `src/animacao/propria.rs` | Animações de quadros-chave feitas no editor |
| `src/animacao/raiz.rs` | Movimento da raiz, lido do glTF |
| `src/config.rs` | Configurações do projeto e preferências do editor |
| `crates/chronos_rede/` | Rede sem Bevy: protocolo, salas, cliente, QUIC, WebSocket, descoberta, encontro e o programa `chronos_encontro` |
| `src/rede/mod.rs` | `RedePlugin`: a sessão do Play, pedidos dos scripts e a ordem no passo |
| `src/rede/anfitriao.rs` | Quem manda: jogadores, comandos, o que mudou e o que é de cada um |
| `src/rede/seguidor.rs` | Quem entrou: aplica a cena e os retratos, interpola e envia comandos |
| `src/rede/comp.rs` | `NaRede`, `ConfigDaRede`, objetos criados e argumentos da linha de comando |
| `src/rede/pontas.rs` | Qual transporte abre para cada endereço |
| `src/scripts/rede.rs` | API Rhai de rede, `sortear` e `embaralhar` |
| `src/editor/rede.rs` | Painel Rede e as janelas extras do Play |
| `src/editor/inspetor_rede.rs` | Seção Rede do Inspetor |
| `src/arquivos.rs` | Leitura unificada de `assets/` (disco no desktop, `assets.pak` `CPAK` na Web e Android) |
| `src/exportar/mod.rs` | Build do jogo (`Plataforma`, `EstadoDoBuild`, despacho e validação) |
| `src/exportar/windows.rs` | Validação de modelo `.exe`, resolução de executável e build nativo ou cruzado (`cargo-xwin`) |
| `src/exportar/web.rs` | Exportação Web (`wasm32-unknown-unknown`, `wasm-bindgen`, `index.html` e `assets.pak`) |
| `src/exportar/android.rs` | Exportação Android (APK ARM64 via `cargo-ndk` + Android SDK, sem Gradle) |
| `src/exportar/empacotar.rs` | Cópia de assets e empacotamento genérico dos builds desktop |
| `src/exportar/modelos.rs` | Download, conferência SHA-256 e instalação automática dos modelos Web, Android e Windows |
| `src/acoes.rs` | Ações prontas dos eventos e a visibilidade dos objetos |
| `src/jogo.rs` | Play, pausa, velocidade do tempo e scripts em 60 Hz |
| `src/scripts/mod.rs` | Motor Rhai (`Scripts`), execução, hot-reload e ponto de entrada do depurador |
| `src/scripts/entrada.rs` | Entrada (`Comandos`, `Entrada`), estado do objeto (`DoObjeto`), pedidos (`Pedido`) e globais |
| `src/scripts/api.rs` | Registro da API Rhai (`obj`, `jogo`, declarações de variáveis e depurador) |
| `src/logica.rs` | `Logica`: variáveis do Inspetor, grupos e ligações de eventos |
| `src/entrada.rs` | Teclas, mouse, controle, zona morta e o mapa de entrada |
| `src/vibracao.rs` | Vibração pedida pelos scripts; para na pausa e no Parar |
| `src/editor/controle.rs` | Painel Controle: o que cada controle está mandando |
| `src/cursor.rs` | Cursor preso no Play (`travar_mouse`) |
| `src/vigia.rs` | Vigia de `assets/`: avisa o que mudou fora do editor |
| `src/editor/recarregar.rs` | Recarrega o que mudou fora |
| `src/registro.rs` | Registro em arquivo (panics, quadros lentos) e medição |
| `src/fisica/mod.rs` | Componente `Fisica` (Rigidbody, colisores, personagem, juntas, força) |
| `src/fisica/simulacao.rs` | Corpos do Avian no Play, personagem, colisões e gatilhos |
| `src/fisica/personagem.rs` | Character Controller num passo: degrau, descida, rampa |
| `src/fisica/malha.rs` | Triângulos de um Modelo 3D para o Mesh Collider |
| `src/fisica/gerar.rs` | "Gerar colisores" de um modelo |
| `src/fisica/testes.rs` | Simulação sem janela |
| `src/projeto.rs` | Arquivos de `assets/`: criar, listar, importar, excluir; `Material` |
| `src/idioma.rs` | Traduções em `assets/idiomas/*.ron`: fallback, `@chave`, interpolação e recurso `Traducoes` |
| `src/obj.rs` | Conversor nativo de Wavefront `.obj`/`.mtl` para `.glb` na importação |
| `src/console.rs` | Mensagens da aba Console |
| `src/mcp/mod.rs` | Servidor MCP: ligar, desligar, token e o sistema que atende |
| `src/mcp/servidor.rs` | HTTP em `127.0.0.1`, proteção e threads |
| `src/mcp/protocolo.rs` | JSON-RPC e as revisões do MCP |
| `src/mcp/ferramentas.rs` | Lista das ferramentas e as de leitura de arquivo |
| `src/mcp/mundo.rs` | O que as ferramentas leem do mundo |
| `src/mcp/escrita.rs` | Ferramentas que alteram: permissão, recusas, validação e desfazer |
| `src/mcp/escrita/objetos.rs` | `criar_objeto`, `mudar_objeto`, `excluir_objetos` e os componentes |
| `src/mcp/escrita/itens.rs` | `importar_arquivo`, `excluir_arquivo` e prefabs |
| `src/mcp/escrita/cenas.rs` | `abrir_cena`, `salvar_cena`, `desfazer` e `configurar_projeto` |
| `src/mcp/formatos.rs` | `formato_dos_componentes`: campos e exemplo de cada um |
| `src/mcp/importacao.rs` | Pastas que a pessoa liberou para importar |
| `src/mcp/play.rs` | `jogar`, `pausar`, `avancar` e `parar` |
| `src/mcp/arquivos.rs` | Leitura e escrita presas à pasta `assets/` |
| `src/editor/mod.rs` | Painéis encaixáveis, atalhos, barra de status e integração do editor |
| `src/editor/comandos.rs` | Despacho de menus, janelas, comandos, MCP, abertura/salvamento de scripts e saída |
| `src/editor/paineis.rs` | Painéis encaixáveis: arranjo inicial, abrir, fechar e gravar |
| `src/editor/menu.rs` | Barra de menus: desenha e devolve um `Pedido` |
| `src/editor/janelas/mod.rs` | Despacho e tipos dos modais (`Janela`, `Resposta`) e helpers compartilhados |
| `src/editor/janelas/dialogos.rs` | Modais de projeto, cena, importar, confirmação de saída, sobre e conflito de disco/prefab |
| `src/editor/janelas/config.rs` | Modais de Preferências do editor e Configurações do projeto (mixer, entrada, eventos) |
| `src/editor/janelas/build.rs` | Modal de Build do jogo (plataformas e modelos opcionais) |
| `src/editor/janelas/mcp.rs` | Modal de configuração do servidor MCP (Acesso para IAs) |
| `src/editor/janelas/doc.rs` | Modais de Documentação rápida e API dos scripts |
| `src/editor/barra.rs` | Barra de cima, ícones e destaque do Play |
| `src/editor/hierarquia.rs` | Lista de objetos; criar, duplicar, excluir |
| `src/editor/inspetor.rs` | Propriedades do objeto selecionado |
| `src/editor/inspetor_varios.rs` | O mesmo para vários objetos: o que têm em comum |
| `src/editor/inspetor_fisica.rs` | Componentes de física e "Adicionar componente" |
| `src/editor/inspetor_visual.rs` | Céu, neblina, pós-processamento e sombras no Inspetor |
| `src/editor/inspetor_navegacao.rs` | Seção Navegação: agente, obstáculo, salto, área |
| `src/editor/inspetor_particulas.rs` | Seção Partículas e os modelos prontos |
| `src/editor/inspetor_animacao.rs` | Animações no Inspetor: prévia, eventos e quadros-chave |
| `src/editor/animador.rs` | Painel Animador: estados, transições, misturas e camadas |
| `src/editor/arquivos.rs` | Painel Projeto, janelas de criar/excluir, inspetor de arquivos |
| `src/editor/vista.rs` | Câmera do editor, grade, contornos e clique na vista |
| `src/editor/alcas.rs` | Ferramentas: desenho e arrasto das alças (mover, girar, escalar) |
| `src/editor/orientacao.rs` | Gizmo de eixos no canto da vista |
| `src/editor/interface.rs` | Selecionar, mover e redimensionar a interface na aba Jogo |
| `src/editor/icones.rs` | Ícones clicáveis de câmera, luzes e objeto vazio |
| `src/editor/selecao.rs` | `Selecionado` (vários; o último é o principal) |
| `src/editor/inspetor_logica.rs` | Variáveis dos scripts e grupos, no Inspetor |
| `src/editor/eventos.rs` | Aba Eventos: ligar eventos a ações ou funções |
| `src/editor/script/mod.rs` | Painel Script: abas, edição, autocompletar, dobras, marcadores e depurador |
| `src/editor/script/busca.rs` | Busca e substituição em todos os arquivos de script do projeto |
| `src/editor/script/texto.rs` | Funções puras de texto, cursor, seleção, atalhos e operações por linha |
| `src/editor/completar.rs` | Sugestões do autocompletar |
| `src/editor/ajuda.rs` | F1 e visualização formatada da API dos scripts (seções, Markdown e Rhai) |
| `src/editor/tutorial.rs` | Painel Tutorial (Ajuda > Tutorial), com o `docs/tutorial.md` embutido |
| `src/editor/dobras.rs` | Blocos entre chaves e o texto diagramado com eles dobrados |
| `src/editor/realce.rs` | Cores do código Rhai |
| `src/editor/externo.rs` | Abre scripts no editor externo, como alternativa |
| `src/editor/arrastar.rs` | Arrastar arquivos do Projeto para a vista e o Inspetor |
| `src/editor/prefab.rs` | Prefabs (inclusive aninhados): criar, comparar cópias, propagar e impedir ciclos |
| `src/editor/traducoes.rs` | Painel Traduções: tabela de idiomas, chaves e prévia ao vivo |
| `src/editor/desempenho.rs` | Painel Desempenho: gráfico de quadros, FPS, 1% low, P95/P99, GPU real (timestamp), geometria, luzes, partículas, CSV e diagnóstico visual |
| `src/editor/diagnostico.rs` | Modos opcionais de visualização diagnóstica na vista do editor (Wireframe, Normais, Profundidade, UV, Albedo, Rugosidade, Metálico, Emissão, Overdraw, Complexidade etc.) |
| `src/editor/previa_material.rs` | Prévia 3D interativa de materiais no editor (Esfera, Cubo, Plano, luz e fundo) |
| `src/editor/realce_wgsl.rs` | Destaque de sintaxe WGSL, sugestões, referência e localização de linha de erro no editor de shaders |
| `src/editor/extensoes.rs` | Extensões do editor em `assets/extensoes/*.rhai`, menu e execução com desfazer |
| `src/editor/historico.rs` | Desfazer e refazer, da cena e dos arquivos mudados pela IA |
| `src/editor/versionamento.rs` | Painel Versionamento: alterações, diff, commit, ramos, histórico e travas |
| `src/versionamento/mod.rs` | `Provedor` (trait), tipos, detecção, bloqueios, ignorados e binários grandes, sem interface |
| `src/versionamento/comando.rs` | Roda `git` e `cm` sem terminal e com prazo |
| `src/versionamento/git.rs` | Provedor Git |
| `src/versionamento/plastic.rs` | Provedor Plastic SCM (`cm`), com os parsers e o diff |
| `src/versionamento/tarefas.rs` | `Gerente`: operações em outra thread e o retrato do repositório |
| `fontes/` | Noto Sans e Noto Sans Mono (OFL), embutidas em `chronos_ui` |

## Dados

Um projeto é uma pasta com `assets/` (e, ao lado, `build/` e `.lixeira/`). O
repositório também vale como projeto.

```
assets/cenas/*.ron        cenas (a inicial é principal.ron)
assets/materiais/*.ron    cor, texturas, transparência, luz própria, shader
assets/shaders/*.wgsl     shaders dos materiais (só a função `superficie`)
assets/shaders/*.grafo.ron grafos de shader; o `.wgsl` de mesmo nome é gerado
assets/scripts/*.rhai     comportamento dos objetos
assets/audios/*           sons das Fontes de áudio (`.ogg`, `.wav`, `.mp3`, `.flac`)
assets/imagens/*          imagens da interface, texturas, sprites e céu (`.png`, `.jpg`, `.webp`, `.bmp`, `.tga`, `.hdr`)
assets/prefabs/*.ron      prefabs (formato da cena, sem câmera, raiz primeiro; suporta prefabs aninhados)
assets/idiomas/*.ron      traduções por idioma (`nome` e mapa `textos`)
assets/fontes/*.ttf,*.otf fontes da interface do jogo
assets/extensoes/*.rhai   extensões do editor (menu Extensões e MCP `executar_extensao`)
assets/terrenos/*.ron     relevo e camadas de um Terreno
assets/vegetacao/*.ron    espécies e mudas de uma Vegetação
assets/mapas/*.ron        grade, paleta/folha e blocos de um Mapa de blocos 2D
assets/luz/               atlas de luz por cena (`.ron` e `.hdr`), gerado
assets/sondas/            panoramas `.hdr` capturados de sondas de luz/reflexo (`SondaDeLuz`)
assets/modelos/           modelos `.glb`/`.gltf` (`.obj` é convertido para `.glb` ao importar)
assets/projeto.ron        rede (porta, máximo, taxa, encontro…), nome, cena inicial, modo_2d, icone, orientacao_android, idioma_padrao,
                          tipografia_padrao,
                          limite_de_operacoes, gravidade, janela, mapa de entrada, scripts globais, eventos declarados
                          e versão do editor
build/                    saída do build (fora do Git)
.gitignore, ignore.conf   ignorados do Git ou do Plastic (`/build` e `/.lixeira`)
testes/cena.ron           cena fixa dos testes (no formato antigo, de propósito)
testes/2d                 câmera ortográfica, sprites em camadas, animação por folha,
                          tilemap, física 2D e gatilho; `heroi.rhai` anda e pula;
                          as imagens saem de `ferramentas/sprites_de_teste.py`
testes/animacao/          projeto de demonstração da animação (`cargo run --
                          --projeto testes/animacao`); o `boneco.glb` dele sai de
                          `ferramentas/boneco_de_teste.py`, no Blender
testes/animador           mistura, camada, escudo no osso, root motion e cubo
                          animado; `boneco_de_teste.py ... --raiz` gera o modelo
testes/fontes             fonte padrão, várias famílias (`.ttf` e `.otf`),
                          botões, lista e caixa, reserva de glifos e troca por
                          script (teclas 1–4); origem das fontes no `LICENSE`
testes/menus              menu, opções, pausa, salvar, carregar e sair, sem
                          script
testes/navegacao          inimigo que patrulha, persegue e investiga por script
testes/agentes            agentes sem script: patrulha, perseguição, obstáculo
                          móvel, lama com custo, salto e dois tamanhos
testes/mundo              terreno, vegetação, trecho e luz pré-calculada, sem
                          script (Play e ande com a câmera parada: o trecho
                          segue o objeto "Andarilho")
testes/audio              mixer, som 3D, transições e voz abaixando a música,
                          sem script
testes/brilho             bloom, folha de quadros, curvas, formas, rastro e
                          colisão
testes/visual             céu, neblina, sombras, texturas e os shaders, sem
                          script; as imagens saem de
                          `ferramentas/imagens_de_teste.py`
testes/graficos           demonstração PSX HD-Retro completa (G2–G14): texturas
                          pixeladas vs. suaves, shader com vertex snapping +
                          affine + iluminação quantizada + Bayer, GLB animado
                          com materiais individuais por slot, luzes coloridas e
                          tocha oscilante, rastro contínuo, neblina por altura e
                          volume local, bloom, pós-processamento WGSL e toggles
                          por tecla 1–6 com HUD independente
testes/fase2              demonstração gráfica Fase 2 (G17–G21): colunata
                          instanciada com LOD/visibilidade, material mestre com
                          instâncias (musgo, ouro, runa), decals 3D (estáticos e
                          `criar_decal` no Play), volume visual de cripta
                          (teclas 1/2) e sondas de luz/reflexo; imagens geradas
                          por `ferramentas/arte_fase2.py`
testes/ambiente           demonstração G22, G23 e G25: ciclo dia/noite e presets
                          de clima (teclas 1–6), vento global (`e.vento` em
                          bandeira WGSL), lago 3D realista + fonte PSX retrô com
                          espuma e boia flutuando via `altura_da_agua`, e 16 mil
                          partículas simuladas em GPU
testes/luz2d              demonstração G24: masmorra 2D pixel-art com luzes 2D
                          (ambiente, tocha pontual em órbita e holofote ciano),
                          normal maps em sprites e tilemap, sombras 2D dos
                          blocos sólidos e shaders WGSL 2D; arte gerada por
                          `ferramentas/arte_luz2d.py`
testes/grafo              demonstração G26: material com shader feito em grafo
testes/mundos             demonstração G27: cem casas num conjunto HLOD, textura
                          comprimida e limite de envio
testes/reflexos           demonstração G28: chão polido com SSR na câmera
testes/particulas         faísca, traçante e brasa (Espaço atira, F faísca, C lenta)
testes/controle           dois jogadores, cada um com seu controle, e vibração
testes/eventos            gatilho que abre uma porta, sem nenhum script
testes/colisor            caixa de dano num osso e corpo dinâmico côncavo, sem
                          script; o `ponte.gltf` sai de `ferramentas/ponte_de_teste.py`
testes/cartas             vazas para 4 com mãos secretas e bots; as regras são um
                          script global
testes/arena              até 4 bonecos com predição, moeda e um bot, tudo por
                          script
testes/fisica             projeto com escada, paredes e rampas de 30° e 55°; o
                          `percurso.glb` sai de `ferramentas/percurso_de_teste.py`
.lixeira/                 itens excluídos pelo editor (fora do Git)
projetos/                 os projetos-modelo (vazio-3d, vazio-2d, aventura-3d,
                          plataforma-2d), cada um com `LEIA-ME.md` e créditos; a
                          arte sai de `ferramentas/arte_dos_projetos.py`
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
`version` em `Cargo.toml`, `hub/Cargo.toml` e `crates/chronos_ui/Cargo.toml`,
atualize o `README.md` (versão e novidades), faça o commit e envie a etiqueta:

```sh
git tag v0.2.0
git push origin v0.2.0
```

Saem também os `chronos-encontro-*` (o servidor de encontro), os pacotes `chronos-hub-*` (só o Hub, para baixar à mão; sem editor nenhum,
ele instala o mais novo do índice ao abrir),
`chronos-editor-*`, `chronos-modelo-*` (modelos de exportação `web` e `android`,
compilados no job paralelo `modelos`) e o `versoes.ron` (`ferramentas/indice.py`).
O Editor (`Arquivo > Build do jogo`) e o Hub ("Baixar versões") baixam esses
modelos sob demanda direto do índice (`CHRONOS_INDICE` sobrescreve a URL).
Enviar o `main` ou o ramo `ci-versao` só testa e empacota, sem publicar (mudanças
só em documentação não rodam). A execução do `main` guarda as dependências
compiladas em cache, que a etiqueta reaproveita: envie a etiqueta depois que ela
terminar.

## Cena modificada

- Para saber se há mudanças não salvas use `Instantaneo::difere_de` ou
  `equivale` (`src/cena/comparar.rs`), nunca `==`: o arquivo pode ter mais de
  quatro casas, -180 ou outro jeito de escrever o mesmo giro, e a tela não
  guarda isso. Vale no editor, no MCP, no desfazer e na Hierarquia.
- `Cena::conservar` roda antes de gravar: o que não mudou fica com os números do
  arquivo. `ArquivoDaCena::salvo` é o que foi lido ou gravado, sem normalizar.
- Com o clima girando o Sol (`rotacionar_sol`), o giro dele não conta.
- Campo novo que o editor recalcula sozinho entra em `comparar::iguais`.

## Regras da arquitetura

- **Comportamento vem de scripts.** Não crie "papéis" ou tipos de ator fixos em
  Rust; a engine só fornece tempo, entrada e física.
- **Mecânicas do jogo não entram na engine.** O Chronos do GDD (barra, tecla,
  câmera lenta) é o usuário quem monta, com scripts; não o recoloque em Rust.
- O editor altera componentes (`Tipo`, `UsaMaterial`, `UsaScripts`, `Transform`,
  `Fisica`, `Logica`, `Animacao`, `Name`). Quem cria malha, material e luz é `aplicar_tipo`, em `cena.rs`.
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
- O editor instalado não depende do código-fonte: no build para o próprio sistema
  ele copia a si mesmo. Para exportar para Windows a partir do Linux, o editor
  nunca copia o binário Linux: usa um modelo `.exe` validado pela mesma versão
  (`editor.ron` + `chronos_engine.exe` de `chronos-editor-<versão>-windows-x86_64.tar.gz`
  em `~/.config/chronos-engine/modelos/<versão>/windows-x86_64/`, ou escolhido na
  janela Build) ou, quando rodando dentro de `target/`, compila com
  `cargo xwin build --release --target x86_64-pc-windows-msvc` (saída em
  `target/x86_64-pc-windows-msvc/release/chronos_engine.exe`). No Windows em
  release (`windows_subsystem = "windows"`), o jogo não abre console e comandos
  de terminal (`--versao`, etc.) anexam ao console pai só se stdout não vier
  redirecionado.
- Para exportar para **Web** (`Plataforma::Web`, `wasm32-unknown-unknown`), só o
  runtime do jogo é compilado (sem editor, MCP nem vigia). O build gera
  `index.html`, `chronos_jogo.js`, `chronos_jogo_bg.wasm`, `assets.pak` (formato
  `CPAK`, lido via `arquivos.rs`), `assets/` e o marcador `chronos_jogo`. Pelo
  código-fonte usa `cargo build --release --target wasm32-unknown-unknown` com
  `RUSTFLAGS='--cfg getrandom_backend="wasm_js"'` e `wasm-bindgen --target web`
  (`0.2.131`); no editor instalado usa um modelo Web validado da mesma versão em
  `~/.config/chronos-engine/modelos/<versão>/web/`. Salvamentos e opções na Web
  vão para `localStorage`; sirva a pasta via HTTP (ex.: `python3 -m http.server`).
- Para exportar para **Android** (`Plataforma::Android`, `aarch64-linux-android`),
  só o runtime do jogo é compilado como `cdylib` (`libchronos_engine.so`) via
  `cargo ndk -t arm64-v8a --platform 26 rustc --lib --release --crate-type cdylib`
  (ou lido de um modelo `.so` ARM64 validado em
  `~/.config/chronos-engine/modelos/<versão>/android/`). O APK (`NativeActivity`,
  API mínima 26, sem Gradle) é montado com `aapt2`, `zip`/`jar` (`-0` sem
  compressão para o `.so`), `zipalign -p 4` e assinado em debug com `apksigner`
  + `keytool` (`~/.config/chronos-engine/android-debug.keystore`), empacotando
  `assets/` e `assets/assets.pak` (lido pelo `AssetManager` no `#[bevy_main]`).
  Abre em tela cheia (`Theme.NoTitleBar.Fullscreen`) na orientação definida em
  `orientacao_android` (`Horizontal` padrão, `Vertical` ou `Livre`) e compila
  os mipmaps do ícone configurado em `icone` (em `Configurações do projeto`).
  Salvamentos e opções vão para `internal_data_path()`. Toques na tela acionam
  botões/barras/listas nos menus e chegam aos scripts em `jogo.toques` (com
  `nx`/`ny` normalizados de 0 a 1).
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

## Rede

- A engine só dá salas, jogadores, mensagens e sincronização; regra de jogo é
  script. A autoridade é do anfitrião ou do servidor dedicado, e se o anfitrião
  sai a partida acaba.
- `chronos_rede` não usa Bevy. Os sockets ficam em threads próprias; o jogo só
  troca mensagens por filas (`Ponta`), sem bloquear o passo de 60 Hz.
- Ordem do passo: a rede recebe antes dos scripts (`PassoDaRede`) e envia depois
  do `FimDoPasso`.
- Tudo o que chega é conferido: tamanho por mensagem (16 KiB do cliente, 1 MiB
  do servidor), profundidade e itens dos valores, 150 mensagens e 32 KiB por
  segundo por jogador, prazo para entrar e expulsão de quem insiste em pacote
  inválido. O cliente só manda comandos e mensagens; o script confere a jogada.
- Quem entra informa `versao_do_jogo` (cenas, prefabs, scripts, ações e versão da
  engine). Se diferir, é recusado: mude o jogo e todos precisam do build novo.
- Segredo (`definir_privado`) só é enviado ao dono.
- Segurança do caminho: QUIC é sempre criptografado, mas só há certeza de quem
  está do outro lado quando o endereço traz a impressão (`ip:porta#...`, o
  "Copiar convite") ou num nome público de servidor de encontro. O anfitrião
  também ouve WebSocket **sem TLS** (`ws://`), para navegadores na rede local.
  Pelo código de sala o tráfego passa pelo encontro, que consegue lê-lo, segredos
  inclusive: use um encontro em que você confie.
- Objeto sincronizado é o que tem `rede: Some((...))`. No cliente, os scripts
  dele só apresentam (`NO_CLIENTE` em `scripts/mod.rs`); o resto é do anfitrião.
  Objetos criados no jogo têm id a partir de 1.000.000.
- Predição só com Character Controller; os demais corpos são interpolados e, no
  cliente, cinemáticos.
- No navegador só há WebSocket: um endereço simples vira `ws://host:porta`, não
  dá para hospedar (só pelo encontro) nem procurar salas, e uma página `https`
  exige `wss://`.
- Portas: a do jogo (41800, UDP e TCP) e 41801 a 41808 para a descoberta na rede
  local. Pela internet, sem encontro, é preciso abrir a porta no roteador.
- **Jogadores no Play** (painel Rede, `jogadores_no_play` nas preferências): o
  editor hospeda e abre `--jogo --entrar` para os outros, e fecha no Parar.
- O build pede `INTERNET` no Android só se o projeto usa rede
  (`android::projeto_usa_rede`). Build de servidor dedicado (Linux e Windows)
  grava `chronos_servidor` ao lado do jogo.

## Versionamento

- O projeto é a pasta que tem `assets/`. `.git` nela é Git; `.plastic/` é
  Plastic SCM. Um repositório que esteja só numa pasta acima não é detectado.
- Nenhum comando roda na thread da interface: peça uma `Operacao` ao `Gerente`
  (uma por vez). O estado é relido ao abrir o painel, depois de cada operação,
  ao salvar, ao a janela ganhar foco e quando o vigia avisa.
- Trocar ou criar ramo, `pull`/`update` e reverter são recusados no Play e com
  cena ou script não salvos (`versionamento::bloqueio`). Enquanto rodam, o
  editor não salva nem dá Play; depois relê os arquivos (o vigia relê a cena e
  recusa um arquivo inválido, como um com marcas de conflito).
- Reverter guarda na `.lixeira` a versão que seria perdida.
- Operação nova: variante em `Operacao`, método no `Provedor` e, se mudar
  arquivos, entrada em `mexe_no_disco`.
- O Hub não usa este módulo: lê o ramo direto de `.git/HEAD` e
  `.plastic/plastic.selector`.
- Os testes do Git usam o `git` instalado; os do Plastic não usam o `cm`.
- `CHRONOS_PAINEL=Versionamento` abre o painel nas capturas.

## Projetos-modelo e tutorial

- Arquivo novo ou removido em `projetos/<chave>/` muda também a lista em
  `modelos_de_projeto.rs` (um teste compara as duas). Eles são criados por cima
  de um projeto comum: **Arquivo > Novo projeto** ("Começar de"), o Hub e
  `--projeto-modelo`. O Hub pergunta a lista ao editor; com editor antigo, fica
  a escolha 3D/2D.
- Cada modelo tem um teste que o cria, dá Play e joga até o fim por
  `Entradas::simular`. Mecânica de jogo fica nos scripts deles, nunca em Rust.
- `docs/tutorial.md`: capítulos são `## `; o script de um passo vem depois de
  "O arquivo é `scripts/x.rhai`" num bloco `rhai`; todo nome em **negrito** tem
  de existir na interface (entre `**` e `**`, `A » B` é um caminho de menu).
  Testes cobram os dois: `editor/tutorial.rs` e
  `o_jogo_do_tutorial_se_vence_e_recomeca`.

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

## Entrada e controle

- O mapa de entrada aceita teclas, `mouse_*` e as do controle: `controle_a b x y
  lb rb lt rt ls rs start select cima baixo esquerda direita guia c z`,
  `controle_extra1`..`extra16`, `controle_outro<código>` e `lstick_`/`rstick_` +
  `cima baixo esquerda direita`. Gatilhos e analógicos contam como apertados a
  partir de 0,5. Em **Configurações do projeto**, "Capturar" acrescenta o que se
  apertar.
- Os extras são os `BTN_TRIGGER_HAPPY` do Linux (704 a 719). O botão central e os
  traseiros dependem do driver: o Windows (XInput) não os entrega, o Steam pode
  interceptar o central, e sem o aparelho não se confere.
- O tipo do controle (nomes na tela) vem do fabricante USB ou do nome; o que não
  se reconhece vale como Xbox. A posição é o que manda: `controle_a` é sempre o
  de baixo.
- Vagas: o primeiro controle livre é o jogador 1, até 4. Quem desconecta libera
  a vaga; quem chega pega a primeira livre.
- `zona_morta` (padrão 0,15, círculo) fica no `projeto.ron` só se mudada.
- `jogo::juntar_entradas` roda a cada quadro de tela e guarda os toques em
  `Entradas` até um passo de 60 Hz vê-los, uma vez só. Os scripts leem
  `Entradas`, nunca `ButtonInput` direto. Pausado, os toques são descartados.
- Com a janela sem foco, os controles são ignorados. Conectar e desconectar
  aparece no Console.
- O painel **Controle** (menu Janela) mostra ao vivo botões, analógicos e
  gatilhos de cada controle e testa a vibração.
- `vibracao.rs` atende `vibrar()` e para tudo na pausa e no Parar.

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
- `CHRONOS_PERFIL=arquivo.json` grava no `AppExit` um resumo completo de
  `Desempenho` e dos passes ativos `render/*` do `RenderDiagnosticsPlugin` (sem
  custo por quadro; útil com `CHRONOS_SCREENSHOT` para auditorias de desempenho).
- O planejamento e as métricas da Evolução Gráfica Fase 2 (G16–G28) ficam em
  `EVOLUCAO_GRAFICA_FASE2.md`.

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

## Eventos

- Uma `Ligacao` tem `funcao` (chama o script do alvo) ou `acao`
  (`acoes::AcaoPronta`), e `atraso`. Sem atraso ela acontece na mesma rodada de
  `despachar`; com atraso espera em `Scripts` e volta como `Pedido::Disparar`.
- Ação nova: variante em `AcaoPronta`, `modelos`, `executar` e, se tiver
  parâmetro, `eventos::parametros`.
- `Mostrar`/`Esconder` gravam `visivel` nas variáveis do objeto; na interface
  quem lê é `ui.rs`, no mundo é `acoes::aplicar_visibilidade` (o Parar restaura).

## Prefabs

- Cada objeto de uma cópia tem `prefab: Some(DoPrefab { arquivo, parte, no_pai })`.
  A raiz é a parte 0; os de dentro pertencem à raiz mais próxima acima.
- Prefabs aninhados são suportados: quando uma raiz de prefab fica dentro de
  outro prefab, `no_pai` guarda o número de parte dela no prefab pai. Ao criar ou
  propagar, ciclos entre prefabs são detectados e impedidos (`src/editor/prefab.rs`).
- Posição e giro da raiz são de cada cópia; nomes não contam como alteração.
- Ao salvar, se uma cópia mudou desde o último salvamento e difere do arquivo, o
  editor pergunta se as outras mudam. "Alterar todas" propaga primeiro os prefabs
  mais internos, grava o prefab, mescla campo a campo nas outras cópias (o
  personalizado fica) e regrava as outras cenas e prefabs que o contêm.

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

## Elementos, menus e telas

- `Tipo::Botao`, `Barra`, `Marcacao` (caixa de marcar), `Lista` e `Grupo`, além
  de `Imagem` e `Texto`. `e_elemento()` e `e_clicavel()` em `cena.rs`.
- `Grupo` arruma os filhos em linha ou coluna (flexbox): a posição deles é
  ignorada e a ordem é o Z, depois a de criação. `tela_inteira` faz dele uma
  tela; esconder o grupo esconde tudo o que há dentro.
- Elementos clicáveis têm cores de normal, sobre, apertado e desativado
  (`Aparencia`). Funcionam no Play e no build: mouse; setas, direcional e
  analógico movem o foco; Tab passa ao próximo; Enter, Espaço e `controle_a`
  apertam. O que o menu usa não chega aos scripts naquele passo.
- Foco automático (`do_menu` em `ui/interacao.rs`): o menu abre focado e não fica
  sem foco; o mouse assume ao passar por cima e, ao sair, o foco fica onde estava.
- `opcao` liga o elemento a uma opção do jogador (`Volume`, `VolumeDoGrupo(grupo)`, `TelaCheia`,
  `Sincronizacao`, `Resolucao`, `Tecla(ação)`, `Salvamento(n)`, que desativa o
  botão sem salvamento). Sem `opcao`, o valor é do próprio elemento.
- Eventos `ao_clicar` e `ao_mudar`, para ações ou funções.
- Em `logica`: `oculto` (começa escondido), `na_pausa` (continua na pausa) e
  `salva: (posicao, variaveis, visivel)`. Escondido, o elemento só aparece no
  editor enquanto selecionado.

## Mouse na interface

- Quem fica com o mouse: `logica.mouse` (`Padrao`, fora do arquivo; `Bloqueia`;
  `Passa`), no Inspetor em **No jogo » Mouse**. No padrão, `Texto` deixa passar,
  `Grupo` fica quando a opacidade é maior que zero e o resto fica. Vale para
  mouse e toque, não para teclado e controle. A escolha é do objeto, não herda.
- Quem fica recebe `ao_pressionar`, `ao_arrastar` (a partir de 4 pontos),
  `ao_soltar` (mesmo solto fora) e `ao_cancelar_arrasto`, e o clique não vira
  `jogo.mouse` nem ação. Controle desativado fica com o clique e não recebe nada.
- Cancelam: Esc, botão direito, `controle_b`, perder o foco, o elemento sumir,
  o ponteiro deixar de ser do jogo (cursor preso ou fora da vista no editor),
  pausa do editor, carregamento e toque cancelado. Depois, nada vale até soltar.
- `jogo.ponteiro` é o mesmo aperto sem filtro, para scripts de interface;
  `jogo.mouse` é o do jogo, sem o que a interface usou. O que foi engolido não
  deixa `soltou`.
- Os eventos saem de `ui/interacao.rs` como `Pedido::Interface`. `ao_arrastar`
  não é emitido como evento (não se liga na aba Eventos).
- Com o MCP jogando, vale o `mouse` que ele dá (nunca o cursor da pessoa), e
  `clicar` falha se o elemento estiver coberto.

## Fontes da interface

- `Texto`, `Botao`, `Marcacao` e `Lista` têm `tipografia`: um `.ttf` ou `.otf`
  relativo a `assets/`, `"embutida"` (Noto Sans da engine) ou vazio, que herda
  `tipografia_padrao` do `projeto.ron` (Configurações do projeto). Vazio fica
  fora do arquivo. Em `Aparencia`, `fonte` é o **tamanho** das letras.
- Ordem de tentativa, caractere a caractere: a do elemento, a do projeto e a
  Noto Sans. `"embutida"` pula a do projeto. Arquivo ausente ou inválido é
  pulado e avisado uma vez no Console. Fontes do sistema não são usadas.
- Cada arquivo é uma fonte (um `Handle<Font>` em `FontesDoJogo`). Negrito e
  itálico são arquivos separados: o seletor agrupa pela família lida do arquivo
  e oferece a variante. Fonte variável usa só a instância padrão. `.ttc` e WOFF
  são recusados.
- A cada 0,5 s os arquivos em uso são conferidos; um mudado ganha handle novo (o
  Bevy não relê um `Font` alterado). Um que não abre mantém o anterior.
- O tamanho dos textos soltos e dos Grupos é medido de novo; botões, listas e
  caixas mantêm o `tamanho` escolhido, que é a área clicável.
- A tela de carregamento usa a do projeto. A fonte do editor não muda: a prévia
  entra no egui com nome próprio.
- O build copia `assets/` inteiro (e o `assets.pak`), então as fontes vão junto.

## Pausa, saída e carregamento

- A pausa do jogo (`Jogo::pausa_do_jogo`) é outra que a do editor. Param física,
  animação, partículas, agentes, timers, sons e o cursor preso. Continuam a
  interface, os objetos `na_pausa`, os sons deles e os scripts globais; o
  `atualizar` deles recebe `dt` 0 (use `jogo.dt_real`).
- "Sair" fecha o build; no editor, para o Play.
- `carregamento` no `projeto.ron` (Configurações do projeto): ligada, cor,
  imagem, texto e tempo mínimo. A cena é montada de uma vez; a tela cobre a
  troca e espera modelos e imagens, sem barra de progresso.

## Salvamentos e opções do jogador

- Pasta de dados: `chronos-jogos/<nome do jogo>` em `%APPDATA%`,
  `XDG_DATA_HOME` ou `~/.local/share` (`CHRONOS_DADOS` muda o lugar).
- `salvamento_N.ron`: cena, valores globais, `salvar_valor`, o que cada objeto
  marcou em `salva` e os destruídos. Só a cena atual; objetos criados durante o
  jogo não são salvos. Gravação por arquivo temporário e renomeação; um arquivo
  corrompido não é sobrescrito.
- `global.ron`: dados compartilhados entre todos os espaços de salvamento
  (`salvar_global`, `ler_global`, `apagar_global`, `limpar_globais`), com a mesma
  gravação atômica, proteção contra arquivo corrompido e suporte a `localStorage`
  (Web) e pasta interna do Android.
- `opcoes.ron`: volume, tela cheia, sincronização, resolução e teclas trocadas.
  O volume vale na hora; janela, resolução e sincronização só no build. Na Web a
  resolução não vale: o jogo ocupa a página. A
  resolução vale em janela (o Wayland não deixa mudar o modo de vídeo).
- Trocar uma tecla substitui as do mesmo aparelho (teclado/mouse ou controle);
  Esc cancela.

## Áudio

- `Audio` (Fonte de áudio): `arquivo`, `volume` (0 a 2), `repetir`, `ao_iniciar`,
  `grupo` (`Efeitos`, o padrão, `Musica`, `Voz`), `tom` (0.1 a 4, muda também a
  duração), `entrada`/`saida` (segundos) e, no som 3D, `espacial`,
  `distancia_minima`, `distancia_maxima` e `queda` (`Natural`, `Linear`). Os
  campos no padrão ficam fora do arquivo. Um objeto tem uma Fonte só.
- O volume final multiplica: fonte, `volume_do_som`, entrada/saída, mixer do
  projeto (`mixer` no `projeto.ron`), mixer do jogo (`Mesa`, que scripts e
  eventos mudam e o Parar zera), grupo e volume geral das opções do jogador.
- Som 3D: quem ouve é a câmera da cena. O volume cai entre as distâncias e o
  lado vira panorama (até 90%). Não há HRTF nem efeito de frente e trás, cima e
  baixo, parede ou Doppler. O arquivo vira mono. Na interface não vale.
- Não use `spatial` nem `PlaybackMode::Loop` do Bevy: o panorama do rodio é
  quase inútil e o laço dele grava as amostras com o volume da primeira volta.
  `faixa::Faixa` cuida dos dois.
- Transições usam tempo real (a câmera lenta não as muda) e param com o som na
  pausa. A troca de cena corta tudo, sem saída.
- Destruído o objeto, o som que repete para; o outro termina onde estava.
- "Ao iniciar" vale uma vez para cada fonte que aparece no Play: as do começo e
  as de objetos criados depois (`criar`, Trecho, rede). Na troca de cena, valem
  as da cena nova.
- Som avulso (`tocar_audio`): `Pedido::SomAvulso` » recurso `Avulsos` » um `Som`
  sem `dono`. É 2D, toca uma vez, não dispara `ao_terminar_som` e não se para
  por script (Parar, troca de cena ou o fim). Na pausa do jogo, só segue com
  `na_pausa`; com `manter_na_troca`, atravessa a troca de cena. No máximo 64 ao
  mesmo tempo: os pedidos a mais são ignorados.
- É local: só soa na máquina que rodou o script. Nada vai pela rede.
- No Play, a ferramenta MCP `estado` traz `sons`: quem toca (`objeto` é nulo e
  `avulso` é verdadeiro no som avulso), arquivo, grupo, volume, cada ouvido,
  tom e se está saindo.

## Modelos 3D

- `Tipo::Modelo` carrega a cena 0 do arquivo, sem as câmeras e luzes dele, como
  filhos (`ChildOf`) do objeto. Esses filhos não têm `NaCena`.
- O `AssetPlugin` aponta para a pasta do projeto.
- `Limites` é a caixa medida das malhas; clique e contorno usam ela.
- Colisor pela malha: veja Física.

## Animação

- Campo `animacao: Some((...))` do objeto (opcional): `inicial`, `transicao`
  (segundos), `tempo_real` e `clipes`, pelo nome da animação:
  `"atacar": (repetir: false, velocidade: 1.0, eventos: [(nome: "golpe",
  quadro: 18, ate: Some(26))])`. Sem ajuste, a animação repete em velocidade 1.
- Quadro é 1/60 s da animação. Com `ate`, o evento é uma janela: emite `nome` ao
  abrir e `nome:fim` ao fechar, também quando é interrompida.
- A engine conta o tempo no `FixedUpdate` (`animacao::avancar`) e só posiciona o
  `AnimationPlayer`, sempre pausado, em `posar`. Não use `AnimationTransitions`
  nem os eventos do `AnimationClip`.
- Uma animação pedida no quadro N está no quadro 0 dele; o evento do quadro q sai
  no quadro N+q do jogo. Os pedidos são atendidos entre as rodadas de
  `despachar`; o que se emite ali é entregue no mesmo quadro.
- Os nomes e durações (`Clipes`) só existem com o modelo carregado; até lá o
  relógio espera e os pedidos ficam na fila.
- Sem animação, os ossos voltam à pose do arquivo (`PoseOriginal`). Fora do Play
  o editor mostra o começo da inicial, ou a prévia do Inspetor (`Previa`), que
  não altera a cena.
- Outros campos (`src/animacao/`): `proprias` (quadros-chave; valores em relação
  ao começo, aplicados como diferença ao `Transform`, sem prévia no editor),
  `misturas` e `transicoes` e `camadas` (`maquina.rs`), `movimento_da_raiz` e
  `posicoes` (caixas do Animador). Estado é uma animação ou mistura; não há
  entidade de estado.
- Uma transição precisa de condição ou `ao_terminar`; `de` vazio é qualquer um,
  `para` vazio desliga a camada. São decididas em `avancar`, a cada passo.
- Camada: até 5 por objeto, por máscara de ossos no `AnimationGraph` (`posar.rs`);
  a que não repete some ao acabar. Só a base emite o movimento da raiz.
- Movimento da raiz (`raiz.rs`) lê o glTF direto: o osso mais alto que a
  animação desloca fica no lugar e o objeto anda no plano. Só deslocamento, sem
  giro. Num Character Controller ou Rigidbody a posição é escrita no `Transform`.
- `no_osso: Some((osso: "mao", posicao: (..), giro: (..)))`: o objeto, dentro
  (`pai`) de um Modelo, segue o osso. No Play usa a pose do quadro de tela
  anterior. A posição e o giro dele não vão para o arquivo.
  É a base para prender armas e caixas de dano.

## Partículas

- Campo `particulas: Some((...))` em qualquer objeto. `outros: [(...)]` são os
  demais emissores do mesmo objeto; `nome` serve ao `rajada_de`. Faísca,
  Traçante e Brasa são só valores de partida.
- `emissao`: `Esfera` (padrão), `Cone`, `Caixa(tamanho)`, `Anel` ou `Malha`
  (superfície do próprio objeto, parada como no arquivo) — `forma.rs`.
- Aparência: `textura` (imagem de `imagens/`), `amostragem` (Nearest/Linear/Trilinear/mipmaps),
  `material`/`shader` opcionais, `folha` (colunas, linhas), `quadros_por_segundo`,
  `quadro_inicial_aleatorio`, `orientacao` (`BillboardEsferico`, `BillboardCilindrico`,
  `PelaVelocidade`, `FixoNoMundo`), `rotacao_inicial`, `velocidade_angular`,
  `alongamento_velocidade`, `cor_variacao`, `mistura` (`Alfa`, `Aditivo`, `Multiplicativo`),
  `suavizar_intersecao`, `bloom_explicito`, `curva_de_tamanho`, `curva_de_cor` e `rastro`.
- Rastros contínuos independentes (`particulas/rastro.rs`, salvos em `Visual::rastro`):
  suportam 2 pontos (objetos ou ossos animados, ex.: guarda e ponta de espada) ou fita
  centrada por largura, curvas de largura/cor, textura, emissão HDR, bloom explícito e
  controle por Rhai (`obj.rastro_ativo`).
- Bloom: controlado em `Visual::bloom` na câmera (intensidade, limiar, suavidade,
  dispersão, frequências, qualidade mip, escala, composição e modo seletivo `Luminosidade`
  ou `Explicito`), com fallback automático a `ConfigDoProjeto::brilho_ao_redor` para projetos antigos.

## Visual

- Campo `visual: Some((...))` do objeto. Na **Camera**: `ortografica`, `ceu`,
  `ambiente`, `neblina` (Linear, Exponencial, ExponencialQuadratica, Atmosferica,
  `altura` por altura analítica e `volumetrica` opcional desligada por padrão),
  `pos`, `bloom` (`ConfigBloom`), `efeitos_pos` (pilha ordenável de shaders WGSL
  no `Core3d`), `resolucao_interna` (`Nativa`/`Escala`/`Fixa` com upscaling
  `Nearest`/`Linear` e UI independente em resolução nativa) e `qualidade`
  (mapa do Sol, mapa pontual, filtro Duro/Suave/Temporal e cascatas).
- Em luzes (`Sol`, `LuzPontual`, `Holofote`): `cor` RGB, `ligada`, `raio`,
  `angulo_interno` e `sombra` (`ligada`, `distancia`, `vies`, `vies_profundidade`,
  `vies_normal`), tudo editável em tempo real por Rhai sem recriar componentes.
- Em objetos/modelos 3D: `amostragem`, `materiais_do_modelo` (substituição por
  nome/`#indice` de slots GLB), `parametros_material` (sobrescritas individuais),
  `projetar_sombras`, `receber_sombras`, `bloom_explicito`, `rastro` e `volume_de_neblina`.

### Materiais e shaders

- Materiais `.ron` funcionam em formas 3D e modelos `.glb`/`.gltf` (global ou por slot
  em `Visual::materiais_do_modelo`), com prévia 3D no editor (`previa_material.rs`),
  amostragem configurável (`Padrao`/`Pixelado`/`Suave`/`Personalizado`, global e por mapa),
  PBR completo (`refletancia`, `cor_especular`, `intensidade_normal`, `intensidade_oclusao`,
  `cor_emissiva_hdr`, `faces`, `modo_transparencia`, `rotacao_uv`, `canal_uv`,
  `receber_neblina`, `receber_sombras`, `projetar_sombras`, `vies_profundidade`,
  `intensidade_affine`, `expansao_culling`, `bloom_explicito`) e `parametros_nomeados`.
- Shaders de material (`shaders/*.wgsl`, WGSL puro sem `import`/`@group`):
  - `fn vertice(e: EntradaVertice, v: Vertice) -> Vertice` (opcional, pós-skinning/morph,
    com suporte a `prepass_shader` para sombras/profundidade e `v.usar_clip` para vertex snapping).
  - `fn superficie(e: Entrada, s: Superficie) -> Superficie` (pré-iluminação PBR).
  - `fn apos_iluminacao(e: Entrada, r: Iluminacao) -> Iluminacao` (opcional, pós-PBR em HDR linear).
  - `//@param nome: tipo = padrao [min..max passo=p] "desc" @categoria "Cat" @ordem N`
    (float, int, bool, vec2, vec3, vec4, cor, cor_rgba, textura, enum; até 16 slots Vec4 e 4 texturas auxiliares).
- Shaders de pós-processamento (`fn efeito(e: EntradaPos) -> vec4<f32>`): rodam no `Core3d`
  em `AntesDoTonemapping`, `DepoisDoTonemapping` ou `AntesDaInterface`, com `cor_da_cena(uv)`,
  `profundidade(uv)` e `normal_da_cena(uv)`. A UI (`ui_pass`) permanece fora por padrão.
- `shader::conferir` (Naga) valida antes da GPU com número de linha; o editor WGSL traz destaque,
  numeração de linhas, autocompletar, referência e 18 exemplos originais (`shader_exemplos.rs`).

### Grafo de shader, HLOD, compressão e reflexos

- O `.wgsl` de um grafo começa com `grafo::CABECALHO`; sem essa linha, nunca é
  sobrescrito. **Janela > Grafo de shader** edita; `--conferir` e o MCP compilam.
- `visual.hlod` (distância e folga): só no Play, sem texturas, e deixa de fora
  quem tem script, física, animação, eventos, LOD ou visibilidade próprios.
- `comprimir_texturas` e `envio_por_quadro_mb` no `projeto.ron`
  (Configurações do projeto). `.ktx2` é aceito como imagem e usado como está.
- Trechos são lidos e têm os modelos pedidos a 1,6 × o raio.
- `visual.reflexos` (câmera): SSR, desligado por padrão, sem WebGL 2; liga
  *deferred* e desliga o MSAA. Materiais com shader do projeto não refletem. O
  SSR do Bevy erra num recorte da janela: na vista do editor a cena passa pela
  imagem da resolução interna, e a câmera do editor não recebe o efeito.
- `atualizar_resolucao_interna` precisa rodar antes de `CameraUpdateSystems`,
  que recorta o `viewport` para caber na imagem.

## Terreno e vegetação

- `Tipo::Terreno(arquivo)` e `Tipo::Vegetacao(arquivo)`; os dados ficam no
  arquivo, não na cena. Com `arquivo` vazio o editor cria um. Duas cópias do
  objeto dividem o arquivo.
- Relevo: quadrado centrado no objeto, `resolucao` 65, 129, 257 ou 513, até 4
  camadas com pesos por vértice. Não faz caverna nem parede vertical. Giro em
  volta de X ou Z funciona para desenhar, mas os pincéis supõem o terreno em pé.
- Vegetação: até 20000 mudas por objeto; espécie é um modelo ou uma forma
  simples. `colisor` faz um tronco; `distancia` some de longe. Sem vento.
- Pincéis no Inspetor do objeto: botão esquerdo pinta, Shift inverte, Esc sai.
  Cada traço é um passo do desfazer e grava o arquivo. O pincel "Objetos"
  espalha um prefab como objetos comuns.
- Terreno e troncos entram na física (malha) e na navegação.
- `CHRONOS_PINCEL=elevar|pintar|plantar|objetos` escolhe o pincel nas capturas.

## Trechos (fases carregadas aos poucos)

- `Tipo::Trecho(cena, raio, alvo)`: no Play, os objetos de `cena` entram quando o
  alvo (nome de objeto; vazio é a câmera) chega a `raio` metros no plano, e
  saem a `raio * 1.15`. Posições relativas à posição do Trecho (sem giro nem
  escala). Câmera, Sol e outros Trechos da cena carregada são ignorados.
- O arquivo é lido em outra thread; entram 100 objetos por passo (no primeiro
  passo do Play, todos). Nome repetido ganha número. O que é destruído não volta
  enquanto durar o Play; o resto volta como no arquivo.
- Não entram nos salvamentos, não mostram prévia no editor e não têm luz
  pré-calculada. Modelos e imagens são carregados na primeira entrada.

## Luz pré-calculada

- Só a luz indireta (céu, ambiente e rebatida) vai para o atlas; Sol, lâmpadas
  e sombras continuam em tempo real. Calcula-se no Inspetor da câmera, com o
  jogo parado, numa thread à parte.
- Recebem luz: formas, terrenos e **modelos `.glb`/`.gltf` estáticos sem esqueleto**
  (`SkinnedMesh` ausente) cujas primitivas possuam segundo canal UV (`TEXCOORD_1`)
  válido (verificado por `luz::validar_uv2`: existência, faixa `[0,1]`, área e detecção
  de sobreposição). Primitivas sem UV2 válido geram aviso no editor e continuam
  participando como oclusoras e rebatedoras de luz. Personagens animados e objetos móveis
  nunca recebem lightmap estático. Luzes coloridas entram com sua cor linear no cálculo.
- Cada entrada guarda uma chave (transformação, forma, relevo): objeto mudado
  perde o lightmap e o editor avisa. Mudar o Sol, o céu ou outro objeto não é
  percebido: calcule de novo.
- Onde há lightmap, a luz ambiente e a difusa do céu são desligadas (já estão
  nele). Atlas de até 4096 x 4096; até 1024 pontos por lado de um objeto.

## Física

- Um campo só na cena, `fisica: Some((...))`, com tudo do objeto.
- Em projetos 2D (`modo_2d: true`) ou em `Sprite` e `MapaDeBlocos`, a física usa
  o mesmo `avian3d` preso ao plano XY (`z = 0`, rotação só em Z), preservando o
  `z` visual das camadas; o `MapaDeBlocos` mescla os blocos sólidos em retângulos.
  Um `Personagem` sem gravidade em 2D desliza livremente em XY (jogos top-down).
- Os corpos do Avian são entidades separadas, criadas no Play e descartadas no
  Parar. Nunca ponha componentes do Avian nos objetos da cena.
- O Avian roda no schedule `PassoDaFisica`, chamado em `FixedUpdate`, então
  pausa, "Quadro" e câmera lenta (velocidade relativa) valem para ele.
- Ordem do quadro: montar, scripts, mover (e personagens), física, devolver,
  avisar colisões.
- Colisor sem Rigidbody é estático, ou cinemático se o objeto tem script
  (atravessa paredes; para andar com colisão use Character Controller).
- Mesh Collider em Modelo usa os triângulos de todas as partes (`Malhas`), com
  a malha parada (não segue animação). Sem `convexa` é exata (cenário); em corpo
  dinâmico vira o casco. O padrão ao adicionar num modelo é `convexa: false`.
- Até o arquivo de um modelo desses carregar, `Jogo::esperando_modelos` segura o
  passo (scripts e física). Arquivo com problema avisa no Console e não trava.
- Character Controller usa `move_and_slide` (em `personagem.rs`). `degrau`
  (padrão 0,3; fora do arquivo se não mudado) é o que ele sobe andando e o que
  acompanha na descida. Superfície acima de `inclinacao_maxima` vale como parede
  quando ele anda; a quina de um degrau conta pela superfície de cima.

### Colisores de modelos e caixas de dano

- **Gerar colisores** (`fisica/gerar.rs`): uma caixa, uma por parte (malha do
  arquivo), malha exata, casco convexo ou várias partes convexas
  (`Forma::Decomposta`, VHACD do Parry; segue o côncavo em corpo dinâmico, mas é
  uma aproximação e custa para calcular no começo do Play). Troca os sólidos e
  mantém os gatilhos. Pede-se no Inspetor (Colisores do modelo) ou ao importar:
  a escolha fica em `colisores_de_modelos` no `projeto.ron` e vale ao arrastar o
  modelo para a cena. `PedeColisor` espera o arquivo carregar.
- Caixa de dano: objeto com `no_osso`, `pai` no modelo e colisor `gatilho`
  (Inspetor do modelo, **+ Caixa de dano num osso**). Sem Rigidbody é
  cinemático, vai direto à posição do osso (a do quadro anterior) e só é montado
  depois de posto nele (`NoLugar`). Não acerta quem tem o mesmo topo: o
  ancestral mais alto com física (o modelo e a cápsula que o carrega).
- `Colisor::desligado` começa fora da física. Liga e desliga com as ações
  "Ligar colisor"/"Desligar colisor" (ex.: nos eventos `golpe` e `golpe:fim` da
  animação) ou `obj.colisor_ligado`; vale para todos os colisores do objeto e
  volta no Parar. Desligado, não avisa toques nem é visto pelo `raio()`.

## Navegação

- A área é uma grade de pisos (vários por coluna) tirada do cenário parado:
  colisores sólidos sem Rigidbody nem script, ou de Rigidbody estático
  (`navegacao::e_cenario`). Nada é gravado em arquivo.
- As medidas do inimigo ficam em `navegacao`, no `projeto.ron` (só se mudadas),
  em Editar > Configurações do projeto. Valem para todos.
- `navegacao::preparar` entrega o cenário aos scripts no primeiro passo do Play
  e na troca de cena; a grade só é calculada no primeiro `caminho()`. O que se
  move ou é criado depois não recorta a área.
- Não há descida automática de beirais: salto e descida são ligações postas à
  mão.
- **Janela > Área navegável** desenha a grade na aba Cena; no Play mostra o
  último caminho pedido pelo objeto selecionado.

### Agentes, obstáculos, saltos e áreas

- Um componente só no objeto, `navegacao: Some((...))` (`Nav`): `agente`,
  `obstaculo`, `salto` e `area`, todos opcionais. **Adicionar componente >
  Navegação**.
- `Agente`: `destino` (`Parado`, `Objeto(nome)`, `Ponto(x,y,z)` ou
  `Patrulha`), `patrulha` (nomes de objetos) com `espera`, `velocidade`,
  `parada`, `raio`, `altura`, `desviar` e `girar` (vira o +Z, a frente dos
  modelos glTF). Cada tamanho tem a própria grade, calculada quando usada.
- Anda depois dos scripts e antes da física (`PassoDosAgentes`). Com Character
  Controller muda só `x` e `z` (a altura é dele, fora dos saltos); sem ele,
  escreve a posição sobre a grade. Sem Rigidbody, o colisor dele é cinemático.
  Agentes e obstáculos não entram no cenário da grade.
- `obstaculo`: os colisores sólidos (sem eles, a caixa do objeto) fecham os nós
  a cada passo, sem refazer a grade. Desligar o colisor o tira.
- `salto` (`ate`, `ida_e_volta`, `altura`): liga o objeto a outro; o agente
  percorre um arco. `area` é o multiplicador do custo dentro da caixa do objeto
  (num vazio, a escala); com mais de uma, vale a maior. Só encarece ou barateia,
  não proíbe (para isso, um obstáculo).
- O destino pedido por script ou ação vale até o Parar (`DoObjeto::destino`) e o
  `caminho()` dos scripts também vê obstáculos, áreas e saltos.
- O desvio é local: cada um contorna pela própria direita. Numa passagem
  estreita com muita gente eles podem se apertar ou ficar esperando.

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
`ler_arquivo`, `ler_console`, `erros_dos_scripts`, `capturar_vista`,
`api_dos_scripts`, `formato_dos_componentes` e `estado_da_rede` (dos segredos, só
os nomes das chaves).

Alteram: `criar_objeto`, `mudar_objeto`, `excluir_objetos`, `criar_prefab`,
`escrever_arquivo`, `editar_arquivo`, `importar_arquivo`, `excluir_arquivo`,
`abrir_cena`, `salvar_cena`, `desfazer`, `configurar_projeto`,
`editar_terreno`, `editar_vegetacao`, `editar_mapa`, `executar_extensao`,
`calcular_luz` e `exportar_jogo` (os dois últimos rodam em segundo plano, sem
entrar no desfazer; `exportar_jogo` (aceita `servidor`) grava só dentro de `build/` e, com
`baixar_modelo`, busca o modelo oficial; acompanhe em `estado.build`).

Controlam o Play: `jogar`, `pausar`, `avancar` e `parar`.

`criar_objeto` e `mudar_objeto` levam os componentes inteiros (física,
animação, partículas, navegação, visual, eventos, variáveis, osso, áudio,
material, scripts e rede); os formatos saem de `formato_dos_componentes`.

### Importar de fora do projeto

Na janela do MCP a pessoa adiciona pastas pelo seletor do sistema; a lista
começa vazia a cada abertura. `importar_arquivo` só copia imagem, som, fonte e
modelo 3D de dentro delas, recusa ocultos, `..`, links que saem da pasta e arquivo
grande demais, e não substitui nada. `listar_arquivos` com `importaveis` mostra
o que há.

### Fora do MCP

Criar projeto (use `--novo-projeto`); ligar o MCP e permitir alterações;
preferências, tema, painéis e seleção; editar durante o Play; pontos de parada;
descartar cena não salva; controle físico e vibração.

### Play

- Usam a permissão **Permitir alterações**, escrevem "IA: ..." no Console e não
  entram no Ctrl+Z.
- `jogar` (`pausado`) é o botão de Play, mas recusa com script não salvo (a IA
  não salva), janela aberta ou arrasto. Os outros três valem também num Play que
  a pessoa iniciou, e não olham o editor ocupado.
- `pausar` alterna, ou segue `pausado`. `avancar` (`quadros`, 1 a 120) só com o
  jogo pausado, um por vez; `quadros_avancados` é menor se algo o interrompeu.
  `segurar`, `mouse` e `clicar` jogam sem tocar no teclado nem no mouse da
  pessoa (`Entradas::simular`): o que se segura vale até o `avancar` seguinte.
- `capturar_vista` com `aba` ou `foco` muda a vista só durante a captura.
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
- Escrita só em `.ron`, `.rhai` e `.wgsl` dentro de `assets/`. Para substituir, a
  `versao` que o `ler_arquivo` devolve. `.ron` inválido é recusado; script com
  erro de sintaxe é gravado e a resposta traz o erro (shader também).
- A cena aberta não se escreve como arquivo (o próximo salvamento apagaria);
  use as ferramentas de objeto. O `projeto.ron` não pode ser excluído.
- Mudar um prefab atualiza as cópias na cena aberta (sem salvar) e nas outras
  cenas, como o "Alterar todas".
- Excluir arquivo manda para a `.lixeira`.
- `mudar_objeto` muda o `tipo` só dentro do mesmo tipo (tamanho, cor, texto,
  opções); não transforma uma caixa em esfera.
- `configurar_projeto` muda o `projeto.ron` (nome, cena inicial, gravidade,
  janela, ações, eventos, carregamento…); é um passo do Ctrl+Z.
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

### Ciclo de vida e objeto

Os scripts usam **Rhai**. Cada objeto pode ter vários scripts, executados na ordem da lista do Inspetor.

```rhai
fn ao_iniciar(obj) { obj }         // roda uma vez, antes do primeiro atualizar
fn atualizar(obj, dt, jogo) {      // atualizar(obj, dt) também vale
    obj                            // sempre devolva o obj
}
fn ao_destruir(obj) { obj }        // roda quando o objeto é destruído
```

- **Transform de `obj`**: `x`, `y`, `z` (posição) e `rot_x`, `rot_y`, `rot_z` (rotação em graus, ordem YXZ).
- **Estado do objeto**: campos atribuídos em `obj` (ex.: `obj.vida = 100`) persistem até o **Parar** e são compartilhados entre os scripts do mesmo objeto. Variáveis locais (`let`) somem ao fim da função.
- **Tempo**: `dt` é o delta do mundo já multiplicado pela escala do tempo; `jogo.dt_real` é o tempo real (ideal para câmera e controles que não devem desacelerar).
- **Câmera lenta e desempenho**: `escala_do_tempo(0.3)` ajusta a velocidade do mundo (0.05 a 5; volta a 1 em cada Play); `jogo.escala` lê o valor atual; `jogo.fps` informa os quadros por segundo.
- **Mapas somente leitura**: `jogo.tecla`, `jogo.mouse`, `jogo.objetos`, `jogo.controle`, `jogo.acao` e outros mapas de `jogo` não podem ser alterados. Para guardar dados, use `obj` ou `jogo.global`.
- **Outros objetos**: `jogo.objetos["Nome"].x` (também `y` e `z`) lê a posição no início do quadro.

### Variáveis do Inspetor

Declare `fn variaveis()` para expor campos editáveis no Inspetor. Cada chave vira um campo `obj.<nome>` no Play.

```rhai
fn variaveis() {
    #{
        passo: 2.0,                         // número, texto ou verdadeiro/falso
        vida: faixa(100, 0, 100),           // barra: (valor, mínimo, máximo)
        modo: opcoes("parado", ["parado", "seguindo"]),
        tinta: cor(200, 120, 40),
        alvo: objeto("Jogador"),            // seletor de objetos da cena
        bala: arquivo("prefabs/bala.ron"),  // seletor de arquivos do projeto
    }
}
```

### Entrada (teclado, mouse, toque e ações)

- **Ações do mapa de entrada** (`Editar > Configurações do projeto`): valem para teclado, mouse e controle. Use `jogo.acao.pular` (segurada), `jogo.apertou_acao.pular` (quadro do aperto), `jogo.soltou_acao.pular` (quadro da soltura) e `jogo.valor.frente` (0 a 1; teclas valem 1, analógicos e gatilhos são graduais).
- **Teclado direto**: `jogo.tecla.` (segurada) e `jogo.apertou.` (só no quadro do aperto). Aceita letras, `0` a `9` (em `jogo.tecla["1"]`), `espaco`, `shift`, `ctrl`, `alt`, `enter`, `tab`, `esc`, `cima`, `baixo`, `esquerda` e `direita`.
- **Mouse e mira no mundo**: `jogo.mouse` traz `x`, `y` (na vista do jogo), `dx`, `dy` (movimento do quadro), `rolagem`, `esquerdo`, `direito` e `meio`; `jogo.vista` traz `largura` e `altura` lógicas da vista do jogo em pixels. Para projetar o cursor da câmera para o mundo (perspectiva ou ortográfica, na aba Jogo ou em janela própria), use:
  - `mouse_no_chao()` ou `mouse_no_chao(altura)`: devolve `#{ x, y, z }` onde o raio do mouse cruza o plano horizontal `y = altura` (padrão `0.0`), ou `()`.
  - `mouse_2d()` ou `mouse_2d(z)`: devolve `#{ x, y, z }` no plano frontal `z` (padrão `0.0`, ideal para jogos 2D), ou `()`.
  - `raio_do_mouse()` e `raio_da_tela(x, y)`: devolvem `#{ ox, oy, oz, dx, dy, dz }` (origem e direção unitária saindo da câmera), ou `()`. Podem ser passados direto para `raio()`.
- **Cursor preso**: `travar_mouse(true)` prende e esconde o cursor para `jogo.mouse.dx/dy` girar a câmera sem sair da janela (`travar_mouse(false)` solta). No editor vale só no Play da aba Jogo. **Esc** solta, e um clique no jogo prende novamente (esse clique não chega ao script). Também solta ao pausar, parar, num ponto de parada ou ao perder foco. Preso, os painéis não recebem cliques e `jogo.mouse.x/y` aponta o centro da vista. Pode ser chamado todo quadro sem desfazer o Esc.
- **Botões do mouse**: `jogo.mouse.esquerdo` (segurado), `jogo.mouse.apertou.esquerdo` e `jogo.mouse.soltou.esquerdo` (também `direito` e `meio`). São os do jogo: o clique que a interface usou não aparece. Para a interface, use `jogo.ponteiro` (veja "Arrastar e soltar").
- **Toque (celular/touchscreen)**: `jogo.toques` lista os toques ativos ou recém-soltos com `id`, `x`, `y` (pixels), `nx`, `ny` (normalizados de 0 a 1), `dx`, `dy`, `comecou` e `terminou`. Toques também acionam botões, barras e listas dos menus.

```rhai
let mover_x = jogo.valor.direita - jogo.valor.esquerda;
if jogo.apertou_acao.pular {
    // pula no quadro do aperto
}
```

### Controle, jogadores e vibração

`jogo.controle` combina todos os controles conectados. Cada item de `jogo.controles` (índices `0` a `3`) isola um controle com `acao`, `apertou_acao`, `soltou_acao` e `valor`. No Inspetor, **Jogador > Controle** vincula o objeto a um jogador específico (o jogador 1 também recebe teclado e mouse). A vibração para automaticamente na pausa e no Parar.

```rhai
jogo.controle.conectado             // true quando há controle ativo
jogo.controle.lx; jogo.controle.ly  // -1 a 1 (Y para cima, sem zona morta)
jogo.controle.rx; jogo.controle.ry  // analógico direito (-1 a 1)
jogo.controle.lt; jogo.controle.rt  // gatilhos (0 a 1)
jogo.controle.a                     // segurado; também apertou.a e soltou.a
// botões: a b x y lb rb ls rs start select cima baixo esquerda direita
jogo.controle.apertou.guia          // também c, z e extra1..extra16
jogo.controle.nomes.a               // rótulo físico (ex.: "Cruz (baixo)")
jogo.controle.tipo                  // "xbox", "playstation" ou "nintendo"
jogo.controles[1].acao.pular        // jogador 2 (índice começa em 0)
vibrar(0.7, 0.3);                   // força (0 a 1) e duração em segundos
vibrar_jogador(2, 1.0, 0.5);        // vibra só o jogador 2 (1 a 4)
parar_vibracao();
```

### Física e colisões

Propriedades físicas em `obj`: `vx`, `vy`, `vz` (ler ou definir velocidade), `forca_x/y/z`, `impulso_x/y/z`, `torque_x/y/z` (valem só no quadro), `no_chao` (personagem), `teleportar = true` (move personagem sem colidir) e `obj.colisor_ligado = false` (desativa os colisores até o Parar; `true` reativa). No **Character Controller**, alterar `x/y/z` anda com colisão e `vy` controla o pulo.

```rhai
fn ao_colidir(obj, outro, jogo) { obj }         // jogo é opcional
// também: ao_continuar_colisao, ao_sair_colisao,
//         ao_entrar_gatilho, ao_ficar_gatilho, ao_sair_gatilho

let hit = raio(x, y, z, dx, dy, dz, alcance);
if hit != () {
    // hit.nome, hit.distancia, hit.x, hit.y, hit.z, hit.nx, hit.ny, hit.nz
}
```

### Interface e menus

Em elementos de UI (`Imagem`, `Texto`, `Botao`, `Barra`, `Marcacao`, `Lista`), as alterações duram até o Parar:

- **Aparência**: `obj.texto = "Vida " + obj.vida`, `obj.preenchimento = 0.5` (0 a 1, barra da `Imagem`), `obj.visivel = false` (esconde também filhos e objetos 3D; a colisão continua) e `obj.cor = [255, 0, 0]` (também pinta objetos 3D no Play).
- **Posição**: `obj.x` e `obj.y` movem elementos de UI em pixels.
- **Estado dos controles**: `obj.valor = 0.5` (`Barra`), `obj.marcada = true` (`Marcacao`), `obj.escolhida = 2` (`Lista`, começa em 0) e `obj.ativo = false` (desativa interação).

```rhai
fn ao_clicar(obj) { obj }           // Botão, Caixa de marcar e Lista
fn ao_mudar(obj, valor) { obj }     // Barra, Caixa de marcar e Lista

pausar_jogo();
continuar_jogo();
alternar_pausa();
if jogo.pausado { }
sair_do_jogo();
focar("Opções");                    // dá o foco a um controle, pelo nome
```

Um **menu** (controles dentro de um Grupo de tela inteira, ou todos, com o jogo
pausado e sem tela) já abre com o foco no de cima: a primeira seta anda e o
primeiro Enter aperta. Botão solto sobre o jogo não pega o foco sozinho, e Enter
e Espaço continuam do jogo. `focar(nome)` escolhe outro `Botao`, `Barra`,
`Marcacao` ou `Lista`, mesmo fora de um menu; vale quando ele estiver visível e
ativo (espera meio segundo e então avisa no Console). Chame uma vez (ao abrir a
tela), não a cada quadro.

`ao_clicar`, `ao_mudar`, `ao_pressionar`, `ao_soltar` e `ao_cancelar_arrasto` também aparecem na aba **Eventos**, junto com ações prontas para pausar, continuar, alternar, sair, salvar, carregar, apagar salvamento e restaurar opções.

### Arrastar e soltar

O elemento que fica com o mouse (Imagem e controles; `Texto` só com **Mouse »
Bloqueia** no Inspetor) recebe o aperto, o clique não vira ação do jogo e estas
funções rodam nele, também com o jogo pausado:

```rhai
fn ao_pressionar(obj, p) { obj }     // apertou em cima
fn ao_arrastar(obj, p) {             // moveu 4 pontos ou mais, segurando
    obj.x += p.idx;                  // acompanha o ponteiro em qualquer escala
    obj.y += p.idy;
    obj
}
fn ao_soltar(obj, p) {               // soltou, onde quer que esteja
    if !p.arrastou { print("só um clique"); }
    else if p.sobre == "Espaço 2" { print("no destino"); }
    obj
}
fn ao_cancelar_arrasto(obj, p) { obj } // Esc, botão direito, B, perda de foco…
```

`p` traz `x`, `y`, `dx`, `dy`, `inicio_x` e `inicio_y` (pontos da vista); `ix` e
`iy` (o `obj.x`/`obj.y` sob o ponteiro), `idx` e `idy` (o deslocamento em pixels
do Canvas); `arrastou` e `sobre` (o elemento da frente sob o ponteiro, sem
contar o arrastado; `""` se nenhum). Dentro de um Grupo a posição é do grupo:
arraste um elemento solto no Canvas.

Para um script que não está no elemento (um global, um inventário), há
`jogo.ponteiro`, que vale mesmo quando a interface fica com o clique: `x`, `y`,
`dx`, `dy`, `inicio_x`, `inicio_y`, `apertou`, `segurado`, `soltou`, `cancelou`,
`pressionado` (o nome de quem recebeu o aperto) e `sobre`.

### Fontes dos textos

`Texto`, `Botao`, `Marcacao` e `Lista` expõem `obj.tipografia`, para ler e
trocar durante o Play (o Parar restaura):

```rhai
obj.tipografia = "fontes/Titulo.ttf";   // arquivo em assets/
obj.tipografia = "embutida";            // a Noto Sans da engine
obj.tipografia = "";                    // herda a padrão do projeto
let atual = obj.tipografia;             // "" quando herda
```

Negrito e itálico são arquivos separados (`"fontes/Titulo-Bold.ttf"`). Numa
partida em rede, a troca feita pelo anfitrião vale para todos.

### Jogos 2D (sprites, mapas e câmera)

Em um `Sprite`, estas propriedades duram até o Parar: `obj.espelhar_x`, `obj.espelhar_y`, `obj.quadro` (índice da folha quando não há animação tocando), `obj.camada`, `obj.ordem`, `obj.opacidade` (0 a 1) e `obj.cor` (`[r, g, b]`). Animações de folha de sprites usam `animar()`, `reiniciar_animacao()` e `parar_animacao()`.

```rhai
let t = raio_2d(obj.x, obj.y, 1.0, 0.0, 10.0);
// () ou t.nome, t.distancia, t.x, t.y, t.nx, t.ny

let b = bloco_em("Mapa", obj.x, obj.y - 1.0);   // 0 se vazio ou fora
mudar_bloco("Mapa", obj.x, obj.y - 1.0, 0);     // volta no Parar
camera_2d(12.0);                                // altura visível ortográfica
```

### Som e áudio

Para efeitos avulsos (crítico, passos, cliques de interface) não é preciso objeto nem prefab:

```rhai
tocar_audio("audios/critico.wav");  // só o arquivo é obrigatório
tocar_audio("audios/clique.wav", #{ volume: 0.8, tom: 1.05, grupo: "efeitos",
                                    na_pausa: true, manter_na_troca: false });
```

Vale em scripts de objeto e globais. `volume` vai de 0 a 2 e `tom` de 0.1 a 4; `grupo` é `"efeitos"` (padrão), `"musica"` ou `"voz"`, e o mixer, as opções do jogador e `volume_do_grupo` se aplicam. O som é 2D, toca uma vez e se descarta ao acabar (no máximo 64 ao mesmo tempo). Na pausa do jogo só toca com `na_pausa: true`; a troca de cena o corta, a não ser com `manter_na_troca: true`. Arquivo ausente ou inválido avisa no Console.

Numa partida em rede ele soa só na máquina que o chamou: toque em `apresentar` (roda em todas) ou avise os outros com `enviar_a_todos` e toque em `ao_receber`.

As demais funções atuam na **Fonte de áudio** do objeto (não precisa ter física). O som não é afetado pela escala do tempo.

- **Atalhos em `obj`**: `obj.tocar_som = true` e `obj.parar_som = true`.
- **Evento automático**: `fn ao_terminar_som(obj)` roda quando o áudio chega ao fim naturalmente (não roda se parado com `parar_som` nem se estiver em repetição).

```rhai
tocar_som_em(2.0);                  // inicia subindo o volume em 2 s
parar_som_em(2.0);                  // encerra em 2 s
volume_do_som(0.3);                 // 0 a 2, por cima do volume da Fonte
volume_do_som(0.3, 1.5);            // transição suave em 1.5 s
tom_do_som(1.5);                    // 0.1 a 4; também aceita segundos
volume_do_grupo("musica", 0.2);     // grupos: "musica", "efeitos", "voz"
volume_do_grupo("musica", 1.0, 0.8);
```

`volume_do_grupo` dura até o Parar e não altera as opções salvas do jogador. A aba **Eventos** oferece as mesmas ações sem precisar de script.

### Animação

Para **Modelos 3D** (com animações do glTF, quadros-chave do editor ou misturas do **Animador**) e folhas de **Sprites**:

```rhai
animar("andando");                  // seguro chamar todo quadro (não recomeça)
animar("atacando", #{ transicao: 0.05, velocidade: 1.2, repetir: false });
reiniciar_animacao("atacando");     // do início (mesmas opções)
parar_animacao();                   // mantém a pose atual
obj.animacao_tempo_real = true;     // ignora escala do tempo (até o Parar)
animar_camada("tronco", "atacando");
parar_camada("tronco");             // remove a camada suavemente
```

- **Leitura**: `obj.animacao` (`""` se parada) e `obj.quadro_da_animacao` mostram o estado do início do quadro.
- **Painel Animador**: camadas, misturas e transições podem ser configuradas no menu **Janela > Animador** sem script; chamar `animar` todo quadro conflita com transições. Condições e misturas enxergam `velocidade`, `vertical`, `no_chao`, `acao:<nome>`, `apertou:<nome>` e as variáveis do objeto.
- **Eventos de animação**: `fn ao_animacao(obj, evento, jogo)` (ex.: `"golpe"` e `"golpe:fim"`) e `fn ao_terminar_animacao(obj, nome, jogo)` (apenas para clipes que não repetem). Também aparecem na aba **Eventos**.

### Visual e shaders

Sobrepõe temporariamente as configurações da câmera da cena durante o Play (o Parar restaura):

```rhai
neblina(5.0, 40.0);                 // início e alcance total, em metros
densidade_da_neblina(0.05);         // ou modo por densidade
cor_da_neblina(180, 190, 200);
sem_neblina();
exposicao(1.0);                     // +1 dobra a luz
saturacao(0.0);                     // 0 = preto e branco
brilho_do_ceu(0.3);
giro_do_ceu(90.0);                  // em graus
bloom(0.3, 1.2);                    // intensidade e limiar HDR do bloom
ativar_efeito_pos("shaders/pos_psx.wgsl", true);
parametro_pos("shaders/pos_psx.wgsl", "niveis_cor", 16.0);
escala_resolucao(0.5);              // 0.0 ou 1.0 volta para nativa
resolucao_interna(640, 360);        // 0, 0 volta para nativa
vento(1.0, 0.3, 4.0);               // direção (dx, dz) e força em m/s (opcional: rajadas, turbulência)
hora_do_dia(17.5);                  // ajusta a hora do ciclo dia/noite (0..24)
velocidade_do_dia(2.0);             // horas por minuto real (0 pausa o ciclo)
clima("chuva");                     // limpo, nublado, nebuloso, chuva, tempestade ou noite (opcional: intensidade 0..1)
let y = altura_da_agua(x, z);       // altura Y da superfície de água em (x, z), ou () fora da água
```

- **Leitura de ambiente em `jogo`**: `jogo.vento.x`, `jogo.vento.z`, `jogo.vento.forca`, `jogo.vento.rajadas`, `jogo.vento.turbulencia`, `jogo.hora` e `jogo.clima`.

- **Parâmetros de shader por objeto**: `obj.definir_parametro("nome", valor)` e `obj.ler_parametro("nome")` alteram e leem parâmetros `//@param` individualmente neste objeto sem afetar outros objetos que compartilham o material; `obj.parametro_1`..`obj.parametro_4` e `obj.cor` continuam funcionando.
- **Luzes dinâmicas** (Sol, Luz pontual e Holofote): leia e altere em tempo real `obj.cor_luz = [255, 132, 45]`, `obj.intensidade_luz`, `obj.alcance_luz`, `obj.raio_luz`, `obj.angulo_luz`, `obj.angulo_interno_luz`, `obj.sombra_luz` e `obj.luz_ligada` sem recriar componentes.
- **Rastro contínuo (Trail)**: `obj.rastro_ativo = true/false` liga ou pausa a emissão do rastro e `obj.rastro_limpar = true` limpa segmentos antigos.

### Partículas

Para objetos com o componente **Partículas**:

```rhai
obj.emitindo = true;                // liga/desliga emissão contínua
rajada();                           // usa a quantidade do componente
rajada(30);                         // quantidade específica
rajada_de("fumaca");                // só o emissor nomeado (aceita qtd)
rajada_ate(x, y, z);                // projétil/traçante até o destino
rajada_ate(x, y, z, 3);
```

Para efeitos avulsos (faísca, explosão), crie um prefab com **Rajada ao iniciar** e **Destruir ao acabar** e instancie com `criar("prefabs/faisca.ron", x, y, z)`.

### Navegação e agentes

**Consulta de caminho** (retorna `()` se não houver passagem; sobe escadas e rampas e usa alturas do meio do corpo, como `obj.y`):

```rhai
let c = caminho(obj.x, obj.y, obj.z, alvo.x, alvo.y, alvo.z);
if c != () {
    let proximo = c.pontos[0];      // #{x, y, z}: mova em x e z
    let total = c.distancia;        // comprimento total do caminho
}
```

**Agentes automáticos** (componente **Navegação** com agente):

```rhai
ir_ate("Jogador");                  // persegue o objeto pelo nome
ir_para(x, y, z);                   // destino absoluto
patrulhar();                        // usa os pontos definidos no Inspetor
parar_de_andar();
obj.velocidade_do_agente = 6.0;     // dura até o Parar
if obj.chegou { }                   // true no destino ou ponto da patrulha
fn ao_chegar(obj) { obj }           // também disponível na aba Eventos
```

Sem script, a aba **Eventos** tem as ações prontas **Andar até**, **Patrulhar** e **Parar de andar**.

### Eventos

Ligue eventos visualmente na aba **Eventos** (dois cliques) ou dinamicamente por script. A função receptora recebe quem emitiu, os argumentos configurados e o valor de `emitir`:

```rhai
emitir("abriu");                    // ou emitir("dano", 10)
ligar("Porta", "abriu", "Luz", "acender");
desligar("Porta", "abriu", "Luz", "acender");
fn acender(obj, outro, jogo) { obj } // jogo é opcional
```

- **Ações prontas sem script**: tocar/parar som (inclusive gradualmente), volume/tom, mixer, animar, rajada/emissão de partículas, criar prefab, destruir, mostrar/esconder, trocar de cena, emitir outro evento e vibrar. Um evento aceita várias ações, cada uma com atraso no tempo do mundo.
- **Eventos próprios**: declare em **+ Evento próprio** ou em `Configurações do projeto`.
- **Eventos nativos**: `ao_iniciar`, `ao_destruir`, colisões e gatilhos, `ao_apertar:<ação>`, `ao_terminar_som`, `ao_terminar_animacao` e eventos marcados em animações.

### Cenas, trechos e scripts globais

```rhai
trocar_cena("cenas/fase2.ron");     // acontece no fim do quadro
carregar_trecho("Vila");            // carrega o trecho mesmo à distância
descarregar_trecho("Vila");         // descarrega mesmo perto (até o Parar)
```

- **Troca de cena**: timers e variáveis locais dos objetos são descartados, a escala do tempo é mantida e a cena nova roda `ao_iniciar`. Parar volta à cena aberta no editor. Cena inexistente registra erro no Console sem derrubar o jogo.
- **Terreno**: a altura do terreno num ponto pode ser obtida com `raio()` para baixo.
- **Scripts globais**: configure em `Editar > Configurações do projeto`. Não pertencem a nenhum objeto, rodam antes dos demais scripts e sobrevivem à troca de cena (zeram a cada Play). Seu `obj` contém os valores globais, acessíveis em qualquer script via `jogo.global`:

```rhai
// scripts/placar.rhai (global — não precisa devolver obj)
fn variaveis() { #{ vida: 100, pontos: 0 } }
fn ao_iniciar(obj) {}
fn atualizar(obj, dt) {}

// Em qualquer script de objeto:
// jogo.global.pontos += 1;
```

### Grupos, timers e objetos

Criar, destruir e emitir eventos são aplicados no **fim do quadro**. Os timers seguem o tempo do mundo (câmera lenta os desacelera).

```rhai
grupo("inimigos");                  // lista os nomes (editáveis no Inspetor)
avisar_grupo("inimigos", "fugir");  // chama fn fugir(obj, quem) em cada um
depois(2.0, "explodir");            // chama fn explodir(obj) após 2 s
a_cada(0.5, "atirar");              // repete a cada 0.5 s
cancelar("atirar");                 // cancela timer pelo nome da função
let nome = criar("prefabs/bala.ron", obj.x, obj.y, obj.z);
let d = criar_decal("imagens/marca.png", x, y, z, 1.5, 10.0);          // decal no chão (escala, vida s; 0 = permanente)
let d2 = criar_decal("imagens/marca.png", x, y, z, rx, ry, rz, 1.5, 8.0); // com rotação em graus
destruir(nome);                     // ou obj.destruir = true
print("vida " + obj.vida);          // escreve no Console do editor
```

### Salvar e opções do jogador

```rhai
salvar_jogo();  carregar_jogo();  apagar_salvamento();
salvar_jogo(2); carregar_jogo(2); apagar_salvamento(2);
usar_espaco(2);                     // espaço atual inicia em 1 (jogo.espaco)
if existe_salvamento(2) { }

salvar_valor("moedas", 10);         // gravado por espaço de salvamento
let m = ler_valor("moedas", 0);
apagar_valor("moedas");

salvar_global("recorde", 100);      // compartilhado entre todos os espaços (global.ron)
let r = ler_global("recorde", 0);   // ou ler_global("recorde") -> ()
apagar_global("recorde");
limpar_globais();                   // apaga todas as chaves de global.ron

volume(0.5);                        // volume geral do jogador
volume("musica", 0.5);              // volume de grupo do jogador
tela_cheia(true);
sincronizacao_vertical(false);
resolucao(1920, 1080);
restaurar_opcoes();
// leitura: jogo.opcoes.volume, musica, efeitos, voz,
//          tela_cheia, sincronizacao, largura, altura
```

### Tradução e idiomas

Arquivos em `assets/idiomas/<codigo>.ron` no formato `(nome: "Português", textos: { "chave": "Texto" })`. Em elementos de UI (`Texto`, `Botao`, `Marcacao`, `Lista` e tela de carregamento), usar `@chave` traduz automaticamente com fallback para `idioma_padrao`. Uma `Lista` ligada à opção `Idioma` permite trocar sem script.

```rhai
traduzir("menu.jogar");                     // texto no idioma ativo ou chave
traduzir_com("hud.pontos", [150, 300]);     // substitui {0}, {1}, ...
idioma("en");                               // troca e salva nas opções
jogo.idioma;                                // ex.: "pt-BR"
jogo.idiomas;                               // ex.: ["en", "pt-BR"]
```

### Sorteio

```rhai
let dado = sortear(1, 6);           // inteiro, com as duas pontas
let cartas = embaralhar([1, 2, 3]); // devolve a lista em outra ordem
```

Numa partida em rede, sorteie só com `tem_autoridade()`.

### Multiplayer

O anfitrião (ou o servidor dedicado) manda em tudo; quem entra envia os
comandos e recebe o resultado. Sem sessão, a máquina é o jogador 1 e tem a
autoridade, então o mesmo script roda sozinho ou em rede.

Num objeto controlado por outra máquina, `mouse_no_chao()`, `mouse_2d()` e
`raio_do_mouse()` usam o mouse e a câmera de quem o controla. Lá,
`raio_da_tela()` devolve `()` e `jogo.vista` vale 0: a tela dele não é conhecida.

```rhai
hospedar();                                    // ou um mapa de opções:
hospedar(#{ nome: "Mesa", senha: "", maximo: 4, porta: 41800,
            anunciar: true, encontro: false });
entrar("192.168.0.10");                        // endereço, `#impressão` ou código
entrar("K7QM2P", "senha");
procurar_salas();                              // resultado em jogo.rede.salas
sair_da_rede();
pronto(true);  iniciar_partida();  nome_do_jogador("Bia");
expulsar(3);   adicionar_bot();                // expulsar também tira um bot
```

- **Quem é quem**: `quem_sou()` (1 a 32; 0 no servidor dedicado), `jogadores()`
  (`id`, `nome`, `pronto`, `bot`, `conectado`, `ping`), `eh_bot(j)`,
  `na_rede()`, `tem_autoridade()`, `sou_anfitriao()`.
- **Donos**: `quem_manda()` (este objeto) ou `quem_manda("Nome")`, `meu()`,
  `eh_meu("Nome")` e, só com autoridade, `definir_dono("Nome", j)`.
- **Leitura**: `jogo.rede` traz `ativa`, `modo` (`"anfitriao"`, `"cliente"`,
  `"servidor"`), `conectado`, `eu`, `iniciada`, `codigo`, `ping`, `erro`,
  `sala`, `jogadores` e `salas` (`endereco`, `nome`, `jogadores`, `maximo`,
  `senha`). `jogo.digitado` é o texto digitado no quadro, para campos de
  endereço ou chat (`jogo.apertou.apagar` apaga).
- **Estado compartilhado**: `definir_estado("turno", 2)` (só com autoridade) e
  `estado("turno")`, igual em todas as máquinas; `()` apaga.
- **Informação privada**: `definir_privado(j, "mao", cartas)` (só com
  autoridade) envia apenas ao jogador `j`. Ele lê com `privado("mao")`; o
  anfitrião lê de qualquer um com `privado_de(j, "mao")`. Quem hospeda enxerga
  tudo: só o servidor dedicado impede isso.
- **Mensagens**: `enviar("jogar", carta)` vai a quem tem autoridade;
  `enviar_para(j, nome, valor)` e `enviar_a_todos(nome, valor)` partem dela.
  Chegam em `fn ao_receber(obj, nome, valor, de, jogo)`. O valor pode ser
  número, texto, lista ou mapa. **Confira no script** se a jogada vale: o
  cliente pode mandar qualquer coisa.

**Objetos sincronizados** (componente **Rede**: quem controla, posição,
animação, predição, "só com jogador" e variáveis). No cliente, neles só rodam
`ao_iniciar`, `apresentar`, `ao_destruir` e os eventos de rede e de interface.

```rhai
fn mover(obj, dt, jogo) { obj }        // movimento: jogo é o do dono do objeto
fn atualizar(obj, dt, jogo) { obj }    // regras: só com autoridade
fn apresentar(obj, dt, jogo) { obj }   // o que se mostra: em todas as máquinas
```

Com **Predição no dono**, `mover` também roda na máquina dele, que anda na hora
e é corrigida pelo anfitrião (use com Character Controller; não dispare nada
dentro de `mover`). `visivel`, `cor`, `texto`, `preenchimento` e as demais
variáveis de aparência são sincronizadas sozinhas. `criar` e `destruir` feitos
com autoridade valem para todos quando o prefab tem o componente Rede. Scripts
globais rodam em todas as máquinas: proteja as regras com `tem_autoridade()`.

Eventos (também na aba Eventos): `ao_jogador_entrar(obj, j, jogo)`,
`ao_jogador_sair`, `ao_jogador_cair` (a vaga fica guardada),
`ao_jogador_voltar`, `ao_conectar(obj)`, `ao_desconectar(obj, motivo, jogo)`,
`ao_iniciar_partida(obj)`, `ao_mudar_estado(obj, chave, valor, jogo)` e
`ao_mudar_privado(obj, chave, valor, jogo)`. `trocar_cena` feito pelo anfitrião
leva todos junto; quem entra no meio recebe a cena e o estado. Se o anfitrião
sai, a partida acaba para todos.

### Depuração (pontos de parada)

No painel **Script**, clique à esquerda do número de uma linha para criar um ponto de parada. Quando a execução passar ali durante o Play, o jogo pausa e destaca o código: **F9** volta, **F10** avança, **F11** entra na função e **F12** continua. Os valores exibidos são somente para leitura.

Contra laços infinitos, cada chamada de script tem um teto configurável de operações (`limite_de_operacoes` em `Editar > Configurações do projeto`, padrão `100000`, faixa de `10000` a `5000000`). Ao estourar, o Console exibe o aviso com o valor configurado.

## Armadilhas já encontradas

- Câmeras e objetos usam `Transform`: consultas no mesmo sistema precisam de
  filtros disjuntos ou `ParamSet`. Os testes não pegam isso; rode o editor.
- No arquivo da cena a rotação é XYZ; no inspetor e nos scripts é YXZ.
- Na primeira execução os shaders demoram: a captura espera 180 quadros.
- O que um sistema do `RenderApp` insere na câmera (pipeline preparado) não sai
  quando o componente extraído sai: remova você mesmo. Sem bloom a câmera deixa
  de ser HDR, o pipeline antigo não serve mais e o erro de GPU fecha o editor.
- APIs do Bevy e do egui mudam entre versões. Confira no código instalado em
  `~/.cargo/registry/src/*/` antes de supor.

## Conferir na tela

```sh
CHRONOS_SCREENSHOT=/tmp/x.png cargo run     # salva uma imagem e fecha
```

Junto dele: `CHRONOS_CLICAR=Jogar,Pausar` (clica nesses elementos, um a cada
25 quadros do Play; `CHRONOS_DADOS` troca a pasta de dados), `CHRONOS_SELECIONAR=Inimigo`, `CHRONOS_JOGAR=1`,
`CHRONOS_ARQUIVO=materiais/metal.ron` (seleciona no Projeto), `CHRONOS_LIGAR=ao_iniciar` (janela
"Ligar evento"), `CHRONOS_PAINEL=Eventos`,
`CHRONOS_ABA=jogo`, `CHRONOS_CONTROLE=playstation,xbox` (controles de mentira),
`CHRONOS_ANIMACAO=atacando:16` (prévia do selecionado nesse quadro),
`CHRONOS_ANIMADOR=1:0` (no painel Animador: camada, sendo 0 a base, e
transição ou caixa), `CHRONOS_PONTO=7` (ponto de parada no script aberto), `CHRONOS_MARCADOR=3`,
`CHRONOS_DOBRAR=5` (dobra o bloco da linha), `CHRONOS_BUSCAR=obj` (busca nos arquivos), `CHRONOS_AJUDA=raio` (F1),
`CHRONOS_CAPTURA_NO_QUADRO=600` (captura mais tarde que o quadro 180),
`CHRONOS_PAINEL=Rede`, `CHRONOS_JANELA=configuracoes` (ou `mcp`), `CHRONOS_MCP=41737` (abre com o MCP
ligado nessa porta), `CHRONOS_PINCEL=pintar`, `CHRONOS_LUZ=1` (calcula a luz), `CHRONOS_FERRAMENTA=escalar` (ou
`mover`, `girar`), `CHRONOS_TEMA=claro` (ou `escuro`; vale também no Hub). `CHRONOS_SELECIONAR` aceita nomes separados por vírgula. Para não tocar nos arquivos do usuário,
aponte `CHRONOS_PROJETO` e `CHRONOS_CENA` para uma cópia de `assets/`, e `CHRONOS_PREFERENCIAS` para outro
arquivo.

O Hub também aceita `CHRONOS_SCREENSHOT`, com `CHRONOS_HUB` (outra lista) e
`CHRONOS_HUB_ABA=editores`, `CHRONOS_HUB_BUSCAR=1` (lê o índice) e
`CHRONOS_HUB_INSTALAR=0.1.0` (instala; use um `hub.ron` com pasta temporária).

## Git

`main` acompanha `origin`. Só faça commit ou push quando o usuário pedir.
