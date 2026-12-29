fn nome_da_carta(carta) {
    let valores = ["2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K", "A"];
    let naipes = ["ouros", "espadas", "copas", "paus"];
    valores[carta % 13] + " de " + naipes[carta / 13]
}

fn variaveis() {
    #{ indice: 0 }
}

fn atualizar(obj, dt, jogo) {
    let mao = privado("mao");
    obj.visivel = mao != () && obj.indice < mao.len;
    if obj.visivel {
        obj.texto = nome_da_carta(mao[obj.indice]);
        obj.ativo = estado("fase") == "jogando" && estado("vez") == quem_sou();
    }
    obj
}

fn ao_clicar(obj) {
    enviar("jogar", obj.indice);
    obj
}
