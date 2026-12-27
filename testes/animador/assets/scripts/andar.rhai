// Só move. Quem escolhe as animações é o Animador (mistura, camada e transições).
fn atualizar(obj, dt, jogo) {
    obj.x += (jogo.valor.direita - jogo.valor.esquerda) * -2.0 * dt;
    obj.z += (jogo.valor.frente - jogo.valor.tras) * 2.0 * dt;
    obj
}
