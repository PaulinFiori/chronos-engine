// Anda: W ou o analógico. Ataca: Espaço, clique, A ou RT.
// C liga a câmera lenta e R faz o boneco ignorá-la.
fn atualizar(obj, dt, jogo) {
    if jogo.apertou.c { escala_do_tempo(if jogo.escala < 1.0 { 1.0 } else { 0.3 }); }
    if jogo.apertou.r { obj.animacao_tempo_real = obj.animacao_tempo_real != true; }
    if jogo.apertou_acao.pular || jogo.apertou_acao.atirar {
        reiniciar_animacao("atacando");
    } else if obj.animacao != "atacando" || obj.quadro_da_animacao >= 45 {
        // Quanto mais inclinado o analógico, mais rápido o passo.
        let passo = jogo.valor.frente;
        if passo > 0.0 { animar("andando", #{ velocidade: passo }); } else { animar("parado"); }
    }
    obj
}

// "golpe" abre a janela de dano (quadro 18) e "golpe:fim" a fecha (26).
fn ao_animacao(obj, evento) {
    print(evento + " no quadro " + obj.quadro_da_animacao);
    obj
}
