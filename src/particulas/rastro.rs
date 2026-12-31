//! Rastros contínuos (trails) independentes para objetos e ossos animados.
//!
//! Suporta modo de dois pontos (ex.: guarda e ponta de uma espada em um esqueleto
//! animado ou dois objetos da cena) e modo de fita centrada por largura, com
//! curvas de largura e cor, textura/amostragem, material personalizado, emissão
//! HDR, bloom explícito, integração com animação/pausa/escala de tempo e
//! ativação em tempo real via Rhai (`obj.rastro_ativo`).

use std::collections::{HashMap, VecDeque};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::NaCena,
    fisica::Mundo,
    jogo::Jogo,
    projeto::Projeto,
    visual::{Amostragem, BloomExplicitoAtivo, Texturas, Visual},
};

/// Configuração persistente de um rastro contínuo (salva em `Visual::rastro`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Rastro {
    /// Se o rastro grava novos segmentos (`obj.rastro_ativo` altera no Play).
    pub ativo: bool,
    /// Nome do objeto ou osso inicial (vazio = posição do próprio objeto).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub inicio: String,
    /// Nome do objeto ou osso final (vazio = fita centrada usando `largura`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub fim: String,
    /// Tempo de vida de cada amostra da fita, em segundos.
    pub tempo_de_vida: f32,
    /// Largura base da fita (usada no modo 1 ponto; no modo 2 pontos, escala a fita).
    pub largura: f32,
    /// Curva de largura `(fração_vida 0..1, multiplicador)`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub curva_de_largura: Vec<(f32, f32)>,
    /// Cor inicial (ponta recente do rastro).
    pub cor: (u8, u8, u8, u8),
    /// Cor final (cauda antiga do rastro).
    pub cor_final: (u8, u8, u8, u8),
    /// Curva de cor `(fração_vida 0..1, rgba)`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub curva_de_cor: Vec<(f32, (u8, u8, u8, u8))>,
    /// Textura opcional esticada ao longo da fita.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub textura: Option<String>,
    /// Filtragem da textura do rastro.
    #[serde(skip_serializing_if = "Amostragem::e_padrao")]
    pub amostragem: Amostragem,
    /// Material `.ron` opcional do projeto (sobrescreve textura/cor/transparência).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// Intensidade emissiva HDR.
    pub emissao: f32,
    /// Se verdadeiro, usa mistura aditiva (`AlphaMode::Add`); falso usa `AlphaMode::Blend`.
    pub aditivo: bool,
    /// Participa do bloom seletivo explícito.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bloom_explicito: bool,
    /// Quantidade máxima de amostras simultâneas (2..=512).
    pub maximo_segmentos: u32,
    /// Distância mínima (em metros) para registrar nova amostra.
    pub distancia_minima: f32,
    /// Ignora a escala de tempo (câmera lenta).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tempo_real: bool,
}

impl Default for Rastro {
    fn default() -> Self {
        Self {
            ativo: true,
            inicio: String::new(),
            fim: String::new(),
            tempo_de_vida: 0.25,
            largura: 0.35,
            curva_de_largura: Vec::new(),
            cor: (220, 240, 255, 220),
            cor_final: (80, 140, 255, 0),
            curva_de_cor: Vec::new(),
            textura: None,
            amostragem: Amostragem::default(),
            material: None,
            emissao: 2.0,
            aditivo: true,
            bloom_explicito: true,
            maximo_segmentos: 64,
            distancia_minima: 0.04,
            tempo_real: false,
        }
    }
}

impl Rastro {
    pub fn conferir(&self) -> Result<(), String> {
        let ok = |nome: &str, v: f32, min: f32, max: f32| {
            if v.is_finite() && (min..=max).contains(&v) {
                Ok(())
            } else {
                Err(format!("rastro.{nome} precisa ficar entre {min} e {max}"))
            }
        };
        ok("tempo_de_vida", self.tempo_de_vida, 0.01, 30.0)?;
        ok("largura", self.largura, 0.001, 100.0)?;
        ok("emissao", self.emissao, 0.0, 100.0)?;
        ok("distancia_minima", self.distancia_minima, 0.0, 10.0)?;
        if !(2..=512).contains(&self.maximo_segmentos) {
            return Err("rastro.maximo_segmentos precisa ficar entre 2 e 512".into());
        }
        self.amostragem.conferir()?;
        Ok(())
    }

    pub fn fator_largura_em(&self, t: f32) -> f32 {
        super::na_curva(&self.curva_de_largura, t, |a, b, f| a + (b - a) * f)
            .unwrap_or(1.0 - t)
            .max(0.0)
    }

