//! Mapa de blocos 2D (tilemap), guardado em `assets/mapas/`.
//! A geometria, o preenchimento e a mesclagem dos retângulos sólidos ficam aqui;
//! a pintura na vista fica em `editor/pincel.rs`.

use std::collections::{HashMap, VecDeque};

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::{NaCena, Tipo, VersaoDosMateriais},
    guardados::{Dados, Guardados},
    jogo::Jogo,
    projeto::Projeto,
    sprite::{profundidade, uvs_do_quadro},
    visual::Texturas,
};

/// Os mapas de blocos do projeto, lidos uma vez.
pub type Mapas = Guardados<MapaDeBlocos>;

/// Alterações temporárias feitas por scripts (`mudar_bloco`) durante o Play.
/// Descartadas no Parar, sem tocar no arquivo.
#[derive(Resource, Default)]
pub struct MapasNoPlay {
    pub alterados: HashMap<Entity, (MapaDeBlocos, u64)>,
    pub versao: u64,
}

impl MapasNoPlay {
    pub fn atualizar(&mut self, entidade: Entity, mapa: MapaDeBlocos) {
        self.versao += 1;
        self.alterados.insert(entidade, (mapa, self.versao));
    }

    pub fn limpar(&mut self) {
        self.alterados.clear();
        self.versao = 0;
    }
}

pub const LADO_MAXIMO: u32 = 512;

fn um() -> f32 {
    1.0
}

