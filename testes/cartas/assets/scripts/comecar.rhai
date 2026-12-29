// Quem manda completa a mesa com bots e começa. Os outros avisam que estão
// prontos, e é assim que um servidor dedicado sabe quando começar.
fn atualizar(obj, dt, jogo) {
    if tem_autoridade() {
        obj.ativo = true;
        obj.texto = "Começar (bots completam a mesa)";
        return obj;
    }
    let pronto = jogadores().some(|p| p.id == quem_sou() && p.pronto);
    obj.ativo = !pronto;
    obj.texto = if pronto { "Pronto! Esperando começar" } else { "Estou pronto" };
    obj
}

fn ao_clicar(obj) {
    if !tem_autoridade() {
        pronto(true);
        return obj;
    }
    if na_rede() {
        for i in jogadores().len..4 {
            adicionar_bot();
        }
    }
    iniciar_partida();
    obj
}
