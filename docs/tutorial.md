# Tutorial da Chronos Engine

Do zero até um jogo exportado: um herói que anda e pula, moedas para pegar, um
placar e uma tela de vitória. Leva menos de uma hora. Cada passo termina com um
**Confira**: só siga adiante quando ele der certo.

Nomes em negrito são os que aparecem na tela. `A » B` quer dizer: abra **A** e
escolha **B**.

## 1. Criar o projeto

1. No editor, abra **Arquivo » Novo projeto...** (no Chronos Hub, o botão
   **+ Novo projeto**).
2. Dê o nome `Moedas`, escolha a pasta e, em **Começar de**, marque
   **Vazio 3D**.
3. Clique em **Criar**. Um novo editor abre com o projeto.

**Confira:** a **Hierarquia** mostra `Chao`, `Sol`, `Camera` e `Tela`.

## 2. Conhecer a tela

- **Hierarquia**: os objetos da cena.
- **Cena e jogo**: a aba **Cena** é onde você monta; a aba **Jogo** é o que a
  câmera vê.
- **Inspetor**: as propriedades do objeto selecionado.
- **Projeto**: os arquivos (scripts, imagens, sons).
- **Console**: avisos e erros.

Aperte Ctrl+P para dar Play e Ctrl+P de novo para parar. Nada que acontece no
Play fica gravado na cena.

**Confira:** no Play, a tecla Esc abre o menu de pausa e **Continuar** o fecha.

## 3. Criar o herói

1. Na Hierarquia, **+ Criar » Objeto 3D » Cápsula**.
2. No Inspetor, troque o nome para `Jogador` (o campo do topo). Os scripts
   procuram os objetos pelo nome, então escreva exatamente assim.
3. Em **Transform**, deixe a posição em X 0, Y 1, Z 3.
4. No fim do Inspetor, **+ Adicionar componente » Character Controller**.

**Confira:** no Play, a cápsula fica em pé no chão, sem afundar.

## 4. Andar e pular

1. No painel Projeto, clique na pasta `scripts` e depois em
   **+ Criar » Script**, com o nome `jogador`.
2. Dê dois cliques no arquivo, apague tudo, cole o texto abaixo e salve com
   Ctrl+S.

O arquivo é `scripts/jogador.rhai`:

```rhai
// Aparece no Inspetor: dá para mudar sem mexer no script.
fn variaveis() { #{ velocidade: 5.0, pulo: 5.5 } }

// Roda 60 vezes por segundo.
fn atualizar(obj, dt, jogo) {
    obj.x += (jogo.valor.direita - jogo.valor.esquerda) * obj.velocidade * dt;
    obj.z += (jogo.valor.tras - jogo.valor.frente) * obj.velocidade * dt;
    if jogo.apertou_acao.pular && obj.no_chao {
        obj.vy = obj.pulo;
    }
    obj
}
```

3. Selecione o `Jogador` e, no Inspetor, **+ Adicionar script**, escolhendo
   `scripts/jogador.rhai`.

**Confira:** no Play, WASD (ou as setas) anda e Espaço pula. Se nada acontecer,
veja o Console: ele diz a linha do erro.

## 5. A câmera segue o herói

Crie outro script na pasta `scripts`, chamado `camera`.

O arquivo é `scripts/camera.rhai`:

```rhai
// Fica sempre no mesmo lugar em relação ao herói.
fn atualizar(obj, dt, jogo) {
    let alvo = jogo.objetos["Jogador"];
    obj.x = alvo.x;
    obj.z = alvo.z + 10.0;
    obj
}
```

Coloque-o no objeto `Camera`.

**Confira:** no Play, o herói continua no meio da vista enquanto anda.

## 6. A primeira moeda

1. **+ Criar » Objeto 3D » Caixa**, com o nome `Moeda 1`.
2. Posição X 4, Y 1, Z 0. Em **Forma**, **Tamanho** 0.5 nos três eixos.
3. A caixa já nasce com um **Box Collider**. No componente, marque
   **Is Trigger**: assim o herói atravessa e a engine só avisa o toque.
4. Na seção **Grupos**, escreva `moedas` e aperte Enter.

