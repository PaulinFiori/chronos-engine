//! As imagens dos materiais: com repetição e mipmaps, que o carregador do Bevy
//! não faz, e cada uma no espaço de cor certo.

use std::{collections::HashMap, path::Path, time::SystemTime};

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use image::imageops::FilterType;

/// (arquivo, modo) → o que já foi carregado e de quando é o arquivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Modo {
    Cor,
    Dados,
    SpriteSuave,
    SpritePixelado,
}

#[derive(Resource, Default)]
pub struct Texturas(HashMap<(String, Modo), (Option<SystemTime>, Handle<Image>)>);

impl Texturas {
    /// `e_cor` distingue pintura (sRGB) de dados (normal, rugosidade).
    pub fn carregar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        e_cor: bool,
        imagens: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        let modo = if e_cor { Modo::Cor } else { Modo::Dados };
        self.carregar_com_modo(raiz, arquivo, modo, imagens)
    }

    /// Imagem 2D (sprite ou folha de blocos): sem mipmaps, borda presa e filtro
    /// opcional sem borrado (pixel art).
    pub fn carregar_sprite(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        pixelado: bool,
        imagens: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        let modo = if pixelado {
            Modo::SpritePixelado
        } else {
            Modo::SpriteSuave
        };
        self.carregar_com_modo(raiz, arquivo, modo, imagens)
    }

    fn carregar_com_modo(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        modo: Modo,
        imagens: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        if arquivo.is_empty() {
            return None;
        }
        let caminho = raiz.join(arquivo);
        let quando = std::fs::metadata(&caminho).and_then(|m| m.modified()).ok();
        let chave = (arquivo.to_string(), modo);
        let antes = self.0.get(&chave);
        if let Some((de, imagem)) = antes
            && *de == quando
        {
            return Some(imagem.clone());
        }
        let antes = antes.map(|(_, i)| i.clone());
        let lida = match modo {
            Modo::Cor => ler(&caminho, true),
            Modo::Dados => ler(&caminho, false),
            Modo::SpriteSuave => ler_sprite(&caminho, false),
            Modo::SpritePixelado => ler_sprite(&caminho, true),
        };
        match lida {
            Ok(nova) => {
                // No mesmo `Handle`, para quem já usa ver a imagem nova.
                let handle = match antes {
                    Some(h) if imagens.insert(h.id(), nova.clone()).is_ok() => h,
                    _ => imagens.add(nova),
                };
                self.0.insert(chave, (quando, handle.clone()));
                Some(handle)
            }
            Err(erro) => {
                error!("{arquivo}: {erro}");
                // Pela metade: fica a última boa.
                antes
            }
        }
    }
}

fn ler_sprite(caminho: &Path, pixelado: bool) -> Result<Image, String> {
    let base = image::open(caminho).map_err(|e| e.to_string())?.to_rgba8();
    let (largura, altura) = base.dimensions();
    let tamanho = Extent3d {
        width: largura,
        height: altura,
        depth_or_array_layers: 1,
    };
    let mut imagem = Image::new(
        tamanho,
        TextureDimension::D2,
        base.into_raw(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    let filtro = if pixelado {
        ImageFilterMode::Nearest
    } else {
        ImageFilterMode::Linear
    };
    imagem.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: filtro,
        min_filter: filtro,
        mipmap_filter: filtro,
        ..default()
    });
    Ok(imagem)
}

fn ler(caminho: &Path, e_cor: bool) -> Result<Image, String> {
    let base = image::open(caminho).map_err(|e| e.to_string())?.to_rgba8();
    let (largura, altura) = base.dimensions();
    let mut dados = base.as_raw().clone();
    let mut niveis = 1;
    let mut anterior = base;
    while anterior.width() > 1 || anterior.height() > 1 {
        let (l, a) = (
            (anterior.width() / 2).max(1),
            (anterior.height() / 2).max(1),
        );
        anterior = image::imageops::resize(&anterior, l, a, FilterType::Triangle);
        dados.extend_from_slice(anterior.as_raw());
        niveis += 1;
    }
    let formato = if e_cor {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let tamanho = Extent3d {
        width: largura,
        height: altura,
        depth_or_array_layers: 1,
    };
    let mut imagem = Image::new_uninit(
        tamanho,
        TextureDimension::D2,
        formato,
        RenderAssetUsages::default(),
    );
    imagem.texture_descriptor.mip_level_count = niveis;
    imagem.data = Some(dados);
    imagem.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    Ok(imagem)
}
