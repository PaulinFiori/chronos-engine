# Novas features da Chronos Engine

Planejamento. **Os itens sem marca ainda não existem.**

1. [Scripts em C#](#1-scripts-em-c) (adiado)
2. [Chronos Hub](#2-chronos-hub)
3. [Eventos e scripts como no Godot](#3-eventos-e-scripts-como-no-godot)
4. [MCP: acesso para IAs](#4-mcp-acesso-para-ias)
5. [Tema claro e escuro](#5-tema-claro-e-escuro)
6. [Jogos 2D](#6-jogos-2d) (depois do MCP)
7. [Ferramentas para qualquer jogo](#7-ferramentas-para-qualquer-jogo)
8. [Versionamento (Git e Plastic SCM)](#8-versionamento-git-e-plastic-scm)

---

## 1. Scripts em C#

**Adiado (26/12/2026):** os scripts continuam em Rhai. Esta seção fica como
ideia, para rever se o Rhai limitar o jogo.

### Objetivo

Escrever o comportamento dos objetos em C#, como no Unity. A engine continua em
Rust; só os scripts mudam de linguagem.

### Como é hoje

- Scripts Rhai em `assets/scripts/*.rhai`.
- `atualizar(obj, dt, jogo)` roda 60 vezes por segundo no Play.
- São editados no painel Script da engine; o editor externo é opcional.

### Como deve ficar

```csharp
public class Girar : Script
{
    public override void Atualizar(float dt)
    {
        Objeto.RotY += 90f * dt;
    }
}
```

(Os nomes são um exemplo, a definir.)

### O que precisa ser feito

- [ ] Carregar o .NET dentro da engine (`hostfxr`; avaliar o crate `netcorehost`).
- [ ] Criar a biblioteca C# `Chronos` com a API dos scripts.
- [ ] Criar o `.csproj` de cada projeto, para o editor externo autocompletar.
- [ ] Cores, funções e erros de C# no painel Script.
- [ ] Compilar os scripts ao salvar ou antes do Play.
- [ ] Mostrar erros de compilação e exceções no Console, com arquivo e linha.
- [ ] Recarregar os scripts compilados sem fechar o editor.
- [ ] "Criar > Script" gera um `.cs`; o painel Script e a prévia valem para `.cs`.
- [ ] Levar o .NET junto no build do jogo.
- [ ] Atualizar "Ajuda > API dos scripts" e o `AGENTS.md`.

### A API precisa cobrir tudo o que o Rhai cobre

| Área | Hoje no Rhai |
|---|---|
| Transformação | `x y z`, `rot_x rot_y rot_z` |
| Tempo | `dt`, `jogo.dt_real`, `jogo.escala`, `escala_do_tempo()` |
| Entrada | `jogo.tecla`, `jogo.apertou` |
| Outros objetos | `jogo.objetos["Nome"]` |
| Física | `vx vy vz`, força, impulso, torque, `no_chao`, `teleportar`, `raio()` |
| Colisões | `ao_colidir`, `ao_sair_colisao`, gatilhos e variações |
| Som | `tocar_som`, `parar_som` |

### Fases

1. **Teste:** só o `girar` em C#, convivendo com o Rhai.
2. **API completa:** reescrever `jogador` e `inimigo` e comparar o comportamento.
3. **Build:** jogo exportado rodando em uma máquina sem o .NET instalado.
4. **Fim do Rhai** (opcional): remover depois que tudo funcionar em C#.

**Pronto quando:** os três scripts atuais funcionam em C#, no editor e no build,
e um erro em um script aparece no Console sem derrubar o editor.

### Pontos de atenção

- Diferente do Rhai, um script C# pode guardar variáveis entre quadros. É
  preciso definir quando elas zeram (sugestão: a cada Play).
- O Rhai tem limite contra laço infinito. No C#, um laço infinito trava o
  editor, a menos que se crie uma proteção.
- Compilar leva mais tempo que interpretar.
- Como levar o .NET no build precisa ser testado cedo.

---

## 2. Chronos Hub

### Objetivo

Um programa de entrada, como o Unity Hub: mostra os projetos e os editores
instalados. Abrir um projeto abre o editor da Chronos naquele projeto.

### Telas

**Projetos**

- Lista com nome, pasta, versão do editor e última abertura.
- Novo projeto (nome, pasta e versão do editor).
- Adicionar um projeto que já existe no disco.
- Abrir, mostrar na pasta e remover da lista (sem apagar os arquivos).
- Aviso quando a pasta sumiu ou a versão do editor não está instalada.

**Editores**

- Lista com versão e pasta.
- Adicionar um editor já compilado.
- Remover da lista.
- Escolher o padrão para projetos novos.
- Baixar versões de um índice em um endereço configurável, conferir o SHA-256 e
  instalar numa pasta por versão, com progresso, cancelar e erros.

### Fluxo

1. O usuário abre o Hub.
2. Escolhe um projeto.
3. O Hub inicia o editor da versão do projeto, apontando para a pasta dele.
4. O Hub fecha ou minimiza (preferência).

**Situação (26/12/2026):** as fases 1 a 4 estão feitas (`hub/`). As versões saem
no [GitHub Releases](https://github.com/PaulinFiori/chronos-engine/releases),
para Linux e Windows, e o Hub baixa de lá; a 0.1.0 foi instalada assim no Linux.
No Windows, o Hub e o editor passam nos testes, mas **ainda não foram usados**.

### O que precisa mudar na engine

- [x] **Projeto como pasta própria**, fora do repositório da engine. Hoje, sem
      `CHRONOS_PROJETO`, o editor usa os `assets/` do repositório.
- [x] Editor aceitar o projeto na linha de comando, por exemplo
      `chronos_engine --projeto ~/Jogos/ChronosEdge`.
- [x] Gravar a versão do editor em `projeto.ron`, continuando a ler os antigos.
- [x] Modelo de projeto novo (câmera, luz, chão e pastas).
- [x] **Build sem o código-fonte.** Hoje o build roda `cargo build` na pasta onde
      a engine foi compilada; um editor instalado não pode depender disso.
- [x] Instalação de um editor: pasta por versão, com um arquivo dizendo qual é.
- [x] Guardar as listas em `~/.config/chronos-engine/`.

### Sugestão técnica

Hub em Rust, no mesmo repositório (workspace do Cargo), como executável separado
do editor e com o mesmo tema.

### Fases

1. Projetos em pastas próprias e `--projeto` no editor.
2. Hub com a tela de Projetos (criar, adicionar, abrir).
3. Tela de Editores e versão por projeto.
4. Instalar e baixar editores.

**Pronto quando:** dá para criar um projeto no Hub, abrir no editor, fechar e
encontrá-lo de novo na lista.

---

## 3. Eventos e scripts como no Godot

Levantado na documentação do Godot (versão estável, dezembro de 2026):
[sinais](https://docs.godotengine.org/en/stable/getting_started/step_by_step/signals.html),
[editor de scripts](https://docs.godotengine.org/en/stable/tutorials/editor/script_editor.html),
[variáveis exportadas](https://docs.godotengine.org/en/stable/tutorials/scripting/gdscript/gdscript_exports.html).

### Eventos (os "sinais" do Godot)

No Godot, uma aba ao lado do Inspetor lista os eventos do objeto. Dois cliques
em um deles abrem uma janela para escolher quem recebe, e o editor cria a função
no script. Também dá para ligar por código e criar eventos próprios.

Na Chronos isso está na aba **Eventos** e na API dos scripts (`AGENTS.md`).

- [x] Aba **Eventos** ao lado do Inspetor, com os eventos do objeto.
- [x] Ligar um evento a uma função de outro objeto; a ligação é salva na cena.
- [x] Criar a função no script ao ligar, e abrir o painel Script nela.
- [x] Argumentos extras na ligação.
- [x] Marca na linha da função que recebe um evento.
- [x] Eventos próprios: `emitir("morreu")` no script.
- [x] Ligar e desligar por script.
- [x] Eventos novos: início do objeto, destruição e ação apertada. Timers chamam
      a função direto.
- [x] Evento de fim de um som (`ao_terminar_som`).

### O que os scripts podem fazer

- [x] `ao_iniciar`, que roda uma vez.
- [x] Variáveis que duram entre quadros e zeram a cada Play.
- [x] Variáveis editáveis no Inspetor, por objeto (número com faixa, texto,
      cor, lista de opções, arquivo, outro objeto).
- [x] Criar e destruir objetos e instanciar prefabs.
- [x] Timers.
- [x] Grupos (etiquetas), com aviso a todos de um grupo.
- [x] Scripts globais (lista nas configurações do projeto; `jogo.global`).
- [x] Mapa de entrada nas configurações do projeto, com mouse.
- [x] Trocar de cena (`trocar_cena`).
- [x] `print` indo para o Console.

### Editor de scripts

Já existe: cores, números de linha, erro de sintaxe na linha, lista de scripts e
de funções, buscar, substituir (no script e em todos os arquivos), ir para a
linha, comentar, indentar, mover, duplicar e apagar linhas, marcadores,
autocompletar, dobrar blocos, ajuda com F1 e pontos de parada.

- [x] Autocompletar.
- [x] Substituir no script aberto.
- [x] Buscar e substituir em todos os arquivos.
- [x] Ajuda da função sob o cursor (F1).
- [x] Mover, duplicar e apagar linhas.
- [x] Dobrar blocos.
- [x] Marcadores.
- [ ] Vários cursores.
- [x] Abrir o script pelo ícone ao lado do objeto na Hierarquia.

### Depuração

- [x] Pontos de parada, passo a passo e valores das variáveis.
- [x] Ver e mudar os objetos durante o Play (o Parar desfaz).
- [x] Mostrar colisores durante o Play (Janela > Colisores no Play).

**Falta:** vários cursores, no editor de scripts.

---

## 4. MCP: acesso para IAs

### Objetivo

Um servidor MCP para uma IA (como o Claude Code) ver e editar o projeto pela
própria engine, com o editor aberto.

### O que a IA precisa poder fazer

- [x] Listar os objetos da cena e ler os componentes de cada um.
- [x] Criar, mudar e excluir objetos e componentes.
- [x] Ler scripts, materiais, prefabs, cenas e `projeto.ron`.
- [x] Criar e alterar esses arquivos.
- [x] Dar Play, pausar, avançar um quadro e parar.
- [x] Ler o Console e os erros dos scripts.
- [x] Capturar a imagem da vista.
- [x] Ler a API dos scripts.

### Pontos de atenção

- [x] O que a IA mudar deve entrar no desfazer do editor.
- [x] Só aceitar conexões deste computador, e ligar apenas quando o usuário quiser.
- [x] Excluir manda para a `.lixeira`, como no editor.
- [x] O servidor não roda no build do jogo.

### Fases

1. ~~Só leitura: cena, arquivos, Console e captura.~~ Feito (26/12/2026); como
   conectar está no `AGENTS.md`. **Não foi usado no Windows.**
2. ~~Edição de objetos e arquivos.~~ Feito (26/12/2026). **Não foi usada no
   Windows.**
3. ~~Controle do Play.~~ Feito (26/12/2026). **Não foi usado no Windows.**
4. ~~Fazer o que o editor faz: componentes, cenas, importar, jogar com ações e
   cliques.~~ Feito (29/12/2026). De fora, com o motivo: criar projeto (é outro
   editor), ligar o MCP e permitir alterações (são a chave da pessoa),
   preferências, painéis e seleção (são da pessoa), editar durante o Play e
   pontos de parada (só na tela), controle físico e vibração (precisam do
   aparelho). **Não foi usado no Windows.**

Prova (29/12/2026): a Aventura 3D foi recriada só pelo MCP num projeto Vazio 3D
(scripts, materiais, objetos, eventos, importação, Play até a vitória e build
para Linux, que abriu sozinho). Fora dele: criar o projeto, marcar **Permitir
alterações** e liberar a pasta de importação, que são passos da pessoa.

Também de 29/12/2026: projetos-modelo (Vazio 3D e 2D, Aventura 3D, Plataforma
2D) e tutorial. **Não foram testados:** build dos modelos em Windows, Web e
Android, e o tutorial seguido por uma pessoa com o mouse.

**Pronto quando:** uma IA monta um objeto com script, dá Play e confere o
resultado sem o usuário copiar nada.

---

## 5. Tema claro e escuro

### Objetivo

Escolher o tema: claro ou escuro.

**Situação (26/12/2026):** feito, no editor e no Hub. A vista 3D continua
escura nos dois.

### O que precisa ser feito

- [x] Opção **Tema** em Editar > Preferências, trocando na hora.
- [x] Guardar a escolha nas preferências do editor, continuando a ler as antigas
      (que ficam no escuro).
- [x] Cores claras para painéis, cartões, botões e barra de cima (`tema.rs`) e
      para as cores fixas espalhadas nos outros arquivos do editor.
- [x] Cores do código para fundo claro (`realce.rs` e o painel Script).
- [x] Conferir o contraste da grade, dos contornos e das alças na vista 3D.

O jogo exportado não muda: o tema é só do editor e do Hub.

**Pronto quando:** dá para alternar entre os dois e tudo continua legível nos
dois, sem fechar o editor.

---

## 6. Jogos 2D

### Objetivo

Fazer também jogos 2D, além dos 3D, com o mesmo editor, os mesmos scripts e o
mesmo build. Vem **depois do MCP**.

**Situação (27/12/2026):** feito. A física 2D usa o `avian3d` preso ao plano XY
(`z = 0`, rotação em Z), preservando o `z` visual das camadas e mesclando os
blocos sólidos do tilemap em retângulos. Demonstração sem script em `testes/2d`.

### O que precisa ser feito

- [x] Escolher 2D ou 3D ao criar o projeto; os projetos atuais continuam 3D.
- [x] Câmera ortográfica e vista 2D no editor, com grade e alças no plano.
- [x] Sprites, com ordem de desenho (camadas).
- [x] Animação de sprites a partir de uma folha de imagens.
- [x] Mapa de blocos (tilemap).
- [x] Física 2D: corpos, colisores, gatilhos e personagem.
- [x] Texto e interface do jogo na tela (Canvas, Imagem, Texto e controles de menu).
- [x] Scripts: o necessário para sprites e física no plano (`raio_2d`, `bloco_em`,
      `mudar_bloco`, `camera_2d` e campos de sprite em `obj`).

### Pontos de atenção

- O formato da cena precisa continuar lendo o atual.
- Decidir se a física 2D usa o `avian2d` ou o `avian3d` preso a um plano.

**Pronto quando:** dá para montar um jogo 2D simples no editor, dar Play e gerar
o build.

---

## 7. Ferramentas para qualquer jogo

Pedido em 27/12/2026. Animação, gamepad, colisor, partículas, navegação e
eventos foram feitos pensando no que o GDD do Chronos Edge pede. Devem passar a
servir a **qualquer jogo, e a qualquer pessoa que use a engine**: o que for comum
se faz pelo editor, sem depender de script. As listas abaixo são sugestões a
confirmar antes de cada plano.

### Gamepad: mapear tudo — feito em 27/12/2026

- [x] Botão central, C, Z e 16 extras (traseiros), até onde o sistema os entrega.
      No Windows (XInput) o central e os traseiros não chegam; o Steam pode
      interceptar o central. Sem o aparelho, não conferido.
- [x] `apertou` e `soltou` de cada botão em `jogo.controle`.
- [x] Capturar a tecla ou o botão apertando, nas configurações do projeto.
- [x] Vibração (`vibrar`), parando na pausa e no Parar.
- [x] Até 4 jogadores, cada um com o seu controle (Inspetor > Jogador).
- [x] Nomes dos botões conforme o controle (Xbox, PlayStation, Nintendo).
- [x] Painel Controle, que mostra ao vivo o que o controle manda.

### Animação — feito em 27/12/2026

- [x] Misturar pela velocidade (ou outro valor) sem script.
- [x] Camadas por osso (atacar andando) e movimento vindo da animação (root
      motion; só deslocamento, sem giro).
- [x] Editor de estados e transições, com condições (painel Animador).
- [x] Prender um objeto a um osso (Inspetor > Preso a um osso).
- [x] Animar posição, giro, escala e cor por quadros-chave, com ou sem modelo
      (sem prévia no editor: vê-se no Play).

### Partículas — feito em 27/12/2026

- [x] Textura e folha de quadros, curvas de tamanho e cor ao longo da vida.
- [x] Formas de emissão (esfera, cone, caixa, anel, superfície do objeto),
      rastros e colisão com o cenário (sem empurrar nada; só no Play).
- [x] Vários emissores por objeto.
- [x] Bloom opcional, desligado por padrão (Configurações do projeto).

### Colisor — feito em 27/12/2026

- Gerar ao importar o modelo, inteiro ou por parte.
- Decomposição convexa, para corpos dinâmicos de forma côncava.
- Caixas de dano presas aos ossos.

Gerar ao importar ou pelo Inspetor (caixa, caixa por parte, malha, casco ou
várias partes convexas), e caixas de dano presas a ossos, ligadas por evento. A
decomposição é uma aproximação; a caixa segue o osso com um quadro de atraso.

### Navegação — feito em 27/12/2026

- Componente de agente: destino, velocidade e desvio pelo Inspetor.
- Vários tamanhos de agente.
- Obstáculos que se movem, saltos, descidas e áreas com custo.

Componente Navegação no objeto: agente (seguir, ir a um ponto, patrulhar, parar,
desviar), tamanhos por agente, obstáculo que se move, ligações de salto e
descida e áreas com custo. Descida de beirais não é automática.

### Eventos — feito em 27/12/2026

- [x] Ligar um evento a uma ação pronta, sem escrever função.
- [x] Várias ações por evento, com atraso opcional.
- [x] Eventos próprios declarados e escolhidos em listas.

---

## 8. Rumo a uma engine completa

Anotado em 27/12/2026. As fases 1 a 3 estão programadas.

### Objetivo

Cobrir o que quase todo jogo usa em Unity, Unreal ou Godot, para qualquer jogo e
qualquer pessoa. Ter tudo o que elas têm não é meta realista: são muitos anos de
equipes grandes.

### Regras para cada item

- Pode ser feito à mão no editor, sem escrever código.
- A IA faz o mesmo pelo MCP, no mesmo momento em que o item é entregue.
- Os scripts alcançam o que faz sentido durante o jogo.
- Projetos e cenas antigos continuam abrindo.
- A engine dá as peças; mecânicas de um jogo específico ficam fora dela.

### Fase 1: jogo completo

- [x] Botões e menus, com mouse, teclado e controle (foco).
- [x] Salvar e carregar o progresso.
- [x] Pausar o jogo (menus continuam andando) e sair.
- [x] Opções do jogador: volume, resolução, tela cheia e controles.
- [x] Tela de carregamento na troca de cena.

### Fase 2: áudio

- [x] Mixer com grupos (música, efeitos, voz).
- [x] Som 3D, que muda com a distância e a direção.
- [x] Volume, tom e transições por script e por evento.

Os três grupos são fixos. O som 3D é distância e panorama, ouvido da câmera:
sem HRTF, frente e trás, paredes, reverberação ou Doppler.

### Fase 3: visual

- [x] Céu (skybox) e neblina.
- [x] Ajustes de sombra e de pós-processamento.
- [x] Materiais com texturas, editados no editor.
- [x] Shaders.

Ficou de fora: atmosfera física e neblina volumétrica; neblina sobre o céu;
TAA, desfoque de movimento, auto-exposição e sombras de contato; compressão de
texturas; shader de vértice, editor de shader por nós e `tempo` que siga a pausa;
ações de aparência na aba Eventos. (Materiais e shaders em Modelos 3D foram
adicionados na Seção 9.)

### Fase 4: mundo

- [x] Terreno.
- [x] Pintura de vegetação e objetos.
- [x] Fases grandes carregadas aos poucos.
- [x] Luz pré-calculada.

Ficou de fora: cavernas e paredes verticais no terreno, LOD do terreno e mais de
4 camadas; vento e LOD na vegetação; edição de um trecho dentro da cena
principal (cada um é uma cena aberta à parte), trechos nos salvamentos e barra
de progresso; lightmap em modelos 3D e na vegetação, sondas de luz para objetos
móveis, denoiser e cálculo na GPU.

### Fase 5: 2D

Os detalhes estão na seção 6.

- [x] Sprites, tilemaps, física e animação 2D.

Ficou de fora: colisores poligonais arbitrários e plataformas só de subida
(one-way) no tilemap; iluminação 2D (luzes e sombras 2D); camadas múltiplas num
mesmo arquivo de tilemap (use um objeto `MapaDeBlocos` por camada) e auto-tiling;
navegação 2D própria.

### Fase 6: produção

- [x] Prefab dentro de prefab.
- [x] Tradução do jogo para outros idiomas.
- [x] Medidor de desempenho.
- [x] Importação de mais formatos.
- [x] Extensões do editor.

Ficou de fora: pluralização/ICU e fontes por idioma/RTL nas traduções; breakdown
por sistema/GPU no medidor de desempenho (mede quadro total, tempo dos scripts,
contagens e memória RSS); importação de `.fbx`/`.dae`/animações em `.obj` (`.obj`
converte malha, UVs, normais e cores difusas do `.mtl` para `.glb`); extensões
com painéis egui próprios ou bibliotecas nativas (extensões são scripts Rhai em
`assets/extensoes/*.rhai` com ações no menu e execução via MCP).

### Fase 7: plataformas e rede

- [x] Exportar para Windows a partir do Linux.
- [x] Web e celular.
- [x] Multiplayer (feito em 29/12/2026): `crates/chronos_rede` (QUIC e
  WebSocket), salas, servidor de encontro com código de sala, descoberta na rede
  local, servidor dedicado, autoridade no anfitrião, segredos por jogador,
  objetos sincronizados, interpolação, predição do Character Controller, painel
  Rede, Play com várias janelas, ações prontas, API Rhai, MCP `estado_da_rede` e
  as demonstrações `testes/cartas` e `testes/arena`. Uso e regras no `AGENTS.md`.
  - Ficou de fora: furar NAT (UDP hole punching), compensação de atraso,
    predição de Rigidbody, WebTransport, contas e lista pública de salas,
    migração de anfitrião e TLS no WebSocket do próprio jogo.
  - Limites: pelo código de sala o encontro consegue ler o tráfego; endereço sem
    a impressão do certificado é criptografado, mas não autenticado.
  - Testado: testes sem janela (atraso, perda, pacote inválido, queda e
    reconexão); na mesma máquina Linux, anfitrião e cliente com janela, servidor
    sem janela, encontro por código de sala e descoberta por broadcast.
  - Não testado: duas máquinas, a internet, Windows, Web fora do
    Chromium do app e por `wss://` ou código de sala (testados só a entrada e o
    movimento por `ws://` na própria máquina), Android num aparelho (só compila;
    a descoberta na rede local pode não receber sem a trava de multicast) e o
    pacote do encontro no CI.

Exportação para Windows (x86_64): janela `Arquivo > Build do jogo` e ferramenta
MCP `exportar_jogo` (sempre gravando em `build/` e com andamento/erro em
`estado.build`). Pelo código-fonte usa `cargo-xwin` (`x86_64-pc-windows-msvc`);
no editor instalado exige o modelo `.exe` da mesma versão (extraído de
`chronos-editor-<versão>-windows-x86_64.tar.gz` em
`~/.config/chronos-engine/modelos/<versão>/windows-x86_64/`). Validado no Wine
(cabeçalho PE `WINDOWS_GUI`, `--versao`, `--instalar` e execução real de jogo
exportado com captura de tela); ficou de fora o download automático do modelo e
validação em máquina Windows nativa (DirectX 12, WASAPI, XInput).

Exportação para Web (`wasm32-unknown-unknown`): gera `index.html`,
`chronos_jogo.js`, `chronos_jogo_bg.wasm`, `assets.pak` (`CPAK`) e `assets/`
pelo editor ou MCP (`exportar_jogo` com `plataforma: "web"`). Pelo código-fonte
usa `wasm32-unknown-unknown` (`getrandom_backend="wasm_js"`) + `wasm-bindgen`;
no editor instalado exige modelo Web da mesma versão em
`~/.config/chronos-engine/modelos/<versão>/web/`. Salvamentos e opções usam
`localStorage`. Validado rodando em servidor HTTP local no navegador com cena 2D
renderizada sem erros de console; ficou de fora otimização de tamanho com
`wasm-opt`/compressão, download automático de modelo Web e recursos dependentes
de desktop ("Sair" não fecha a aba, autoplay de áudio exige clique, `localStorage`
limitado a ~5 MB).

Exportação para Android (`aarch64-linux-android`, ARM64, API mínima 26): gera um
`.apk` `NativeActivity` assinado em debug via `cargo-ndk` + Android SDK (`aapt2`,
`zipalign`, `apksigner`, `keytool`, sem Gradle) ou modelo `.so` ARM64 em
`~/.config/chronos-engine/modelos/<versão>/android/`, também pelo MCP
(`plataforma: "android"`). Inclui leitura de `assets.pak` pelo `AssetManager`,
tela cheia travada na orientação escolhida (`Horizontal` padrão, `Vertical` ou
`Livre`), ícone do app configurável em `Configurações do projeto` (gerando os
mipmaps `mdpi`..`xxxhdpi` e favicon na Web), salvamentos/opções em
`internal_data_path()` e suporte a toque (menus e `jogo.toques` com `nx`/`ny`).
Validado gerando um APK real assinado (`apksigner verify`, `zipalign -c -p 4` e
`aapt2 dump badging`) e testado em celular Android real; ficou de fora
arquiteturas 32-bit/`x86_64`, assinatura de produção/AAB para Play Store e
teclado virtual nativo.

Modelos de exportação no CI e download automático: o workflow
`.github/workflows/versao.yml` passa a compilar e publicar em paralelo
`chronos-modelo-<versão>-web.tar.gz` e `chronos-modelo-<versão>-android.tar.gz`,
indexados junto aos editores no `versoes.ron` (`ferramentas/indice.py`). Tanto o
modal `Arquivo > Build do jogo` (`src/exportar/modelos.rs`) quanto a aba
"Baixar versões" do Chronos Hub (`hub/src/baixar.rs` e `hub/src/versoes.rs`)
permitem baixar, validar por SHA-256 e instalar os modelos Web, Android e
Windows em `~/.config/chronos-engine/modelos/<versão>/` com um clique.

Consoles exigem contrato e kits dos fabricantes; ficam fora.

### Em paralelo: IA e usuário comum

- [x] MCP com tudo o que o editor já faz (feito na seção 4, fase 4, em
  29/12/2026: navegação, preso a osso, configurações do projeto, importação de
  arquivos, gerar colisores, rede e build).
- [x] Tutorial e projetos-modelo (feitos em 29/12/2026: Vazio 3D, Vazio 2D,
  Aventura 3D, Plataforma 2D e `docs/tutorial.md` em Ajuda > Tutorial).
- [ ] Programar sem escrever código (como os Blueprints). Hoje há só os eventos
  com ações prontas.

---

## 8. Versionamento (Git e Plastic SCM)

### Objetivo

Integrar controle de versão ao Editor e ao Chronos Hub, funcionando tanto com
**Git** quanto com **Plastic SCM (Unity Version Control)** por meio de uma
interface única de provedores.

### Como é hoje

O versionamento está no editor (painel `Versionamento`, barra de status e
"Novo projeto") e no Hub. O provedor Git é testado com o `git` de verdade; o do
Plastic foi escrito a partir da ajuda do `cm` 11 e **ainda não foi usado com um
servidor**.

Ficou de fora: detectar um repositório numa pasta acima do projeto; juntar ramos
(merge) e resolver conflitos pelo editor; escolher trechos de um arquivo no
commit; diff visual de cenas e imagens; histórico de um arquivo só; configurar o
Git LFS; nome e e-mail do Git pelo editor; senha ou frase de SSH (use um agente);
ferramentas MCP de versionamento.

- Cenas, prefabs, materiais, idiomas e `projeto.ron` já são texto puro (RON),
  amigáveis a diff e histórico.
- Projetos novos já nascem com `.gitignore` (`/build` e `/.lixeira`).
- `src/vigia.rs` e `src/editor/recarregar.rs` já detectam e recarregam arquivos
  alterados no disco (por exemplo, após uma troca de ramo ou atualização).

### Provedores e arquitetura

A abordagem recomendada é uma abstração comum (ex.: trait `Provedor` em
`src/versionamento/`) executando as CLIs do sistema em segundo plano, sem travar
a interface e reaproveitando SSH, credenciais e organizações já configurados:

| Provedor | CLI | Detecção | Ignorados | Recursos principais |
|---|---|---|---|---|
| **Git** | `git` | `.git/` | `.gitignore` | Staging, commits, branches, diff, `push`/`pull`/`fetch` e aviso para binários grandes (sugestão de Git LFS). |
| **Plastic SCM (Unity Version Control)** | `cm` | `.plastic/` | `ignore.conf` | Workspaces, pending changes, check-in (changesets), branches, update/switch e **travamento de arquivos (locks)** para binários e cenas compartilhadas (`.glb`, áudios, imagens, `.ron`). |

### Interface no Editor e no Hub

- **Painel encaixável `Versionamento` (`paineis::Painel::Versionamento`):**
  provedor ativo, ramo/branch atual, lista de arquivos alterados/novos/excluídos,
  visualizador simples de diff para texto (`.ron`, `.rhai`, `.wgsl`), campo de
  mensagem + botão Commit/Check-in, reverter arquivo, histórico recente e
  troca/criação de ramo.
- **Barra de status do Editor:** selo discreto com o ramo atual e a contagem de
  arquivos modificados (clicar abre o painel).
- **Modal "Novo projeto" (Editor e Hub):** opção de inicializar o projeto com
  **Nenhum**, **Git** ou **Plastic SCM** (criando `.gitignore` ou `ignore.conf`
  conforme a escolha).
- **Chronos Hub:** selo opcional nos cartões de projeto indicando o provedor e
  o ramo atual.

### Fases

**Fase 1 — Base e Git local**
- [x] Criar a abstração de provedor (`src/versionamento/`) e detecção automática
  por `.git/` ou `.plastic/`.
- [x] Adicionar o painel encaixável `Versionamento` com status dos arquivos,
  diff de texto, commit, reverter arquivo e histórico local.
- [x] Exibir ramo e contagem de pendências na barra de status do Editor.
- [x] Permitir inicializar repositório Git pelo painel e no modal "Novo projeto".

**Fase 2 — Ramos, remoto e Hub**
- [x] Listar, criar e trocar ramos com proteção para cena e scripts não salvos.
- [x] Configurar remoto (`origin`), `push`, `pull` e `fetch`, exibindo commits
  à frente/atrás e aviso de conflitos.
- [x] Alertar antes do commit sobre binários grandes (sugerindo Git LFS).
- [x] Exibir selo de provedor/ramo nos cartões do Chronos Hub.

**Fase 3 — Plastic SCM (`cm`)**
- [x] Implementar o provedor `cm`: status (pending changes), check-in
  (changesets), histórico, branches e update/switch.
- [x] Gerar `ignore.conf` (`/build` e `/.lixeira`) e permitir inicializar ou
  conectar um workspace Plastic.
- [x] Gerenciar **locks** (travar/destravar arquivos e indicar quem travou) no
  painel Projeto e no painel Versionamento.

### Pontos de atenção

- Todos os comandos de CLI rodam em thread separada para nunca travar a
  interface.
- Bloquear troca de ramo, `pull`/`update` ou reversão durante o Play ou quando
  houver cena/script com alterações não salvas (ou oferecer salvar antes).
- Tratar ausência da CLI (`git` ou `cm`) com mensagem clara e instrução de
  instalação.
- Em conflitos de merge em arquivos `.ron`, sinalizar o arquivo para resolução
  externa e nunca sobrescrever a cena aberta com arquivo inválido (o modal
  `cena_mudou_fora` já protege contra isso).

---

## 9. Melhorias apontadas pelo uso

Levantadas em 29/12/2026 ao fazer um jogo de verdade na engine e implementadas
em 29/12/2026.

### O que falta

- [x] **Mira no mouse.** Adicionados `mouse_no_chao()`/`mouse_no_chao(altura)`,
  `mouse_2d()`/`mouse_2d(z)`, `raio_do_mouse()`, `raio_da_tela(x, y)` e
  `jogo.vista` (`largura`, `altura`), reutilizando `Camera::viewport_to_world`
  em câmera perspectiva e ortográfica, na aba Jogo e em janela própria.
- [x] **Material e shader do projeto em modelos.** `Tipo::Modelo` agora aceita
  `UsaMaterial` (Inspetor, seleção múltipla, arrastar e soltar, MCP e
  hot-reload), sobrescrevendo as malhas filhas do glTF com `StandardMaterial` ou
  `ComShader` (incluindo `obj.parametro_1..4` e `obj.cor` no Play) e restaurando
  os materiais originais ao remover.
- [x] **Dados comuns a todos os salvamentos.** Adicionados `salvar_global`,
  `ler_global`, `apagar_global` e `limpar_globais` gravados em `global.ron` com
  gravação atômica, proteção contra arquivo corrompido e suporte a Web
  (`localStorage`) e Android.
- [x] **`raio()` com muitos colisores.** Medido com 500 colisores e 1.000 raios:
  pré-filtragem por AABB contígua (`Vec3A`) com redução progressiva de alcance
  baixou de ~19,5 µs/raio para ~2,8 µs/raio (~7x mais rápido), preservando
  equivalência exata de retorno.
- [x] **Teto de operações dos scripts.** Tornado configurável em `projeto.ron`,
  `Editar > Configurações do projeto` e MCP `configurar_projeto`
  (`limite_de_operacoes`, padrão `100000`, faixa `10000`..`5000000`, nunca
  desligável) com mensagem clara no Console quando estourado.

### Erros e incômodos

- [x] **`AGENTS.md` se contradiz sobre prefabs:** seção "Prefabs" atualizada
  para documentar prefabs aninhados (`DoPrefab { arquivo, parte, no_pai }`) e
  detecção de ciclos.
- [x] **Erro falso no servidor dedicado:** `sem_janela()` agora desativa
  `RenderPlugin` e os plugins de renderização GPU (inicializando manualmente os
  assets necessários), eliminando o `ERROR` falso de `ExtractResourcePlugin::<ClearColor>`.
- [x] **Conferir o projeto sem abrir:** adicionada a flag `--conferir`
  (combinável com `--projeto <pasta>`) para validar `projeto.ron`, cenas,
  prefabs, materiais, shaders `.wgsl`, idiomas e sintaxe de todos os scripts
  Rhai sem janela, saindo com `0` ou erro.

## Ordem sugerida

1. ~~Hub, fases 1 a 4.~~ Feito.
2. ~~Publicar versões (índice e pacotes).~~ Feito: GitHub Releases.
3. ~~MCP, fases 1 a 3.~~ Feito.
4. **Jogo completo** (seção 8, fase 1).
5. **Áudio, visual e mundo** (fases 2 a 4).
6. **Jogos 2D** (fase 5, seção 6).
7. **Produção, plataformas e rede** (fases 6 e 7).
8. ~~Versionamento (Git e Plastic SCM) (seção 8).~~ Feito.

## A decidir

- Se o C# voltar: o Rhai continua junto ou sai? Eventos, variáveis no Inspetor
  e depurador teriam de ser refeitos em parte.
- O `ChronosEdge` passa a ser o primeiro projeto criado pelo Hub?
- Decidido: projeto novo leva o arquivo de ignorados do provedor escolhido; sem
  versionamento, só o `.gitignore`, como antes.
