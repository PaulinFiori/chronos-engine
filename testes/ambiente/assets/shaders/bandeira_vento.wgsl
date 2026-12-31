//@param cor_tecido: cor = (220, 62, 48) "Cor principal da bandeira"
//@param amplitude: float = 0.32 [0.0..1.5] "Amplitude da ondulação ao vento"

fn vertice(e: EntradaVertice, v: Vertice) -> Vertice {
    var s = v;
    let peso = clamp(e.uv.x, 0.0, 1.0);
    let forca = max(e.vento.z, 0.5);
    let fase = e.tempo * (2.5 + forca * 0.65) - e.uv.x * 5.2 + e.uv.y * 1.4;
    let onda = sin(fase) * amplitude * peso * clamp(forca / 4.0, 0.3, 2.2);
    let dir_v = vec3<f32>(e.vento.x, 0.0, e.vento.y);
    let perp = vec3<f32>(-dir_v.z, 0.0, dir_v.x);
    s.posicao_mundo += perp * onda + dir_v * (peso * 0.08 * clamp(forca / 4.0, 0.0, 2.0));
    return s;
}

fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var r = s;
    let listra = step(0.42, e.uv.y) * step(e.uv.y, 0.58);
    r.cor = vec4<f32>(mix(cor_tecido, vec3<f32>(0.96, 0.84, 0.36), listra), 1.0);
    r.rugosidade = 0.72;
    return r;
}
