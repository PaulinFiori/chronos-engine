//@param niveis_cor: float = 24.0 [4.0..64.0 passo=2.0] "Níveis por canal RGB (estilo 15-bit PSX)" @categoria "Paleta" @ordem 1
//@param forca_dither: float = 0.45 [0.0..1.0 passo=0.05] "Intensidade do dithering Bayer 4x4" @categoria "Paleta" @ordem 2

fn bayer4(px: vec2<f32>) -> f32 {
    let x = i32(floor(px.x)) & 3;
    let y = i32(floor(px.y)) & 3;
    let m = array<f32, 16>(
        0.0, 8.0, 2.0, 10.0,
        12.0, 4.0, 14.0, 6.0,
        3.0, 11.0, 1.0, 9.0,
        15.0, 7.0, 13.0, 5.0,
    );
    return m[y * 4 + x] / 16.0 - 0.5;
}

fn efeito(e: EntradaPos) -> vec4<f32> {
    let c = cor_da_cena(e.uv);
    let d = bayer4(e.pixel) * (forca_dither / max(niveis_cor, 2.0));
    let q = floor((c.rgb + vec3<f32>(d)) * niveis_cor + 0.5) / niveis_cor;
    return vec4<f32>(clamp(q, vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
}
