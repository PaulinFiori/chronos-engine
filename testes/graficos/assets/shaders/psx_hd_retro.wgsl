//@param grade_snapping: float = 240.0 [0.0..640.0 passo=10.0] "Resolução virtual do vertex snapping (0 desliga)" @categoria "PSX" @ordem 1
//@param niveis_luz: float = 5.0 [0.0..16.0 passo=1.0] "Faixas de quantização da iluminação (0 = contínua)" @categoria "PSX" @ordem 2
//@param forca_dither: float = 0.25 [0.0..1.0 passo=0.05] "Intensidade do dithering Bayer 4x4" @categoria "PSX" @ordem 3
//@param cor_sombra: cor = (22, 16, 34) "Cor das áreas mais escuras" @categoria "Estilo" @ordem 4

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

fn vertice(e: EntradaVertice, v: Vertice) -> Vertice {
    var out = v;
    if grade_snapping > 1.0 && out.posicao_clip.w > 0.001 {
        let g = vec2<f32>(grade_snapping, grade_snapping * 0.75);
        let ndc = out.posicao_clip.xy / out.posicao_clip.w;
        let quant = floor(ndc * g + 0.5) / g;
        out.posicao_clip = vec4<f32>(quant * out.posicao_clip.w, out.posicao_clip.z, out.posicao_clip.w);
        out.usar_clip = true;
    }
    return out;
}

fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var out = s;
    out.rugosidade = max(out.rugosidade, 0.75);
    return out;
}

fn apos_iluminacao(e: Entrada, r: Iluminacao) -> Iluminacao {
    var out = r;
    if niveis_luz > 0.5 {
        let lum = max(dot(out.cor.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0001);
        let d = bayer4(e.tela) * (forca_dither / niveis_luz);
        let q = max(floor((lum + d) * niveis_luz + 0.5) / niveis_luz, 0.0);
        let base = out.cor.rgb * (q / lum);
        out.cor = vec4<f32>(mix(cor_sombra, base, clamp(q * 2.5, 0.0, 1.0)), out.cor.a);
    }
    return out;
}
