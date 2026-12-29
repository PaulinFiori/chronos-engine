fn nome_da_carta(carta) {
    let valores = ["2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K", "A"];
    let naipes = ["ouros", "espadas", "copas", "paus"];
    valores[carta % 13] + " de " + naipes[carta / 13]
}

fn atualizar(obj, dt, jogo) {
    let mesa = estado("mesa");
    let linhas = "Mesa";
    if mesa != () {
        for jogada in mesa {
            linhas += "\nJogador " + jogada[0] + ": " + nome_da_carta(jogada[1]);
        }
    }
    obj.texto = linhas;
    obj
}
