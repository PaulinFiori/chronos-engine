//! Transforma o fundo do céu no cubo de imagens que o Bevy desenha.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{
        Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
    },
};
use half::f16;
use image::Rgb32FImage;

use super::Fundo;
use crate::projeto::Projeto;

/// Lado de cada face. A luz do céu precisa de uma potência de 2.
const LADO: u32 = 512;

fn linear((r, g, b): (u8, u8, u8)) -> Vec3 {
    let c = Color::srgb_u8(r, g, b).to_linear();
    Vec3::new(c.red, c.green, c.blue)
}

/// Para onde aponta, no mundo, o ponto `(u, v)` (de -1 a 1) de uma face.
/// O cubo é canhoto: o Z é invertido em relação ao mundo.
pub(super) fn direcao(face: u32, u: f32, v: f32) -> Vec3 {
    let cubo = match face {
        0 => Vec3::new(1.0, -v, -u),
        1 => Vec3::new(-1.0, -v, u),
        2 => Vec3::new(u, 1.0, v),
        3 => Vec3::new(u, -1.0, -v),
        4 => Vec3::new(u, -v, 1.0),
        _ => Vec3::new(-u, -v, -1.0),
    };
    (cubo * Vec3::new(1.0, 1.0, -1.0)).normalize()
}

/// Lê o ponto do panorama na direção `d`, misturando os quatro vizinhos.
fn do_panorama(imagem: &Rgb32FImage, d: Vec3) -> Vec3 {
    let (l, a) = imagem.dimensions();
    // O meio da imagem fica na frente (-Z).
    let u = 0.5 + d.x.atan2(-d.z) / std::f32::consts::TAU;
    let v = d.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI;
    let (x, y) = (u * l as f32 - 0.5, v * a as f32 - 0.5);
    let (x0, y0) = (x.floor(), y.floor());
    let ler = |dx: f32, dy: f32| {
        let px = (x0 + dx).rem_euclid(l as f32) as u32 % l;
        let py = (y0 + dy).clamp(0.0, a as f32 - 1.0) as u32;
        Vec3::from(imagem.get_pixel(px, py).0)
    };
    let (fx, fy) = (x - x0, y - y0);
    ler(0.0, 0.0)
        .lerp(ler(1.0, 0.0), fx)
        .lerp(ler(0.0, 1.0).lerp(ler(1.0, 1.0), fx), fy)
}

fn panorama(arquivo: &str, projeto: &Projeto) -> Result<Rgb32FImage, String> {
    if arquivo.is_empty() {
        return Err("escolha a imagem do céu".into());
    }
    let imagem = crate::arquivos::ler_imagem(&projeto.raiz.join(arquivo))
        .map_err(|e| format!("{arquivo}: {e}"))?;
    // O `.hdr` já vem em luz linear; o `.png`, em sRGB.
    let linear_ja = arquivo.to_lowercase().ends_with(".hdr");
    let mut rgb = imagem.to_rgb32f();
    if !linear_ja {
        for pixel in rgb.pixels_mut() {
            let [r, g, b] = pixel.0;
            let c = Color::srgb(r, g, b).to_linear();
            pixel.0 = [c.red, c.green, c.blue];
        }
    }
    Ok(rgb)
}

/// A cor do céu em cada direção, em luz linear.
pub(super) fn radiancia(
    fundo: &Fundo,
    projeto: &Projeto,
) -> Result<Box<dyn Fn(Vec3) -> Vec3 + Send + Sync>, String> {
    let imagem = match fundo {
        Fundo::Imagem(arquivo) => Some(panorama(arquivo, projeto)?),
        _ => None,
    };
    let fundo = fundo.clone();
    Ok(Box::new(move |d: Vec3| match &fundo {
        Fundo::Cor(c) => linear(*c),
        Fundo::Degrade {
            alto,
            horizonte,
            chao,
        } => {
            // A raiz concentra a mudança perto do horizonte.
            let t = d.y.abs().sqrt();
            let outra = if d.y >= 0.0 { *alto } else { *chao };
            linear(*horizonte).lerp(linear(outra), t)
        }
        Fundo::Imagem(_) => imagem.as_ref().map_or(Vec3::ZERO, |i| do_panorama(i, d)),
    }))
}

/// O cubo de seis faces, em luz linear.
pub(super) fn cubo(fundo: &Fundo, projeto: &Projeto) -> Result<Image, String> {
    let na_direcao = radiancia(fundo, projeto)?;
    let mut dados = Vec::with_capacity((LADO * LADO * 6 * 8) as usize);
    for face in 0..6 {
        for y in 0..LADO {
            for x in 0..LADO {
                let ponto = |n: u32| (n as f32 + 0.5) / LADO as f32 * 2.0 - 1.0;
                let c = na_direcao(direcao(face, ponto(x), ponto(y)));
                for v in [c.x, c.y, c.z, 1.0] {
                    dados.extend_from_slice(&f16::from_f32(v.min(60_000.0)).to_le_bytes());
                }
            }
        }
    }
    let mut cubo = Image::new(
        Extent3d {
            width: LADO,
            height: LADO,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        dados,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::default(),
    );
    cubo.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    Ok(cubo)
}
