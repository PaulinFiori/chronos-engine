// Movimento do jogador com WASD.
// Usa `jogo.dt_real` para o Chronos não deixar o jogador lento.
fn atualizar(obj, dt, jogo) {
    let velocidade = 5.0;
    let x = 0.0;
    let z = 0.0;
    if jogo.tecla.w { z -= 1.0; }
    if jogo.tecla.s { z += 1.0; }
    if jogo.tecla.a { x -= 1.0; }
    if jogo.tecla.d { x += 1.0; }

    let tamanho = (x * x + z * z).sqrt();
    if tamanho > 0.0 {
        let passo = velocidade * jogo.dt_real / tamanho;
        obj.x += x * passo;
        obj.z += z * passo;
    }
    obj
}
