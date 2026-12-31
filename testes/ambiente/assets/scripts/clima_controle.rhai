fn atualizar(obj, dt, jogo) {
    if jogo.apertou["1"] { clima("limpo"); }
    if jogo.apertou["2"] { clima("nublado"); }
    if jogo.apertou["3"] { clima("nebuloso"); }
    if jogo.apertou["4"] { clima("chuva"); }
    if jogo.apertou["5"] { clima("tempestade"); }
    if jogo.apertou["6"] { clima("noite"); }
    if jogo.apertou["7"] { hora_do_dia(7.0); }
    if jogo.apertou["8"] { hora_do_dia(16.8); }
    if jogo.apertou["9"] { vento(1.0, 0.35, 11.0, 0.65, 3.0); }
    if jogo.apertou["0"] { vento(1.0, 0.35, 2.5, 0.35, 1.5); }
    obj
}
