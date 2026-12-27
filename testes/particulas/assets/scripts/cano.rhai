// Espaço ou A: a brasa telegrafa o tiro e o traçante sai 0,7 s depois.
// F ou X: faísca de parry no meio. C: câmera lenta.
fn atualizar(obj, dt, jogo) {
    if jogo.apertou_acao.pular {
        emitir("mirou");
        depois(0.7, "atirar");
    }
    if jogo.apertou.f || jogo.controle.x && obj.segurava_x != true {
        criar("prefabs/faisca.ron", 0.0, 1.2, 0.5);
    }
    obj.segurava_x = jogo.controle.x;
    if jogo.apertou.c {
        escala_do_tempo(if jogo.escala < 1.0 { 1.0 } else { 0.2 });
    }
    obj
}

fn atirar(obj) {
    rajada_ate(2.7, 1.2, 0.0);
    obj
}
