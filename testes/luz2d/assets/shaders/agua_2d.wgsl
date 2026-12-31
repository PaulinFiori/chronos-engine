//@param amplitude: float = 0.018 [0.0..0.08] "Amplitude da ondulação"
//@param velocidade: float = 2.6 [0.0..10.0] "Velocidade das ondas"

fn superficie_2d(e: Entrada2d, s: Superficie2d) -> Superficie2d {
    var r = s;
    let dx = sin(e.uv.y * 22.0 + e.tempo * velocidade) * amplitude;
    let dy = cos(e.uv.x * 18.0 + e.tempo * velocidade * 0.8) * amplitude * 0.5;
    let tex = textura_2d(e.uv + vec2<f32>(dx, dy));
    let brilho = smoothstep(0.62, 0.92, sin(e.uv.x * 28.0 + e.tempo * 3.0) * 0.5 + 0.5);
    r.cor = vec4<f32>(tex.rgb + vec3<f32>(0.12, 0.22, 0.26) * brilho, tex.a);
    r.emissao = vec3<f32>(0.04, 0.16, 0.24) * (0.4 + brilho * 0.6);
    return r;
}
