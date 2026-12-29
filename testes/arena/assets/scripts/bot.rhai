fn atualizar(obj, dt, jogo) {
    obj.visivel = jogo.rede.modo == "anfitriao" && jogo.rede.jogadores.len < 4;
    obj
}

fn ao_clicar(obj) {
    adicionar_bot();
    obj
}
