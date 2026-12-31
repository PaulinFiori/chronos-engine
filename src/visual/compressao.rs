//! Compressão de texturas em blocos (BC1 e BC3) feita na própria engine, para
//! gastar menos memória de vídeo: 8 vezes menos sem transparência, 4 com.
//!
//! É com perdas. Só se usa quando o projeto pede, a placa aceita BC e a
//! amostragem é suave (arte pixelada fica como está).

/// Um bloco de 4 × 4 pontos RGBA.
type Bloco = [[u8; 4]; 16];

fn para_565(c: [u8; 3]) -> u16 {
    let q = |v: u8, max: u16| (u16::from(v) * max + 127) / 255;
    (q(c[0], 31) << 11) | (q(c[1], 63) << 5) | q(c[2], 31)
}

fn de_565(v: u16) -> [i32; 3] {
    let r = i32::from((v >> 11) & 31);
    let g = i32::from((v >> 5) & 63);
    let b = i32::from(v & 31);
    [
        (r << 3) | (r >> 2),
        (g << 2) | (g >> 4),
        (b << 3) | (b >> 2),
    ]
}

/// Os 8 bytes de cor, sempre no modo de quatro cores.
fn bloco_de_cor(bloco: &Bloco) -> [u8; 8] {
    // As pontas são os pontos mais distantes na direção em que a cor mais varia.
    let mut media = [0i32; 3];
    for p in bloco {
        for i in 0..3 {
            media[i] += i32::from(p[i]);
        }
    }
    media = media.map(|v| v / 16);
    let (mut min, mut max) = ([255i32; 3], [0i32; 3]);
    for p in bloco {
        for i in 0..3 {
            min[i] = min[i].min(i32::from(p[i]));
            max[i] = max[i].max(i32::from(p[i]));
        }
    }
    let principal = (0..3).max_by_key(|&i| max[i] - min[i]).unwrap_or(1);
    let mut eixo = [0i32; 3];
    for i in 0..3 {
        let junto: i32 = bloco
            .iter()
            .map(|p| (i32::from(p[i]) - media[i]) * (i32::from(p[principal]) - media[principal]))
            .sum();
        eixo[i] = if junto < 0 {
            min[i] - max[i]
        } else {
            max[i] - min[i]
        };
    }
    let projecao = |p: &[u8; 4]| (0..3).map(|i| i32::from(p[i]) * eixo[i]).sum::<i32>();
    let cor = |p: Option<&[u8; 4]>| p.map_or([0; 3], |p| [p[0], p[1], p[2]]);
    let a = para_565(cor(bloco.iter().max_by_key(|p| projecao(p))));
    let b = para_565(cor(bloco.iter().min_by_key(|p| projecao(p))));
    // `c0 > c1` escolhe o modo de quatro cores.
    let (c0, c1) = (a.max(b), a.min(b));
    let (x, y) = (de_565(c0), de_565(c1));
    let paleta = [
        x,
        y,
        [0, 1, 2].map(|i| (2 * x[i] + y[i]) / 3),
        [0, 1, 2].map(|i| (x[i] + 2 * y[i]) / 3),
    ];
    let mut indices = 0u32;
    if c0 != c1 {
        for (n, p) in bloco.iter().enumerate() {
            let perto = (0..4)
                .min_by_key(|&k| {
                    (0..3)
                        .map(|i| (i32::from(p[i]) - paleta[k][i]).pow(2))
                        .sum::<i32>()
                })
                .unwrap_or(0);
            indices |= (perto as u32) << (n * 2);
        }
    }
    let mut saida = [0; 8];
    saida[0..2].copy_from_slice(&c0.to_le_bytes());
    saida[2..4].copy_from_slice(&c1.to_le_bytes());
    saida[4..8].copy_from_slice(&indices.to_le_bytes());
    saida
}

/// Os 8 bytes de transparência do BC3, no modo de oito valores.
fn bloco_de_alfa(bloco: &Bloco) -> [u8; 8] {
    let a0 = bloco.iter().map(|p| p[3]).max().unwrap_or(255);
    let a1 = bloco.iter().map(|p| p[3]).min().unwrap_or(255);
    let mut saida = [0; 8];
    saida[0] = a0;
    saida[1] = a1;
    if a0 == a1 {
        return saida;
    }
    let (x, y) = (u32::from(a0), u32::from(a1));
    let mut paleta = [x, y, 0, 0, 0, 0, 0, 0];
    for i in 1..7u32 {
        paleta[i as usize + 1] = ((7 - i) * x + i * y) / 7;
    }
    let mut indices = 0u64;
    for (n, p) in bloco.iter().enumerate() {
        let perto = (0..8)
            .min_by_key(|&k| paleta[k].abs_diff(u32::from(p[3])))
            .unwrap_or(0);
        indices |= (perto as u64) << (n * 3);
    }
    saida[2..8].copy_from_slice(&indices.to_le_bytes()[0..6]);
    saida
}

