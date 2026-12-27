// A luz própria vai e volta. Parâmetro 1: vezes por segundo.
fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let ritmo = select(e.parametros.x, 1.0, e.parametros.x == 0.0);
    let onda = sin(e.tempo * ritmo * 6.2831853) * 0.5 + 0.5;
    saida.brilho = s.cor.rgb * onda * 2.0;
    return saida;
}
