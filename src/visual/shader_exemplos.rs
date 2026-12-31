//! Exemplos funcionais e originais de shaders WGSL usando a API pública da Chronos.

/// Todos os shaders de exemplo disponíveis no editor de shaders.
pub const EXEMPLOS: [(&str, &str); 18] = [
    ("Textura simples", crate::projeto::SHADER_NOVO),
    (
        "Pixelização",
        r#"// Amostra a textura numa grade virtual de baixa resolução.
//@param resolucao_virtual: vec2 = (64.0, 64.0) "Quantidade de texels virtuais" @categoria("Retro")
//@param intensidade: float = 1.0 [0.0..1.0 passo=0.05] "Mistura entre normal e pixelado"
fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let grade = max(resolucao_virtual, vec2<f32>(1.0));
    let uv_px = (floor(e.uv * grade) + vec2<f32>(0.5)) / grade;
    let uv_final = mix(e.uv, uv_px, intensidade);
    saida.cor = s.cor * textura(uv_final);
    return saida;
}
"#,
    ),
    (
        "PSX HD-Retro",
        r#"// Estética PlayStation 1 HD-Retro: vertex snapping, iluminação quantizada,
// dithering Bayer 4x4 e paleta reduzida. Combine com filtragem Pixelado e affine no material.
//@param snapping: float = 0.6 [0.0..1.0 passo=0.05] "Força do vertex snapping" @categoria("Geometria") @ordem(1)
//@param grade_vertices: vec2 = (320.0, 240.0) "Grade virtual dos vértices" @categoria("Geometria") @ordem(2)
//@param niveis_luz: int = 5 [2..16] "Degraus de iluminação" @categoria("Iluminação") @ordem(3)
//@param niveis_cor: int = 24 [4..64] "Níveis por canal (32 = 15-bit PSX)" @categoria("Cores") @ordem(4)
//@param intensidade_dither: float = 0.35 [0.0..1.0 passo=0.05] "Força do dithering Bayer" @categoria("Cores") @ordem(5)
//@param cor_sombra: cor = (22, 18, 34) "Tom das áreas escuras" @categoria("Iluminação") @ordem(6)

fn bayer4(p: vec2<f32>) -> f32 {
    let x = i32(floor(p.x)) & 3;
    let y = i32(floor(p.y)) & 3;
    let i = y * 4 + x;
    var m = array<f32, 16>(
        0.0,  8.0,  2.0, 10.0,
       12.0,  4.0, 14.0,  6.0,
        3.0, 11.0,  1.0,  9.0,
       15.0,  7.0, 13.0,  5.0
    );
    return (m[i] / 16.0) - 0.5;
}

fn vertice(e: EntradaVertice, v: Vertice) -> Vertice {
    var saida = v;
    if snapping > 0.001 && v.posicao_clip.w > 0.0001 {
        let grade = max(grade_vertices, vec2<f32>(16.0)) * 0.5;
        let ndc = v.posicao_clip.xy / v.posicao_clip.w;
        let preso = floor(ndc * grade + vec2<f32>(0.5)) / grade;
        let xy = mix(ndc, preso, snapping) * v.posicao_clip.w;
        saida.posicao_clip = vec4<f32>(xy, v.posicao_clip.z, v.posicao_clip.w);
        saida.usar_clip = true;
    }
    return saida;
}

fn superficie(e: Entrada, s: Superficie) -> Superficie {
    return s;
}

fn apos_iluminacao(e: Entrada, r: Iluminacao) -> Iluminacao {
    var saida = r;
    let dither = bayer4(e.tela) * intensidade_dither;
    let degraus = max(f32(niveis_luz), 2.0);
    let lum = dot(r.cor.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let lum_q = floor(max(lum, 0.0) * degraus + 0.5 + dither * 0.5) / degraus;
    let fator = select(0.0, lum_q / max(lum, 0.0001), lum > 0.0001);
    var cor = max(r.cor.rgb * fator, cor_sombra * r.cor_base.rgb * 0.4);
    let passos = max(f32(niveis_cor), 2.0);
    let ldr = clamp(cor, vec3<f32>(0.0), vec3<f32>(1.0));
    let hdr_extra = max(cor - vec3<f32>(1.0), vec3<f32>(0.0));
    let quant = floor(ldr * passos + vec3<f32>(0.5 + dither)) / passos;
    saida.cor = vec4<f32>(clamp(quant, vec3<f32>(0.0), vec3<f32>(1.0)) + hdr_extra, r.cor.a);
    return saida;
}
"#,
    ),
    (
        "Toon shading",
        r#"// Sombreamento em faixas (cel shading) com brilho de borda (rim light).
//@param faixas: int = 3 [2..8] "Quantidade de faixas de luz" @categoria("Toon")
//@param cor_sombra: cor = (28, 22, 46) "Cor das sombras" @categoria("Toon")
//@param forca_borda: float = 0.4 [0.0..2.0 passo=0.05] "Intensidade do rim lighting" @categoria("Borda")
//@param cor_borda: cor = (190, 220, 255) "Cor da borda iluminada" @categoria("Borda")
fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    saida.rugosidade = max(s.rugosidade, 0.85);
    return saida;
}

fn apos_iluminacao(e: Entrada, r: Iluminacao) -> Iluminacao {
    var saida = r;
    let n = max(f32(faixas), 2.0);
    let base = max(r.cor_base.rgb, vec3<f32>(0.001));
    let luz = r.cor.rgb / base;
    let lum = dot(luz, vec3<f32>(0.2126, 0.7152, 0.0722));
    let faixa = floor(clamp(lum, 0.0, 2.0) * n + 0.35) / n;
    let iluminado = mix(cor_sombra, vec3<f32>(1.0), clamp(faixa, 0.0, 1.0)) * r.cor_base.rgb;
    let fresnel = pow(1.0 - max(dot(normalize(e.normal), normalize(e.vista)), 0.0), 3.0);
    let rim = step(0.45, fresnel) * cor_borda * forca_borda;
    saida.cor = vec4<f32>(iluminado + rim, r.cor.a);
    return saida;
}
"#,
    ),
    (
        "Dithering Bayer",
        r#"// Dithering ordenado Bayer 4x4 sobre a imagem iluminada com paleta reduzida.
//@param niveis: int = 8 [2..32] "Níveis por canal"
//@param forca: float = 0.6 [0.0..1.5 passo=0.05] "Força da trama Bayer"
fn bayer(p: vec2<f32>) -> f32 {
    let x = i32(floor(p.x)) & 3;
    let y = i32(floor(p.y)) & 3;
    var m = array<f32, 16>(
        0.0,  8.0,  2.0, 10.0,
       12.0,  4.0, 14.0,  6.0,
        3.0, 11.0,  1.0,  9.0,
       15.0,  7.0, 13.0,  5.0
    );
    return (m[y * 4 + x] / 16.0) - 0.5;
}

fn apos_iluminacao(e: Entrada, r: Iluminacao) -> Iluminacao {
    var saida = r;
    let n = max(f32(niveis), 2.0);
    let d = bayer(e.tela) * forca;
    let c = clamp(r.cor.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let q = floor(c * n + vec3<f32>(0.5 + d)) / n;
    saida.cor = vec4<f32>(clamp(q, vec3<f32>(0.0), vec3<f32>(1.0)), r.cor.a);
    return saida;
}
"#,
    ),
    (
        "Vertex snapping",
        r#"// Prende os vértices projetados numa grade de tela após skinning/animação (estilo PS1).
//@param intensidade: float = 1.0 [0.0..1.0 passo=0.05] "Força do snapping"
//@param grade: vec2 = (240.0, 180.0) "Resolução virtual da grade"
fn vertice(e: EntradaVertice, v: Vertice) -> Vertice {
    var saida = v;
    if intensidade > 0.001 && v.posicao_clip.w > 0.0001 {
        let g = max(grade, vec2<f32>(16.0)) * 0.5;
        let ndc = v.posicao_clip.xy / v.posicao_clip.w;
        let preso = floor(ndc * g + vec2<f32>(0.5)) / g;
        let xy = mix(ndc, preso, intensidade) * v.posicao_clip.w;
        saida.posicao_clip = vec4<f32>(xy, v.posicao_clip.z, v.posicao_clip.w);
        saida.usar_clip = true;
    }
    return saida;
}
"#,
    ),
    (
        "Água animada",
        r#"// Ondulação geométrica nos vértices e reflexo brilhante na superfície.
//@param velocidade: float = 1.2 [0.0..5.0 passo=0.1] "Velocidade das ondas"
//@param amplitude: float = 0.08 [0.0..0.5 passo=0.01] "Altura das ondas"
//@param frequencia: float = 2.5 [0.2..10.0 passo=0.1] "Frequência espacial"
//@param cor_espuma: cor = (210, 240, 255) "Cor das cristas"
fn vertice(e: EntradaVertice, v: Vertice) -> Vertice {
    var saida = v;
    let t = e.tempo * velocidade;
    let p = v.posicao_mundo.xz * frequencia;
    let onda = sin(p.x + t) * cos(p.y * 0.8 - t * 0.9);
    saida.posicao_mundo.y += onda * amplitude;
    return saida;
}

fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let t = e.tempo * velocidade;
    let p = e.posicao.xz * frequencia;
    let onda = sin(p.x + t) * sin(p.y * 1.3 - t * 0.8) * 0.5 + 0.5;
    saida.cor = vec4<f32>(mix(s.cor.rgb * 0.65, cor_espuma, onda * onda * 0.55), s.cor.a);
    saida.rugosidade = 0.1;
    return saida;
}
"#,
    ),
    (
        "Vegetação ao vento",
        r#"// Balanço suave proporcional à altura local do vértice (preserva base fixa no chão).
//@param forca: float = 0.18 [0.0..1.0 passo=0.02] "Amplitude do vento"
//@param velocidade: float = 2.0 [0.0..8.0 passo=0.1] "Frequência do balanço"
//@param direcao: vec2 = (1.0, 0.35) "Direção horizontal do vento"
fn vertice(e: EntradaVertice, v: Vertice) -> Vertice {
    var saida = v;
    let peso = max(e.posicao_local.y, 0.0);
    let fase = e.tempo * velocidade + dot(v.posicao_mundo.xz, vec2<f32>(0.7, 1.1));
    let balanco = (sin(fase) + 0.35 * sin(fase * 2.3)) * forca * peso;
    let dir = normalize(direcao + vec2<f32>(0.0001, 0.0));
    saida.posicao_mundo.x += dir.x * balanco;
    saida.posicao_mundo.z += dir.y * balanco;
    return saida;
}
"#,
    ),
    (
        "Dissolução",
        r#"// Dissolve a superfície com borda incandescente. Também aceita `e.parametros.x`.
//@param progresso: float = 0.0 [0.0..1.0 passo=0.02] "Quanto já sumiu"
//@param escala_ruido: float = 40.0 [4.0..120.0 passo=1.0] "Granulação da dissolução"
//@param cor_borda: cor = (255, 110, 30) "Cor da borda em brasa"
//@param brilho_borda: float = 4.0 [0.0..12.0 passo=0.2] "Intensidade HDR da borda"
fn acaso(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let limite = max(progresso, e.parametros.x);
    let ruido = acaso(floor(e.uv * escala_ruido));
    if ruido < limite {
        discard;
    }
    if limite > 0.001 && ruido < limite + 0.08 {
        saida.brilho = cor_borda * brilho_borda;
    }
    return saida;
}
"#,
    ),
    (
        "Fresnel",
        r#"// Brilho nas silhuetas voltadas de raspão para a câmera (energia, fantasma, magia).
//@param potencia: float = 3.0 [0.5..8.0 passo=0.1] "Nitidez da borda"
//@param intensidade: float = 2.5 [0.0..10.0 passo=0.1] "Brilho HDR"
//@param cor_fresnel: cor = (90, 190, 255) "Cor do brilho"
fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let borda = pow(1.0 - max(dot(normalize(e.normal), normalize(e.vista)), 0.0), potencia);
    saida.brilho = cor_fresnel * borda * intensidade;
    return saida;
}
"#,
    ),
    (
        "Material emissivo",
        r#"// Pulso luminoso HDR ideal para runas, cristais e olhos com bloom seletivo.
//@param ritmo: float = 1.0 [0.0..6.0 passo=0.1] "Ciclos por segundo"
//@param intensidade: float = 3.5 [0.0..15.0 passo=0.1] "Brilho HDR máximo"
//@param cor_luz: cor = (255, 140, 40) "Cor emitida"
fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let onda = sin(e.tempo * ritmo * 6.2831853) * 0.5 + 0.5;
    saida.brilho = cor_luz * (0.4 + 0.6 * onda) * intensidade;
    return saida;
}
"#,
    ),
    (
        "Contorno",
        r#"// Contorno escuro nas silhuetas após a iluminação (ideal para estilo cartoon/quadrinhos).
//@param espessura: float = 0.28 [0.05..0.8 passo=0.02] "Limiar do ângulo da silhueta"
//@param cor_contorno: cor = (15, 12, 20) "Cor do traço"
fn apos_iluminacao(e: Entrada, r: Iluminacao) -> Iluminacao {
    var saida = r;
    let alinhamento = abs(dot(normalize(e.normal), normalize(e.vista)));
    let fator = smoothstep(espessura - 0.04, espessura + 0.04, alinhamento);
    saida.cor = vec4<f32>(mix(cor_contorno, r.cor.rgb, fator), r.cor.a);
    return saida;
}
"#,
    ),
    (
        "Pós: paleta reduzida",
        r#"// Exemplo de shader de pós-processamento (adicione na câmera > Pós-processamento > Efeitos WGSL).
//@param niveis_cor: int = 16 [2..64] "Níveis por canal" @categoria("Paleta")
//@param intensidade_dither: float = 0.35 [0.0..1.0 passo=0.05] "Dithering Bayer" @categoria("Paleta")
//@param pixelizacao: float = 1.0 [1.0..8.0 passo=0.5] "Fator de pixelização (1 = desligado)" @categoria("Tela")
fn bayer4(p: vec2<f32>) -> f32 {
    let x = i32(floor(p.x)) & 3;
    let y = i32(floor(p.y)) & 3;
    var m = array<f32, 16>(
        0.0,  8.0,  2.0, 10.0,
       12.0,  4.0, 14.0,  6.0,
        3.0, 11.0,  1.0,  9.0,
       15.0,  7.0, 13.0,  5.0
    );
    return (m[y * 4 + x] / 16.0) - 0.5;
}

fn efeito(e: EntradaPos) -> vec4<f32> {
    let bloco = max(pixelizacao, 1.0);
    let pixel = floor(e.pixel / bloco) * bloco + vec2<f32>(bloco * 0.5);
    let uv = clamp(pixel / max(e.resolucao, vec2<f32>(1.0)), vec2<f32>(0.0), vec2<f32>(1.0));
    let cor = cor_da_cena(uv);
    let d = bayer4(e.pixel / bloco) * intensidade_dither;
    let n = max(f32(niveis_cor), 2.0);
    let q = floor(clamp(cor.rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * n + vec3<f32>(0.5 + d)) / n;
    return vec4<f32>(clamp(q, vec3<f32>(0.0), vec3<f32>(1.0)), cor.a);
}
"#,
    ),
    (
        "2D: Contorno pixelado",
        r#"// Contorno nítido ao redor de sprites pixel art (adicione em Efeito 2D > Shader).
//@param cor_contorno: cor = (255, 240, 140) "Cor do contorno" @categoria("2D")
//@param espessura: float = 1.0 [1.0..4.0 passo=1.0] "Espessura em pixels" @categoria("2D")
fn superficie_2d(e: Entrada2d, s: Superficie2d) -> Superficie2d {
    var saida = s;
    if s.cor.a > 0.1 {
        return saida;
    }
    let px = e.tamanho_pixel * max(espessura, 1.0);
    let viz = max(
        max(textura_2d(e.uv + vec2<f32>(px.x, 0.0)).a, textura_2d(e.uv - vec2<f32>(px.x, 0.0)).a),
        max(textura_2d(e.uv + vec2<f32>(0.0, px.y)).a, textura_2d(e.uv - vec2<f32>(0.0, px.y)).a),
    );
    if viz > 0.1 {
        saida.cor = vec4<f32>(cor_contorno, 1.0);
        saida.emissao = cor_contorno * 0.35;
    }
    return saida;
}
"#,
    ),
    (
        "2D: Flash de dano",
        r#"// Flash branco/vermelho controlado por script via `obj.definir_parametro("intensidade", 1.0)`.
//@param intensidade: float = 0.0 [0.0..1.0 passo=0.05] "Força do flash" @categoria("2D")
//@param cor_flash: cor = (255, 255, 255) "Cor do flash" @categoria("2D")
fn superficie_2d(e: Entrada2d, s: Superficie2d) -> Superficie2d {
    var saida = s;
    let t = clamp(intensidade, 0.0, 1.0);
    saida.cor = vec4<f32>(mix(s.cor.rgb, cor_flash, t), s.cor.a);
    saida.emissao = cor_flash * (t * 0.65 * s.cor.a);
    return saida;
}
"#,
    ),
    (
        "2D: Dissolução",
        r#"// Dissolução procedural com borda brilhante para sprites e blocos 2D.
//@param progresso: float = 0.25 [0.0..1.0 passo=0.02] "Quanto já dissolveu" @categoria("2D")
//@param escala: float = 24.0 [4.0..96.0 passo=2.0] "Granulação do ruído" @categoria("2D")
//@param cor_borda: cor = (255, 130, 40) "Cor da borda queimada" @categoria("2D")
fn hash_2d(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn superficie_2d(e: Entrada2d, s: Superficie2d) -> Superficie2d {
    var saida = s;
    let cel = floor(e.uv * escala);
    let n = hash_2d(cel);
    if n < progresso {
        saida.cor.a = 0.0;
        return saida;
    }
    let borda = smoothstep(progresso + 0.12, progresso, n);
    saida.emissao = cor_borda * (borda * 2.2 * s.cor.a);
    return saida;
}
"#,
    ),
    (
        "2D: Água animada",
        r#"// Superfície de água 2D com ondulação, reflexo e espuma no topo.
//@param velocidade: float = 2.0 [0.0..8.0 passo=0.1] "Velocidade das ondas" @categoria("Água 2D")
//@param amplitude: float = 0.015 [0.0..0.06 passo=0.002] "Amplitude de distorção" @categoria("Água 2D")
//@param cor_espuma: cor = (220, 245, 255) "Cor da espuma superior" @categoria("Água 2D")
fn superficie_2d(e: Entrada2d, s: Superficie2d) -> Superficie2d {
    var saida = s;
    let onda = sin(e.posicao.x * 5.0 + e.tempo * velocidade + e.vento.x * e.vento.z) * amplitude;
    let uv_ond = vec2<f32>(e.uv.x + onda, e.uv.y + cos(e.posicao.x * 3.5 - e.tempo * velocidade) * amplitude * 0.5);
    let base = textura_2d(uv_ond);
    let espuma = smoothstep(0.14, 0.0, e.uv.y + onda * 1.5);
    let cor_agua = mix(base.rgb * s.cor.rgb, cor_espuma, espuma * 0.85);
    saida.cor = vec4<f32>(cor_agua, base.a * s.cor.a);
    saida.emissao = cor_espuma * (espuma * 0.25);
    return saida;
}
"#,
    ),
    (
        "2D: Troca de paleta",
        r#"// Mapeia a luminância do sprite para uma paleta retrô de 4 tons.
//@param cor_1: cor = (15, 56, 15) "Tom mais escuro" @categoria("Paleta")
//@param cor_2: cor = (48, 98, 48) "Tom médio-escuro" @categoria("Paleta")
//@param cor_3: cor = (139, 172, 15) "Tom médio-claro" @categoria("Paleta")
//@param cor_4: cor = (155, 188, 15) "Tom mais claro" @categoria("Paleta")
fn superficie_2d(e: Entrada2d, s: Superficie2d) -> Superficie2d {
    var saida = s;
    let lum = dot(s.cor.rgb, vec3<f32>(0.299, 0.587, 0.114));
    var c = cor_4;
    if lum < 0.25 {
        c = cor_1;
    } else if lum < 0.52 {
        c = cor_2;
    } else if lum < 0.78 {
        c = cor_3;
    }
    saida.cor = vec4<f32>(c, s.cor.a);
    return saida;
}
"#,
    ),
];
