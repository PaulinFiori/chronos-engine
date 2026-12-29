// Entra no endereço (ou código de sala) digitado.
fn ao_iniciar(obj) {
    obj.endereco = "127.0.0.1";
    obj
}

fn atualizar(obj, dt, jogo) {
    if jogo.digitado != "" {
        obj.endereco += jogo.digitado;
    }
    if jogo.apertou.apagar && obj.endereco.len > 0 {
        obj.endereco = obj.endereco.sub_string(0, obj.endereco.len - 1);
    }
    obj.texto = "Entrar em " + obj.endereco;
    obj
}

fn ao_clicar(obj) {
    entrar(obj.endereco);
    obj
}
