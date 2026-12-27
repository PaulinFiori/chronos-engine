# Chronos Engine

Engine de jogos 3D em Rust, sobre o [Bevy](https://bevy.org), com editor, física
e scripts em [Rhai](https://rhai.rs).

A engine está em desenvolvimento: a versão é a 0.1.0 e formatos e API ainda podem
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

## O que tem

- **Editor** com painéis encaixáveis, hierarquia, inspetor, ferramentas de mover,
  girar e escalar, prefabs, materiais, modelos `.glb`/`.gltf`, desfazer e temas
  claro e escuro.
- **Play dentro do editor**, com pausa, quadro a quadro e velocidade do tempo.
  Dá para ver e mudar os objetos durante o jogo; o Parar desfaz.
- **Scripts em Rhai**, com eventos, timers, scripts globais e troca de cena.
- **Editor de scripts** com autocompletar, pontos de parada, busca em todos os
  arquivos, dobra de blocos e ajuda com F1.
- **Física** (avian3d): corpos, colisores, gatilhos, juntas e Character
  Controller.
- **Build do jogo** em um executável com os `assets/`.
- **Chronos Hub** para organizar projetos e versões do editor.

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
