fn atualizar(obj, dt, jogo) {
    let linhas = "Você é o jogador " + quem_sou();
    for j in 1..5 {
        let pontos = estado("pontos" + j);
        if pontos != () {
            linhas += "\nJogador " + j + ": " + pontos + " pontos, " + estado("cartas" + j) + " cartas";
        }
    }
    let vez = estado("vez");
    let aviso = estado("aviso");
    if aviso != () && aviso != "" {
        linhas += "\n\n" + aviso;
    } else if vez == quem_sou() {
        linhas += "\n\nSua vez";
    } else if vez != () {
        linhas += "\n\nVez do jogador " + vez;
    }
    obj.texto = linhas;
    obj
}