Crie o script `moeda`.

O arquivo é `scripts/moeda.rhai`:

```rhai
// Gira, e some quando o herói encosta.
fn atualizar(obj, dt) {
    obj.rot_y += 90.0 * dt;
    obj
}

fn ao_entrar_gatilho(obj, outro, jogo) {
    if outro == "Jogador" {
        obj.destruir = true;
    }
    obj
}
```

Coloque-o na `Moeda 1`.

**Confira:** no Play, a moeda some quando o herói passa por ela. Ao parar, ela
volta.

## 7. Mais moedas

Com a `Moeda 1` selecionada, aperte Ctrl+D, mude a posição da cópia e repita
(o nome das cópias não importa):

- segunda moeda: X -4, Y 1, Z 0
- terceira moeda: X 0, Y 1, Z -4

As cópias levam o script, o colisor e o grupo.

**Confira:** as três moedas giram no Play e as três podem ser pegas.

## 8. O placar

1. Selecione `Tela` na Hierarquia. Ela é um **Canvas**: o que se cria dentro
   dela é interface.
2. **+ Criar » Interface (UI) » Texto**, com o nome `Placar`.
3. No Inspetor, em **Transform**, posição X 0, Y 300.

Crie o script `placar`.

O arquivo é `scripts/placar.rhai`:

```rhai
fn ao_iniciar(obj) {
    obj.total = grupo("moedas").len();
    obj
}

fn atualizar(obj, dt) {
    let restam = grupo("moedas").len();
    obj.texto = "Moedas " + (obj.total - restam) + " / " + obj.total;
    if restam == 0 && obj.ganhou != true {
        obj.ganhou = true;
        // Chama a função `vencer` de quem estiver no grupo "fim".
        avisar_grupo("fim", "vencer");
    }
    obj
}
```

Coloque-o no `Placar`.

**Confira:** no Play, o placar começa em `0 / 3` e sobe a cada moeda.

## 9. A tela de vitória

1. Selecione `Tela` e crie **+ Criar » Interface (UI) » Grupo (layout)**, com o
   nome `Vitoria`.
2. No Inspetor dele, marque **Tela inteira** e **Começa escondido**, e em
   **Grupos** escreva `fim`.
3. Com `Vitoria` selecionado, crie **+ Criar » Interface (UI) » Texto** (escreva
   `Você venceu!`) e depois selecione `Vitoria` de novo e crie
   **+ Criar » Interface (UI) » Botão**, com o nome e o texto `De novo`.

Crie o script `vitoria`.

O arquivo é `scripts/vitoria.rhai`:

```rhai
fn vencer(obj, quem) {
    obj.visivel = true;
    pausar_jogo();
    obj
}
```

Coloque-o no `Vitoria`.

4. Selecione o botão e abra a aba **Eventos** (ao lado do Inspetor). Dê dois
   cliques em **Clicado**, escolha em **O que fazer**
   **Continuar o jogo** e clique em **Ligar**.
5. Ligue um segundo, também em **Clicado**: **Trocar de cena**, com
   `cenas/principal.ron`.

Salve a cena com Ctrl+S.

**Confira:** pegando as três moedas, a tela aparece e o jogo para; **De novo**
começa outra partida.

## 10. Exportar

1. **Arquivo » Build do jogo...**
2. Em **Plataforma**, deixe **Este sistema**, escolha uma pasta vazia e clique
   em **Construir**.
3. Abra o executável que aparece na pasta.

**Confira:** o jogo abre sozinho, sem o editor, já no Play.

Para Windows, Web ou Android, escolha a plataforma na mesma janela; se faltar o
modelo dela, a própria janela oferece baixar.

## Daqui em diante

- **Ajuda » API dos scripts** lista tudo o que um script pode fazer; F1 sobre um
  nome abre direto nele.
- Crie um projeto a partir de **Aventura 3D** ou **Plataforma 2D** e leia os
  scripts: têm menus, inimigos, sons e derrota.
- **Editar » Acesso para IAs (MCP)...** deixa um assistente ler e, se você
  permitir, alterar o projeto.
