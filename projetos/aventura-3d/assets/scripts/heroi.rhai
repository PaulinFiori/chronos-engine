// Anda com WASD, setas ou analógico; Espaço ou A pula. O guarda tira uma vida
// e devolve o herói ao começo.
fn variaveis() { #{ velocidade: faixa(5.0, 1.0, 12.0), pulo: faixa(5.5, 2.0, 10.0) } }

fn ao_iniciar(obj, jogo) {
    // Começa uma partida nova.
    jogo.global.itens = 0;
    jogo.global.vidas = 3;
    jogo.global.fim = "";
    obj.inicio_x = obj.x;
    obj.inicio_y = obj.y;
    obj.inicio_z = obj.z;
    obj.protegido = 0.0;
    obj
}

fn atualizar(obj, dt, jogo) {
    obj.protegido -= dt;
    if jogo.global.fim != "" { return obj; }

    let x = jogo.valor.direita - jogo.valor.esquerda;
    let z = jogo.valor.tras - jogo.valor.frente;
    let tamanho = sqrt(x * x + z * z);
    if tamanho > 1.0 {
        x /= tamanho;
        z /= tamanho;
    }
    obj.x += x * obj.velocidade * dt;
    obj.z += z * obj.velocidade * dt;
    // Vira para onde anda (a frente do modelo é +Z).
    if tamanho > 0.1 { obj.rot_y = atan(x, z) * 180.0 / PI(); }
    if jogo.apertou_acao.pular && obj.no_chao {
        obj.vy = obj.pulo;
    }
    obj
}

fn ao_entrar_gatilho(obj, outro, jogo) {
    if outro == "Inimigo" && obj.protegido <= 0.0 && jogo.global.fim == "" {
        jogo.global.vidas -= 1;
        obj.protegido = 1.5;
        obj.tocar_som = true;
        obj.x = obj.inicio_x;
        obj.y = obj.inicio_y;
        obj.z = obj.inicio_z;
        obj.teleportar = true;
        if jogo.global.vidas <= 0 { jogo.global.fim = "derrota"; }
    }
    obj
}