fn folha_padrao() -> (u32, u32) {
    (4, 4)
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapaDeBlocos {
    /// Quantidade de colunas (1 a 512).
    pub largura: u32,
    /// Quantidade de linhas (1 a 512).
    pub altura: u32,
    /// Lado de cada bloco em unidades do mundo.
    #[serde(default = "um")]
    pub tamanho: f32,
    /// Folha de imagens dos blocos (relativa a `assets/`); vazio usa a paleta de cores.
    #[serde(default)]
    pub imagem: String,
    /// Colunas e linhas da folha de blocos.
    #[serde(default = "folha_padrao")]
    pub folha: (u32, u32),
    /// Sem borrado (pixel art).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pixelado: bool,
    /// Paleta de cores para blocos sem textura (índice 0 = bloco 1, ...).
    #[serde(default)]
    pub cores: Vec<(u8, u8, u8)>,
    /// Blocos sólidos (valores >= 1). Vazio = todo bloco preenchido é sólido.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub solidos: Vec<u16>,
    /// Linha a linha, de baixo (y = 0) para cima, da esquerda (x = 0) para direita.
    /// 0 é vazio; 1..=N é o tipo do bloco (quadro = valor - 1).
    pub blocos: Vec<u16>,
}

impl MapaDeBlocos {
    pub fn novo(largura: u32, altura: u32) -> Self {
        let largura = largura.clamp(1, LADO_MAXIMO);
        let altura = altura.clamp(1, LADO_MAXIMO);
        Self {
            largura,
            altura,
            tamanho: 1.0,
            imagem: String::new(),
            folha: (4, 4),
            pixelado: true,
            cores: vec![
                (82, 168, 92),   // 1: grama
                (138, 94, 58),   // 2: terra
                (128, 134, 144), // 3: pedra
                (188, 92, 68),   // 4: tijolo
                (64, 142, 214),  // 5: água
                (232, 192, 68),  // 6: ouro
            ],
            solidos: Vec::new(),
            blocos: vec![0; (largura * altura) as usize],
        }
    }

    pub fn total_de_tipos(&self) -> u16 {
        let da_folha = if self.imagem.is_empty() {
            0
        } else {
            self.folha.0.max(1).saturating_mul(self.folha.1.max(1))
        };
        let das_cores = self.cores.len() as u32;
        da_folha.max(das_cores).clamp(1, u16::MAX as u32) as u16
    }

    pub fn indice(&self, x: u32, y: u32) -> usize {
        (y * self.largura + x) as usize
    }

    pub fn obter(&self, x: u32, y: u32) -> u16 {
        if x < self.largura && y < self.altura {
            self.blocos[self.indice(x, y)]
        } else {
            0
        }
    }

    pub fn definir(&mut self, x: u32, y: u32, valor: u16) -> bool {
        if x >= self.largura || y >= self.altura {
            return false;
        }
        let i = self.indice(x, y);
        if self.blocos[i] == valor {
            return false;
        }
        self.blocos[i] = valor;
        true
    }

    pub fn retangulo(&mut self, x: u32, y: u32, largura: u32, altura: u32, valor: u16) {
        let x1 = x.saturating_add(largura).min(self.largura);
        let y1 = y.saturating_add(altura).min(self.altura);
        for cy in y..y1 {
            for cx in x..x1 {
                self.definir(cx, cy, valor);
            }
        }
    }

    /// Preenche a região contígua com o mesmo valor inicial (balde de tinta).
    pub fn preencher(&mut self, x: u32, y: u32, valor: u16) -> usize {
        if x >= self.largura || y >= self.altura {
            return 0;
        }
        let alvo = self.obter(x, y);
        if alvo == valor {
            return 0;
        }
        let mut fila = VecDeque::new();
        fila.push_back((x, y));
        self.definir(x, y, valor);
        let mut mudados = 1;
        while let Some((cx, cy)) = fila.pop_front() {
            for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
                let (nx, ny) = (cx as i32 + dx, cy as i32 + dy);
                if nx < 0 || ny < 0 {
                    continue;
                }
                let (nx, ny) = (nx as u32, ny as u32);
                if nx < self.largura && ny < self.altura && self.obter(nx, ny) == alvo {
                    self.definir(nx, ny, valor);
                    mudados += 1;
                    fila.push_back((nx, ny));
                }
            }
        }
        mudados
    }

    /// Muda as dimensões preservando os blocos que cabem.
    pub fn redimensionar(&mut self, nova_largura: u32, nova_altura: u32) {
        let nl = nova_largura.clamp(1, LADO_MAXIMO);
        let na = nova_altura.clamp(1, LADO_MAXIMO);
        if nl == self.largura && na == self.altura {
            return;
        }
        let mut novos = vec![0; (nl * na) as usize];
        let mx = self.largura.min(nl);
        let my = self.altura.min(na);
        for y in 0..my {
            for x in 0..mx {
                novos[(y * nl + x) as usize] = self.obter(x, y);
            }
        }
        self.largura = nl;
        self.altura = na;
        self.blocos = novos;
    }

    pub fn tamanho_total(&self) -> Vec2 {
        Vec2::new(
            self.largura as f32 * self.tamanho,
            self.altura as f32 * self.tamanho,
        )
    }

    /// Célula `(x, y)` para um ponto local do objeto. `None` se fora do mapa.
    pub fn celula_em(&self, local: Vec2) -> Option<(u32, u32)> {
        let meia = self.tamanho_total() * 0.5;
        let fx = ((local.x + meia.x) / self.tamanho).floor() as i64;
        let fy = ((local.y + meia.y) / self.tamanho).floor() as i64;
        if (0..self.largura as i64).contains(&fx) && (0..self.altura as i64).contains(&fy) {
            Some((fx as u32, fy as u32))
        } else {
            None
        }
    }

    /// Centro local de uma célula `(x, y)`.
    pub fn centro_da_celula(&self, x: u32, y: u32) -> Vec2 {
        let meia = self.tamanho_total() * 0.5;
        Vec2::new(
            (x as f32 + 0.5) * self.tamanho - meia.x,
            (y as f32 + 0.5) * self.tamanho - meia.y,
        )
    }

    pub fn e_solido(&self, valor: u16) -> bool {
        if valor == 0 {
            return false;
        }
        self.solidos.is_empty() || self.solidos.contains(&valor)
    }

    pub fn cor_do_bloco(&self, valor: u16) -> (u8, u8, u8) {
        if !self.imagem.is_empty() {
            return (255, 255, 255);
        }
        let idx = valor.saturating_sub(1) as usize;
        if let Some(&c) = self.cores.get(idx) {
            return c;
        }
        // Cor determinística para blocos fora da paleta.
        let r = ((idx.wrapping_mul(67) + 90) % 200 + 40) as u8;
        let g = ((idx.wrapping_mul(131) + 70) % 200 + 40) as u8;
        let b = ((idx.wrapping_mul(197) + 110) % 200 + 40) as u8;
        (r, g, b)
    }

    /// Mescla blocos sólidos adjacentes em retângulos maiores `(centro_local, tamanho)`
    /// para colisores rápidos e sem costuras.
    pub fn retangulos_solidos(&self) -> Vec<(Vec2, Vec2)> {
        let (w, h) = (self.largura as usize, self.altura as usize);
        let mut usado = vec![false; w * h];
        let mut retangulos = Vec::new();
        let meia = self.tamanho_total() * 0.5;
        for y in 0..h {
            for x in 0..w {
                if usado[y * w + x] || !self.e_solido(self.blocos[y * w + x]) {
                    continue;
                }
                // Estende na horizontal o máximo possível.
                let mut rw = 1;
                while x + rw < w
                    && !usado[y * w + x + rw]
                    && self.e_solido(self.blocos[y * w + x + rw])
                {
                    rw += 1;
                }
                // Estende na vertical enquanto a linha inteira [x..x+rw] estiver livre e sólida.
                let mut rh = 1;
                'linhas: while y + rh < h {
                    for dx in 0..rw {
                        let i = (y + rh) * w + x + dx;
                        if usado[i] || !self.e_solido(self.blocos[i]) {
                            break 'linhas;
                        }
                    }
                    rh += 1;
                }
                for dy in 0..rh {
                    for dx in 0..rw {
                        usado[(y + dy) * w + x + dx] = true;
                    }
                }
                let tam = Vec2::new(rw as f32 * self.tamanho, rh as f32 * self.tamanho);
                let centro = Vec2::new(
                    (x as f32 + rw as f32 * 0.5) * self.tamanho - meia.x,
                    (y as f32 + rh as f32 * 0.5) * self.tamanho - meia.y,
                );
                retangulos.push((centro, tam));
            }
        }
        retangulos
    }

    /// Malha única no plano XY com todos os blocos preenchidos.
    pub fn malha(&self) -> Mesh {
        let mut posicoes: Vec<[f32; 3]> = Vec::new();
        let mut normais: Vec<[f32; 3]> = Vec::new();
        let mut uvs: Vec<[f32; 2]> = Vec::new();
        let mut cores: Vec<[f32; 4]> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let meia = self.tamanho_total() * 0.5;
        let t = self.tamanho;
        let com_imagem = !self.imagem.is_empty();
        for y in 0..self.altura {
            for x in 0..self.largura {
                let valor = self.obter(x, y);
                if valor == 0 {
                    continue;
                }
                let x0 = x as f32 * t - meia.x;
                let y0 = y as f32 * t - meia.y;
                let (x1, y1) = (x0 + t, y0 + t);
                let base = posicoes.len() as u32;
                posicoes.extend_from_slice(&[
                    [x0, y0, 0.0],
                    [x1, y0, 0.0],
                    [x1, y1, 0.0],
                    [x0, y1, 0.0],
                ]);
                normais.extend_from_slice(&[[0.0, 0.0, 1.0]; 4]);
                let uv = if com_imagem {
                    uvs_do_quadro(self.folha, (valor - 1) as u32, false, false)
                } else {
                    [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]
                };
                uvs.extend_from_slice(&uv);
                let (r, g, b) = self.cor_do_bloco(valor);
                let c = Color::srgb_u8(r, g, b).to_linear().to_f32_array();
                cores.extend_from_slice(&[c; 4]);
                indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
        let mut malha = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        malha.insert_attribute(Mesh::ATTRIBUTE_POSITION, posicoes);
        malha.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normais);
        malha.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
        malha.insert_attribute(Mesh::ATTRIBUTE_COLOR, cores);
        malha.insert_indices(Indices::U32(indices));
        malha
    }
}

