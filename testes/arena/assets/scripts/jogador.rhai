// Cada jogador controla um boneco. `mover` roda no anfitrião com os comandos do
// dono e, com predição, também na máquina do dono.
fn mover(obj, dt, jogo) {
    let x = jogo.valor.direita - jogo.valor.esquerda;
    let z = jogo.valor.tras - jogo.valor.frente;
    if tem_autoridade() && eh_bot(quem_manda()) {
        // O bot corre atrás da moeda.
        let moeda = jogo.objetos["Moeda"];
        let dx = moeda.x - obj.x;
        let dz = moeda.z - obj.z;
        let longe = max(sqrt(dx * dx + dz * dz), 0.1);
        x = 0.6 * dx / longe;
        z = 0.6 * dz / longe;
    }
    obj.x += x * 6.0 * dt;
    obj.z += z * 6.0 * dt;
    if jogo.apertou_acao.pular && obj.no_chao {
        obj.vy = 5.0;
    }
    obj
}

fn max(a, b) {
    if a > b { a } else { b }
}
