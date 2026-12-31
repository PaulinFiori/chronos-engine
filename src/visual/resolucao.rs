//! Resolução interna de renderização independente da resolução da janela e da
//! interface (`bevy_ui`).
//!
//! Quando ativa (`Escala` ou `Fixa`), o mundo 3D é renderizado num
//! `RenderTarget::Image` com a resolução interna escolhida e apresentado em
//! resolução nativa com upscaling `Nearest` ou `Linear` (preservando proporção
//! e/ou escala inteira), mantendo a interface 100% nítida na resolução nativa
//! e convertendo corretamente coordenadas de mouse, picking e raycasts.

use bevy::{
    asset::RenderAssetUsages,
    camera::{ClearColorConfig, RenderTarget, Viewport, visibility::RenderLayers},
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages},
};
use serde::{Deserialize, Serialize};

use super::texturas::FiltroDeTextura;

const CAMADA_APRESENTACAO: usize = 30;

/// Modo de resolução interna da câmera do jogo.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum ModoDeResolucao {
    /// Renderiza diretamente na resolução da janela/viewport (padrão).
    #[default]
    Nativa,
    /// Multiplica a resolução da vista por um fator (ex.: 0.5 = metade da largura/altura).
    Escala(f32),
    /// Resolução virtual fixa em pixels (ex.: 640x360, 960x540, 1280x720).
    Fixa { largura: u32, altura: u32 },
}

/// Configuração completa da resolução interna de renderização.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ResolucaoInterna {
    pub modo: ModoDeResolucao,
    /// Mantém a proporção da imagem interna com faixas pretas (letterbox/pillarbox).
    pub preservar_proporcao: bool,
    /// Usa apenas múltiplos inteiros (1x, 2x, 3x...) para pixels perfeitamente quadrados.
    pub escala_inteira: bool,
    /// Filtro do upscaling ao exibir o mundo na janela (`Nearest` = pixelado nítido).
    pub filtro: FiltroDeTextura,
}

impl Default for ResolucaoInterna {
    fn default() -> Self {
        Self {
            modo: ModoDeResolucao::Nativa,
            preservar_proporcao: true,
            escala_inteira: false,
            filtro: FiltroDeTextura::Nearest,
        }
    }
}

impl ResolucaoInterna {
    pub fn ativa(&self) -> bool {
        !matches!(self.modo, ModoDeResolucao::Nativa)
    }

    pub fn conferir(&self) -> Result<(), String> {
        match self.modo {
            ModoDeResolucao::Nativa => Ok(()),
            ModoDeResolucao::Escala(f) => {
                if f.is_finite() && (0.1..=2.0).contains(&f) {
                    Ok(())
                } else {
                    Err("resolucao_interna.escala precisa ficar entre 0.1 e 2.0".into())
                }
            }
            ModoDeResolucao::Fixa { largura, altura } => {
                if (64..=4096).contains(&largura) && (64..=4096).contains(&altura) {
                    Ok(())
                } else {
                    Err("resolucao_interna fixa precisa ficar entre 64 e 4096 pixels".into())
                }
            }
        }
    }
}

/// Resultado geométrico do mapeamento entre tela e buffer interno.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetanguloDeApresentacao {
    /// Dimensão do buffer interno de renderização do mundo 3D.
    pub interno: UVec2,
    /// Retângulo (em pixels lógicos relativos à vista) onde o mundo é exibido.
    pub destino_pos: Vec2,
    pub destino_tam: Vec2,
}

/// Calcula o tamanho interno e o retângulo de destino na vista, respeitando
/// `preservar_proporcao` e `escala_inteira`.
pub fn calcular_layout(area_logica: Vec2, cfg: &ResolucaoInterna) -> RetanguloDeApresentacao {
    let area_w = area_logica.x.max(1.0);
    let area_h = area_logica.y.max(1.0);
    let interno = match cfg.modo {
        ModoDeResolucao::Nativa => UVec2::new(area_w.round() as u32, area_h.round() as u32),
        ModoDeResolucao::Escala(f) => {
            let f = f.clamp(0.1, 2.0);
            UVec2::new(
                (area_w * f).round().clamp(64.0, 4096.0) as u32,
                (area_h * f).round().clamp(64.0, 4096.0) as u32,
            )
        }
        ModoDeResolucao::Fixa { largura, altura } => {
            UVec2::new(largura.clamp(64, 4096), altura.clamp(64, 4096))
        }
    };
    let iw = interno.x as f32;
    let ih = interno.y as f32;
    let (dw, dh) = if cfg.escala_inteira {
        let k = (area_w / iw).min(area_h / ih).floor().max(1.0);
        ((iw * k).min(area_w), (ih * k).min(area_h))
    } else if cfg.preservar_proporcao {
        let k = (area_w / iw).min(area_h / ih);
        (iw * k, ih * k)
    } else {
        (area_w, area_h)
    };
    let destino_pos = Vec2::new((area_w - dw) * 0.5, (area_h - dh) * 0.5);
    RetanguloDeApresentacao {
        interno,
        destino_pos,
        destino_tam: Vec2::new(dw.max(1.0), dh.max(1.0)),
    }
}

