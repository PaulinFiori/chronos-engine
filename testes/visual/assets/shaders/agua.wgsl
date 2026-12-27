// Parâmetros: 1 velocidade, 2 tamanho das ondas (0 usa o padrão).
fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let pressa = select(e.parametros.x, 1.0, e.parametros.x == 0.0);
    let escala = select(e.parametros.y, 2.0, e.parametros.y == 0.0);
    let t = e.tempo * pressa;
    let p = e.posicao.xz * escala;
    let onda = sin(p.x + t) * sin(p.y * 1.3 - t * 0.8) * 0.5 + 0.5;
    saida.cor = vec4<f32>(mix(s.cor.rgb * 0.6, s.cor.rgb * 1.6, onda * onda), s.cor.a);
    saida.rugosidade = 0.08;
    return saida;
}
