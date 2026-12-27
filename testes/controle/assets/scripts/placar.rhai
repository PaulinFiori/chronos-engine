// Mostra os botões com o nome que cada controle usa.
fn atualizar(obj, dt, jogo) {
    let texto = "";
    for i in 0..2 {
        let c = jogo.controles[i];
        let linha = "Jogador " + (i + 1) + ": ";
        if c.conectado {
            linha += c.tipo + " - pula com " + c.nomes.a;
            if c.a { linha += " (apertado)"; }
        } else {
            linha += "sem controle";
        }
        texto += linha + "\n";
    }
    obj.texto = texto;
    obj
}