/// Converte um ponto na vista do jogo (pixels lógicos relativos à vista) para
/// coordenadas de viewport dentro do buffer interno da câmera 3D.
pub fn converter_ponto_para_interno(
    ponto_vista: Vec2,
    layout: &RetanguloDeApresentacao,
) -> Option<Vec2> {
    let local = ponto_vista - layout.destino_pos;
    if local.x < 0.0
        || local.y < 0.0
        || local.x > layout.destino_tam.x
        || local.y > layout.destino_tam.y
    {
        return None;
    }
    let uv = local / layout.destino_tam.max(Vec2::ONE);
    Some(uv * layout.interno.as_vec2())
}

/// Recurso global que informa a resolução interna ativa da câmera da cena (para
/// `mouse_no_chao()`, `mouse_2d()`, `raio_do_mouse()`, `raio_da_tela()` e `ui.rs`).
#[derive(Resource, Default, Clone)]
pub struct EstadoResolucaoInterna {
    pub ativa: bool,
    pub layout: Option<RetanguloDeApresentacao>,
    pub imagem: Option<Handle<Image>>,
    pub filtro: FiltroDeTextura,
    pub camera_apresentacao: Option<Entity>,
    pub viewport_tela: Option<Viewport>,
    quad: Option<Entity>,
}

impl EstadoResolucaoInterna {
    /// Retorna a câmera de apresentação (resolução nativa) quando ativa, ou `camera_cena`.
    pub fn camera_da_ui(&self, camera_cena: Entity) -> Entity {
        if self.ativa {
            self.camera_apresentacao.unwrap_or(camera_cena)
        } else {
            camera_cena
        }
    }
}

#[derive(Component)]
pub struct CameraDeApresentacao;

#[derive(Component)]
pub(crate) struct QuadDeApresentacao;

fn criar_imagem_alvo(tamanho: UVec2, filtro: FiltroDeTextura) -> Image {
    let extent = Extent3d {
        width: tamanho.x.max(1),
        height: tamanho.y.max(1),
        depth_or_array_layers: 1,
    };
    let mut img = Image::new_fill(
        extent,
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Bgra8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    let f = match filtro {
        FiltroDeTextura::Nearest => ImageFilterMode::Nearest,
        FiltroDeTextura::Linear => ImageFilterMode::Linear,
    };
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: f,
        min_filter: f,
        mipmap_filter: f,
        ..default()
    });
    img
}

fn viewport_igual(a: &Option<Viewport>, b: &Option<Viewport>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(va), Some(vb)) => {
            va.physical_position == vb.physical_position
                && va.physical_size == vb.physical_size
                && va.depth == vb.depth
        }
        _ => false,
    }
}

