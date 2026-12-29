// A/D, setas ou analógico andam; Espaço, W ou A do controle pulam. Espinho,
// gosma ou buraco tiram uma vida e devolvem o herói ao começo.
fn variaveis() { #{ velocidade: faixa(5.5, 1.0, 12.0), pulo: faixa(8.0, 3.0, 14.0) } }

fn ao_iniciar(obj, jogo) {
    jogo.global.itens = 0;
    jogo.global.vidas = 3;
    jogo.global.fim = "";
    obj.inicio_x = obj.x;
    obj.inicio_y = obj.y;
    obj.protegido = 0.0;
    obj.perdeu = false;
    obj
}

fn atualizar(obj, dt, jogo) {
    obj.protegido -= dt;
    if jogo.global.fim != "" { return obj; }

    let dir = jogo.valor.direita - jogo.valor.esquerda;
    obj.x += dir * obj.velocidade * dt;
    if dir > 0.05 {
        obj.espelhar_x = false;
        animar("correr");
    } else if dir < -0.05 {
        obj.espelhar_x = true;
        animar("correr");
    } else {
        parar_animacao();
        obj.quadro = 0;
    }
    if (jogo.apertou_acao.pular || jogo.apertou_acao.frente) && obj.no_chao {
        obj.vy = obj.pulo;
    }

    // Caiu num buraco, ou um perigo encostou (`ao_entrar_gatilho` avisa).
    if (obj.y < -8.0 || obj.perdeu) && obj.protegido <= 0.0 {
        jogo.global.vidas -= 1;
        obj.protegido = 1.0;
        obj.tocar_som = true;
        obj.x = obj.inicio_x;
        obj.y = obj.inicio_y;
        obj.vy = 0.0;
        obj.teleportar = true;
        if jogo.global.vidas <= 0 { jogo.global.fim = "derrota"; }
    }
    obj.perdeu = false;
    obj
}

fn ao_entrar_gatilho(obj, outro, jogo) {
    if grupo("perigos").contains(outro) { obj.perdeu = true; }
    obj
}
