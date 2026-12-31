//! Sprites 2D no plano XY: malha com recorte de folha de quadros, ordem por
//! camada e integração com o sistema de animações e variáveis de script no Play.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use rhai::Dynamic;

use crate::{
    animacao::{Animacao, Previa, QUADROS, Tocadores},
    cena::{NaCena, Tipo, VersaoDosMateriais},
    fisica::Mundo,
    jogo::Jogo,
    projeto::Projeto,
    visual::Texturas,
};

/// Profundidade Z de desenho a partir da camada, da ordem na camada e do índice
/// na cena (desempate sem z-fighting).
pub fn profundidade(camada: i32, ordem: i32, numero: u32) -> f32 {
    camada as f32 * 0.1 + ordem as f32 * 0.001 + (numero % 1000) as f32 * 1e-6
}

/// UVs dos 4 cantos (inf-esq, inf-dir, sup-dir, sup-esq) para um quadro da folha.
pub fn uvs_do_quadro(
    folha: (u32, u32),
    quadro: u32,
    espelhar_x: bool,
    espelhar_y: bool,
) -> [[f32; 2]; 4] {
    let colunas = folha.0.max(1);
    let linhas = folha.1.max(1);
    let total = colunas.saturating_mul(linhas).max(1);
    let q = quadro % total;
    let col = q % colunas;
    let lin = q / colunas;
    let eps = if colunas > 1 || linhas > 1 { 2e-3 } else { 0.0 };
    let (mut u0, mut u1) = (
        col as f32 / colunas as f32 + eps,
        (col + 1) as f32 / colunas as f32 - eps,
    );
    let (mut v0, mut v1) = (
        lin as f32 / linhas as f32 + eps,
        (lin + 1) as f32 / linhas as f32 - eps,
    );
    if espelhar_x {
        std::mem::swap(&mut u0, &mut u1);
    }
    if espelhar_y {
        std::mem::swap(&mut v0, &mut v1);
    }
    [[u0, v1], [u1, v1], [u1, v0], [u0, v0]]
}

/// Malha retangular no plano XY, centrada na origem, virada para +Z.
pub fn malha_do_sprite(
    tamanho: Vec2,
    folha: (u32, u32),
    quadro: u32,
    espelhar_x: bool,
    espelhar_y: bool,
) -> Mesh {
    let mw = tamanho.x.max(0.001) * 0.5;
    let mh = tamanho.y.max(0.001) * 0.5;
    let posicoes = vec![
        [-mw, -mh, 0.0],
        [mw, -mh, 0.0],
        [mw, mh, 0.0],
        [-mw, mh, 0.0],
    ];
    let normais = vec![[0.0, 0.0, 1.0]; 4];
    let uvs = uvs_do_quadro(folha, quadro, espelhar_x, espelhar_y).to_vec();
    let mut malha = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    malha.insert_attribute(Mesh::ATTRIBUTE_POSITION, posicoes);
    malha.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normais);
    malha.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    malha.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    malha
}

/// Marca o filho interno que desenha o sprite, com o último estado aplicado.
#[derive(Component, Clone, PartialEq)]
struct DesenhoDoSprite {
    arquivo: String,
    cor: (u8, u8, u8),
    opacidade: f32,
    tamanho: (f32, f32),
    camada: i32,
    ordem: i32,
    espelhar_x: bool,
    espelhar_y: bool,
    pixelado: bool,
    folha: (u32, u32),
    quadro: u32,
    versao: u32,
}

/// Filho visual associado a um objeto `Tipo::Sprite` (exposto a `visual::luz_2d`).
#[derive(Component)]
pub(crate) struct FilhoDoSprite {
    pub entity: Entity,
    pub material_base: Handle<StandardMaterial>,
    pub camada: i32,
    pub pixelado: bool,
}

fn ler_cor(valor: &Dynamic) -> Option<(u8, u8, u8)> {
    let lista = valor.clone().try_cast::<rhai::Array>()?;
    if lista.len() < 3 {
        return None;
    }
    let canal = |d: &Dynamic| {
        d.as_int()
            .ok()
            .map(|n| n.clamp(0, 255) as u8)
            .or_else(|| d.as_float().ok().map(|f| f.round().clamp(0.0, 255.0) as u8))
    };
    Some((canal(&lista[0])?, canal(&lista[1])?, canal(&lista[2])?))
}

fn ler_num(valor: &Dynamic) -> Option<f32> {
    valor
        .as_float()
        .ok()
        .map(|f| f as f32)
        .or_else(|| valor.as_int().ok().map(|n| n as f32))
}

fn ler_int(valor: &Dynamic) -> Option<i32> {
    valor
        .as_int()
        .ok()
        .map(|n| n as i32)
        .or_else(|| valor.as_float().ok().map(|f| f.round() as i32))
}

