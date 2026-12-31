//! Sistema de Decals 3D (G19).
//!
//! Usa `ForwardDecal` nativo do Bevy 0.20 (requer `DepthPrepass` na câmera;
//! MSAA é ajustado automaticamente). Em modo servidor dedicado (`--servidor`),
//! onde não há `RenderApp`, o módulo opera como no-op seguro sem panic.

use bevy::{
    pbr::decal::{ForwardDecal, ForwardDecalMaterial, ForwardDecalMaterialExt},
    prelude::*,
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::{NaCena, VersaoDosMateriais},
    jogo::Jogo,
    projeto::Projeto,
    visual::{
        Visual,
        texturas::{Amostragem, Texturas},
    },
};

/// Configuração de projeção de decal 3D sobre superfícies próximas (anexável a `Visual::decal`).
///
/// A projeção ocorre ao longo do eixo local `-Y` dentro da caixa unitária escalada
/// pelo `Transform` do objeto (ex.: escala `(2.0, 0.5, 2.0)` projeta um decal de 2×2 m
/// até 0,25 m acima e abaixo da origem).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigDecal {
    pub ativo: bool,
    /// Textura principal de cor (albedo + alfa), relativa a `assets/`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub textura: String,
    /// Normal map opcional do decal.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub normal: String,
    /// Textura emissiva opcional (ex.: runas, brasas, queimaduras brilhantes).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub emissivo: String,
    /// Filtragem/amostragem das texturas do decal (ex.: `Pixelado` ou `Suave`).
    #[serde(skip_serializing_if = "Amostragem::e_padrao")]
    pub amostragem: Amostragem,
    /// Tinge a textura principal do decal.
    pub cor: (u8, u8, u8),
    /// Opacidade global (0.0 a 1.0).
    pub opacidade: f32,
    /// Cor emissiva somada quando `brilho > 0`.
    pub cor_emissiva: (u8, u8, u8),
    /// Intensidade de emissão (0 = sem brilho próprio).
    pub brilho: f32,
    /// Fator de suavização por profundidade (`ForwardDecalMaterialExt::depth_fade_factor`, metros).
    pub fade_profundidade: f32,
    /// Suavização adicional por ângulo/borda (0.0 a 1.0).
    pub fade_angulo: f32,
    /// Ordem de sobreposição (valores maiores aparecem acima em superfícies coincidentes).
    pub prioridade: i32,
    /// Tempo de vida em segundos no Play (`0.0` = permanente; > 0 faz fade suave e remove).
    pub tempo_de_vida: f32,
}

impl Default for ConfigDecal {
    fn default() -> Self {
        Self {
            ativo: true,
            textura: String::new(),
            normal: String::new(),
            emissivo: String::new(),
            amostragem: Amostragem::default(),
            cor: (255, 255, 255),
            opacidade: 1.0,
            cor_emissiva: (255, 255, 255),
            brilho: 0.0,
            fade_profundidade: 8.0,
            fade_angulo: 0.2,
            prioridade: 0,
            tempo_de_vida: 0.0,
        }
    }
}

impl ConfigDecal {
    pub fn conferir(&self) -> Result<(), String> {
        let faixa = |nome: &str, v: f32, min: f32, max: f32| {
            if v.is_finite() && (min..=max).contains(&v) {
                Ok(())
            } else {
                Err(format!("{nome} precisa ficar entre {min} e {max}"))
            }
        };
        faixa("decal.opacidade", self.opacidade, 0.0, 1.0)?;
        faixa("decal.brilho", self.brilho, 0.0, 50.0)?;
        faixa(
            "decal.fade_profundidade",
            self.fade_profundidade,
            0.01,
            100.0,
        )?;
        faixa("decal.fade_angulo", self.fade_angulo, 0.0, 1.0)?;
        faixa("decal.tempo_de_vida", self.tempo_de_vida, 0.0, 86_400.0)?;
        if !(-1000..=1000).contains(&self.prioridade) {
            return Err("decal.prioridade precisa ficar entre -1000 e 1000".into());
        }
        Ok(())
    }

    /// Calcula fator de opacidade restante para um tempo de vida em andamento (fade nos últimos 25%).
    pub fn fator_fade_vida(restante: f32, total: f32) -> f32 {
        if total <= 0.0 {
            return 1.0;
        }
        let janela = (total * 0.25).max(0.05);
        if restante >= janela {
            1.0
        } else {
            (restante / janela).clamp(0.0, 1.0)
        }
    }
}

