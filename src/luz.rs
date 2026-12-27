//! Luz pré-calculada: a luz indireta dos objetos parados fica num atlas em
//! `assets/luz/`, um por cena, que o Bevy aplica como lightmap. A luz direta e
//! as sombras continuam em tempo real.

mod assar;
#[cfg(test)]
mod testes;

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread::JoinHandle,
    time::SystemTime,
};

use bevy::{
    asset::RenderAssetUsages,
    ecs::system::SystemParam,
    image::{ImageSampler, ImageSamplerDescriptor},
    light::GlobalAmbientLight,
    math::Affine3A,
    mesh::VertexAttributeValues,
    pbr::Lightmap,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use half::f16;
use serde::{Deserialize, Serialize};

pub use assar::Ajustes;
use assar::{Lampada, Superficie};

use crate::{
    animacao::Animacao,
    cena::{ArquivoDaCena, NaCena, Tipo, UsaMaterial, UsaScripts},
    console::Console,
    fisica::{Fisica, Malhas, Modelo, TipoDeCorpo},
    jogo::Jogo,
    navegacao::Nav,
    projeto::{Material, Projeto},
    terreno::{Relevo, Relevos},
    visual::{self, Visual},
};

/// Quantos pontos do atlas um lado de um objeto pode ter.
const MAIOR_LADO: f32 = 1024.0;

/// O que se escolhe antes de calcular; fica no arquivo do atlas.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(default)]
pub struct Qualidade {
    /// Pontos do atlas por metro.
    pub pontos_por_metro: f32,
    /// Raios por ponto.
    pub amostras: u32,
    pub rebotes: u32,
}

impl Default for Qualidade {
    fn default() -> Self {
        Self {
            pontos_por_metro: 4.0,
            amostras: 64,
            rebotes: 2,
        }
    }
}

impl Qualidade {
    pub fn conferir(&self) -> Result<(), String> {
        if !(0.25..=32.0).contains(&self.pontos_por_metro) {
            return Err("pontos_por_metro vai de 0.25 a 32".into());
        }
        if !(1..=1024).contains(&self.amostras) || self.rebotes > 6 {
            return Err("amostras vai de 1 a 1024 e rebotes de 0 a 6".into());
        }
        Ok(())
    }
}

/// Onde a luz de um objeto está no atlas.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
struct Entrada {
    nome: String,
    /// Posição, forma e relevo de quando foi calculada.
    chave: u64,
    canto: (u32, u32),
    lados: (u32, u32),
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct Indice {
    qualidade: Qualidade,
    lado: u32,
    objetos: Vec<Entrada>,
}

/// O atlas da cena na tela.
struct Carregada {
    cena: String,
    gravado: Option<SystemTime>,
    atlas: Option<(Handle<Image>, Indice)>,
}

struct Assando {
    cena: String,
    tarefa: JoinHandle<Result<(), String>>,
    feito: Arc<AtomicUsize>,
    total: Arc<AtomicUsize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PedidoDeLuz {
    Calcular,
    Apagar,
}

#[derive(Resource, Default)]
pub struct Luz {
    pub qualidade: Qualidade,
    pub pedido: Option<PedidoDeLuz>,
    /// Muda quando um atlas é gravado ou apagado.
    versao: u32,
    carregada: Option<Carregada>,
    assando: Option<Assando>,
    /// Objetos que mudaram desde o cálculo.
    pub velhos: usize,
}

impl Luz {
    /// De 0 a 1, enquanto calcula.
    pub fn andamento(&self) -> Option<f32> {
        let a = self.assando.as_ref()?;
        let total = a.total.load(Ordering::Relaxed);
        Some(a.feito.load(Ordering::Relaxed) as f32 / total.max(1) as f32)
    }

    /// Se a cena na tela tem um atlas.
    pub fn tem_atlas(&self) -> bool {
        self.carregada.as_ref().is_some_and(|c| c.atlas.is_some())
    }
}

/// Os arquivos do atlas de uma cena (`cenas/x.ron`): o índice e a imagem.
pub fn arquivos(raiz: &Path, cena: &str) -> (PathBuf, PathBuf) {
    let nome = cena.trim_end_matches(".ron").replace(['/', '\\'], "-");
    let pasta = raiz.join("luz");
    (
        pasta.join(format!("{nome}.ron")),
        pasta.join(format!("{nome}.hdr")),
    )
}

/// Acrescenta o segundo UV às formas, sem sobreposição.
pub fn com_uv2(malha: &mut Mesh, tipo: &Tipo) {
    let Some(VertexAttributeValues::Float32x2(uv)) = malha.attribute(Mesh::ATTRIBUTE_UV_0) else {
        return;
    };
    let mut uv = uv.clone();
    // As faces da caixa se sobrepõem no primeiro UV: cada uma ganha um quadro.
    if matches!(tipo, Tipo::Caixa { .. }) {
        for (i, ponto) in uv.iter_mut().enumerate() {
            let face = (i / 4) as u32;
            let quadro = [(face % 3) as f32, (face / 3) as f32];
            for eixo in 0..2 {
                let dentro = 0.04 + ponto[eixo].clamp(0.0, 1.0) * 0.92;
                ponto[eixo] = (quadro[eixo] + dentro) / [3.0, 2.0][eixo];
            }
        }
    }
    malha.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv);
}

/// Quantos pontos do atlas a forma pede.
fn lados(tipo: &Tipo, escala: Vec3, relevo: Option<&Relevo>, por_metro: f32) -> UVec2 {
    let e = escala.abs();
    let h = e.x.max(e.z);
    let pi = std::f32::consts::PI;
    let (largura, altura) = match *tipo {
        Tipo::Plano { tamanho, .. } => (tamanho * e.x, tamanho * e.z),
        Tipo::Caixa {
            tamanho: (x, y, z), ..
        } => {
            let maior = (x * e.x).max(y * e.y).max(z * e.z);
            (maior * 3.0, maior * 2.0)
        }
        Tipo::Esfera { raio, .. } => (2.0 * pi * raio * h, pi * raio * e.y),
        Tipo::Capsula {
            raio, comprimento, ..
        } => (2.0 * pi * raio * h, (comprimento + pi * raio) * e.y),
        Tipo::Terreno { .. } => {
            let lado = relevo.map_or(0.0, |r| r.tamanho);
            (lado * e.x, lado * e.z)
        }
        _ => return UVec2::ZERO,
    };
    let pontos = |m: f32| (m * por_metro).ceil().clamp(6.0, MAIOR_LADO) as u32;
    UVec2::new(pontos(largura), pontos(altura))
}

/// Muda quando o que foi calculado deixa de valer para o objeto.
fn chave(tipo: &Tipo, transform: &Transform, relevo: Option<&Relevo>) -> u64 {
    let mut h = DefaultHasher::new();
    let arredondar = |v: f32| (v * 1000.0).round() as i64;
    let q = transform.rotation;
    // `q` e `-q` são o mesmo giro.
    let sinal = if q.w < 0.0 { -1.0 } else { 1.0 };
    for v in transform.translation.to_array() {
        arredondar(v).hash(&mut h);
    }
    for v in transform.scale.to_array() {
        arredondar(v).hash(&mut h);
    }
    for v in q.to_array() {
        arredondar(v * sinal).hash(&mut h);
    }
    format!("{tipo:?}").hash(&mut h);
    if let Some(relevo) = relevo {
        for altura in &relevo.alturas {
            altura.to_bits().hash(&mut h);
        }
    }
    h.finish()
}

fn parado(fisica: Option<&Fisica>, scripts: bool, animacao: bool, nav: Option<&Nav>) -> bool {
    let corpo_parado = fisica.is_none_or(|f| {
        f.personagem.is_none() && f.corpo.is_none_or(|c| c.tipo == TipoDeCorpo::Estatico)
    });
    let agente = nav.is_some_and(|n| n.agente.is_some() || n.obstaculo);
    corpo_parado && !scripts && !animacao && !agente
}

/// A cor média de uma imagem, em luz linear.
fn media(raiz: &Path, arquivo: &str, guardadas: &mut HashMap<String, Vec3>) -> Vec3 {
    if arquivo.is_empty() {
        return Vec3::ONE;
    }
    *guardadas.entry(arquivo.to_string()).or_insert_with(|| {
        let Ok(imagem) = crate::arquivos::ler_imagem(&raiz.join(arquivo)) else {
            return Vec3::ONE;
        };
        let pequena = imagem.thumbnail(32, 32).to_rgb8();
        let soma: Vec3 = pequena
            .pixels()
            .map(|p| linear((p.0[0], p.0[1], p.0[2])))
            .sum();
        soma / pequena.pixels().len().max(1) as f32
    })
}

fn linear((r, g, b): (u8, u8, u8)) -> Vec3 {
    let c = Color::srgb_u8(r, g, b).to_linear();
    Vec3::new(c.red, c.green, c.blue)
}

type DadosDaLuz<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Name,
        &'static Transform,
        &'static Tipo,
        Option<&'static Fisica>,
        Option<&'static UsaMaterial>,
        Has<UsaScripts>,
        Has<Animacao>,
        Option<&'static Nav>,
        Option<&'static Visual>,
        Option<&'static Mesh3d>,
        Option<&'static Lightmap>,
    ),
    With<NaCena>,
>;

#[derive(SystemParam)]
struct Entradas<'w, 's> {
    objetos: DadosDaLuz<'w, 's>,
    projeto: Res<'w, Projeto>,
    relevos: Res<'w, Relevos>,
    malhas: Res<'w, Assets<Mesh>>,
    modelos: Malhas<'w, 's>,
}

/// A malha no mundo. `None` sem os atributos necessários.
fn superficie(malha: &Mesh, onde: Affine3A) -> Option<Superficie> {
    let posicoes = malha.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?;
    let normais = malha.attribute(Mesh::ATTRIBUTE_NORMAL)?.as_float3()?;
    let Some(VertexAttributeValues::Float32x2(uvs)) = malha.attribute(Mesh::ATTRIBUTE_UV_1) else {
        return None;
    };
    let giro = onde.matrix3.inverse().transpose();
    let indices: Vec<u32> = match malha.indices() {
        Some(i) => i.iter().map(|i| i as u32).collect(),
        None => (0..posicoes.len() as u32).collect(),
    };
    Some(Superficie {
        vertices: posicoes
            .iter()
            .map(|&p| onde.transform_point3(p.into()))
            .collect(),
        normais: normais
            .iter()
            .map(|&n| (giro * Vec3::from(n).to_vec3a()).normalize_or_zero().into())
            .collect(),
        uvs: uvs.iter().map(|&u| u.into()).collect(),
        indices: indices
            .chunks_exact(3)
            .map(|t| [t[0], t[1], t[2]])
            .collect(),
        cores: Vec::new(),
        emissao: Vec3::ZERO,
        lados: UVec2::ZERO,
    })
}

/// Junta as superfícies paradas, com o nome e a chave das que recebem luz.
fn reunir(entradas: &Entradas, por_metro: f32) -> (Vec<Superficie>, Vec<Option<(String, u64)>>) {
    let raiz = &entradas.projeto.raiz;
    let mut medias = HashMap::new();
    let (mut superficies, mut donos) = (Vec::new(), Vec::new());
    for (entidade, nome, transform, tipo, fisica, material, scripts, animacao, nav, _, malha, _) in
        &entradas.objetos
    {
        if !parado(fisica, scripts, animacao, nav) {
            continue;
        }
        // Um modelo não tem o segundo UV: só faz sombra e rebate luz.
        if matches!(tipo, Tipo::Modelo { .. }) {
            if let Modelo::Pronto(t) = entradas.modelos.do_modelo(entidade) {
                let onde = transform.compute_affine();
                superficies.push(Superficie {
                    cores: vec![Vec3::splat(0.4); t.indices.len()],
                    vertices: t
                        .vertices
                        .iter()
                        .map(|&v| onde.transform_point3(v))
                        .collect(),
                    normais: Vec::new(),
                    uvs: Vec::new(),
                    indices: t.indices,
                    emissao: Vec3::ZERO,
                    lados: UVec2::ZERO,
                });
                donos.push(None);
            }
            continue;
        }
        let relevo = match tipo {
            Tipo::Terreno { arquivo } => entradas.relevos.obter(raiz, arquivo).map(|r| r.0),
            _ => None,
        };
        if !(tipo.tem_malha() || relevo.is_some()) {
            continue;
        }
        let Some(mut s) = malha
            .and_then(|m| entradas.malhas.get(&m.0))
            .and_then(|m| superficie(m, transform.compute_affine()))
        else {
            continue;
        };
        s.lados = lados(tipo, transform.scale, relevo.as_deref(), por_metro);
        match &relevo {
            Some(relevo) => {
                let camadas: Vec<Vec3> = relevo
                    .camadas
                    .iter()
                    .map(|c| linear(c.cor) * media(raiz, &c.textura, &mut medias))
                    .collect();
                s.cores = s
                    .indices
                    .iter()
                    .map(|t| {
                        let i = t[0] as usize;
                        let p = relevo.pesos.get(i).copied().unwrap_or((255, 0, 0, 0));
                        [p.0, p.1, p.2, p.3]
                            .iter()
                            .enumerate()
                            .map(|(n, &p)| {
                                camadas.get(n).copied().unwrap_or(Vec3::ONE) * (p as f32 / 255.0)
                            })
                            .sum()
                    })
                    .collect();
            }
            None => {
                let dados = material.and_then(|m| Material::ler(&raiz.join(&m.0)).ok());
                let cor = match (&dados, tipo) {
                    (Some(m), _) => linear(m.cor) * media(raiz, &m.textura, &mut medias),
                    (
                        None,
                        Tipo::Plano { cor, .. }
                        | Tipo::Capsula { cor, .. }
                        | Tipo::Caixa { cor, .. }
                        | Tipo::Esfera { cor, .. },
                    ) => linear(*cor),
                    _ => Vec3::splat(0.5),
                };
                s.emissao = dados.map_or(Vec3::ZERO, |m| linear(m.cor_emissiva) * m.brilho);
                s.cores = vec![cor; s.indices.len()];
            }
        }
        donos.push(Some((
            nome.to_string(),
            chave(tipo, transform, relevo.as_deref()),
        )));
        superficies.push(s);
    }
    (superficies, donos)
}

fn lampadas(objetos: &DadosDaLuz) -> Vec<Lampada> {
    let candelas = |lumens: f32| Vec3::splat(lumens / (4.0 * std::f32::consts::PI));
    objetos
        .iter()
        .filter_map(|o| {
            let (transform, tipo) = (o.2, o.3);
            Some(match *tipo {
                Tipo::Sol { lux } => Lampada::Sol {
                    direcao: transform.forward().into(),
                    forca: Vec3::splat(lux),
                },
                Tipo::LuzPontual { lumens, alcance } => Lampada::Ponto {
                    posicao: transform.translation,
                    forca: candelas(lumens),
                    alcance,
                    cone: None,
                },
                Tipo::Holofote {
                    lumens,
                    alcance,
                    angulo,
                } => Lampada::Ponto {
                    posicao: transform.translation,
                    forca: candelas(lumens),
                    alcance,
                    cone: Some((
                        transform.forward().into(),
                        (angulo * 0.8).to_radians().cos(),
                        angulo.to_radians().cos(),
                    )),
                },
                _ => return None,
            })
        })
        .collect()
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn gravar_atlas(
    raiz: &Path,
    cena: &str,
    atlas: &assar::Atlas,
    donos: Vec<Option<(String, u64)>>,
    lados_de: &[UVec2],
    qualidade: Qualidade,
) -> Result<(), String> {
    let (indice, imagem) = arquivos(raiz, cena);
    let pontos: Vec<image::Rgb<f32>> = atlas
        .pontos
        .iter()
        .map(|p| image::Rgb(p.to_array()))
        .collect();
    let mut bytes = Vec::new();
    image::codecs::hdr::HdrEncoder::new(&mut bytes)
        .encode(&pontos, atlas.lado as usize, atlas.lado as usize)
        .map_err(|e| e.to_string())?;
    crate::mcp::arquivos::gravar(&imagem, &bytes)?;
    let objetos = donos
        .into_iter()
        .zip(&atlas.cantos)
        .zip(lados_de)
        .filter_map(|((dono, canto), lados)| {
            let (nome, chave) = dono?;
            (*lados != UVec2::ZERO).then(|| Entrada {
                nome,
                chave,
                canto: (canto.x, canto.y),
                lados: (lados.x, lados.y),
            })
        })
        .collect();
    let dados = Indice {
        qualidade,
        lado: atlas.lado,
        objetos,
    };
    let texto = ron::ser::to_string_pretty(&dados, default()).map_err(|e| e.to_string())?;
    crate::mcp::arquivos::gravar(&indice, texto.as_bytes())
}

/// A cena na tela, relativa a `assets/`.
fn cena_na_tela(jogo: &Jogo, arquivo: Option<&ArquivoDaCena>, projeto: &Projeto) -> Option<String> {
    jogo.cena_do_jogo
        .clone()
        .or_else(|| Some(projeto.relativo(&arquivo?.caminho)))
}

/// `CHRONOS_LUZ=1` calcula a luz ao abrir, para as capturas de tela.
fn pedir_do_ambiente(mut quadros: Local<u32>, mut luz: ResMut<Luz>) {
    *quadros += 1;
    if *quadros == 30 && std::env::var_os("CHRONOS_LUZ").is_some() {
        luz.pedido = Some(PedidoDeLuz::Calcular);
    }
}

fn atender(
    entradas: Entradas,
    jogo: Res<Jogo>,
    arquivo: Option<Res<ArquivoDaCena>>,
    mut luz: ResMut<Luz>,
    mut console: ResMut<Console>,
) {
    if luz.assando.as_ref().is_some_and(|a| a.tarefa.is_finished()) {
        let Some(assando) = luz.assando.take() else {
            return;
        };
        match assando.tarefa.join() {
            Ok(Ok(())) => console.escrever(format!("Luz calculada: {}", assando.cena)),
            Ok(Err(erro)) => console.escrever(format!("Erro ao calcular a luz: {erro}")),
            Err(_) => console.escrever("Erro ao calcular a luz."),
        }
        luz.versao += 1;
    }
    let Some(pedido) = luz.pedido.take() else {
        return;
    };
    let projeto = &entradas.projeto;
    let Some(cena) = cena_na_tela(&jogo, arquivo.as_deref(), projeto) else {
        return;
    };
    if pedido == PedidoDeLuz::Apagar {
        let (indice, imagem) = arquivos(&projeto.raiz, &cena);
        for arquivo in [indice, imagem] {
            if arquivo.exists() && projeto.excluir(&arquivo).is_ok() {
                crate::vigia::anotar(&arquivo);
            }
        }
        luz.versao += 1;
        return;
    }
    if luz.assando.is_some() || jogo.rodando() {
        console.escrever("A luz se calcula com o jogo parado, um cálculo por vez.");
        return;
    }
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    {
        let _ = (&entradas, projeto, cena);
        console.escrever("Cálculo de luz não existe nesta plataforma.");
        return;
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        let qualidade = luz.qualidade;
        let (superficies, donos) = reunir(&entradas, qualidade.pontos_por_metro);
        if superficies.iter().all(|s| s.lados == UVec2::ZERO) {
            console.escrever("Não há objeto parado para receber luz.");
            return;
        }
        let lampadas = lampadas(&entradas.objetos);
        let camera = entradas.objetos.iter().find(|o| *o.3 == Tipo::Camera);
        let ceu = match visual::luz_do_ceu(camera.and_then(|c| c.9), projeto) {
            Ok(ceu) => ceu,
            Err(erro) => {
                console.escrever(format!("Erro no céu: {erro}"));
                return;
            }
        };
        let (feito, total) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (raiz, nome) = (projeto.raiz.clone(), cena.clone());
        let (f, t) = (feito.clone(), total.clone());
        let tarefa = std::thread::spawn(move || {
            let ajustes = Ajustes {
                amostras: qualidade.amostras,
                rebotes: qualidade.rebotes,
            };
            let atlas = assar::calcular(&superficies, &lampadas, ceu.as_ref(), ajustes, &f, &t)
                .ok_or("não cabe num atlas de 4096: use menos pontos por metro")?;
            let lados: Vec<UVec2> = superficies.iter().map(|s| s.lados).collect();
            gravar_atlas(&raiz, &nome, &atlas, donos, &lados, qualidade)
        });
        console.escrever(format!("Calculando a luz de {cena}…"));
        luz.assando = Some(Assando {
            cena,
            tarefa,
            feito,
            total,
        });
    }
}

fn ler_atlas(
    raiz: &Path,
    cena: &str,
    imagens: &mut Assets<Image>,
) -> Option<(Handle<Image>, Indice)> {
    let (indice, imagem) = arquivos(raiz, cena);
    let texto = crate::arquivos::ler_texto(&indice).ok()?;
    let indice: Indice = match ron::from_str(&texto) {
        Ok(indice) => indice,
        Err(erro) => {
            warn!("{cena}: atlas de luz com erro: {erro}");
            return None;
        }
    };
    let pontos = crate::arquivos::ler_imagem(&imagem).ok()?.to_rgb32f();
    let mut dados = Vec::with_capacity(pontos.len() / 3 * 8);
    for p in pontos.pixels() {
        for v in [p.0[0], p.0[1], p.0[2], 1.0] {
            dados.extend_from_slice(&f16::from_f32(v.min(60_000.0)).to_le_bytes());
        }
    }
    let mut atlas = Image::new(
        Extent3d {
            width: pontos.width(),
            height: pontos.height(),
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        dados,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::default(),
    );
    atlas.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    Some((imagens.add(atlas), indice))
}

/// Põe o lightmap nos objetos que ainda estão como quando ele foi calculado.
fn aplicar(
    mut commands: Commands,
    entradas: Entradas,
    jogo: Res<Jogo>,
    arquivo: Option<Res<ArquivoDaCena>>,
    mut luz: ResMut<Luz>,
    mut imagens: ResMut<Assets<Image>>,
    mut visto: Local<(u32, u32)>,
) {
    let projeto = &entradas.projeto;
    let Some(cena) = cena_na_tela(&jogo, arquivo.as_deref(), projeto) else {
        return;
    };
    // De vez em quando olha o disco: outro programa pode ter mudado o atlas.
    visto.0 = visto.0.wrapping_add(1);
    let olhar = visto.0 % 30 == 0 || visto.1 != luz.versao;
    let outra = luz.carregada.as_ref().is_none_or(|c| c.cena != cena);
    if outra || olhar {
        visto.1 = luz.versao;
        let gravado = std::fs::metadata(arquivos(&projeto.raiz, &cena).0)
            .and_then(|m| m.modified())
            .ok();
        if outra || luz.carregada.as_ref().is_some_and(|c| c.gravado != gravado) {
            let atlas = ler_atlas(&projeto.raiz, &cena, &mut imagens);
            if let Some((_, indice)) = &atlas {
                luz.qualidade = indice.qualidade;
            }
            luz.carregada = Some(Carregada {
                cena,
                gravado,
                atlas,
            });
        }
    }
    let atlas = luz.carregada.as_ref().and_then(|c| c.atlas.as_ref());
    let por_nome: HashMap<&str, &Entrada> = atlas
        .iter()
        .flat_map(|(_, i)| &i.objetos)
        .map(|e| (e.nome.as_str(), e))
        .collect();
    let mut velhos = 0;
    for objeto in &entradas.objetos {
        let (entidade, nome, transform, tipo, atual) =
            (objeto.0, objeto.1, objeto.2, objeto.3, objeto.11);
        let querido = atlas
            .zip(por_nome.get(nome.as_str()))
            .and_then(|((imagem, i), e)| {
                let relevo = match tipo {
                    Tipo::Terreno { arquivo } => {
                        entradas.relevos.obter(&projeto.raiz, arquivo).map(|r| r.0)
                    }
                    _ => None,
                };
                if chave(tipo, transform, relevo.as_deref()) != e.chave {
                    velhos += 1;
                    return None;
                }
                let lado = i.lado as f32;
                let canto = Vec2::new(e.canto.0 as f32, e.canto.1 as f32) / lado;
                let tamanho = Vec2::new(e.lados.0 as f32, e.lados.1 as f32) / lado;
                Some((imagem.clone(), Rect::from_corners(canto, canto + tamanho)))
            });
        match querido {
            Some((image, uv_rect)) => {
                if !atual.is_some_and(|l| l.image == image && l.uv_rect == uv_rect) {
                    commands.entity(entidade).insert(Lightmap {
                        image,
                        uv_rect,
                        bicubic_sampling: false,
                    });
                    refazer_shaders(&mut commands, entidade, objeto.10);
                }
            }
            None => {
                if atual.is_some() {
                    commands.entity(entidade).remove::<Lightmap>();
                    refazer_shaders(&mut commands, entidade, objeto.10);
                }
            }
        }
    }
    if luz.velhos != velhos {
        luz.velhos = velhos;
    }
}

/// O Bevy só refaz o shader de um objeto quando a malha ou o material mudam:
/// sem isto, o de sombra fica com o de antes do lightmap e a GPU recusa.
fn refazer_shaders(commands: &mut Commands, entidade: Entity, malha: Option<&Mesh3d>) {
    if let Some(malha) = malha {
        commands.entity(entidade).insert(malha.clone());
    }
}

/// Onde há lightmap, o ambiente já está nele.
fn sem_ambiente_dobrado(mut ambiente: ResMut<GlobalAmbientLight>) {
    ambiente.affects_lightmapped_meshes = false;
}

pub struct LuzPlugin;

impl Plugin for LuzPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Luz>()
            .add_systems(
                Startup,
                sem_ambiente_dobrado.run_if(resource_exists::<GlobalAmbientLight>),
            )
            .add_systems(PreUpdate, (pedir_do_ambiente, atender, aplicar).chain());
    }
}
