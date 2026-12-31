//! Pré-visualização 3D offscreen de materiais e shaders no Inspetor do editor.
//! Roda numa `RenderLayers::layer(31)` isolada e só ativa a câmera quando um
//! material ou shader está visível no Inspetor (custo zero quando inativa).

use bevy::{
    asset::RenderAssetUsages,
    camera::{ClearColorConfig, RenderTarget, visibility::RenderLayers},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages},
};
use bevy_egui::{EguiTextureHandle, EguiUserTextures, egui};

use crate::{
    cena::material_padrao,
    projeto::{Material, Projeto},
    visual::{
        Amostragem, Texturas,
        shader::{ComShader, DadosDoShader, DoProjeto, SHADER_AFFINE_INTERNO, Shaders},
    },
};

const CAMADA_PREVIA: usize = 31;
const LADO_PREVIA: u32 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FormaPrevia {
    #[default]
    Esfera,
    Cubo,
    Plano,
}

impl FormaPrevia {
    pub const TODAS: [Self; 3] = [Self::Esfera, Self::Cubo, Self::Plano];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Esfera => "Esfera",
            Self::Cubo => "Cubo",
            Self::Plano => "Plano",
        }
    }
}

#[derive(Component)]
pub(crate) struct CameraDaPrevia;

#[derive(Component)]
pub(crate) struct LuzDaPrevia;

#[derive(Component)]
pub(crate) struct MalhaDaPrevia;

/// Estado compartilhado entre o egui e os sistemas de prévia 3D.
#[derive(Resource)]
pub struct PreviaDeMaterial {
    pub forma: FormaPrevia,
    pub fundo_claro: bool,
    pub giro_y: f32,
    pub giro_x: f32,
    pub angulo_luz: f32,
    pub intensidade_luz: f32,
    /// Material pedido no quadro atual (`None` desliga a câmera da prévia).
    pub pedido: Option<Material>,
    ultimo_aplicado: Option<(Material, FormaPrevia, u32)>,
    pub textura_egui: Option<egui::TextureId>,
    imagem: Option<Handle<Image>>,
    esfera: Option<Handle<Mesh>>,
    cubo: Option<Handle<Mesh>>,
    plano: Option<Handle<Mesh>>,
}

impl Default for PreviaDeMaterial {
    fn default() -> Self {
        Self {
            forma: FormaPrevia::Esfera,
            fundo_claro: false,
            giro_y: 0.4,
            giro_x: -0.25,
            angulo_luz: 40.0,
            intensidade_luz: 12_000.0,
            pedido: None,
            ultimo_aplicado: None,
            textura_egui: None,
            imagem: None,
            esfera: None,
            cubo: None,
            plano: None,
        }
    }
}

/// Desenha o widget interativo de pré-visualização 3D no Inspetor de Material/Shader.
pub fn widget(ui: &mut egui::Ui, previa: &mut PreviaDeMaterial, material: Material) {
    previa.pedido = Some(material);
    ui.horizontal(|ui| {
        for f in FormaPrevia::TODAS {
            ui.selectable_value(&mut previa.forma, f, f.nome());
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let rotulo = if previa.fundo_claro {
                "Claro"
            } else {
                "Escuro"
            };
            if ui.small_button(rotulo).clicked() {
                previa.fundo_claro = !previa.fundo_claro;
            }
        });
    });
    if let Some(tex_id) = previa.textura_egui {
        let lado = ui.available_width().clamp(120.0, 220.0);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(lado, lado), egui::Sense::drag());
        if resp.dragged() {
            let d = resp.drag_delta();
            previa.giro_y += d.x * 0.015;
            previa.giro_x = (previa.giro_x + d.y * 0.015).clamp(-1.3, 1.3);
        }
        ui.painter().image(
            tex_id,
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
    ui.horizontal(|ui| {
        ui.label("Luz");
        ui.add(
            egui::Slider::new(&mut previa.angulo_luz, -180.0..=180.0)
                .suffix("°")
                .show_value(false),
        );
        ui.add(
            egui::DragValue::new(&mut previa.intensidade_luz)
                .speed(250.0)
                .range(0.0..=80_000.0),
        );
    });
}

