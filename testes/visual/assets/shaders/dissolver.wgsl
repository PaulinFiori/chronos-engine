// Parâmetro 1: quanto já sumiu, de 0 a 1.
fn acaso(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let ruido = acaso(floor(e.uv * 40.0));
    if ruido < e.parametros.x {
        discard;
    }
    if e.parametros.x > 0.0 && ruido < e.parametros.x + 0.08 {
        saida.brilho = vec3<f32>(4.0, 1.2, 0.2);
    }
    return saida;
}