impl Dados for MapaDeBlocos {
    fn conferir(&self) -> Result<(), String> {
        if !(1..=LADO_MAXIMO).contains(&self.largura) || !(1..=LADO_MAXIMO).contains(&self.altura) {
            return Err(format!("largura e altura vão de 1 a {LADO_MAXIMO}"));
        }
        if !(self.tamanho.is_finite() && self.tamanho > 0.0 && self.tamanho <= 100.0) {
            return Err("o tamanho do bloco precisa ser maior que zero e até 100".into());
        }
        if self.folha.0 == 0 || self.folha.1 == 0 {
            return Err("colunas e linhas da folha precisam ser pelo menos 1".into());
        }
        let total = (self.largura * self.altura) as usize;
        if self.blocos.len() != total {
            return Err(format!(
                "são {total} blocos ({}x{})",
                self.largura, self.altura
            ));
        }
        Ok(())
    }
}

#[derive(Component, Clone, PartialEq)]
struct DesenhoDoMapa {
    arquivo: String,
    versao_mapa: u64,
    versao_play: u64,
    versao_arq: u32,
    camada: i32,
    ordem: i32,
    imagem: String,
    pixelado: bool,
}

#[derive(Component)]
pub(crate) struct FilhoDoMapa {
    pub entity: Entity,
    pub material_base: Handle<StandardMaterial>,
    pub camada: i32,
    pub pixelado: bool,
}

