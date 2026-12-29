// Gira no lugar; quando o herói encosta, conta um ponto e some.
fn atualizar(obj, dt) {
    obj.rot_y += 90.0 * dt;
    obj
}

fn ao_entrar_gatilho(obj, outro, jogo) {
    if outro == "Heroi" && obj.pego != true {
        obj.pego = true;
        obj.visivel = false;
        obj.colisor_ligado = false;
        obj.tocar_som = true;
        jogo.global.itens += 1;
        if jogo.global.itens >= grupo("cristais").len() { jogo.global.fim = "vitoria"; }
    }
    obj
}
