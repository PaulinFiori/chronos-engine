//! As imagens dos materiais, modelos, sprites e partículas: filtragem
//! configurável, mipmaps, repetição, espaço de cor (sRGB vs. linear) e cache
//! indexado pela configuração de amostragem.

use std::{collections::HashMap, path::Path, sync::Arc, time::SystemTime};

use bevy::{
    asset::{AssetId, RenderAssetUsages},
    image::{
        CompressedImageFormats, ImageAddressMode, ImageFilterMode, ImageSampler,
        ImageSamplerDescriptor, ImageType,
    },
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use image::imageops::FilterType;
use serde::{Deserialize, Serialize};

use super::compressao;

/// Opção simplificada de filtragem exibida no Inspetor.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ModoDeFiltragem {
    /// Comportamento padrão da engine: linear + mipmaps + anisotropia 8x.
    #[default]
    Padrao,
    /// Pixel art / retro: nearest em mag/min, sem mipmaps e sem anisotropia.
    Pixelado,
    /// Trilinear suave com anisotropia alta (16x) e mipmaps.
    Suave,
    /// Controle manual de todos os campos de amostragem.
    Personalizado,
}

impl ModoDeFiltragem {
    pub const TODOS: [Self; 4] = [
        Self::Padrao,
        Self::Pixelado,
        Self::Suave,
        Self::Personalizado,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Padrao => "Padrão",
            Self::Pixelado => "Pixelado",
            Self::Suave => "Suave",
            Self::Personalizado => "Personalizado",
        }
    }
}

/// Filtro de amostragem para ampliação, redução ou entre níveis de mipmap.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FiltroDeTextura {
    Nearest,
    #[default]
    Linear,
}

impl FiltroDeTextura {
    pub const TODOS: [Self; 2] = [Self::Nearest, Self::Linear];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Nearest => "Nearest (pixelado)",
            Self::Linear => "Linear",
        }
    }

    fn do_bevy(self) -> ImageFilterMode {
        match self {
            Self::Nearest => ImageFilterMode::Nearest,
            Self::Linear => ImageFilterMode::Linear,
        }
    }
}

/// Como a textura se comporta fora do intervalo `[0, 1]` de UV.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RepeticaoDeTextura {
    #[default]
    Repetir,
    PrenderNaBorda,
    Espelhar,
}

impl RepeticaoDeTextura {
    pub const TODOS: [Self; 3] = [Self::Repetir, Self::PrenderNaBorda, Self::Espelhar];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Repetir => "Repetir",
            Self::PrenderNaBorda => "Prender na borda",
            Self::Espelhar => "Espelhar",
        }
    }

    fn do_bevy(self) -> ImageAddressMode {
        match self {
            Self::Repetir => ImageAddressMode::Repeat,
            Self::PrenderNaBorda => ImageAddressMode::ClampToEdge,
            Self::Espelhar => ImageAddressMode::MirrorRepeat,
        }
    }
}

/// Configuração completa de filtragem, mipmaps e repetição de uma textura.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Amostragem {
    pub modo: ModoDeFiltragem,
    /// Filtro quando cada texel ocupa vários pixels na tela (magnificação).
    pub ampliacao: FiltroDeTextura,
    /// Filtro quando vários texels cabem em um pixel na tela (minificação).
    pub reducao: FiltroDeTextura,
    /// Gera e usa níveis de mipmap. Desligado em `Pixelado` para manter nitidez.
    pub mipmaps: bool,
    /// Filtro entre níveis de mipmap (`Linear` = trilinear, `Nearest` = bilinear).
    pub filtro_mipmap: FiltroDeTextura,
    /// Filtragem anisotrópica (1 a 16). WebGPU exige 1 quando algum filtro é `Nearest`.
    pub anisotropia: u16,
    /// Endereçamento horizontal (eixo U).
    pub repeticao_u: RepeticaoDeTextura,
    /// Endereçamento vertical (eixo V).
    pub repeticao_v: RepeticaoDeTextura,
    /// Nível mínimo de detalhe (LOD) dos mipmaps (0.0 é o nível base).
    pub lod_min: f32,
    /// Nível máximo de detalhe (LOD) dos mipmaps.
    pub lod_max: f32,
}

