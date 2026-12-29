// Procura na rede local e entra na primeira sala achada.
fn ao_iniciar(obj) {
    obj.procurando = false;
    obj
}

fn atualizar(obj, dt, jogo) {
    let salas = jogo.rede.salas;
    if obj.procurando && salas.len > 0 {
        obj.procurando = false;
        entrar(salas[0].endereco);
    }
    obj.texto = if obj.procurando { "Procurando salas..." } else { "Procurar na rede local" };
    obj
}

fn ao_clicar(obj) {
    obj.procurando = true;
    procurar_salas();
    obj
}
