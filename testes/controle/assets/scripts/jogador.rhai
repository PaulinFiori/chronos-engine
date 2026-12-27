// O mesmo script para os dois: o campo Jogador do Inspetor diz de quem é o
// controle. O jogador 1 também joga pelo teclado (WASD e espaço).
fn atualizar(obj, dt, jogo) {
    obj.x += (jogo.valor.direita - jogo.valor.esquerda) * 5.0 * dt;
    obj.z += (jogo.valor.tras - jogo.valor.frente) * 5.0 * dt;
    if jogo.apertou_acao.pular {
        obj.y = 2.0;
        vibrar(0.8, 0.25);
    }
    if obj.y > 0.5 { obj.y -= 4.0 * dt; }
    obj
}
