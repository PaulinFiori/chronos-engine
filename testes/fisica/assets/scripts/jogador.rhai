// Anda com WASD, as setas ou o analógico; Espaço ou A pula.
// Em frente fica a escada, à esquerda a rampa de 30 graus e à direita a de 55,
// que é íngreme demais (o limite é 45).
fn variaveis() {
    #{ velocidade: 4.0, pulo: 5.0 }
}

fn atualizar(obj, dt, jogo) {
    let x = jogo.valor.direita - jogo.valor.esquerda;
    let z = jogo.valor.tras - jogo.valor.frente;
    let tamanho = sqrt(x * x + z * z);
    if tamanho > 1.0 {
        x /= tamanho;
        z /= tamanho;
    }
    obj.x += x * obj.velocidade * dt;
    obj.z += z * obj.velocidade * dt;
    if jogo.apertou_acao.pular && obj.no_chao {
        obj.vy = obj.pulo;
    }
    obj
}
