// Jogo de vazas para 4: cada um joga uma carta por vez e a maior leva a mesa.
// Só quem tem autoridade decide; a mão de cada um só vai para o dono.
fn ao_iniciar(obj) {}

fn humano(j) {
    if !na_rede() {
        return j == 1;
    }
    for p in jogadores() {
        if p.id == j {
            return !p.bot && p.conectado;
        }
    }
    false
}

fn passar_a_vez(j) {
    definir_estado("vez", j);
    cancelar("jogar_bot");
    if !humano(j) {
        depois(0.8, "jogar_bot");
    }
}

fn dar_as_cartas() {
    let baralho = [];
    for carta in 0..52 {
        baralho.push(carta);
    }
    baralho = embaralhar(baralho);
    for j in 1..5 {
        let mao = [];
        for i in 0..5 {
            mao.push(baralho.pop());
        }
        definir_privado(j, "mao", mao);
        definir_estado("cartas" + j, 5);
        definir_estado("pontos" + j, 0);
    }
    definir_estado("mesa", []);
    definir_estado("aviso", "");
    definir_estado("fase", "jogando");
    passar_a_vez(1);
}

fn ao_iniciar_partida(obj) {
    if tem_autoridade() {
        dar_as_cartas();
    }
}

// Maior número ganha; no empate, o naipe.
fn forca(carta) {
    (carta % 13) * 4 + carta / 13
}

fn jogar(j, indice) {
    if estado("fase") != "jogando" || estado("vez") != j {
        return;
    }
    let mao = privado_de(j, "mao");
    if mao == () || type_of(indice) != "i64" || indice < 0 || indice >= mao.len {
        return;
    }
    let carta = mao.remove(indice);
    definir_privado(j, "mao", mao);
    definir_estado("cartas" + j, mao.len);
    let mesa = estado("mesa");
    mesa.push([j, carta]);
    definir_estado("mesa", mesa);
    if mesa.len < 4 {
        passar_a_vez(j % 4 + 1);
        return;
    }
    let melhor = mesa[0];
    for jogada in mesa {
        if forca(jogada[1]) > forca(melhor[1]) {
            melhor = jogada;
        }
    }
    let vencedor = melhor[0];
    definir_estado("pontos" + vencedor, estado("pontos" + vencedor) + 1);
    definir_estado("aviso", "Jogador " + vencedor + " leva a mesa");
    definir_estado("fase", "recolhendo");
    definir_estado("vez", vencedor);
    depois(2.0, "recolher");
}

fn recolher(obj) {
    definir_estado("mesa", []);
    let vencedor = estado("vez");
    if estado("cartas" + vencedor) > 0 {
        definir_estado("aviso", "");
        definir_estado("fase", "jogando");
        passar_a_vez(vencedor);
        return;
    }
    let campeao = 1;
    for j in 2..5 {
        if estado("pontos" + j) > estado("pontos" + campeao) {
            campeao = j;
        }
    }
    definir_estado("aviso", "Fim de jogo: jogador " + campeao + " venceu");
    definir_estado("fase", "fim");
}

fn jogar_bot(obj) {
    let j = estado("vez");
    if !humano(j) {
        jogar(j, 0);
    }
}

fn ao_receber(obj, nome, valor, de) {
    if tem_autoridade() && nome == "jogar" {
        jogar(de, valor);
    }
}

// Quem cai ou sai passa a ser jogado pelo computador.
fn ao_jogador_cair(obj, j) {
    if tem_autoridade() && estado("vez") == j {
        depois(0.8, "jogar_bot");
    }
}

fn ao_jogador_sair(obj, j) {
    if tem_autoridade() && estado("vez") == j {
        depois(0.8, "jogar_bot");
    }
}