/// Comprime um nível. Fora da borda repete o último ponto, como nos níveis
/// pequenos dos mipmaps.
fn nivel(rgba: &[u8], largura: u32, altura: u32, com_alfa: bool, saida: &mut Vec<u8>) {
    for by in 0..altura.div_ceil(4) {
        for bx in 0..largura.div_ceil(4) {
            let mut bloco: Bloco = [[0; 4]; 16];
            for (n, ponto) in bloco.iter_mut().enumerate() {
                let x = (bx * 4 + n as u32 % 4).min(largura - 1);
                let y = (by * 4 + n as u32 / 4).min(altura - 1);
                let i = ((y * largura + x) * 4) as usize;
                ponto.copy_from_slice(&rgba[i..i + 4]);
            }
            if com_alfa {
                saida.extend_from_slice(&bloco_de_alfa(&bloco));
            }
            saida.extend_from_slice(&bloco_de_cor(&bloco));
        }
    }
}

/// O BC exige o nível base múltiplo de 4.
pub fn serve(largura: u32, altura: u32) -> bool {
    largura >= 4 && altura >= 4 && largura.is_multiple_of(4) && altura.is_multiple_of(4)
}

/// Comprime os mipmaps RGBA seguidos. Devolve os dados e se é BC3 (com alfa).
pub fn comprimir(rgba: &[u8], largura: u32, altura: u32, niveis: u32) -> (Vec<u8>, bool) {
    let base = (largura * altura * 4) as usize;
    let com_alfa = rgba[..base].chunks_exact(4).any(|p| p[3] != 255);
    let mut saida = Vec::new();
    let (mut l, mut a, mut inicio) = (largura, altura, 0);
    for _ in 0..niveis {
        let fim = inicio + (l * a * 4) as usize;
        nivel(&rgba[inicio..fim], l, a, com_alfa, &mut saida);
        inicio = fim;
        (l, a) = ((l / 2).max(1), (a / 2).max(1));
    }
    (saida, com_alfa)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tamanhos_e_cores_lisas() {
        let vermelho: Vec<u8> = [255, 0, 0, 255].repeat(8 * 8);
        let (dados, alfa) = comprimir(&vermelho, 8, 8, 1);
        assert!(!alfa);
        assert_eq!(dados.len(), 4 * 8);
        // As duas pontas são o vermelho puro em 565.
        assert_eq!(&dados[0..4], &[0x00, 0xF8, 0x00, 0xF8]);

        let mut com_furo = vermelho.clone();
        com_furo[3] = 0;
        let (dados, alfa) = comprimir(&com_furo, 8, 8, 1);
        assert!(alfa);
        assert_eq!(dados.len(), 4 * 16);
        assert_eq!(&dados[0..2], &[255, 0]);
    }

    #[test]
    fn mipmaps_pequenos_ocupam_um_bloco() {
        // 8x8, 4x4, 2x2 e 1x1.
        let rgba = vec![128; (64 + 16 + 4 + 1) * 4];
        let (dados, alfa) = comprimir(&rgba, 8, 8, 4);
        assert!(alfa);
        assert_eq!(dados.len(), (4 + 1 + 1 + 1) * 16);
        assert!(serve(8, 8) && !serve(10, 8) && !serve(2, 2));
    }

    #[test]
    fn degrade_fica_perto_do_original() {
        let mut rgba = Vec::new();
        for i in 0..16u8 {
            rgba.extend_from_slice(&[i * 16, 255 - i * 16, 40, 255]);
        }
        let (d, _) = comprimir(&rgba, 4, 4, 1);
        let c0 = de_565(u16::from_le_bytes([d[0], d[1]]));
        let c1 = de_565(u16::from_le_bytes([d[2], d[3]]));
        // Vermelho e verde variam ao contrário: as pontas acompanham.
        assert!((c0[0] - c1[0]).abs() > 200 && (c0[1] - c1[1]).abs() > 200);
        assert!((c0[0] > c1[0]) != (c0[1] > c1[1]), "{c0:?} {c1:?}");
    }
}
