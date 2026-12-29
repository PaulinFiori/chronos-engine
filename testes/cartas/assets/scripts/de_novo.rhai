fn atualizar(obj, dt, jogo) {
    obj.visivel = estado("fase") == "fim" && tem_autoridade();
    obj
}

fn ao_clicar(obj) {
    iniciar_partida();
    obj
}