fn criar_malha(forma: impl Into<Mesh>) -> Mesh {
    let mut m: Mesh = forma.into();
    let _ = m.generate_tangents();
    m
}

/// Cria a câmera, luz e malha isoladas na camada 31 (inicia desativada).
pub fn iniciar(
    mut commands: Commands,
    mut previa: ResMut<PreviaDeMaterial>,
    mut imagens: ResMut<Assets<Image>>,
    mut malhas: ResMut<Assets<Mesh>>,
    mut materiais: ResMut<Assets<StandardMaterial>>,
    mut egui_tex: ResMut<EguiUserTextures>,
) {
    let tamanho = Extent3d {
        width: LADO_PREVIA,
        height: LADO_PREVIA,
        depth_or_array_layers: 1,
    };
    let mut img = Image::new_fill(
        tamanho,
        TextureDimension::D2,
        &[28, 32, 40, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    let handle = imagens.add(img);
    let tex_id = egui_tex.add_image(EguiTextureHandle::Weak(handle.id()));
    previa.imagem = Some(handle.clone());
    previa.textura_egui = Some(tex_id);

    let esfera = malhas.add(criar_malha(Sphere::new(0.85).mesh().uv(48, 24)));
    let cubo = malhas.add(criar_malha(Cuboid::new(1.25, 1.25, 1.25)));
    let plano = malhas.add(criar_malha(Plane3d::default().mesh().size(1.6, 1.6)));
    previa.esfera = Some(esfera.clone());
    previa.cubo = Some(cubo);
    previa.plano = Some(plano);

    let camada = RenderLayers::layer(CAMADA_PREVIA);
    commands.spawn((
        CameraDaPrevia,
        Camera3d::default(),
        Camera {
            order: -10,
            is_active: false,
            clear_color: ClearColorConfig::Custom(Color::srgb_u8(28, 32, 40)),
            ..default()
        },
        RenderTarget::Image(handle.into()),
        Transform::from_xyz(0.0, 0.2, 2.6).looking_at(Vec3::ZERO, Vec3::Y),
        camada.clone(),
    ));
    commands.spawn((
        LuzDaPrevia,
        DirectionalLight {
            illuminance: 12_000.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, 0.7, -0.7, 0.0)),
        camada.clone(),
    ));
    commands.spawn((
        MalhaDaPrevia,
        Mesh3d(esfera),
        MeshMaterial3d(materiais.add(StandardMaterial::default())),
        Transform::default(),
        camada,
    ));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn atualizar(
    mut commands: Commands,
    mut previa: ResMut<PreviaDeMaterial>,
    projeto: Res<Projeto>,
    versao: Res<crate::cena::VersaoDosMateriais>,
    mut cameras: Query<&mut Camera, With<CameraDaPrevia>>,
    mut luzes: Query<
        (&mut DirectionalLight, &mut Transform),
        (With<LuzDaPrevia>, Without<MalhaDaPrevia>),
    >,
    mut alvos: Query<(Entity, &mut Mesh3d, &mut Transform), With<MalhaDaPrevia>>,
    mut imagens: ResMut<Assets<Image>>,
    mut texturas: ResMut<Texturas>,
    mut shaders: ResMut<Shaders>,
    mut codigos: ResMut<Assets<bevy::shader::Shader>>,
    mut materiais: ResMut<Assets<StandardMaterial>>,
    mut com_shader: ResMut<Assets<ComShader>>,
) {
    let pedido = previa.pedido.take();
    let ativo = pedido.is_some();
    let cor_fundo = ClearColorConfig::Custom(if previa.fundo_claro {
        Color::srgb_u8(215, 220, 228)
    } else {
        Color::srgb_u8(28, 32, 40)
    });
    for mut cam in &mut cameras {
        if cam.is_active != ativo {
            cam.is_active = ativo;
        }
        let mudou_cor = !matches!(
            (cam.clear_color, cor_fundo),
            (ClearColorConfig::Custom(a), ClearColorConfig::Custom(b)) if a == b
        );
        if mudou_cor {
            cam.clear_color = cor_fundo;
        }
    }
    let Some(dados) = pedido else {
        return;
    };
    for (mut luz, mut tr) in &mut luzes {
        luz.illuminance = previa.intensidade_luz;
        tr.rotation = Quat::from_euler(EulerRot::YXZ, previa.angulo_luz.to_radians(), -0.65, 0.0);
    }
    let Ok((ent, mut mesh_comp, mut tr)) = alvos.single_mut() else {
        return;
    };
    tr.rotation = if previa.forma == FormaPrevia::Plano {
        Quat::from_euler(
            EulerRot::YXZ,
            previa.giro_y,
            previa.giro_x + std::f32::consts::FRAC_PI_2,
            0.0,
        )
    } else {
        Quat::from_euler(EulerRot::YXZ, previa.giro_y, previa.giro_x, 0.0)
    };
    let chave_atual = (dados.clone(), previa.forma, versao.0);
    if previa.ultimo_aplicado.as_ref() == Some(&chave_atual) {
        return;
    }
    previa.ultimo_aplicado = Some(chave_atual);
    if let Some(m) = match previa.forma {
        FormaPrevia::Esfera => previa.esfera.clone(),
        FormaPrevia::Cubo => previa.cubo.clone(),
        FormaPrevia::Plano => previa.plano.clone(),
    } {
        mesh_comp.0 = m;
    }

    let mut tex = |arq: &str, e_cor: bool, a: &Amostragem| {
        texturas.carregar_com(&projeto.raiz, arq, e_cor, a, &mut imagens)
    };
    let base = material_padrao(&dados, &mut tex);
    let shader_arq = if !dados.shader.is_empty() {
        Some(dados.shader.as_str())
    } else if dados.intensidade_affine > 0.0 {
        Some(SHADER_AFFINE_INTERNO)
    } else {
        None
    };
    let carregado = shader_arq.and_then(|arq| {
        shaders.carregar_com_opcoes(
            &projeto.raiz,
            arq,
            dados.intensidade_affine > 0.0,
            &mut codigos,
        )
    });
    let mut e = commands.entity(ent);
    if let Some(carregado) = carregado {
        let legados = Vec4::from(<[f32; 4]>::from(dados.parametros));
        let (slots, aux_nomes) = carregado
            .layout
            .empacotar(&dados.parametros_nomeados, None, None);
        let tex_principal = tex(&dados.textura, true, dados.amostragem_de("textura"));
        let mut aux_tex = |nome: &Option<String>| {
            let arq = nome.as_deref()?;
            tex(arq, true, &dados.amostragem)
        };
        let handle = com_shader.add(ComShader {
            extension: DoProjeto {
                dados: DadosDoShader {
                    parametros: legados,
                    ambiente: Vec4::new(
                        0.0,
                        dados.intensidade_affine.clamp(0.0, 1.0),
                        LADO_PREVIA as f32,
                        LADO_PREVIA as f32,
                    ),
                    vento: Vec4::ZERO,
                    slots,
                },
                textura: tex_principal,
                textura_aux_1: aux_tex(&aux_nomes[0]),
                textura_aux_2: aux_tex(&aux_nomes[1]),
                textura_aux_3: aux_tex(&aux_nomes[2]),
                textura_aux_4: aux_tex(&aux_nomes[3]),
                shader: carregado.id,
                prepass_shader: carregado.prepass_id,
                usa_vertice_custom: carregado.usa_vertice_custom,
            },
            base,
        });
        e.insert(MeshMaterial3d(handle))
            .remove::<MeshMaterial3d<StandardMaterial>>();
    } else {
        let handle = materiais.add(base);
        e.insert(MeshMaterial3d(handle))
            .remove::<MeshMaterial3d<ComShader>>();
    }
}
