# Chronos Engine: guia para agentes de IA

Leia este arquivo antes de explorar o código. Ele diz onde cada coisa está, para
você abrir só o que a tarefa pede. **Atualize-o quando mudar a estrutura, um
formato de arquivo ou a API dos scripts.**

## O projeto

Engine própria em Rust sobre o Bevy 0.20, com editor no estilo da Unity
(bevy_egui 0.43). Primeiro serve ao jogo Chronos Edge, depois a outros.
O usuário fala português: código, comentários, interface e respostas em português.

O GDD do jogo fica fora deste repositório, no projeto Unreal:
`~/Documentos/Unreal Projects/ChronosEdge/Docs/gdd_chronos_edge.md`.

Acesso da IA pela própria engine (MCP) está adiado pelo usuário. Não proponha.

## Comandos

```sh
cargo run      # abre o editor
cargo test     # testes, sem janela
cargo fmt      # antes de terminar
```

## Mapa do código

| Arquivo | Responsabilidade |
|---|---|
| `src/main.rs` | Monta o app e a captura de tela automática |
| `src/cena.rs` | Formato da cena (`Objeto`, `Tipo`), ler, gravar, restaurar; cria malha e material a partir dos componentes |
| `src/jogo.rs` | Play, pausa, Chronos e execução dos scripts em 60 Hz |
| `src/scripts.rs` | Motor Rhai e o que os scripts enxergam |
| `src/projeto.rs` | Arquivos de `assets/`: criar, listar, excluir; `Material` |
| `src/console.rs` | Mensagens da aba Console |
| `src/editor/mod.rs` | Layout, barra de cima, atalhos e comandos |
| `src/editor/hierarquia.rs` | Lista de objetos; criar, duplicar, excluir |
| `src/editor/inspetor.rs` | Propriedades do objeto selecionado |
| `src/editor/arquivos.rs` | Painel Projeto, janelas de criar/excluir, inspetor de arquivos |
| `src/editor/vista.rs` | Câmera do editor, grade, clique, setas e anéis |
| `src/editor/historico.rs` | Desfazer e refazer |
| `src/editor/tema.rs` | Cores e espaçamentos |

## Dados

```
assets/cenas/*.ron        cenas (a inicial é principal.ron)
assets/materiais/*.ron    cor, metalico, rugosidade
assets/scripts/*.rhai     comportamento dos objetos
testes/cena.ron           cena fixa dos testes (no formato antigo, de propósito)
.lixeira/                 itens excluídos pelo editor (fora do Git)
```

`assets/` é conteúdo do usuário, editado pelo editor. Não sobrescreva sem
necessidade, e não use esses arquivos como base de testes.

## Regras da arquitetura

- **Comportamento vem de scripts.** Não crie "papéis" ou tipos de ator fixos em
  Rust; a engine só fornece tempo, entrada e o Chronos.
- O editor altera componentes (`Tipo`, `UsaMaterial`, `UsaScripts`, `Transform`,
  `Name`). Quem cria malha, material e luz é `aplicar_tipo`, em `cena.rs`.
- `NaCena(n)` marca o que pertence à cena e guarda a ordem.
- Arquivos `.ron` são alterados por pedidos (`PedidoDeCena`), atendidos em `Last`.
- Uma cena tem exatamente uma câmera.
- Campo novo em `Objeto` precisa entrar em: ler, `criar`, `restaurar`,
  `capturar`, duplicar (hierarquia) e no teste do histórico.
- Mudar o formato da cena exige continuar lendo o antigo
  (veja `Objeto::atualizar_formato`).

## API dos scripts

```rhai
fn atualizar(obj, dt, jogo) {   // `atualizar(obj, dt)` também vale
    obj                          // sempre devolva o obj
}
```

- `obj`: `x`, `y`, `z`, `rot_x`, `rot_y`, `rot_z` (graus, ordem YXZ).
- `dt`: tempo do mundo, a 30% com o Chronos ativo.
- `jogo.dt_real`: tempo sem Chronos (use no jogador).
- `jogo.tecla.`: `w a s d espaco shift cima baixo esquerda direita`.
- `jogo.objetos["Nome"].x` (também `y`, `z`): posições no início do quadro.
- Um objeto pode ter vários scripts; rodam na ordem da lista.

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
`CHRONOS_ARQUIVO=materiais/metal.ron`. Para não tocar nos arquivos do usuário,
aponte `CHRONOS_PROJETO` e `CHRONOS_CENA` para uma cópia de `assets/`.

## Git

`main` acompanha `origin`. Só faça commit ou push quando o usuário pedir.
