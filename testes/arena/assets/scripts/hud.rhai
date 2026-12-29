fn atualizar(obj, dt, jogo) {
    let r = jogo.rede;
    let linhas = if r.ativa {
        "Você é o jogador " + quem_sou() + if r.modo == "cliente" { ", ping " + r.ping + " ms" } else { "" }
    } else {
        "WASD anda, Espaço pula"
    };
    for j in 1..5 {
        let pontos = estado("pontos" + j);
        if pontos != () && (!r.ativa && j == 1 || r.jogadores.some(|p| p.id == j)) {
            linhas += "\nJogador " + j + ": " + pontos;
        }
    }
    obj.texto = linhas;
    obj
}