/// Atualiza o `RenderTarget::Image` da câmera da cena e a câmera de apresentação
/// em resolução nativa quando `Visual::resolucao_interna` está ativa.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn atualizar_resolucao_interna(
    mut commands: Commands,
    mut estado: ResMut<EstadoResolucaoInterna>,
    imagens: Option<ResMut<Assets<Image>>>,
    janela: Query<&Window>,
    mut cam_cena: Query<
        (
            Entity,
            &mut Camera,
            &mut RenderTarget,
            Option<&super::Visual>,
        ),
        (With<Camera3d>, With<crate::cena::NaCena>),
    >,
    mut cam_apres: Query<
        (&mut Camera, &mut Projection),
        (With<CameraDeApresentacao>, Without<crate::cena::NaCena>),
    >,
    mut quads: Query<(&mut Sprite, &mut Transform), With<QuadDeApresentacao>>,
) {
    let Some(mut imagens) = imagens else {
        return;
    };
    let Ok((_ent_cena, mut camera, mut target, visual)) = cam_cena.single_mut() else {
        return;
    };
    let cfg = visual.and_then(|v| v.resolucao_interna).unwrap_or_default();
    // O SSR do Bevy erra num recorte da janela (a vista do editor): aí a cena
    // também passa pela imagem à parte, mesmo na resolução nativa.
    let no_recorte = (camera.viewport.is_some() || estado.viewport_tela.is_some())
        && visual.is_some_and(super::reflexos::ligado);
    if !cfg.ativa() && !no_recorte {
        if estado.ativa {
            *target = RenderTarget::default();
            if let Some(vp) = estado.viewport_tela.take() {
                camera.viewport = Some(vp);
            }
            if let Some(c) = estado.camera_apresentacao
                && let Ok((mut cam, _)) = cam_apres.get_mut(c)
            {
                cam.is_active = false;
            }
            estado.ativa = false;
            estado.layout = None;
        }
        return;
    }

    let Ok(win) = janela.single() else {
        return;
    };
    let escala = win.scale_factor().max(0.1);
    if camera.viewport.is_some() {
        estado.viewport_tela = camera.viewport.clone();
    }
    let viewport_tela = estado.viewport_tela.clone();
    let area_logica = match &viewport_tela {
        Some(vp) => vp.physical_size.as_vec2() / escala,
        None => Vec2::new(win.width(), win.height()),
    };
    let layout = calcular_layout(area_logica, &cfg);
    let precisa_nova_imagem = match &estado.imagem {
        Some(h) => {
            imagens.get(h).is_none_or(|img| {
                img.texture_descriptor.size.width != layout.interno.x
                    || img.texture_descriptor.size.height != layout.interno.y
            }) || estado.filtro != cfg.filtro
        }
        None => true,
    };
    if precisa_nova_imagem {
        let nova = imagens.add(criar_imagem_alvo(layout.interno, cfg.filtro));
        estado.imagem = Some(nova);
        estado.filtro = cfg.filtro;
    }
    let Some(img_handle) = estado.imagem.clone() else {
        return;
    };

    // A câmera 3D da cena renderiza na imagem interna inteira (sem viewport parcial).
    if !matches!(&*target, RenderTarget::Image(i) if i.handle == img_handle) {
        *target = RenderTarget::Image(img_handle.clone().into());
    }
    if camera.viewport.is_some() {
        camera.viewport = None;
    }
    let cena_ativa = camera.is_active;

    // Cria câmera 2D de apresentação + sprite em camada isolada na primeira ativação.
    if estado.camera_apresentacao.is_none() {
        let camada = RenderLayers::layer(CAMADA_APRESENTACAO);
        let cam_ent = commands
            .spawn((
                CameraDeApresentacao,
                Camera2d,
                Camera {
                    order: 5,
                    is_active: cena_ativa,
                    clear_color: ClearColorConfig::Custom(Color::BLACK),
                    viewport: viewport_tela.clone(),
                    ..default()
                },
                camada.clone(),
            ))
            .id();
        let quad_ent = commands
            .spawn((
                QuadDeApresentacao,
                Sprite {
                    image: img_handle.clone(),
                    custom_size: Some(layout.destino_tam),
                    ..default()
                },
                Transform::default(),
                camada,
            ))
            .id();
        estado.camera_apresentacao = Some(cam_ent);
        estado.quad = Some(quad_ent);
    } else {
        if let Some(c) = estado.camera_apresentacao
            && let Ok((mut cam, _)) = cam_apres.get_mut(c)
        {
            if cam.is_active != cena_ativa {
                cam.is_active = cena_ativa;
            }
            if !viewport_igual(&cam.viewport, &viewport_tela) {
                cam.viewport = viewport_tela;
            }
        }
        if let Some(q) = estado.quad
            && let Ok((mut sprite, mut tr)) = quads.get_mut(q)
        {
            if sprite.image != img_handle {
                sprite.image = img_handle;
            }
            if sprite.custom_size != Some(layout.destino_tam) {
                sprite.custom_size = Some(layout.destino_tam);
            }
            if tr.translation != Vec3::ZERO {
                tr.translation = Vec3::ZERO;
            }
        }
    }
    if !estado.ativa {
        estado.ativa = true;
    }
    if estado.layout != Some(layout) {
        estado.layout = Some(layout);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn calcula_escala_inteira_proporcao_e_converte_mouse() {
        let cfg = ResolucaoInterna {
            modo: ModoDeResolucao::Fixa {
                largura: 640,
                altura: 360,
            },
            preservar_proporcao: true,
            escala_inteira: true,
            filtro: FiltroDeTextura::Nearest,
        };
        let layout = calcular_layout(Vec2::new(1920.0, 1080.0), &cfg);
        assert_eq!(layout.interno, UVec2::new(640, 360));
        assert_eq!(layout.destino_tam, Vec2::new(1920.0, 1080.0));
        assert_eq!(layout.destino_pos, Vec2::ZERO);

        // Centro da tela 1920x1080 mapeia exatamente para centro 320x180.
        let centro = converter_ponto_para_interno(Vec2::new(960.0, 540.0), &layout).unwrap();
        assert!((centro - Vec2::new(320.0, 180.0)).length() < 1e-3);

        // Janela 1600x1080 com escala inteira usa 2x = 1280x720 centralizado.
        let layout_int = calcular_layout(Vec2::new(1600.0, 1080.0), &cfg);
        assert_eq!(layout_int.destino_tam, Vec2::new(1280.0, 720.0));
        assert_eq!(layout_int.destino_pos, Vec2::new(160.0, 180.0));
        assert!(converter_ponto_para_interno(Vec2::new(10.0, 10.0), &layout_int).is_none());
    }
}
