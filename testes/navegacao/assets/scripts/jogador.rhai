// Anda com WASD, as setas ou o analógico; Espaço ou A pula.
// Esconda-se atrás do muro ou do pilar para o inimigo perder você de vista.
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