impl Default for Amostragem {
    fn default() -> Self {
        Self {
            modo: ModoDeFiltragem::Padrao,
            ampliacao: FiltroDeTextura::Linear,
            reducao: FiltroDeTextura::Linear,
            mipmaps: true,
            filtro_mipmap: FiltroDeTextura::Linear,
            anisotropia: 8,
            repeticao_u: RepeticaoDeTextura::Repetir,
            repeticao_v: RepeticaoDeTextura::Repetir,
            lod_min: 0.0,
            lod_max: 32.0,
        }
    }
}

/// Valores efetivos já resolvidos (prontos para virar sampler e chave de cache).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChaveDeAmostragem {
    pub ampliacao: FiltroDeTextura,
    pub reducao: FiltroDeTextura,
    pub mipmaps: bool,
    pub filtro_mipmap: FiltroDeTextura,
    pub anisotropia: u16,
    pub repeticao_u: RepeticaoDeTextura,
    pub repeticao_v: RepeticaoDeTextura,
    pub lod_min_bits: u32,
    pub lod_max_bits: u32,
}

impl ChaveDeAmostragem {
    pub fn descriptor(self) -> ImageSamplerDescriptor {
        let lod_min = f32::from_bits(self.lod_min_bits);
        let lod_max = f32::from_bits(self.lod_max_bits).max(lod_min);
        ImageSamplerDescriptor {
            address_mode_u: self.repeticao_u.do_bevy(),
            address_mode_v: self.repeticao_v.do_bevy(),
            mag_filter: self.ampliacao.do_bevy(),
            min_filter: self.reducao.do_bevy(),
            mipmap_filter: self.filtro_mipmap.do_bevy(),
            lod_min_clamp: lod_min,
            lod_max_clamp: lod_max,
            anisotropy_clamp: self.anisotropia,
            ..default()
        }
    }
}

impl Amostragem {
    pub fn padrao() -> Self {
        Self::default()
    }

    /// Pixel art 3D: nearest em mag/min, sem mipmaps e sem anisotropia.
    pub fn pixelado() -> Self {
        Self {
            modo: ModoDeFiltragem::Pixelado,
            ampliacao: FiltroDeTextura::Nearest,
            reducao: FiltroDeTextura::Nearest,
            mipmaps: false,
            filtro_mipmap: FiltroDeTextura::Nearest,
            anisotropia: 1,
            ..Self::default()
        }
    }

    /// Atlas pixelado: nearest, sem mipmaps e borda presa para evitar vazamento.
    #[allow(dead_code)]
    pub fn atlas_pixelado() -> Self {
        Self {
            repeticao_u: RepeticaoDeTextura::PrenderNaBorda,
            repeticao_v: RepeticaoDeTextura::PrenderNaBorda,
            ..Self::pixelado()
        }
    }

    /// Trilinear suave com anisotropia máxima.
    pub fn suave() -> Self {
        Self {
            modo: ModoDeFiltragem::Suave,
            ampliacao: FiltroDeTextura::Linear,
            reducao: FiltroDeTextura::Linear,
            mipmaps: true,
            filtro_mipmap: FiltroDeTextura::Linear,
            anisotropia: 16,
            ..Self::default()
        }
    }

    /// Sincroniza os campos explícitos quando o usuário escolhe um modo pronto no editor.
    pub fn aplicar_modo(&mut self, modo: ModoDeFiltragem) {
        let (u, v) = (self.repeticao_u, self.repeticao_v);
        match modo {
            ModoDeFiltragem::Padrao => {
                *self = Self::padrao();
            }
            ModoDeFiltragem::Pixelado => {
                *self = Self {
                    repeticao_u: u,
                    repeticao_v: v,
                    ..Self::pixelado()
                };
            }
            ModoDeFiltragem::Suave => {
                *self = Self {
                    repeticao_u: u,
                    repeticao_v: v,
                    ..Self::suave()
                };
            }
            ModoDeFiltragem::Personalizado => {
                self.modo = ModoDeFiltragem::Personalizado;
            }
        }
    }