fn reler(versao: Res<VersaoDosMateriais>, mapas: Res<Mapas>, projeto: Res<Projeto>) {
    if versao.is_changed() {
        mapas.reler_mudados(&projeto.raiz);
    }
}

fn limpar_play(jogo: Res<Jogo>, mut no_play: ResMut<MapasNoPlay>) {
    if !jogo.rodando() && !no_play.alterados.is_empty() {
        no_play.limpar();
    }
}

#[allow(clippy::too_many_arguments)]
fn sincronizar(
    mut commands: Commands,
    objetos: Query<(Entity, &NaCena, &Tipo, Option<&FilhoDoMapa>)>,
    mut desenhos: Query<(&mut DesenhoDoMapa, &mut Transform, &Mesh3d)>,
    mapas: Res<Mapas>,
    no_play: Res<MapasNoPlay>,
    jogo: Res<Jogo>,
    projeto: Res<Projeto>,
    versao: Res<VersaoDosMateriais>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materiais: ResMut<Assets<StandardMaterial>>,
    mut imagens: Option<ResMut<Assets<Image>>>,
    mut texturas: Option<ResMut<Texturas>>,
) {
    for (entidade, na_cena, tipo, filho) in &objetos {
        let Tipo::MapaDeBlocos {
            arquivo,
            camada,
            ordem,
        } = tipo
        else {
            if let Some(filho) = filho {
                commands.entity(filho.entity).despawn();
                commands.entity(entidade).remove::<FilhoDoMapa>();
            }
            continue;
        };

        let guardado;
        let (mapa_ref, versao_mapa, versao_play): (&MapaDeBlocos, u64, u64) = if jogo.rodando()
            && let Some((m, vp)) = no_play.alterados.get(&entidade)
        {
            (m, 0u64, *vp)
        } else {
            let Some((m, vm)) = mapas.obter(&projeto.raiz, arquivo) else {
                continue;
            };
            guardado = m;
            (&guardado, vm, 0u64)
        };

        let z = profundidade(*camada, *ordem, na_cena.0);
        // Caminho rápido sem alocar Strings quando nada mudou neste mapa.
        if let Some(filho) = filho
            && let Ok((atual, transform, _)) = desenhos.get(filho.entity)
            && atual.arquivo == *arquivo
            && atual.versao_mapa == versao_mapa
            && atual.versao_play == versao_play
            && atual.versao_arq == versao.0
            && atual.camada == *camada
            && atual.ordem == *ordem
            && atual.imagem == mapa_ref.imagem
            && atual.pixelado == mapa_ref.pixelado
            && (transform.translation.z - z).abs() < 1e-6
        {
            continue;
        }

        let estado = DesenhoDoMapa {
            arquivo: arquivo.clone(),
            versao_mapa,
            versao_play,
            versao_arq: versao.0,
            camada: *camada,
            ordem: *ordem,
            imagem: mapa_ref.imagem.clone(),
            pixelado: mapa_ref.pixelado,
        };

        if let Some(filho) = filho
            && let Ok((mut atual, mut transform, mesh_handle)) = desenhos.get_mut(filho.entity)
        {
            if *atual == estado && (transform.translation.z - z).abs() < 1e-6 {
                continue;
            }
            let mudou_mat = atual.imagem != estado.imagem
                || atual.pixelado != estado.pixelado
                || atual.versao_arq != estado.versao_arq;
            if let Some(mut m) = meshes.get_mut(&mesh_handle.0) {
                *m = mapa_ref.malha();
            }
            if mudou_mat && let Some(mut mat) = materiais.get_mut(&filho.material_base) {
                let tex = texturas.as_mut().and_then(|t| {
                    t.carregar_sprite(
                        &projeto.raiz,
                        &estado.imagem,
                        estado.pixelado,
                        imagens.as_mut()?,
                    )
                });
                *mat = material_do_mapa(tex);
            }
            if filho.camada != estado.camada || filho.pixelado != estado.pixelado {
                commands.entity(entidade).insert(FilhoDoMapa {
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
                &estado.imagem,
                estado.pixelado,
                imagens.as_mut()?,
            )
        });
        let malha = meshes.add(mapa_ref.malha());
        let camada_val = estado.camada;
        let pixelado_val = estado.pixelado;
        let material = materiais.add(material_do_mapa(tex));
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
            FilhoDoMapa {
                entity: filho_id,
                material_base: material,
                camada: camada_val,
                pixelado: pixelado_val,
            },
            Visibility::Inherited,
        ));
    }
}

