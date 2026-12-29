// Quando o herói encosta, conta um ponto e some.
fn ao_entrar_gatilho(obj, outro, jogo) {
    if outro == "Heroi" && obj.pega != true {
        obj.pega = true;
        obj.visivel = false;
        obj.colisor_ligado = false;
        obj.tocar_som = true;
        jogo.global.itens += 1;
    }
    obj
}