    pub fn e_padrao(&self) -> bool {
        *self == Self::default()
    }

    /// Chave efetiva já respeitando restrições da GPU/WebGPU:
    /// `anisotropy_clamp > 1` exige todos os filtros como `Linear`.
    pub fn chave(&self) -> ChaveDeAmostragem {
        let (ampliacao, reducao, mipmaps, filtro_mipmap, anisotropia, u, v, lod_min, lod_max) =
            match self.modo {
                ModoDeFiltragem::Padrao => (
                    FiltroDeTextura::Linear,
                    FiltroDeTextura::Linear,
                    true,
                    FiltroDeTextura::Linear,
                    8,
                    RepeticaoDeTextura::Repetir,
                    RepeticaoDeTextura::Repetir,
                    0.0_f32,
                    32.0_f32,
                ),
                ModoDeFiltragem::Pixelado => (
                    FiltroDeTextura::Nearest,
                    FiltroDeTextura::Nearest,
                    false,
                    FiltroDeTextura::Nearest,
                    1,
                    self.repeticao_u,
                    self.repeticao_v,
                    0.0_f32,
                    32.0_f32,
                ),
                ModoDeFiltragem::Suave => (
                    FiltroDeTextura::Linear,
                    FiltroDeTextura::Linear,
                    true,
                    FiltroDeTextura::Linear,
                    16,
                    self.repeticao_u,
                    self.repeticao_v,
                    0.0_f32,
                    32.0_f32,
                ),
                ModoDeFiltragem::Personalizado => {
                    let lod_min = if self.lod_min.is_finite() {
                        self.lod_min.clamp(0.0, 32.0)
                    } else {
                        0.0
                    };
                    let lod_max = if self.lod_max.is_finite() {
                        self.lod_max.clamp(lod_min, 32.0)
                    } else {
                        32.0
                    };
                    (
                        self.ampliacao,
                        self.reducao,
                        self.mipmaps,
                        self.filtro_mipmap,
                        self.anisotropia.clamp(1, 16),
                        self.repeticao_u,
                        self.repeticao_v,
                        lod_min,
                        lod_max,
                    )
                }
            };
        // WebGPU/wgpu exige anisotropy_clamp == 1 se qualquer filtro for Nearest.
        let tudo_linear = ampliacao == FiltroDeTextura::Linear
            && reducao == FiltroDeTextura::Linear
            && filtro_mipmap == FiltroDeTextura::Linear;
        let anisotropia = if tudo_linear && mipmaps {
            anisotropia.clamp(1, 16)
        } else {
            1
        };
        let lod_min = lod_min.clamp(0.0, 32.0);
        let lod_max = if mipmaps {
            lod_max.clamp(lod_min, 32.0)
        } else {
            0.0_f32.max(lod_min)
        };
        ChaveDeAmostragem {
            ampliacao,
            reducao,
            mipmaps,
            filtro_mipmap,
            anisotropia,
            repeticao_u: u,
            repeticao_v: v,
            lod_min_bits: lod_min.to_bits(),
            lod_max_bits: lod_max.to_bits(),
        }
    }

    #[allow(dead_code)]
    pub fn descriptor(&self) -> ImageSamplerDescriptor {
        self.chave().descriptor()
    }

    pub fn conferir(&self) -> Result<(), String> {
        if !(1..=16).contains(&self.anisotropia) {
            return Err("amostragem.anisotropia precisa ficar entre 1 e 16".into());
        }
        if !self.lod_min.is_finite() || !(0.0..=32.0).contains(&self.lod_min) {
            return Err("amostragem.lod_min precisa ficar entre 0 e 32".into());
        }
        if !self.lod_max.is_finite() || !(self.lod_min..=32.0).contains(&self.lod_max) {
            return Err("amostragem.lod_max precisa ficar entre lod_min e 32".into());
        }
        Ok(())
    }
}

/// Dados RGBA8 decodificados uma única vez por arquivo para evitar re-decodificação
/// quando a mesma imagem é amostrada com configurações diferentes.
struct Decodificada {
    largura: u32,
    altura: u32,
    rgba: Vec<u8>,
}

