// Mostra o placar no texto em que está.
fn atualizar(obj, dt, jogo) {
    obj.texto = "Cristais " + jogo.global.itens + " / " + obj.total + "    Vidas " + jogo.global.vidas;
    obj
}

fn ao_iniciar(obj) {
    obj.total = grupo("cristais").len();
    obj
}
