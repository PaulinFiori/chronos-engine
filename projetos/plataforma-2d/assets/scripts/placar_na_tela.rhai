// Mostra o placar no texto em que está.
fn atualizar(obj, dt, jogo) {
    obj.texto = "Moedas " + jogo.global.itens + " / " + obj.total + "    Vidas " + jogo.global.vidas;
    obj
}

fn ao_iniciar(obj) {
    obj.total = grupo("moedas").len();
    obj
}
