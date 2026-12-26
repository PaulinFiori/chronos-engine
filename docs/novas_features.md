# Novas features da Chronos Engine

Planejamento. **Nada daqui está implementado.**

1. [Scripts em C#](#1-scripts-em-c)
2. [Chronos Hub](#2-chronos-hub)

---

## 1. Scripts em C#

### Objetivo

Escrever o comportamento dos objetos em C#, como no Unity. A engine continua em
Rust; só os scripts mudam de linguagem.

### Como é hoje

- Scripts Rhai em `assets/scripts/*.rhai`.
- `atualizar(obj, dt, jogo)` roda 60 vezes por segundo no Play.
- Abrem em um editor externo; no Inspetor há só a prévia.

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
- [ ] Compilar os scripts ao salvar ou antes do Play.
- [ ] Mostrar erros de compilação e exceções no Console, com arquivo e linha.
- [ ] Recarregar os scripts compilados sem fechar o editor.
- [ ] "Criar > Script" gera um `.cs`; prévia e editor externo valem para `.cs`.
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
- Baixar versões pelo Hub fica para depois, quando houver onde publicá-las.

### Fluxo

1. O usuário abre o Hub.
2. Escolhe um projeto.
3. O Hub inicia o editor da versão do projeto, apontando para a pasta dele.
4. O Hub fecha ou minimiza (preferência).

### O que precisa mudar na engine

- [ ] **Projeto como pasta própria**, fora do repositório da engine. Hoje, sem
      `CHRONOS_PROJETO`, o editor usa os `assets/` do repositório.
- [ ] Editor aceitar o projeto na linha de comando, por exemplo
      `chronos_engine --projeto ~/Jogos/ChronosEdge`.
- [ ] Gravar a versão do editor em `projeto.ron`, continuando a ler os antigos.
- [ ] Modelo de projeto novo (câmera, luz, chão e pastas).
- [ ] **Build sem o código-fonte.** Hoje o build roda `cargo build` na pasta onde
      a engine foi compilada; um editor instalado não pode depender disso.
- [ ] Instalação de um editor: pasta por versão, com um arquivo dizendo qual é.
- [ ] Guardar as listas em `~/.config/chronos-engine/`.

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

## Ordem sugerida

1. **Hub, fases 1 e 2.** Separar projeto e engine define onde ficam os scripts.
2. **C#, fases 1 a 3.**
3. **Hub, fases 3 e 4.**

## A decidir

- O Rhai continua junto com o C# ou sai?
- O Hub precisa rodar só no Linux ou também no Windows?
- O `ChronosEdge` passa a ser o primeiro projeto criado pelo Hub?