type SpritesDaCena<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static NaCena,
        &'static Tipo,
        Option<&'static Animacao>,
        Option<&'static FilhoDoSprite>,
    ),
>;

#[allow(clippy::too_many_arguments)]
fn sincronizar(
    mut commands: Commands,
    sprites: SpritesDaCena,
    mut desenhos: Query<(&mut DesenhoDoSprite, &mut Transform, &Mesh3d)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materiais: ResMut<Assets<StandardMaterial>>,
    mut imagens: Option<ResMut<Assets<Image>>>,
    mut texturas: Option<ResMut<Texturas>>,
    projeto: Res<Projeto>,
    versao: Res<VersaoDosMateriais>,
    jogo: Res<Jogo>,
    mundo: Res<Mundo>,
    tocadores: Res<Tocadores>,
    mut previa: ResMut<Previa>,
    tempo: Res<Time>,
) {
    // Avança a prévia da animação de folha de sprites no editor.
    if !jogo.rodando()
        && previa.tocando
        && let Some(alvo) = previa.entidade
        && let Ok((_, _, Tipo::Sprite { .. }, Some(animacao), _)) = sprites.get(alvo)
        && let Some(folha) = animacao.quadros.get(&previa.clipe)
    {
        let total = (f64::from(folha.duracao()) * QUADROS).max(1.0) as f32;
        let velocidade = animacao
            .clipes
            .get(&previa.clipe)
            .map_or(1.0, |c| c.velocidade)
            .max(0.0);
        previa.quadro = (previa.quadro + tempo.delta_secs() * QUADROS as f32 * velocidade) % total;
    }

    for (entidade, na_cena, tipo, animacao, filho) in &sprites {
        let Tipo::Sprite {
            arquivo,
            cor,
            opacidade,
            tamanho,
            camada,
            ordem,
            espelhar_x,
            espelhar_y,
            pixelado,
            folha,
            quadro,
        } = tipo
        else {
            if let Some(filho) = filho {
                commands.entity(filho.entity).despawn();
                commands.entity(entidade).remove::<FilhoDoSprite>();
            }
            continue;
        };

        let mut estado = DesenhoDoSprite {
            arquivo: arquivo.clone(),
            cor: *cor,
            opacidade: *opacidade,
            tamanho: *tamanho,
            camada: *camada,
            ordem: *ordem,
            espelhar_x: *espelhar_x,
            espelhar_y: *espelhar_y,
            pixelado: *pixelado,
            folha: *folha,
            quadro: *quadro,
            versao: versao.0,
        };

        if jogo.rodando() {
            if let Some(do_obj) = mundo.estados.get(&entidade) {
                if let Some(v) = do_obj.variaveis.get("quadro").and_then(ler_int) {
                    estado.quadro = v.max(0) as u32;
                }
                if let Some(v) = do_obj
                    .variaveis
                    .get("espelhar_x")
                    .and_then(|d| d.as_bool().ok())
                {
                    estado.espelhar_x = v;
                }
                if let Some(v) = do_obj
                    .variaveis
                    .get("espelhar_y")
                    .and_then(|d| d.as_bool().ok())
                {
                    estado.espelhar_y = v;
                }
                if let Some(v) = do_obj.variaveis.get("camada").and_then(ler_int) {
                    estado.camada = v;
                }
                if let Some(v) = do_obj.variaveis.get("ordem").and_then(ler_int) {
                    estado.ordem = v;
                }
                if let Some(v) = do_obj.variaveis.get("opacidade").and_then(ler_num) {
                    estado.opacidade = v.clamp(0.0, 1.0);
                }
                if let Some(c) = do_obj.variaveis.get("cor").and_then(ler_cor) {
                    estado.cor = c;
                }
            }
            // Animação de folha tocando vence o quadro estático.
            if let Some(anim) = animacao
                && let Some(q) = tocadores.quadro_do_sprite(entidade, anim)
            {
                estado.quadro = q;
            }
        } else if let Some(anim) = animacao
            && previa.entidade == Some(entidade)
            && let Some(seq) = anim.quadros.get(&previa.clipe)
        {
            let repetir = anim.clipes.get(&previa.clipe).is_none_or(|c| c.repetir);
            estado.quadro = seq.quadro_em(previa.quadro / QUADROS as f32, repetir);
        }

        let z = profundidade(estado.camada, estado.ordem, na_cena.0);
        if let Some(filho) = filho
            && let Ok((mut atual, mut transform, mesh_handle)) = desenhos.get_mut(filho.entity)
        {
            if *atual == estado && (transform.translation.z - z).abs() < 1e-6 {
                continue;
            }
            let mudou_malha = atual.tamanho != estado.tamanho
                || atual.folha != estado.folha
                || atual.quadro != estado.quadro
                || atual.espelhar_x != estado.espelhar_x
                || atual.espelhar_y != estado.espelhar_y;
            let mudou_mat = atual.arquivo != estado.arquivo
                || atual.cor != estado.cor
                || atual.opacidade != estado.opacidade
                || atual.pixelado != estado.pixelado
                || atual.versao != estado.versao;
            if mudou_malha && let Some(mut m) = meshes.get_mut(&mesh_handle.0) {
                *m = malha_do_sprite(
                    Vec2::from(estado.tamanho),
                    estado.folha,
                    estado.quadro,
                    estado.espelhar_x,
                    estado.espelhar_y,
                );
            }
            if mudou_mat && let Some(mut mat) = materiais.get_mut(&filho.material_base) {
                let tex = texturas.as_mut().and_then(|t| {
                    t.carregar_sprite(
                        &projeto.raiz,
                        &estado.arquivo,
                        estado.pixelado,
                        imagens.as_mut()?,
                    )
                });
                *mat = material_do_sprite(estado.cor, estado.opacidade, tex);
            }
            if filho.camada != estado.camada || filho.pixelado != estado.pixelado {
                commands.entity(entidade).insert(FilhoDoSprite {
                    entity: filho.entity,
                    material_base: filho.material_base.clone(),
                    camada: estado.camada,
                    pixelado: estado.pixelado,
                });
            }
            transform.translation.z = z;
            *atual = estado;
            continue;
        }

        let tex = texturas.as_mut().and_then(|t| {
            t.carregar_sprite(
                &projeto.raiz,
                &estado.arquivo,
                estado.pixelado,
                imagens.as_mut()?,
            )
        });
        let malha = meshes.add(malha_do_sprite(
            Vec2::from(estado.tamanho),
            estado.folha,
            estado.quadro,
            estado.espelhar_x,
            estado.espelhar_y,
        ));
        let camada_val = estado.camada;
        let pixelado_val = estado.pixelado;
        let material = materiais.add(material_do_sprite(estado.cor, estado.opacidade, tex));
        let filho_id = commands
            .spawn((
                ChildOf(entidade),
                Mesh3d(malha),
                MeshMaterial3d(material.clone()),
                Transform::from_xyz(0.0, 0.0, z),
                Visibility::Inherited,
                estado,
            ))
            .id();
        commands.entity(entidade).insert((
            FilhoDoSprite {
                entity: filho_id,
                material_base: material,
                camada: camada_val,
                pixelado: pixelado_val,
            },
            Visibility::Inherited,
        ));
    }
}