fn material_do_mapa(textura: Option<Handle<Image>>) -> StandardMaterial {
    let alpha_mode = if textura.is_some() {
        AlphaMode::Blend
    } else {
        AlphaMode::Opaque
    };
    StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: textura,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        alpha_mode,
        ..default()
    }
}

pub struct MapaPlugin;

impl Plugin for MapaPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Mapas>()
            .init_resource::<MapasNoPlay>()
            .add_systems(PreUpdate, (reler, limpar_play))
            .add_systems(Update, sincronizar);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn pintar_preencher_e_redimensionar_funcionam() {
        let mut mapa = MapaDeBlocos::novo(6, 4);
        assert!(mapa.conferir().is_ok());
        mapa.retangulo(0, 0, 6, 1, 1);
        assert_eq!(mapa.obter(3, 0), 1);
        assert_eq!(mapa.obter(3, 1), 0);
        // Balde preenche toda a parte vazia de cima (6 * 3 = 18 células).
        assert_eq!(mapa.preencher(2, 2, 2), 18);
        assert_eq!(mapa.obter(0, 3), 2);
        assert_eq!(mapa.obter(0, 0), 1);

        mapa.redimensionar(4, 3);
        assert_eq!((mapa.largura, mapa.altura), (4, 3));
        assert_eq!(mapa.obter(0, 0), 1);
        assert_eq!(mapa.obter(3, 2), 2);
    }

    #[test]
    fn mescla_retangulos_solidos_sem_costuras() {
        let mut mapa = MapaDeBlocos::novo(8, 4);
        // Chão de 8x1 vira 1 retângulo único.
        mapa.retangulo(0, 0, 8, 1, 1);
        let rects = mapa.retangulos_solidos();
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].1, Vec2::new(8.0, 1.0));

        // Plataforma 2x2 separada vira um segundo retângulo.
        mapa.retangulo(2, 2, 2, 2, 2);
        assert_eq!(mapa.retangulos_solidos().len(), 2);

        // Marcando só o tipo 1 como sólido, a plataforma de tipo 2 deixa de colidir.
        mapa.solidos = vec![1];
        assert_eq!(mapa.retangulos_solidos().len(), 1);
    }

    #[test]
    fn celula_em_e_centro_sao_inversos() {
        let mapa = MapaDeBlocos::novo(10, 6);
        let centro = mapa.centro_da_celula(4, 2);
        assert_eq!(mapa.celula_em(centro), Some((4, 2)));
        assert_eq!(mapa.celula_em(Vec2::new(99.0, 0.0)), None);
    }
}
