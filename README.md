# Chronos Engine

Engine de jogos 3D e 2D em Rust, sobre o [Bevy](https://bevy.org), com editor,
física e scripts em [Rhai](https://rhai.rs).

A engine está em desenvolvimento: a versão é a 0.13.0 e formatos e API ainda podem
mudar.

## Baixar

Os pacotes ficam na página de
[Releases](https://github.com/PaulinFiori/chronos-engine/releases). Baixe o
`chronos-hub` do seu sistema, extraia e abra o `chronos_hub`:

| Sistema | Arquivo |
|---|---|
| Linux (x86_64) | `chronos-hub-<versão>-linux-x86_64.tar.gz` |
| Windows (x86_64) | `chronos-hub-<versão>-windows-x86_64.zip` |

O pacote traz só o Hub. Na primeira vez que abre, ele baixa e instala a versão
mais nova do editor (precisa de internet), em `~/Chronos`. Os arquivos
`chronos-editor-*` e o `versoes.ron` são os que o Hub usa para isso; não é
preciso baixá-los à mão.

Se a página estiver vazia, ainda não há uma versão publicada: compile pelo
código, como abaixo. A versão para Windows ainda não foi testada em uso.

## Novidades da 0.13.0

- **Evolução completa do sistema gráfico e de shaders (G1–G15)**:
  - **Filtragem de texturas configurável**: modos `Padrão`, `Pixelado` (Nearest),
    `Suave` (Trilinear/Anisotrópico) e `Personalizado` por material, por mapa,
    em modelos `.glb`/`.gltf` animados e em partículas, com cache multi-sampler
    e proteção automática para WebGPU.
  - **Iluminação colorida e dinâmica**: cor RGB, estado ligado/desligado, raio,
    ângulo interno e ajuste fino de bias em Sol, Luz pontual e Holofote, com
    controle ao vivo em Rhai (`obj.cor_luz`, `obj.intensidade_luz`, `obj.alcance_luz`…)
    e baking de lightmap respeitando as cores das luzes.
  - **Shaders WGSL completos e editor integrado**: suporte a `fn vertice`
    (pós-skinning/morph + prepass de sombras/profundidade para vertex snapping),
    `fn superficie`, `fn apos_iluminacao` (HDR linear para toon/PSX/Bayer),
    interpolação affine de UV (`@interpolate(linear)`), parâmetros nomeados
    `//@param` (com controles automáticos no Inspetor e `obj.definir_parametro`/`obj.ler_parametro`),
    destaque WGSL, numeração de linhas, prévia 3D de materiais e 13 exemplos funcionais.
  - **Materiais PBR avançados e slots individuais em GLB/GLTF**: refletância,
    cor especular, intensidade de normal/oclusão, emissão HDR, faces visíveis,
    8 modos de transparência, rotação/canal de UV e substituição individual por
    nome/`#indice` dos materiais internos de modelos `.glb`/`.gltf`.
  - **Bloom avançado e sombras configuráveis**: limiar, suavidade, dispersão,
    frequências, qualidade mip, escala, composição, modo seletivo explícito,
    `PointLightShadowMap`, cascatas configuráveis e pré-ajustes de sombra.
  - **Pós-processamento WGSL e resolução interna**: pilha ordenável no `Core3d`
    (antes/depois do tonemapping e antes da interface) com cor, profundidade e
    normais, mais resolução interna independente (`Nativa`, `Escala`, `Fixa`,
    escala inteira, `Nearest`/`Linear`) mantendo a interface nítida e raycasts
    de mouse exatos.
  - **Partículas avançadas e Rastros contínuos (Trails)**: orientações/billboards,
    rotação, alongamento por velocidade, variação de cor, mistura multiplicativa,
    quadro inicial aleatório e componente `Rastro` independente para objetos e
    ossos animados (`obj.rastro_ativo`).
  - **Neblina avançada e volumétrica**: queda exponencial quadrática e atmosférica,
    neblina por altura analítica, volumes locais (caixa/esfera com ruído e movimento)
    e iluminação volumétrica nativa opcional (`VolumetricFog`/`FogVolume`).
  - **Lightmaps em modelos GLB estáticos**: leitura e validação de `TEXCOORD_1`
    (com detecção de sobreposição e avisos no editor) por primitiva estática.
  - **Diagnóstico gráfico e MCP**: painel Desempenho com P95/P99/1% low, tempo
    de GPU real via timestamp queries (quando suportado), geometria visível/culled,
    VRAM estimada, 15 modos de visualização diagnóstica e nova ferramenta MCP
    `metricas_graficas`.
  - **Nova demonstração `testes/graficos`**: cena PSX HD-Retro completa com
    toggles individuais por tecla (`1`–`6`).

## Novidades da 0.12.2

- Foco de teclado no Play dentro do editor: `Tab`, setas e demais teclas ficam
  no jogo em vez de navegar pelos menus do topo quando a aba Jogo está ativa e
  nenhum campo de texto do editor está focado; dar Play, retomar ou clicar na
  vista do jogo devolve o foco ao jogo automaticamente.

## Novidades da 0.12.1

- Desempenho: os materiais deixaram de ser marcados como alterados a cada
  quadro, um problema da 0.12.0.
- Em rede, a mira no mouse de um objeto passa a ser a de quem o controla. O
  protocolo mudou: todos na partida precisam do mesmo build.
- `--conferir` acusa os arquivos citados que faltam (imagens, sons, ícone,
  prefabs e cenas de eventos…) e confere terrenos, vegetação e mapas.

## Novidades da 0.12.0

- Mira no mouse para scripts (`mouse_no_chao`, `mouse_2d`, `raio_do_mouse`,
  `raio_da_tela` e `jogo.vista`), em perspectiva e ortográfica, na aba Jogo e em
  janela própria.
- Materiais e shaders `.wgsl` do projeto em modelos `.glb`/`.gltf` (Inspetor,
  arrastar e soltar, hot-reload, MCP e `obj.parametro_1..4`/`obj.cor` no Play).
- Dados globais compartilhados entre salvamentos em `global.ron`
  (`salvar_global`, `ler_global`, `apagar_global` e `limpar_globais`).
- `raio()` ~7x mais rápido com muitos colisores via filtragem por AABB contígua.
- Limite configurável de operações dos scripts (`limite_de_operacoes` em
  `Configurações do projeto` e MCP).
- Nova flag `--conferir` para validar `projeto.ron`, cenas, prefabs, materiais,
  shaders e scripts sem abrir janela, e remoção do erro falso de `ClearColor`
  no `--servidor`.

## O que tem

- **Editor** com painéis encaixáveis, janela sem moldura com barra de status,
  confirmação de saída ao fechar com alterações pendentes, modais unificados,
  nova visualização da Documentação e API dos scripts, hierarquia, inspetor,
  ferramentas de mover, girar e escalar, prefabs (inclusive aninhados), materiais,
  modelos `.glb`/`.gltf`/`.obj`, imagens (`.png`, `.jpg`, `.webp`, `.bmp`, `.tga`,
  `.hdr`), áudio (`.ogg`, `.wav`, `.mp3`, `.flac`), desfazer, temas claro e
  escuro, medidor de desempenho (`Janela > Desempenho`) e extensões em Rhai
  (`assets/extensoes/`).
- **Tradução (idiomas)**: arquivos em `assets/idiomas/*.ron`, painel
  `Janela > Traduções` com prévia ao vivo, chaves `@chave` na interface, seletor
  de idioma para o jogador (`Opcao::Idioma`) e funções `traduzir()`/`idioma()` nos scripts.
- **Visual e Shaders**: céu, neblina avançada (linear, exponencial, exponencial quadrática,
  atmosférica, por altura, volumes locais e iluminação volumétrica opcional), sombras
  configuráveis (cascatas, mapa pontual, filtros Duro/Suave/Temporal e bias fino),
  luzes coloridas dinâmicas em Rhai, bloom avançado e seletivo, filtragem de texturas
  configurável (`Padrão`, `Pixelado`, `Suave`, `Personalizado`), materiais PBR completos
  com prévia 3D no editor, substituição individual de slots em modelos `.glb`/`.gltf`,
  shaders WGSL com `fn vertice` (pós-skinning), `fn superficie`, `fn apos_iluminacao` (HDR),
  interpolação affine de UV, parâmetros nomeados `//@param`, editor WGSL com destaque e
  13 exemplos, pós-processamento WGSL ordenável, resolução interna independente da UI e
  lightmaps com validação UV2 em modelos GLB estáticos.
- **Mundo**: terreno esculpido e pintado, vegetação e prefabs com pincel, fases
  carregadas aos poucos e luz indireta pré-calculada.
- **Jogos 2D**: projetos 2D e 3D (no editor e no Hub), câmera ortográfica e
  vista 2D com grade e alças no plano, sprites em camadas, animação por folha de
  imagens, mapa de blocos (tilemap) pintado no editor e física 2D no plano.
- **Play dentro do editor**, com pausa, quadro a quadro e velocidade do tempo.
  Dá para ver e mudar os objetos durante o jogo; o Parar desfaz.
- **Scripts em Rhai**, com eventos, timers, scripts globais, troca de cena,
  mira no mouse (`mouse_no_chao`, `mouse_2d`, `raio_do_mouse`, `raio_da_tela` e
  `jogo.vista`), dados globais compartilhados entre salvamentos (`global.ron`) e
  teto de operações configurável.
- **Validação por linha de comando** (`--conferir [--projeto <pasta>]`): confere
  `projeto.ron`, cenas, prefabs, materiais, shaders, terrenos, vegetação, mapas,
  os arquivos que eles citam e a sintaxe de todos os scripts sem abrir janela.
- **Editor de scripts** com autocompletar, pontos de parada, busca em todos os
  arquivos, dobra de blocos e ajuda com F1.
- **Física** (avian3d): corpos, colisores, gatilhos, juntas, Character
  Controller, colisor pela malha do modelo e caixas de dano presas a ossos.
- **Eventos sem script**: ligar um evento a ações prontas (som, animação,
  partículas, criar, destruir, trocar de cena e outras), com atraso.
- **Animação**: misturas, camadas por osso, movimento pela raiz, painel Animador,
  objetos presos a ossos e quadros-chave para objetos sem modelo.
- **Partículas e Rastros**: texturas com filtragem configurável, curvas, formas de emissão,
  orientações/billboards, rotação, mistura Alfa/Aditivo/Multiplicativo, colisão, bloom e
  rastros contínuos (trails) para objetos e ossos animados.
- **Navegação**: agentes com patrulha e desvio, obstáculos que se movem, saltos
  e áreas com custo.
- **Controle**: todos os botões, vibração, até 4 jogadores e um painel de teste.
- **Interface do jogo**: Canvas, imagens e textos.
- **Multiplayer**: hospedar e entrar pela
  rede local, por endereço ou por código de sala; servidor dedicado; salas com
  senha, bots, queda e reconexão; autoridade no anfitrião, informação secreta,
  objetos sincronizados, interpolação e predição; teste com até 4 janelas a
  partir do Play e painel de rede. Os Releases também trazem o
  `chronos-encontro`, o servidor dos códigos de sala. Testado só numa máquina
  Linux; ver limites no
  [roteiro](docs/novas_features.md).
- **Acesso para IAs (MCP)**: uma IA lê o projeto, edita a cena e os scripts e
  controla o Play, com a sua permissão: objetos e todos os componentes (inclusive Rede), cenas,
  arquivos, importação (só das pastas que você liberar), jogar segurando ações e
  clicando nos menus, capturar a vista e exportar.
- **Projetos-modelo** ao criar um projeto, no editor, no Hub ou com
  `--projeto-modelo`: Vazio 3D, Vazio 2D, Aventura 3D e Plataforma 2D.
- **Tutorial** dentro do editor (**Ajuda > Tutorial**) e em
  [docs/tutorial.md](docs/tutorial.md): do zero até o jogo exportado.
- **Build do jogo** para o sistema atual, **Windows (x86_64)** a partir do Linux
  (via `cargo-xwin` ou modelo `.exe` dos Releases), **Web (WASM)** (`index.html`,
  WebAssembly e `assets.pak`) e **Android (APK ARM64)** (`NativeActivity` em
  tela cheia com orientação configurável, ícone do projeto em `Configurações do
  projeto`, `cargo-ndk` + Android SDK/NDK ou modelo `.so`, suporte a toque nos
  menus e `jogo.toques`; download automático dos modelos direto pela janela de
  Build ou pelo Hub; todas acessíveis também pelo MCP `exportar_jogo`).
- **Versionamento** com Git ou Plastic SCM (Unity Version Control): painel com
  alterações, diff, commit/check-in, reverter, histórico, ramos, `pull`/`push` e
  travas no Plastic; ramo na barra de status e nos cartões do Hub; escolha ao
  criar o projeto. Precisa do `git` ou do `cm` instalado. O Plastic ainda não
  foi testado com um servidor.
- **Chronos Hub** para organizar projetos (com favoritos), versões do editor e
  modelos de exportação (Web, Android e Windows), em interface unificada com o
  tema da engine.

O que ainda falta está no [roteiro](docs/novas_features.md).

## Demonstrações

Cada pasta de `testes/` abaixo é um projeto pronto; abra e dê Play:

```sh
cargo run -- --projeto testes/agentes
```

| Projeto | Mostra |
|---|---|
| `testes/eventos` | um gatilho que abre uma porta, sem script |
| `testes/2d` | câmera ortográfica, sprites em camadas, animação por folha, tilemap, física 2D e controles (teclado, controle e toque) |
| `testes/animador` | mistura, camada, investida e escudo na mão |
| `testes/brilho` | partículas e bloom |
| `testes/mundo` | terreno, vegetação, trecho e luz pré-calculada, sem script |
| `testes/visual` | céu, neblina, texturas e shaders, sem script |
| `testes/graficos` | demonstração PSX HD-Retro completa: texturas pixeladas, vertex snapping, affine UV, iluminação quantizada, Bayer, GLB animado por slot, tocha dinâmica, rastro, neblina por altura, bloom, pós-processamento WGSL e resolução interna |
| `testes/colisor` | caixa de dano e corpo côncavo |
| `testes/agentes` | patrulha, perseguição, salto e obstáculo |
| `testes/controle` | dois jogadores (precisa de controles) |
| `testes/cartas` | rede por turnos: 4 jogadores, mãos secretas e bots |
| `testes/arena` | rede em tempo real: movimento com predição e uma moeda |

Para as de rede, abra duas vezes com `--jogo`, ou escolha os **Jogadores no
Play** no painel Rede do editor:

```sh
cargo run -- --jogo --projeto testes/arena --hospedar
cargo run -- --jogo --projeto testes/arena --entrar 127.0.0.1
```

Os projetos-modelo também servem de demonstração:

```sh
cargo run -- --novo-projeto /tmp/aventura --projeto-modelo aventura-3d
cargo run -- --projeto /tmp/aventura
```

## Compilar pelo código

É preciso o [Rust](https://rustup.rs) estável. No Debian e no Ubuntu, instale
antes:

```sh
sudo apt-get install libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev pkg-config
```

Depois:

```sh
cargo run                       # abre o editor com os assets/ do repositório
cargo build --workspace         # compila o editor e o Hub
cargo run -p chronos_hub        # abre o Hub (compile o editor antes)
cargo test --workspace          # testes
```

A primeira compilação demora, porque inclui o Bevy.

## Um script

```rhai
// Gira o objeto 90 graus por segundo.
fn atualizar(obj, dt) {
    obj.rot_y += 90.0 * dt;
    obj
}
```

A API completa está em *Ajuda > API dos scripts*, no editor, e em
[AGENTS.md](AGENTS.md#api-dos-scripts).

## Documentação

- [docs/tutorial.md](docs/tutorial.md): o primeiro jogo, passo a passo.
- [AGENTS.md](AGENTS.md): mapa do código, formatos de arquivo, regras da
  arquitetura e como publicar uma versão.
- [docs/novas_features.md](docs/novas_features.md): o que está feito e o que está
  planejado.

## Licença

Copyright (c) 2026 PaulinFiori. Você pode usar a Chronos Engine sob **uma** das
três licenças, à sua escolha:

- [MIT](LICENSE-MIT)
- [Apache 2.0](LICENSE-APACHE)
- [Mozilla Public License 2.0](LICENSE-MPL)

As fontes em `fontes/` (Noto) têm a licença própria, a OFL.

Contribuições enviadas ao projeto entram sob as mesmas três licenças, sem termos
adicionais.