    pub fn cor_em(&self, t: f32) -> Vec4 {
        if !self.curva_de_cor.is_empty()
            && let Some(c) = super::cor_na_curva(&self.curva_de_cor, t)
        {
            return c;
        }
        super::cor_linear_rgba(self.cor).lerp(super::cor_linear_rgba(self.cor_final), t)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AmostraDeRastro {
    pub ponto_a: Vec3,
    pub ponto_b: Vec3,
    pub idade: f32,
}

#[derive(Default, Debug, Clone)]
pub struct EstadoDoRastro {
    pub amostras: VecDeque<AmostraDeRastro>,
}

impl EstadoDoRastro {
    /// Envelhece amostras existentes e opcionalmente registra uma nova amostra se moveu o suficiente.
    pub fn atualizar(&mut self, cfg: &Rastro, dt: f32, novo_par: Option<(Vec3, Vec3)>) {
        for a in &mut self.amostras {
            a.idade += dt;
        }
        let vida = cfg.tempo_de_vida.max(0.01);
        while self.amostras.back().is_some_and(|a| a.idade >= vida) {
            self.amostras.pop_back();
        }
        if let Some((a, b)) = novo_par {
            let min_dist = cfg.distancia_minima.max(0.0);
            let registrar = match self.amostras.front() {
                None => true,
                Some(ult) => {
                    ult.ponto_a.distance(a) >= min_dist || ult.ponto_b.distance(b) >= min_dist
                }
            };
            if registrar {
                self.amostras.push_front(AmostraDeRastro {
                    ponto_a: a,
                    ponto_b: b,
                    idade: 0.0,
                });
                let limite = cfg.maximo_segmentos.clamp(2, 512) as usize;
                while self.amostras.len() > limite {
                    self.amostras.pop_back();
                }
            } else if let Some(ult) = self.amostras.front_mut() {
                // Mantém a ponta grudada no movimento contínuo mesmo abaixo do limiar.
                ult.ponto_a = a;
                ult.ponto_b = b;
            }
        }
    }

    /// Constrói a malha de fita contínua a partir das amostras.
    pub fn construir_malha(&self, cfg: &Rastro, fator_emissao: f32) -> Option<Mesh> {
        if self.amostras.len() < 2 {
            return None;
        }
        let vida = cfg.tempo_de_vida.max(0.01);
        let n = self.amostras.len();
        let mut posicoes = Vec::with_capacity(n * 2);
        let mut uvs = Vec::with_capacity(n * 2);
        let mut cores = Vec::with_capacity(n * 2);
        let mut indices = Vec::with_capacity((n - 1) * 6);
        let brilho = Vec4::new(fator_emissao, fator_emissao, fator_emissao, 1.0);

        for (i, amostra) in self.amostras.iter().enumerate() {
            let t = (amostra.idade / vida).clamp(0.0, 1.0);
            let u = i as f32 / (n - 1) as f32;
            let meio = (amostra.ponto_a + amostra.ponto_b) * 0.5;
            let largura_f = cfg.fator_largura_em(t);
            let pa = meio + (amostra.ponto_a - meio) * largura_f;
            let pb = meio + (amostra.ponto_b - meio) * largura_f;
            let cor = (cfg.cor_em(t) * brilho).to_array();

            posicoes.push(pa.to_array());
            posicoes.push(pb.to_array());
            uvs.push([u, 0.0]);
            uvs.push([u, 1.0]);
            cores.push(cor);
            cores.push(cor);

            if i + 1 < n {
                let base = (i * 2) as u32;
                indices.extend_from_slice(&[
                    base,
                    base + 1,
                    base + 2,
                    base + 1,
                    base + 3,
                    base + 2,
                ]);
            }
        }
        let mut malha = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        malha.insert_attribute(Mesh::ATTRIBUTE_POSITION, posicoes);
        malha.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
        malha.insert_attribute(Mesh::ATTRIBUTE_COLOR, cores);
        malha.insert_indices(Indices::U32(indices));
        Some(malha)
    }
}

/// Estado em runtime de todos os rastros ativos.
#[derive(Resource, Default)]
pub struct RastrosAtivos(pub HashMap<Entity, EstadoDoRastro>);

#[derive(Component)]
pub(crate) struct MalhaDeRastro {
    dono: Entity,
    malha: Handle<Mesh>,
    textura_arq: Option<String>,
    amostragem: Amostragem,
    versao_mat: u32,
    textura_cache: Option<Handle<Image>>,
}

fn achar_descendente_por_nome(
    ent: Entity,
    alvo: &str,
    filhos: &Query<&Children>,
    nomes: &Query<(&Name, &GlobalTransform)>,
) -> Option<Vec3> {
    if let Ok((nome, gt)) = nomes.get(ent)
        && nome.as_str() == alvo
    {
        return Some(gt.translation());
    }
    if let Ok(ch) = filhos.get(ent) {
        for filho in ch.iter() {
            if let Some(p) = achar_descendente_por_nome(filho, alvo, filhos, nomes) {
                return Some(p);
            }
        }
    }
    None
}

fn resolver_ponto(
    dono: Entity,
    gt_dono: &GlobalTransform,
    alvo: &str,
    filhos: &Query<&Children>,
    nomes: &Query<(&Name, &GlobalTransform)>,
) -> Vec3 {
    if alvo.is_empty() {
        return gt_dono.translation();
    }
    if let Some(p) = achar_descendente_por_nome(dono, alvo, filhos, nomes) {
        return p;
    }
    for (nome, gt) in nomes.iter() {
        if nome.as_str() == alvo {
            return gt.translation();
        }
    }
    gt_dono.translation()
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct AssetsRastro<'w> {
    malhas: Option<ResMut<'w, Assets<Mesh>>>,
    materiais: Option<ResMut<'w, Assets<StandardMaterial>>>,
    imagens: Option<ResMut<'w, Assets<Image>>>,
    texturas: Option<ResMut<'w, Texturas>>,
    projeto: Option<Res<'w, Projeto>>,
    versao: Option<Res<'w, crate::cena::VersaoDosMateriais>>,
    bloom_exp: Option<Res<'w, BloomExplicitoAtivo>>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn atualizar_e_desenhar_rastros(
    mut commands: Commands,
    tempo: Res<Time>,
    jogo: Option<Res<Jogo>>,
    mundo: Option<Res<Mundo>>,
    mut rastros: ResMut<RastrosAtivos>,
    donos: Query<(Entity, &GlobalTransform, &Visual), With<NaCena>>,
    filhos: Query<&Children>,
    nomes: Query<(&Name, &GlobalTransform)>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut desenhos: Query<(
        Entity,
        &mut MalhaDeRastro,
        &mut Visibility,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    recursos: AssetsRastro,
) {
    let AssetsRastro {
        malhas,
        materiais,
        imagens,
        mut texturas,
        projeto,
        versao,
        bloom_exp,
    } = recursos;
    let rodando = jogo.as_deref().is_some_and(Jogo::rodando);
    let pausado = jogo.as_deref().is_some_and(|j| j.pausa_do_jogo);
    let escala = jogo.as_deref().map_or(1.0, |j| j.escala_do_tempo);
    let versao_mat = versao.as_deref().map_or(0, |v| v.0);

    // Fora do Play, limpa os rastros acumulados para não sobrarem na cena editada.
    if !rodando {
        if !rastros.0.is_empty() {
            rastros.0.clear();
        }
        for (ent, ..) in &desenhos {
            commands.entity(ent).despawn();
        }
        return;
    }

    let dt_real = tempo.delta_secs().min(0.1);
    let cam_up = cameras
        .iter()
        .find(|(c, _)| c.is_active)
        .map_or(Vec3::Y, |(_, gt)| *gt.up());

    // Remove estados de entidades que deixaram de existir ou perderam `Visual::rastro`.
    rastros
        .0
        .retain(|e, _| donos.get(*e).is_ok_and(|(_, _, v)| v.rastro.is_some()));

    for (ent, gt, visual) in &donos {
        let Some(cfg) = &visual.rastro else {
            continue;
        };
        let dt = if pausado {
            0.0
        } else if cfg.tempo_real {
            dt_real
        } else {
            dt_real * escala
        };
        let vars = mundo
            .as_deref()
            .and_then(|m| m.estados.get(&ent))
            .map(|e| &e.variaveis);
        let ativo = vars
            .and_then(|v| v.get("rastro_ativo"))
            .and_then(|d| d.as_bool().ok())
            .unwrap_or(cfg.ativo);
        let limpar = vars
            .and_then(|v| v.get("rastro_limpar"))
            .and_then(|d| d.as_bool().ok())
            .unwrap_or(false);
        let estado = rastros.0.entry(ent).or_default();
        if limpar {
            estado.amostras.clear();
        }
        if dt <= 0.0 {
            continue;
        }
        let novo_par = if ativo {
            let pa = resolver_ponto(ent, gt, &cfg.inicio, &filhos, &nomes);
            let pb = if cfg.fim.is_empty() {
                let meio = cfg.largura.max(0.001) * 0.5;
                let eixo = gt.up().as_vec3().try_normalize().unwrap_or(cam_up);
                let a = pa - eixo * meio;
                let b = pa + eixo * meio;
                return_par(a, b)
            } else {
                let pb = resolver_ponto(ent, gt, &cfg.fim, &filhos, &nomes);
                (pa, pb)
            };
            Some(pb)
        } else {
            None
        };
        estado.atualizar(cfg, dt, novo_par);
    }

    let (Some(mut malhas), Some(mut materiais), Some(mut imagens)) = (malhas, materiais, imagens)
    else {
        return;
    };

    let fator_emissao = |cfg: &Rastro| -> f32 {
        let base = cfg.emissao.max(0.0);
        if let Some(be) = bloom_exp.as_deref()
            && be.ativo
        {
            if cfg.bloom_explicito {
                base.max(be.limiar_explicito + 1.0)
            } else {
                base.min((be.limiar_explicito - 1.0).max(0.5))
            }
        } else {
            base
        }
    };

    let mut textura_de = |cfg: &Rastro| -> Option<Handle<Image>> {
        let arq = cfg.textura.as_deref()?;
        if let (Some(tx), Some(proj)) = (texturas.as_deref_mut(), projeto.as_deref()) {
            tx.carregar_particula(&proj.raiz, arq, &cfg.amostragem, &mut imagens)
        } else {
            None
        }
    };

    let mut existentes = Vec::new();
    for (ent_desenho, mut mr, mut vis, mat_h) in &mut desenhos {
        let Ok((_, _, visual)) = donos.get(mr.dono) else {
            commands.entity(ent_desenho).despawn();
            continue;
        };
        let Some(cfg) = &visual.rastro else {
            commands.entity(ent_desenho).despawn();
            continue;
        };
        existentes.push(mr.dono);
        let Some(estado) = rastros.0.get(&mr.dono) else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        let Some(nova_malha) = estado.construir_malha(cfg, fator_emissao(cfg)) else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        vis.set_if_neq(Visibility::Inherited);
        if let Some(mut m) = malhas.get_mut(&mr.malha) {
            *m = nova_malha;
        }
        let modo = if cfg.aditivo {
            AlphaMode::Add
        } else {
            AlphaMode::Blend
        };
        if mr.versao_mat != versao_mat
            || mr.textura_arq != cfg.textura
            || mr.amostragem != cfg.amostragem
        {
            mr.versao_mat = versao_mat;
            mr.textura_arq = cfg.textura.clone();
            mr.amostragem = cfg.amostragem.clone();
            mr.textura_cache = textura_de(cfg);
        }
        let tex = mr.textura_cache.clone();
        if materiais
            .get(&mat_h.0)
            .is_some_and(|m| m.alpha_mode != modo || m.base_color_texture != tex)
            && let Some(mut m) = materiais.get_mut(&mat_h.0)
        {
            m.alpha_mode = modo;
            m.base_color_texture = tex;
        }
    }

    for (ent, _, visual) in &donos {
        let Some(cfg) = &visual.rastro else {
            continue;
        };
        if existentes.contains(&ent) {
            continue;
        }
        let Some(estado) = rastros.0.get(&ent) else {
            continue;
        };
        let Some(nova_malha) = estado.construir_malha(cfg, fator_emissao(cfg)) else {
            continue;
        };
        let malha_h = malhas.add(nova_malha);
        let tex_h = textura_de(cfg);
        let mat_h = materiais.add(StandardMaterial {
            base_color_texture: tex_h.clone(),
            unlit: true,
            cull_mode: None,
            alpha_mode: if cfg.aditivo {
                AlphaMode::Add
            } else {
                AlphaMode::Blend
            },
            ..default()
        });
        commands.spawn((
            MalhaDeRastro {
                dono: ent,
                malha: malha_h.clone(),
                textura_arq: cfg.textura.clone(),
                amostragem: cfg.amostragem.clone(),
                versao_mat,
                textura_cache: tex_h,
            },
            Mesh3d(malha_h),
            MeshMaterial3d(mat_h),
            Transform::default(),
            Visibility::default(),
            NoFrustumCulling,
            NotShadowCaster,
        ));
    }
}

fn return_par(a: Vec3, b: Vec3) -> (Vec3, Vec3) {
    (a, b)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn rastro_gera_fita_continua_e_envelhece() {
        let cfg = Rastro {
            tempo_de_vida: 0.5,
            distancia_minima: 0.1,
            maximo_segmentos: 8,
            ..default()
        };
        assert!(cfg.conferir().is_ok());
        let mut estado = EstadoDoRastro::default();
        estado.atualizar(&cfg, 0.1, Some((Vec3::ZERO, Vec3::Y)));
        estado.atualizar(&cfg, 0.1, Some((Vec3::X, Vec3::new(1.0, 1.0, 0.0))));
        estado.atualizar(&cfg, 0.1, Some((Vec3::X * 2.0, Vec3::new(2.0, 1.0, 0.0))));
        assert_eq!(estado.amostras.len(), 3);
        let malha = estado.construir_malha(&cfg, 2.0).expect("malha do rastro");
        assert_eq!(malha.count_vertices(), 6);

        // Após expirar tempo_de_vida, amostras antigas somem.
        estado.atualizar(&cfg, 0.6, None);
        assert!(estado.amostras.is_empty());
        assert!(estado.construir_malha(&cfg, 2.0).is_none());
    }
}
