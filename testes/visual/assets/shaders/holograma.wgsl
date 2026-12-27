// A borda brilha e linhas sobem. Parâmetro 1: velocidade.
fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let borda = pow(1.0 - abs(dot(normalize(e.normal), normalize(e.vista))), 2.0);
    let pressa = select(e.parametros.x, 1.0, e.parametros.x == 0.0);
    let linhas = step(0.5, fract(e.posicao.y * 8.0 - e.tempo * pressa * 2.0));
    saida.brilho = s.cor.rgb * (borda * 3.0 + linhas * 0.4);
    saida.cor = vec4<f32>(s.cor.rgb * 0.2, s.cor.a);
    return saida;
}
