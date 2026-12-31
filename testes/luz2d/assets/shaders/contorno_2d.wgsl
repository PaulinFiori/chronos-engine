//@param cor_borda: cor = (255, 214, 92) "Cor do contorno pixelado"
//@param espessura: float = 1.0 [1.0..4.0] "Espessura em pixels"

fn superficie_2d(e: Entrada2d, s: Superficie2d) -> Superficie2d {
    var r = s;
    if r.cor.a < 0.1 {
        let p = e.tamanho_pixel * espessura;
        let viz = max(
            max(textura_2d(e.uv + vec2<f32>(p.x, 0.0)).a, textura_2d(e.uv - vec2<f32>(p.x, 0.0)).a),
            max(textura_2d(e.uv + vec2<f32>(0.0, p.y)).a, textura_2d(e.uv - vec2<f32>(0.0, p.y)).a)
        );
        if viz > 0.25 {
            r.cor = vec4<f32>(cor_borda, 1.0);
            r.emissao = cor_borda * 0.45;
        }
    }
    return r;
}
