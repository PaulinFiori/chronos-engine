// Movimento 2D: A/D ou setas no desktop/Web, controle, e toque na tela no celular.
fn atualizar(obj, dt, jogo) {
    let dir = jogo.valor.direita - jogo.valor.esquerda;
    let quer_pular = jogo.apertou_acao.pular || jogo.apertou_acao.frente;

    // Controles virtuais por toque (multi-touch: andar na esquerda + pular na direita).
    for t in jogo.toques {
        if t.terminou {
            continue;
        }
        if t.ny > 0.55 {
            if t.nx < 0.17 {
                dir = -1.0;
            } else if t.nx < 0.35 {
                dir = 1.0;
            } else if t.nx > 0.72 {
                quer_pular = true;
            }
        }
    }

    let velocidade = 5.5;
    obj.x += dir * velocidade * dt;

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

    if quer_pular && obj.no_chao {
        obj.vy = 7.8;
    }

    obj
}