/// Entidade filha gerenciada que renderiza o `ForwardDecal` de um objeto com `Visual::decal`.
#[derive(Component)]
struct DesenhoDeDecal {
    material: Handle<ForwardDecalMaterial<StandardMaterial>>,
    config_aplicada: ConfigDecal,
    versao_aplicada: u32,
}

/// Estado de tempo de vida de um decal temporário no Play.
#[derive(Component, Debug, Clone, Copy)]
struct VidaDecal {
    restante: f32,
    total: f32,
}

fn montar_material_decal(
    cfg: &ConfigDecal,
    fator_vida: f32,
    projeto: &Projeto,
    texturas: &mut Texturas,
    imagens: &mut Assets<Image>,
) -> ForwardDecalMaterial<StandardMaterial> {
    let base_color_texture = (!cfg.textura.is_empty())
        .then(|| texturas.carregar_com(&projeto.raiz, &cfg.textura, true, &cfg.amostragem, imagens))
        .flatten();
    let normal_map_texture = (!cfg.normal.is_empty())
        .then(|| texturas.carregar_com(&projeto.raiz, &cfg.normal, false, &cfg.amostragem, imagens))
        .flatten();
    let emissive_texture = (!cfg.emissivo.is_empty())
        .then(|| {
            texturas.carregar_com(&projeto.raiz, &cfg.emissivo, true, &cfg.amostragem, imagens)
        })
        .flatten();
    let opacidade = (cfg.opacidade * fator_vida).clamp(0.0, 1.0);
    let emissive = Color::srgb_u8(cfg.cor_emissiva.0, cfg.cor_emissiva.1, cfg.cor_emissiva.2)
        .to_linear()
        * (cfg.brilho * fator_vida);
    // Ajusta suavemente o fator de profundidade levando em conta o fade de ângulo/borda.
    let depth_fade_factor = (cfg.fade_profundidade * (1.0 + cfg.fade_angulo * 0.5)).max(0.01);
    ForwardDecalMaterial {
        base: StandardMaterial {
            base_color: Color::srgb_u8(cfg.cor.0, cfg.cor.1, cfg.cor.2).with_alpha(opacidade),
            base_color_texture,
            normal_map_texture,
            emissive,
            emissive_texture,
            alpha_mode: AlphaMode::Blend,
            // Prioridade controla pequeno depth_bias para evitar z-fighting entre decals sobrepostos.
            depth_bias: cfg.prioridade as f32 * 0.001,
            perceptual_roughness: 0.75,
            metallic: 0.0,
            ..default()
        },
        extension: ForwardDecalMaterialExt { depth_fade_factor },
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sincronizar_decals(
    mut commands: Commands,
    projeto: Res<Projeto>,
    versao: Res<VersaoDosMateriais>,
    materiais_decal: Option<ResMut<Assets<ForwardDecalMaterial<StandardMaterial>>>>,
    imagens: Option<ResMut<Assets<Image>>>,
    texturas: Option<ResMut<Texturas>>,
    objetos: Query<(Entity, Option<&Visual>, Option<&Children>, Has<Visibility>), With<NaCena>>,
    mut desenhos: Query<(Entity, &mut DesenhoDeDecal)>,
) {
    // Sem `ForwardDecalMaterial` (ex.: modo `--servidor` ou testes headless), não insere `ForwardDecal`
    // pois seu hook `on_add` exige `ForwardDecalMesh` registrado pelo `PbrPlugin`.
    let (Some(mut materiais_decal), Some(mut imagens), Some(mut texturas)) =
        (materiais_decal, imagens, texturas)
    else {
        return;
    };

    for (entidade, visual, filhos, tem_vis) in &objetos {
        let cfg_ativa = visual.and_then(|v| v.decal.as_ref()).filter(|d| d.ativo);
        let filho_existente = filhos
            .into_iter()
            .flatten()
            .find_map(|&f| desenhos.contains(f).then_some(f));

        match (cfg_ativa, filho_existente) {
            (Some(cfg), None) => {
                let mat = montar_material_decal(cfg, 1.0, &projeto, &mut texturas, &mut imagens);
                let handle = materiais_decal.add(mat);
                if !tem_vis {
                    commands.entity(entidade).insert(Visibility::Inherited);
                }
                commands.entity(entidade).with_children(|p| {
                    p.spawn((
                        ForwardDecal,
                        MeshMaterial3d(handle.clone()),
                        Transform::IDENTITY,
                        Visibility::Inherited,
                        DesenhoDeDecal {
                            material: handle,
                            config_aplicada: cfg.clone(),
                            versao_aplicada: versao.0,
                        },
                    ));
                });
            }
            (Some(cfg), Some(filho)) => {
                if let Ok((_, mut d)) = desenhos.get_mut(filho)
                    && (d.config_aplicada != *cfg || d.versao_aplicada != versao.0)
                {
                    let mat =
                        montar_material_decal(cfg, 1.0, &projeto, &mut texturas, &mut imagens);
                    if let Some(mut m) = materiais_decal.get_mut(&d.material) {
                        *m = mat;
                    }
                    d.config_aplicada = cfg.clone();
                    d.versao_aplicada = versao.0;
                }
            }
            (None, Some(filho)) => {
                commands.entity(filho).despawn();
            }
            (None, None) => {}
        }
    }
}

/// Gerencia tempo de vida e fade-out suave de decals temporários durante o Play.
#[allow(clippy::type_complexity)]
fn atualizar_vida_decals(
    mut commands: Commands,
    jogo: Option<Res<Jogo>>,
    tempo: Option<Res<Time>>,
    materiais_decal: Option<ResMut<Assets<ForwardDecalMaterial<StandardMaterial>>>>,
    mut objetos: Query<(Entity, &Visual, Option<&mut VidaDecal>, Option<&Children>), With<NaCena>>,
    desenhos: Query<&DesenhoDeDecal>,
) {
    let (Some(jogo), Some(tempo)) = (jogo, tempo) else {
        return;
    };
    let mut materiais_decal = materiais_decal;
    if !jogo.rodando() {
        for (ent, _, vida, _) in &mut objetos {
            if vida.is_some() {
                commands.entity(ent).remove::<VidaDecal>();
            }
        }
        return;
    }
    let dt = if jogo.pausa_do_jogo {
        0.0
    } else {
        tempo.delta_secs() * jogo.escala_do_tempo
    };
    for (ent, visual, vida, filhos) in &mut objetos {
        let Some(cfg) = visual
            .decal
            .as_ref()
            .filter(|d| d.ativo && d.tempo_de_vida > 0.0)
        else {
            continue;
        };
        let Some(mut vida) = vida else {
            commands.entity(ent).insert(VidaDecal {
                restante: cfg.tempo_de_vida,
                total: cfg.tempo_de_vida,
            });
            continue;
        };
        vida.restante -= dt;
        if vida.restante <= 0.0 {
            commands.entity(ent).despawn();
            continue;
        }
        let fator = ConfigDecal::fator_fade_vida(vida.restante, vida.total);
        if fator < 0.999
            && let Some(mats) = materiais_decal.as_deref_mut()
            && let Some(filhos) = filhos
        {
            for &f in filhos {
                if let Ok(d) = desenhos.get(f)
                    && let Some(mut m) = mats.get_mut(&d.material)
                {
                    let op = (cfg.opacidade * fator).clamp(0.0, 1.0);
                    m.base.base_color =
                        Color::srgb_u8(cfg.cor.0, cfg.cor.1, cfg.cor.2).with_alpha(op);
                    m.base.emissive =
                        Color::srgb_u8(cfg.cor_emissiva.0, cfg.cor_emissiva.1, cfg.cor_emissiva.2)
                            .to_linear()
                            * (cfg.brilho * fator);
                }
            }
        }
    }
}

pub struct DecalPlugin;

impl Plugin for DecalPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (sincronizar_decals, atualizar_vida_decals).chain());
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn decal_valida_faixas_e_fade_de_vida() {
        let padrao = ConfigDecal::default();
        assert!(padrao.conferir().is_ok());
        assert!((ConfigDecal::fator_fade_vida(10.0, 10.0) - 1.0).abs() < 1e-4);
        assert!((ConfigDecal::fator_fade_vida(2.5, 10.0) - 1.0).abs() < 1e-4);
        assert!((ConfigDecal::fator_fade_vida(1.25, 10.0) - 0.5).abs() < 1e-4);
        assert!((ConfigDecal::fator_fade_vida(0.0, 10.0) - 0.0).abs() < 1e-4);

        let invalido = ConfigDecal {
            opacidade: 1.5,
            ..default()
        };
        assert!(invalido.conferir().is_err());
    }

    #[test]
    fn decal_serializa_e_le_ron_sem_perdas() {
        let cfg = ConfigDecal {
            textura: "imagens/rachadura.png".into(),
            cor: (220, 40, 40),
            opacidade: 0.85,
            prioridade: 5,
            tempo_de_vida: 12.0,
            ..default()
        };
        let texto = ron::to_string(&cfg).unwrap();
        let lido: ConfigDecal = ron::from_str(&texto).unwrap();
        assert_eq!(lido, cfg);
    }
}