fn material_do_sprite(
    cor: (u8, u8, u8),
    opacidade: f32,
    textura: Option<Handle<Image>>,
) -> StandardMaterial {
    let opacidade = opacidade.clamp(0.0, 1.0);
    let alpha_mode = if textura.is_some() || opacidade < 1.0 {
        AlphaMode::Blend
    } else {
        AlphaMode::Opaque
    };
    StandardMaterial {
        base_color: Color::srgb_u8(cor.0, cor.1, cor.2).with_alpha(opacidade),
        base_color_texture: textura,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        alpha_mode,
        ..default()
    }
}

pub struct SpritePlugin;

impl Plugin for SpritePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, sincronizar);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::animacao::FolhaDeQuadros;

    #[test]
    fn uvs_recortam_a_folha_e_espelham() {
        let uvs = uvs_do_quadro((4, 2), 5, false, false);
        // Quadro 5 numa folha 4x2 é coluna 1, linha 1.
        assert!((uvs[0][0] - 0.25).abs() < 3e-3);
        assert!((uvs[1][0] - 0.50).abs() < 3e-3);
        assert!((uvs[3][1] - 0.50).abs() < 3e-3);
        assert!((uvs[0][1] - 1.00).abs() < 3e-3);

        let esp = uvs_do_quadro((4, 2), 5, true, false);
        assert!((esp[0][0] - 0.50).abs() < 3e-3);
        assert!((esp[1][0] - 0.25).abs() < 3e-3);
    }

    #[test]
    fn camada_maior_fica_na_frente() {
        assert!(profundidade(1, 0, 0) > profundidade(0, 50, 99));
        assert!(profundidade(0, 2, 0) > profundidade(0, 1, 99));
    }

    #[test]
    fn folha_de_quadros_avanca_e_repete() {
        let f = FolhaDeQuadros {
            inicio: 2,
            fim: 5,
            lista: Vec::new(),
            fps: 4.0,
        };
        assert_eq!(f.quadro_em(0.0, true), 2);
        assert_eq!(f.quadro_em(0.26, true), 3);
        assert_eq!(f.quadro_em(0.76, true), 5);
        assert_eq!(f.quadro_em(1.01, true), 2);
        assert_eq!(f.quadro_em(10.0, false), 5);
    }
}
