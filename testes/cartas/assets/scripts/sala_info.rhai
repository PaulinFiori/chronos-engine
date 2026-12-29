// Quem está na sala.
fn atualizar(obj, dt, jogo) {
    let r = jogo.rede;
    let linhas = "";
    if r.erro != "" {
        linhas = r.erro;
    } else if r.ativa && !r.conectado {
        linhas = "Conectando...";
    } else if r.ativa {
        linhas = "Sala " + r.sala;
        if r.codigo != "" {
            linhas += " (código " + r.codigo + ")";
        }
        for j in r.jogadores {
            linhas += "\n" + j.id + ". " + j.nome + if j.id == r.eu { " (você)" } else { "" };
        }
    } else {
        linhas = "Hospede, entre em uma sala ou jogue sozinho.";
    }
    obj.texto = linhas;
    obj
}