/// Cache de texturas indexado por `(arquivo, sRGB, configuração de amostragem)`
/// mais variantes de texturas já carregadas em memória (ex.: embutidas em GLB).
#[derive(Resource, Default)]
pub struct Texturas {
    decodificadas: HashMap<String, (Option<SystemTime>, Arc<Decodificada>)>,
    carregadas: HashMap<(String, bool, ChaveDeAmostragem), (Option<SystemTime>, Handle<Image>)>,
    /// Variantes de imagens embutidas (GLB/GLTF) com outro sampler/mipmaps.
    variantes: HashMap<(AssetId<Image>, ChaveDeAmostragem), Handle<Image>>,
    /// O projeto pediu e a placa aceita BC (ver `ajustar_compressao`).
    comprimir: bool,
}

impl Texturas {
    /// Carrega com a amostragem padrão (compatível com projetos antigos).
    /// `e_cor` distingue pintura (sRGB) de dados (normal, rugosidade, oclusão).
    pub fn carregar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        e_cor: bool,
        imagens: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        self.carregar_com(raiz, arquivo, e_cor, &Amostragem::default(), imagens)
    }

    /// Carrega uma textura de normal map aplicando `intensidade` aos canais XY
    /// quando `intensidade != 1.0` (cacheada; custo zero quando `1.0`).
    pub fn carregar_normal(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        amostragem: &Amostragem,
        intensidade: f32,
        imagens: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        if (intensidade - 1.0).abs() < 1e-3 {
            return self.carregar_com(raiz, arquivo, false, amostragem, imagens);
        }
        let escala = intensidade.clamp(0.0, 4.0);
        let chave_extra = format!("{arquivo}#norm:{}", (escala * 1000.0).round() as u32);
        self.carregar_transformada(
            raiz,
            arquivo,
            &chave_extra,
            amostragem.chave(),
            imagens,
            |rgba| {
                for px in rgba.chunks_exact_mut(4) {
                    let nx = (f32::from(px[0]) / 255.0 * 2.0 - 1.0) * escala;
                    let ny = (f32::from(px[1]) / 255.0 * 2.0 - 1.0) * escala;
                    let nz = f32::from(px[2]) / 255.0 * 2.0 - 1.0;
                    let v = Vec3::new(nx, ny, nz.max(0.001)).normalize_or_zero();
                    px[0] = ((v.x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    px[1] = ((v.y * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    px[2] = ((v.z * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            },
        )
    }

    /// Carrega uma textura de oclusão ambiente aplicando `intensidade` ao canal R
    /// quando `intensidade != 1.0` (cacheada; custo zero quando `1.0`).
    pub fn carregar_oclusao(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        amostragem: &Amostragem,
        intensidade: f32,
        imagens: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        if (intensidade - 1.0).abs() < 1e-3 {
            return self.carregar_com(raiz, arquivo, false, amostragem, imagens);
        }
        let forca = intensidade.clamp(0.0, 2.0);
        let chave_extra = format!("{arquivo}#ao:{}", (forca * 1000.0).round() as u32);
        self.carregar_transformada(
            raiz,
            arquivo,
            &chave_extra,
            amostragem.chave(),
            imagens,
            |rgba| {
                for px in rgba.chunks_exact_mut(4) {
                    let ao = f32::from(px[0]) / 255.0;
                    let ajustado = (1.0 - (1.0 - ao) * forca).clamp(0.0, 1.0);
                    px[0] = (ajustado * 255.0).round() as u8;
                }
            },
        )
    }

    fn carregar_transformada(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        chave_nome: &str,
        chave_amostragem: ChaveDeAmostragem,
        imagens: &mut Assets<Image>,
        transformar: impl FnOnce(&mut [u8]),
    ) -> Option<Handle<Image>> {
        if arquivo.is_empty() {
            return None;
        }
        let caminho = raiz.join(arquivo);
        let quando = std::fs::metadata(&caminho).and_then(|m| m.modified()).ok();
        let chave = (chave_nome.to_string(), false, chave_amostragem);
        let antes = self.carregadas.get(&chave);
        if let Some((de, imagem)) = antes
            && *de == quando
        {
            return Some(imagem.clone());
        }
        let antes = antes.map(|(_, i)| i.clone());
        match self.decodificar(raiz, arquivo) {
            Ok((quando, base)) => {
                let mut rgba = base.rgba.clone();
                transformar(&mut rgba);
                let ajustada = Decodificada {
                    largura: base.largura,
                    altura: base.altura,
                    rgba,
                };
                let nova = construir_imagem(&ajustada, false, chave_amostragem);
                let handle = match antes {
                    Some(h) if imagens.insert(h.id(), nova.clone()).is_ok() => h,
                    _ => imagens.add(nova),
                };
                self.carregadas.insert(chave, (quando, handle.clone()));
                Some(handle)
            }
            Err(erro) => {
                error!("{arquivo}: {erro}");
                antes
            }
        }
    }

    /// Carrega uma textura respeitando `amostragem` (incluída na chave de cache).
    pub fn carregar_com(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        e_cor: bool,
        amostragem: &Amostragem,
        imagens: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        self.carregar_com_chave(raiz, arquivo, e_cor, amostragem.chave(), imagens)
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
        let filtro = if pixelado {
            FiltroDeTextura::Nearest
        } else {
            FiltroDeTextura::Linear
        };
        let chave = ChaveDeAmostragem {
            ampliacao: filtro,
            reducao: filtro,
            mipmaps: false,
            filtro_mipmap: filtro,
            anisotropia: 1,
            repeticao_u: RepeticaoDeTextura::PrenderNaBorda,
            repeticao_v: RepeticaoDeTextura::PrenderNaBorda,
            lod_min_bits: 0.0_f32.to_bits(),
            lod_max_bits: 0.0_f32.to_bits(),
        };
        self.carregar_com_chave(raiz, arquivo, true, chave, imagens)
    }

    /// Variante de partícula: no modo `Padrao`, prende na borda sem repetir para
    /// não vazar bordas em sprites/atlas de partículas.
    pub fn carregar_particula(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        amostragem: &Amostragem,
        imagens: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        let chave = if amostragem.e_padrao() {
            ChaveDeAmostragem {
                ampliacao: FiltroDeTextura::Linear,
                reducao: FiltroDeTextura::Linear,
                mipmaps: false,
                filtro_mipmap: FiltroDeTextura::Linear,
                anisotropia: 1,
                repeticao_u: RepeticaoDeTextura::PrenderNaBorda,
                repeticao_v: RepeticaoDeTextura::PrenderNaBorda,
                lod_min_bits: 0.0_f32.to_bits(),
                lod_max_bits: 0.0_f32.to_bits(),
            }
        } else {
            amostragem.chave()
        };
        self.carregar_com_chave(raiz, arquivo, true, chave, imagens)
    }

    /// Cria ou reutiliza uma variante de uma imagem já carregada (ex.: textura
    /// embutida de um `.glb`/`.gltf`) com outra configuração de amostragem, sem
    /// alterar a imagem original nem corromper o espaço de cor (sRGB vs. linear).
    pub fn variante_de(
        &mut self,
        origem: &Handle<Image>,
        amostragem: &Amostragem,
        imagens: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        let chave = amostragem.chave();
        let id = origem.id();
        if let Some(existente) = self.variantes.get(&(id, chave))
            && imagens.contains(existente.id())
        {
            return Some(existente.clone());
        }
        let base = imagens.get(id)?.clone();
        let nova = reamostrar_imagem(base, chave);
        let handle = imagens.add(nova);
        self.variantes.insert((id, chave), handle.clone());
        Some(handle)
    }

    fn decodificar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
    ) -> Result<(Option<SystemTime>, Arc<Decodificada>), String> {
        let caminho = raiz.join(arquivo);
        let quando = std::fs::metadata(&caminho).and_then(|m| m.modified()).ok();
        if let Some((de, dados)) = self.decodificadas.get(arquivo)
            && *de == quando
        {
            return Ok((*de, Arc::clone(dados)));
        }
        let base = crate::arquivos::ler_imagem(&caminho)?.to_rgba8();
        let (largura, altura) = base.dimensions();
        let dados = Arc::new(Decodificada {
            largura,
            altura,
            rgba: base.into_raw(),
        });
        self.decodificadas
            .insert(arquivo.to_string(), (quando, Arc::clone(&dados)));
        Ok((quando, dados))
    }

    fn carregar_com_chave(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        e_cor: bool,
        chave_amostragem: ChaveDeAmostragem,
        imagens: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        if arquivo.is_empty() {
            return None;
        }
        let caminho = raiz.join(arquivo);
        let quando = std::fs::metadata(&caminho).and_then(|m| m.modified()).ok();
        let chave = (arquivo.to_string(), e_cor, chave_amostragem);
        let antes = self.carregadas.get(&chave);
        if let Some((de, imagem)) = antes
            && *de == quando
        {
            return Some(imagem.clone());
        }
        let antes = antes.map(|(_, i)| i.clone());
        let lida = if arquivo.to_ascii_lowercase().ends_with(".ktx2") {
            ler_ktx2(&caminho, e_cor, chave_amostragem).map(|i| (quando, i))
        } else {
            self.decodificar(raiz, arquivo).map(|(quando, d)| {
                let imagem = construir_imagem(&d, e_cor, chave_amostragem);
                // Só as suaves de cor: arte pixelada e normal map perderiam demais.
                if self.comprimir && e_cor && chave_amostragem.mipmaps {
                    (quando, comprimir_imagem(imagem))
                } else {
                    (quando, imagem)
                }
            })
        };
        match lida {
            Ok((quando, nova)) => {
                // No mesmo `Handle`, para quem já usa ver a imagem nova.
                let handle = match antes {
                    Some(h) if imagens.insert(h.id(), nova.clone()).is_ok() => h,
                    _ => imagens.add(nova),
                };
                self.carregadas.insert(chave, (quando, handle.clone()));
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

fn construir_imagem(decodificada: &Decodificada, e_cor: bool, chave: ChaveDeAmostragem) -> Image {
    let formato = if e_cor {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let tamanho = Extent3d {
        width: decodificada.largura,
        height: decodificada.altura,
        depth_or_array_layers: 1,
    };
    let (dados, niveis) = if chave.mipmaps {
        gerar_mipmaps_rgba8(
            decodificada.largura,
            decodificada.altura,
            &decodificada.rgba,
        )
    } else {
        (decodificada.rgba.clone(), 1)
    };
    let mut imagem = Image::new_uninit(
        tamanho,
        TextureDimension::D2,
        formato,
        RenderAssetUsages::default(),
    );
    imagem.texture_descriptor.mip_level_count = niveis;
    imagem.data = Some(dados);
    imagem.sampler = ImageSampler::Descriptor(chave.descriptor());
    imagem
}

/// Um `.ktx2` pronto, como foi feito: a engine não converte.
fn ler_ktx2(caminho: &Path, e_cor: bool, chave: ChaveDeAmostragem) -> Result<Image, String> {
    let bytes = crate::arquivos::ler_bytes(caminho).map_err(|e| e.to_string())?;
    Image::from_buffer(
        &bytes,
        ImageType::Extension("ktx2"),
        CompressedImageFormats::all(),
        e_cor,
        ImageSampler::Descriptor(chave.descriptor()),
        RenderAssetUsages::default(),
    )
    .map_err(|e| e.to_string())
}

/// Troca os pontos RGBA8 por blocos BC1 (ou BC3, com transparência).
fn comprimir_imagem(mut imagem: Image) -> Image {
    let tamanho = imagem.texture_descriptor.size;
    if !compressao::serve(tamanho.width, tamanho.height) {
        return imagem;
    }
    let Some(rgba) = imagem.data.as_deref() else {
        return imagem;
    };
    let (dados, com_alfa) = compressao::comprimir(
        rgba,
        tamanho.width,
        tamanho.height,
        imagem.texture_descriptor.mip_level_count,
    );
    imagem.texture_descriptor.format = if com_alfa {
        TextureFormat::Bc3RgbaUnormSrgb
    } else {
        TextureFormat::Bc1RgbaUnormSrgb
    };
    imagem.data = Some(dados);
    imagem
}

/// Liga a compressão conforme o projeto e a placa; mudando, relê as imagens.
pub fn ajustar_compressao(
    config: Option<Res<crate::config::ConfigDoProjeto>>,
    placa: Option<Res<bevy::render::renderer::RenderDevice>>,
    mut texturas: ResMut<Texturas>,
) {
    let quer = config.is_some_and(|c| c.comprimir_texturas)
        && placa.is_some_and(|p| {
            p.features()
                .contains(bevy::render::render_resource::WgpuFeatures::TEXTURE_COMPRESSION_BC)
        });
    if texturas.comprimir != quer {
        texturas.comprimir = quer;
        // Fica o mesmo `Handle`: só a data é esquecida para reler.
        for (quando, _) in texturas.carregadas.values_mut() {
            *quando = None;
        }
    }
}

fn gerar_mipmaps_rgba8(largura: u32, altura: u32, base_rgba: &[u8]) -> (Vec<u8>, u32) {
    let mut dados = base_rgba.to_vec();
    let mut niveis = 1;
    let Some(mut anterior) = image::RgbaImage::from_raw(largura, altura, base_rgba.to_vec()) else {
        return (dados, 1);
    };
    while anterior.width() > 1 || anterior.height() > 1 {
        let (l, a) = (
            (anterior.width() / 2).max(1),
            (anterior.height() / 2).max(1),
        );
        anterior = image::imageops::resize(&anterior, l, a, FilterType::Triangle);
        dados.extend_from_slice(anterior.as_raw());
        niveis += 1;
    }
    (dados, niveis)
}

/// Aplica uma `ChaveDeAmostragem` a uma `Image` já existente (ex.: vinda de um GLB),
/// preservando o formato (sRGB vs. linear) e gerando ou removendo mipmaps conforme pedido.
fn reamostrar_imagem(mut imagem: Image, chave: ChaveDeAmostragem) -> Image {
    let formato = imagem.texture_descriptor.format;
    let tamanho = imagem.texture_descriptor.size;
    let e_rgba8 = matches!(
        formato,
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
    );
    if e_rgba8
        && tamanho.depth_or_array_layers == 1
        && let Some(dados) = &imagem.data
    {
        let bytes_nivel0 = (tamanho.width as usize) * (tamanho.height as usize) * 4;
        if dados.len() >= bytes_nivel0 {
            if chave.mipmaps && imagem.texture_descriptor.mip_level_count <= 1 {
                let (com_mips, niveis) =
                    gerar_mipmaps_rgba8(tamanho.width, tamanho.height, &dados[..bytes_nivel0]);
                imagem.data = Some(com_mips);
                imagem.texture_descriptor.mip_level_count = niveis;
            } else if !chave.mipmaps && imagem.texture_descriptor.mip_level_count > 1 {
                imagem.data = Some(dados[..bytes_nivel0].to_vec());
                imagem.texture_descriptor.mip_level_count = 1;
            }
        }
    }
    imagem.sampler = ImageSampler::Descriptor(chave.descriptor());
    imagem
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ktx2_e_lido_como_foi_feito() {
        // Um KTX2 RGBA8 sRGB de 2x2, sem supercompressão.
        let mut b = vec![
            0xAB, b'K', b'T', b'X', b' ', b'2', b'0', 0xBB, b'\r', b'\n', 0x1A, b'\n',
        ];
        for v in [43u32, 1, 2, 2, 0, 0, 1, 1, 0] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        // O descritor de formato vazio (só o tamanho); sem chaves nem dados globais.
        for v in [104u32, 4, 0, 0] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&[0; 16]);
        for v in [108u64, 16, 16] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&4u32.to_le_bytes());
        b.extend_from_slice(&[255; 16]);
        let caminho = std::env::temp_dir().join(format!("chronos-{}.ktx2", std::process::id()));
        std::fs::write(&caminho, b).unwrap();
        let imagem = ler_ktx2(&caminho, true, Amostragem::padrao().chave()).unwrap();
        std::fs::remove_file(&caminho).unwrap();
        assert_eq!(imagem.width(), 2);
        assert_eq!(
            imagem.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb
        );
    }

    #[test]
    fn comprimir_so_o_que_o_bc_aceita() {
        let imagem = |lado: u32| {
            let d = Decodificada {
                largura: lado,
                altura: lado,
                rgba: [200, 100, 50, 255].repeat((lado * lado) as usize),
            };
            construir_imagem(&d, true, Amostragem::padrao().chave())
        };
        let boa = comprimir_imagem(imagem(16));
        assert_eq!(
            boa.texture_descriptor.format,
            TextureFormat::Bc1RgbaUnormSrgb
        );
        // 16, 8, 4, 2 e 1: 16 + 4 + 1 + 1 + 1 blocos.
        assert_eq!(boa.data.unwrap().len(), 23 * 8);
        let impar = comprimir_imagem(imagem(10));
        assert_eq!(
            impar.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb
        );
    }

    #[test]
    fn nearest_trava_anisotropia_em_um_para_webgpu() {
        let mut a = Amostragem {
            modo: ModoDeFiltragem::Personalizado,
            ampliacao: FiltroDeTextura::Nearest,
            reducao: FiltroDeTextura::Linear,
            mipmaps: true,
            filtro_mipmap: FiltroDeTextura::Linear,
            anisotropia: 16,
            ..default()
        };
        assert_eq!(a.chave().anisotropia, 1);
        a.ampliacao = FiltroDeTextura::Linear;
        assert_eq!(a.chave().anisotropia, 16);
        a.mipmaps = false;
        assert_eq!(a.chave().anisotropia, 1);
    }

    #[test]
    fn mesma_imagem_convive_com_dois_samplers_e_preserva_srgb() {
        let pasta = std::env::temp_dir().join(format!("chronos-tex-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 100, 50, 255]));
        img.save(pasta.join("a.png")).unwrap();

        let mut cache = Texturas::default();
        let mut assets = Assets::<Image>::default();
        let h_padrao = cache
            .carregar_com(&pasta, "a.png", true, &Amostragem::padrao(), &mut assets)
            .unwrap();
        let h_pixel = cache
            .carregar_com(&pasta, "a.png", true, &Amostragem::pixelado(), &mut assets)
            .unwrap();
        let h_dados = cache
            .carregar_com(&pasta, "a.png", false, &Amostragem::pixelado(), &mut assets)
            .unwrap();

        assert_ne!(h_padrao, h_pixel);
        assert_ne!(h_pixel, h_dados);
        // Uma única decodificação do arquivo em CPU.
        assert_eq!(cache.decodificadas.len(), 1);

        let img_padrao = assets.get(&h_padrao).unwrap();
        let img_pixel = assets.get(&h_pixel).unwrap();
        let img_dados = assets.get(&h_dados).unwrap();
        assert_eq!(
            img_padrao.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb
        );
        assert!(img_padrao.texture_descriptor.mip_level_count > 1);
        assert_eq!(
            img_pixel.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb
        );
        assert_eq!(img_pixel.texture_descriptor.mip_level_count, 1);
        assert_eq!(
            img_dados.texture_descriptor.format,
            TextureFormat::Rgba8Unorm
        );

        // Variante de imagem em memória (como textura embutida de GLB) não altera a original.
        let h_var = cache
            .variante_de(&h_padrao, &Amostragem::atlas_pixelado(), &mut assets)
            .unwrap();
        assert_ne!(h_var, h_padrao);
        let img_var = assets.get(&h_var).unwrap();
        assert_eq!(img_var.texture_descriptor.mip_level_count, 1);
        assert_eq!(
            img_var.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb
        );
        let ImageSampler::Descriptor(desc) = &img_var.sampler else {
            panic!("esperava descriptor");
        };
        assert_eq!(desc.mag_filter, ImageFilterMode::Nearest);
        assert_eq!(desc.address_mode_u, ImageAddressMode::ClampToEdge);

        std::fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn serializacao_ron_retrocompativel_e_validacao() {
        let padrao = Amostragem::default();
        assert!(padrao.e_padrao());
        assert!(padrao.conferir().is_ok());

        let pixel = Amostragem::pixelado();
        let texto = ron::ser::to_string(&pixel).unwrap();
        let lido: Amostragem = ron::from_str(&texto).unwrap();
        assert_eq!(lido, pixel);
    }
}
