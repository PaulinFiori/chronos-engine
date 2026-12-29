// Aparece quando o heroi chega na bandeira.
// Os scripts da interface continuam rodando com o jogo pausado.
fn atualizar(obj, dt, jogo) {
    if jogo.global.fim == "vitoria" && obj.mostrada != true {
        obj.mostrada = true;
        obj.visivel = true;
        obj.tocar_som = true;
        pausar_jogo();
    }
    obj
}
