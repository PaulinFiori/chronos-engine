// Terceira pessoa: a câmera fica acima e atrás do herói, sem girar.
fn variaveis() { #{ altura: faixa(10.0, 2.0, 20.0), distancia: faixa(7.0, 3.0, 20.0) } }

fn atualizar(obj, dt, jogo) {
    let alvo = jogo.objetos["Heroi"];
    obj.x = alvo.x;
    obj.y = alvo.y + obj.altura;
    obj.z = alvo.z + obj.distancia;
    obj
}
