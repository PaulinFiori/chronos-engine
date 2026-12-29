// Tela inicial: aparece uma vez por Play, com o jogo parado. O botão "Jogar"
// (veja a aba Eventos dele) continua o jogo e esconde esta tela.
fn ao_iniciar(obj, jogo) {
    if jogo.global.comecou != true {
        jogo.global.comecou = true;
        obj.visivel = true;
        pausar_jogo();
    }
    obj
}
