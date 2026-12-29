// A chegada.
fn ao_entrar_gatilho(obj, outro, jogo) {
    if outro == "Heroi" && jogo.global.fim == "" { jogo.global.fim = "vitoria"; }
    obj
}
