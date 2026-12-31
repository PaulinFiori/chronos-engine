//! Partículas: o componente dos objetos, a simulação (no passo de 60 Hz, ou em
//! tempo real na prévia do editor) e o desenho. São contadas na CPU, uma malha
//! por emissor. A colisão é contra os colisores que o `raio()` enxerga.

use std::{collections::HashMap, sync::Arc};

mod forma;
pub mod gpu;
pub mod rastro;

pub use forma::{FormaDeEmissao, Superficie};
pub use gpu::{
    ContagemParticulasGpu, MAXIMO_GPU, ModoSimulacaoParticulas, RajadasGpuPendentes,
    SuporteParticulasGpu,
};
pub use rastro::Rastro;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::NaCena,
    fisica::{Malhas, Modelo, Mundo, Triangulos},
    jogo::{FimDoPasso, Jogo, Passo, despachar},
    scripts::Scripts,
};

/// Teto de partículas de um emissor, para um número errado não travar o jogo.
const MAXIMO: u32 = 5000;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum FormaDaParticula {
    #[default]
    Ponto,
    /// Esticada para trás no sentido do movimento, para traçantes e faíscas.
    Traco { comprimento: f32 },
}

/// Bater no cenário e quicar. Só no Play e nas que ficam no mundo.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Colisao {
    /// Quanto da velocidade volta: 0 gruda, 1 não perde nada.
    pub quique: f32,
    /// Fração da vida que cada batida gasta: 1 some na primeira.
    pub desgaste: f32,
}

impl Default for Colisao {
    fn default() -> Self {
        Self {
            quique: 0.4,
            desgaste: 0.0,
        }
    }
}

/// Como o quadrado de cada partícula é orientado no espaço 3D.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OrientacaoDaParticula {
    /// Sempre de frente para a câmera (padrão).
    #[default]
    BillboardEsferico,
    /// Gira apenas em torno do eixo vertical Y (ideal para fogo, tochas e fumaça).
    BillboardCilindrico,
    /// Alinhada à direção de velocidade da partícula.
    PelaVelocidade,
    /// Mantém a orientação fixa do objeto emissor no mundo.
    FixoNoMundo,
}

impl OrientacaoDaParticula {
    pub const TODAS: [Self; 4] = [
        Self::BillboardEsferico,
        Self::BillboardCilindrico,
        Self::PelaVelocidade,
        Self::FixoNoMundo,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Self::BillboardEsferico => "Billboard esférico",
            Self::BillboardCilindrico => "Billboard cilíndrico (Y)",
            Self::PelaVelocidade => "Pela velocidade",
            Self::FixoNoMundo => "Fixo no mundo",
        }
    }

    fn e_padrao(&self) -> bool {
        *self == Self::BillboardEsferico
    }
}

/// Modo de mistura de cor das partículas.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModoMisturaParticula {
    #[default]
    Alfa,
    Aditivo,
    Multiplicativo,
}

impl ModoMisturaParticula {
    pub const TODOS: [Self; 3] = [Self::Alfa, Self::Aditivo, Self::Multiplicativo];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Alfa => "Alfa (transparência)",
            Self::Aditivo => "Aditivo (somar como luz)",
            Self::Multiplicativo => "Multiplicativo",
        }
    }
}

#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Particulas {
    /// Se a emissão contínua começa ligada (`obj.emitindo` muda no Play).
    pub emitindo: bool,
    pub por_segundo: f32,
    /// Quantas saem de uma vez no `rajada()`.
    pub rajada: u32,
    /// Solta uma rajada quando o objeto aparece no Play.
    pub ao_iniciar: bool,
    pub maximo: u32,
    /// Destrói o objeto quando a última partícula some e não há emissão.
    pub destruir_ao_acabar: bool,
    /// Segundos, sorteados entre os dois.
    pub vida: (f32, f32),
    /// Metros por segundo, sorteados entre os dois.
    pub velocidade: (f32, f32),
    /// Gira com o objeto.
    pub direcao: (f32, f32, f32),
    /// Em graus, em volta da direção. 180 é para todos os lados.
    pub abertura: f32,
    /// Raio da esfera em que nascem.
    pub raio: f32,
    /// De onde saem, relativo ao objeto.
    pub centro: (f32, f32, f32),
    /// 1 cai como um corpo, negativo sobe.
    pub gravidade: f32,
    pub arrasto: f32,
    /// Influência do vento global (G22): 0 ignora, 1 recebe a força completa do vento.
    #[serde(default, skip_serializing_if = "zero")]
    pub vento: f32,
    /// Onde as partículas são simuladas (`Cpu` padrão ou `Gpu` de alta densidade com fallback CPU, G25).
    #[serde(default, skip_serializing_if = "ModoSimulacaoParticulas::e_cpu")]
    pub modo: ModoSimulacaoParticulas,
    pub forma: FormaDaParticula,
    /// No começo e no fim da vida.
    pub tamanho: (f32, f32),
    pub cor: (u8, u8, u8, u8),
    pub cor_final: (u8, u8, u8, u8),
    /// Variação opcional sorteada junto com `cor` no nascimento.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cor_variacao: Option<(u8, u8, u8, u8)>,
    pub brilho: f32,
    /// A cor se soma ao que está atrás, como luz (retrocompatível; usado se `mistura` for `None`).
    pub aditivo: bool,
    /// Modo de mistura explícito (`Alfa`, `Aditivo` ou `Multiplicativo`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mistura: Option<ModoMisturaParticula>,
    /// Participa do bloom seletivo explícito (quando o modo explícito estiver ligado na câmera).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bloom_explicito: bool,
    /// Modo de orientação do quad da partícula.
    #[serde(skip_serializing_if = "OrientacaoDaParticula::e_padrao")]
    pub orientacao: OrientacaoDaParticula,
    /// Rotação inicial em graus, sorteada entre `(min, max)`.
    #[serde(skip_serializing_if = "par_zero")]
    pub rotacao_inicial: (f32, f32),
    /// Velocidade angular em graus/s, sorteada entre `(min, max)`.
    #[serde(skip_serializing_if = "par_zero")]
    pub velocidade_angular: (f32, f32),
    /// Alonga o quad proporcionalmente à rapidez da partícula.
    #[serde(skip_serializing_if = "zero")]
    pub alongamento_velocidade: f32,
    /// Suavização de interseção / depth bias nas bordas com o cenário (0 = desativado).
    #[serde(skip_serializing_if = "zero")]
    pub suavizar_intersecao: f32,
    /// Depois de sair, não acompanham o objeto.
    pub no_mundo: bool,
    /// Ignoram a câmera lenta.
    pub tempo_real: bool,
    /// Onde nascem.
    #[serde(skip_serializing_if = "FormaDeEmissao::e_esfera")]
    pub emissao: FormaDeEmissao,
    /// Imagem no lugar do ponto macio.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub textura: Option<String>,
    /// Filtragem, mipmaps e repetição da textura das partículas.
    #[serde(skip_serializing_if = "crate::visual::Amostragem::e_padrao")]
    pub amostragem: crate::visual::Amostragem,
    /// Material `.ron` personalizado opcional para o emissor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// Shader `.wgsl` personalizado opcional para o emissor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shader: Option<String>,
    /// (colunas, linhas) de quadros na imagem.
    #[serde(skip_serializing_if = "um_quadro")]
    pub folha: (u32, u32),
    /// 0 percorre a folha uma vez durante a vida.
    #[serde(skip_serializing_if = "zero")]
    pub quadros_por_segundo: f32,
    /// Sorteia um quadro inicial da spritesheet no nascimento.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub quadro_inicial_aleatorio: bool,
    /// (fração da vida, tamanho). Vazia, vale o começo e o fim de `tamanho`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub curva_de_tamanho: Vec<(f32, f32)>,
    /// (fração da vida, cor). Vazia, valem `cor` e `cor_final`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub curva_de_cor: Vec<(f32, (u8, u8, u8, u8))>,
    /// Segundos de rastro atrás de cada uma; 0 é sem.
    #[serde(skip_serializing_if = "zero")]
    pub rastro: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colisao: Option<Colisao>,
    /// Para o `rajada_de()` dos scripts.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub nome: String,
    /// Os outros emissores do objeto.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub outros: Vec<Particulas>,
}

fn um_quadro(folha: &(u32, u32)) -> bool {
    *folha == (1, 1)
}

fn zero(valor: &f32) -> bool {
    *valor == 0.0
}

fn par_zero(valor: &(f32, f32)) -> bool {
    *valor == (0.0, 0.0)
}

impl Default for Particulas {
    fn default() -> Self {
        Self {
            emitindo: true,
            por_segundo: 20.0,
            rajada: 20,
            ao_iniciar: false,
            maximo: 200,
            destruir_ao_acabar: false,
            vida: (0.4, 0.8),
            velocidade: (1.0, 2.0),
            direcao: (0.0, 1.0, 0.0),
            abertura: 25.0,
            raio: 0.0,
            centro: (0.0, 0.0, 0.0),
            gravidade: 0.0,
            arrasto: 0.0,
            vento: 0.0,
            modo: ModoSimulacaoParticulas::Cpu,
            forma: FormaDaParticula::Ponto,
            tamanho: (0.1, 0.02),
            cor: (255, 200, 80, 255),
            cor_final: (255, 80, 20, 0),
            cor_variacao: None,
            brilho: 1.5,
            aditivo: true,
            mistura: None,
            bloom_explicito: false,
            orientacao: OrientacaoDaParticula::BillboardEsferico,
            rotacao_inicial: (0.0, 0.0),
            velocidade_angular: (0.0, 0.0),
            alongamento_velocidade: 0.0,
            suavizar_intersecao: 0.0,
            no_mundo: true,
            tempo_real: false,
            emissao: FormaDeEmissao::Esfera,
            textura: None,
            amostragem: crate::visual::Amostragem::default(),
            material: None,
            shader: None,
            folha: (1, 1),
            quadros_por_segundo: 0.0,
            quadro_inicial_aleatorio: false,
            curva_de_tamanho: Vec::new(),
            curva_de_cor: Vec::new(),
            rastro: 0.0,
            colisao: None,
            nome: String::new(),
            outros: Vec::new(),
        }
    }
}

/// O valor de uma curva (ordenada ou não) num ponto de 0 a 1.
fn na_curva<T: Copy>(curva: &[(f32, T)], t: f32, misturar: impl Fn(T, T, f32) -> T) -> Option<T> {
    let antes = curva
        .iter()
        .filter(|p| p.0 <= t)
        .max_by(|a, b| a.0.total_cmp(&b.0));
    let depois = curva
        .iter()
        .filter(|p| p.0 > t)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    match (antes, depois) {
        (Some(a), Some(b)) => Some(misturar(a.1, b.1, (t - a.0) / (b.0 - a.0))),
        (Some(p), None) | (None, Some(p)) => Some(p.1),
        (None, None) => None,
    }
}

/// Converte `(r, g, b, a)` em sRGBA para `Vec4` linear.
#[inline]
pub(super) fn cor_linear_rgba((r, g, b, a): (u8, u8, u8, u8)) -> Vec4 {
    let cor = Color::srgba_u8(r, g, b, a).to_linear();
    Vec4::new(cor.red, cor.green, cor.blue, cor.alpha)
}

/// Avalia uma curva de cor `(t, rgba)` diretamente sem alocar `Vec` intermediário.
pub(super) fn cor_na_curva(curva: &[(f32, (u8, u8, u8, u8))], t: f32) -> Option<Vec4> {
    let antes = curva
        .iter()
        .filter(|p| p.0 <= t)
        .max_by(|a, b| a.0.total_cmp(&b.0));
    let depois = curva
        .iter()
        .filter(|p| p.0 > t)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    match (antes, depois) {
        (Some(a), Some(b)) => {
            Some(cor_linear_rgba(a.1).lerp(cor_linear_rgba(b.1), (t - a.0) / (b.0 - a.0)))
        }
        (Some(p), None) | (None, Some(p)) => Some(cor_linear_rgba(p.1)),
        (None, None) => None,
    }
}

impl Particulas {
    /// Este e os outros emissores do objeto.
    pub fn emissores(&self) -> impl Iterator<Item = &Particulas> {
        std::iter::once(self).chain(&self.outros)
    }

    pub fn tamanho_em(&self, t: f32) -> f32 {
        na_curva(&self.curva_de_tamanho, t, |a, b, f| a + (b - a) * f)
            .unwrap_or(self.tamanho.0 + (self.tamanho.1 - self.tamanho.0) * t)
            .max(0.0)
    }

    pub fn mistura_efetiva(&self) -> ModoMisturaParticula {
        self.mistura.unwrap_or(if self.aditivo {
            ModoMisturaParticula::Aditivo
        } else {
            ModoMisturaParticula::Alfa
        })
    }

    /// A cor, já em linear, aplicando eventual variação sorteada na cor inicial.
    pub fn cor_em_com_variacao(&self, t: f32, fator_cor: f32) -> Vec4 {
        let base_ini = match self.cor_variacao {
            Some(v) => {
                cor_linear_rgba(self.cor).lerp(cor_linear_rgba(v), fator_cor.clamp(0.0, 1.0))
            }
            None => cor_linear_rgba(self.cor),
        };
        if !self.curva_de_cor.is_empty() {
            let c = cor_na_curva(&self.curva_de_cor, t).unwrap_or(base_ini);
            if self.cor_variacao.is_some() {
                return c.lerp(base_ini, (1.0 - t) * 0.5);
            }
            return c;
        }
        base_ini.lerp(cor_linear_rgba(self.cor_final), t)
    }

    /// A cor, já em linear.
    #[allow(dead_code)]
    pub fn cor_em(&self, t: f32) -> Vec4 {
        self.cor_em_com_variacao(t, 0.0)
    }

    /// O canto de cima à esquerda e o tamanho do quadro da folha, em UV.
    pub fn quadro_em_com_offset(&self, idade: f32, t: f32, offset: u32) -> (Vec2, Vec2) {
        let (colunas, linhas) = (self.folha.0.clamp(1, 64), self.folha.1.clamp(1, 64));
        let total = colunas * linhas;
        let quadro = if self.quadros_por_segundo > 0.0 {
            ((idade * self.quadros_por_segundo) as u32 + offset) % total
        } else if self.quadro_inicial_aleatorio {
            (((t * total as f32) as u32) + offset) % total
        } else {
            ((t * total as f32) as u32).min(total - 1)
        };
        let passo = Vec2::new(1.0 / colunas as f32, 1.0 / linhas as f32);
        let canto = Vec2::new((quadro % colunas) as f32, (quadro / colunas) as f32);
        (canto * passo, passo)
    }

    /// O canto de cima à esquerda e o tamanho do quadro da folha, em UV.
    #[allow(dead_code)]
    pub fn quadro_em(&self, idade: f32, t: f32) -> (Vec2, Vec2) {
        self.quadro_em_com_offset(idade, t, 0)
    }

    /// Os pontos de partida oferecidos pelo editor.
    pub fn modelos() -> [(&'static str, Self); 3] {
        let faisca = Self {
            emitindo: false,
            por_segundo: 0.0,
            rajada: 28,
            ao_iniciar: true,
            destruir_ao_acabar: true,
            vida: (0.12, 0.3),
            velocidade: (3.0, 8.0),
            abertura: 180.0,
            gravidade: 0.8,
            arrasto: 4.0,
            forma: FormaDaParticula::Traco { comprimento: 0.18 },
            tamanho: (0.035, 0.0),
            cor: (90, 170, 255, 255),
            cor_final: (20, 60, 255, 0),
            brilho: 2.5,
            ..default()
        };
        let tracante = Self {
            emitindo: false,
            por_segundo: 0.0,
            rajada: 1,
            vida: (0.5, 0.5),
            velocidade: (45.0, 45.0),
            direcao: (0.0, 0.0, -1.0),
            abertura: 0.0,
            forma: FormaDaParticula::Traco { comprimento: 1.4 },
            tamanho: (0.07, 0.07),
            cor: (255, 215, 130, 255),
            cor_final: (255, 130, 40, 255),
            brilho: 3.0,
            ..default()
        };
        let brasa = Self {
            por_segundo: 35.0,
            rajada: 12,
            vida: (0.3, 0.7),
            velocidade: (0.1, 0.5),
            abertura: 60.0,
            raio: 0.04,
            gravidade: -0.08,
            tamanho: (0.05, 0.0),
            cor: (255, 160, 50, 255),
            cor_final: (180, 30, 0, 0),
            brilho: 2.5,
            ..default()
        };
        [("Faísca", faisca), ("Traçante", tracante), ("Brasa", brasa)]
    }
}

/// O que um script pediu a um emissor.
#[derive(Debug, Clone, Copy)]
pub struct Rajada {
    /// Sem ela, a do componente.
    pub quantas: Option<u32>,
    /// Voam até este ponto e somem ao chegar.
    pub ate: Option<Vec3>,
    /// Só o emissor com este nome; sem ele, todos.
    pub emissor: Option<u64>,
}

/// O nome de um emissor, reduzido a um número para o pedido ser leve.
pub fn chave_do_nome(nome: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    nome.hash(&mut hasher);
    hasher.finish()
}

#[derive(Debug, Clone)]
pub struct Particula {
    /// No mundo, ou relativa ao emissor se não é `no_mundo`.
    pub posicao: Vec3,
    pub velocidade: Vec3,
    pub idade: f32,
    pub vida: f32,
    /// Quanto já voou, para o traço não passar de onde saiu.
    pub andou: f32,
    /// Por onde passou, com a idade que tinha: o rastro.
    pub trilha: Vec<(Vec3, f32)>,
    /// Ângulo atual em radianos.
    pub rotacao: f32,
    /// Velocidade angular em radianos por segundo.
    pub vel_angular: f32,
    /// Fator sorteado (0..1) para `cor_variacao`.
    pub fator_cor: f32,
    /// Quadro inicial sorteado na spritesheet.
    pub quadro_inicial: u32,
}

#[derive(Default)]
pub struct Emissor {
    pub particulas: Vec<Particula>,
    pendentes: Vec<Rajada>,
    /// Fração de partícula que sobrou do passo anterior.
    resto: f32,
    iniciado: bool,
    emitiu: bool,
    sorte: u32,
    /// Os de `Particulas::outros`, na mesma ordem.
    pub outros: Vec<Emissor>,
    /// De onde nascem as de `FormaDeEmissao::Malha`.
    superficie: Option<Arc<Superficie>>,
}

/// Onde o caminho de uma partícula bate: (ponto, normal).
type Toque<'a> = &'a dyn Fn(Vec3, Vec3) -> Option<(Vec3, Vec3)>;

impl Emissor {
    /// O emissor de um índice de `Particulas::emissores`.
    pub fn emissor(&self, indice: usize) -> Option<&Emissor> {
        match indice.checked_sub(1) {
            None => Some(self),
            Some(i) => self.outros.get(i),
        }
    }

    fn emitiu_algo(&self) -> bool {
        self.emitiu || self.outros.iter().any(|o| o.emitiu)
    }

    fn vazio(&self) -> bool {
        self.particulas.is_empty() && self.outros.iter().all(|o| o.particulas.is_empty())
    }

    /// Um número de 0 a 1 (xorshift): o mesmo jogo dá as mesmas partículas.
    fn sortear(&mut self) -> f32 {
        let mut n = self.sorte.max(1);
        n ^= n << 13;
        n ^= n >> 17;
        n ^= n << 5;
        self.sorte = n;
        (n >> 8) as f32 / (1u32 << 24) as f32
    }

    fn entre(&mut self, (a, b): (f32, f32)) -> f32 {
        a + (b - a) * self.sortear()
    }

    /// Uma direção qualquer a até `abertura` graus de `eixo`.
    fn no_cone(&mut self, eixo: Vec3, abertura: f32) -> Vec3 {
        let minimo = abertura.clamp(0.0, 180.0).to_radians().cos();
        let z = self.entre((minimo, 1.0));
        let volta = self.sortear() * std::f32::consts::TAU;
        let lado = (1.0 - z * z).max(0.0).sqrt();
        Quat::from_rotation_arc(Vec3::Z, eixo)
            * Vec3::new(lado * volta.cos(), lado * volta.sin(), z)
    }

    fn envelhecer(
        &mut self,
        p: &Particulas,
        emissor: &Transform,
        gravidade: f32,
        vento_global: Vec3,
        dt: f32,
        toque: Toque,
    ) {
        let mut aceleracao = Vec3::NEG_Y * gravidade * p.gravidade;
        if p.vento > 0.0 {
            aceleracao += vento_global * p.vento.clamp(0.0, 5.0);
        }
        let queda = if p.no_mundo {
            aceleracao
        } else {
            emissor.rotation.inverse() * aceleracao
        };
        let freio = (-p.arrasto.max(0.0) * dt).exp();
        for particula in &mut self.particulas {
            particula.idade += dt;
            particula.rotacao += particula.vel_angular * dt;
            particula.velocidade = (particula.velocidade + queda * dt) * freio;
            if p.rastro > 0.0 {
                particula.trilha.push((particula.posicao, particula.idade));
                let limite = particula.idade - p.rastro.min(2.0);
                particula.trilha.retain(|q| q.1 >= limite);
            }
            let destino = particula.posicao + particula.velocidade * dt;
            let batida = p
                .colisao
                .filter(|_| p.no_mundo)
                .and_then(|c| toque(particula.posicao, destino).map(|t| (c, t)));
            match batida {
                Some((colisao, (ponto, normal))) => {
                    // Um pouco para fora, para não começar o próximo passo dentro.
                    particula.posicao = ponto + normal * 0.002;
                    let de_frente = particula.velocidade.dot(normal).min(0.0) * normal;
                    let de_lado = particula.velocidade - de_frente;
                    particula.velocidade = de_lado * 0.9 - de_frente * colisao.quique.max(0.0);
                    particula.idade += particula.vida * colisao.desgaste.max(0.0);
                }
                None => particula.posicao = destino,
            }
            particula.andou += particula.velocidade.length() * dt;
        }
        self.particulas.retain(|p| p.idade < p.vida);
    }

    fn soltar(&mut self, p: &Particulas, emissor: &Transform, quantas: u32, ate: Option<Vec3>) {
        let cabem = p.maximo.min(MAXIMO) as usize;
        let centro =
            emissor.translation + emissor.rotation * (Vec3::from(p.centro) * emissor.scale);
        let eixo = Vec3::from(p.direcao).try_normalize().unwrap_or(Vec3::Y);
        for _ in 0..quantas {
            if self.particulas.len() >= cabem {
                break;
            }
            let (desvio, para_onde) = self.nascer(p, emissor, eixo);
            let rapidez = self.entre(p.velocidade).max(0.0);
            let (direcao, vida) = match ate {
                Some(alvo) => {
                    let caminho = alvo - (centro + desvio);
                    let Some(direcao) = caminho.try_normalize() else {
                        continue;
                    };
                    (direcao, caminho.length() / rapidez.max(0.1))
                }
                None => (emissor.rotation * para_onde, self.entre(p.vida)),
            };
            let (mut posicao, mut velocidade) = (centro + desvio, direcao * rapidez);
            if ate.is_some() {
                velocidade = direcao * rapidez.max(0.1);
            }
            if !p.no_mundo {
                let volta = emissor.rotation.inverse();
                posicao = volta * (posicao - emissor.translation);
                velocidade = volta * velocidade;
            }
            let rotacao = self.entre(p.rotacao_inicial).to_radians();
            let vel_angular = self.entre(p.velocidade_angular).to_radians();
            let fator_cor = self.sortear();
            let total_quadros = (p.folha.0.clamp(1, 64) * p.folha.1.clamp(1, 64)).max(1);
            let quadro_inicial = if p.quadro_inicial_aleatorio && total_quadros > 1 {
                ((self.sortear() * total_quadros as f32) as u32).min(total_quadros - 1)
            } else {
                0
            };
            self.particulas.push(Particula {
                posicao,
                velocidade,
                idade: 0.0,
                vida: vida.max(0.001),
                andou: 0.0,
                trilha: Vec::new(),
                rotacao,
                vel_angular,
                fator_cor,
                quadro_inicial,
            });
            self.emitiu = true;
        }
    }

    /// Um passo: as que existem andam, e saem as novas.
    #[allow(clippy::too_many_arguments)]
    fn avancar(
        &mut self,
        p: &Particulas,
        emissor: &Transform,
        emitindo: bool,
        gravidade: f32,
        vento_global: Vec3,
        dt: f32,
        toque: Toque,
    ) {
        self.envelhecer(p, emissor, gravidade, vento_global, dt, toque);
        for rajada in std::mem::take(&mut self.pendentes) {
            let quantas = rajada.quantas.unwrap_or(p.rajada);
            self.soltar(p, emissor, quantas, rajada.ate);
        }
        if emitindo && p.por_segundo > 0.0 {
            self.resto += p.por_segundo * dt;
            let quantas = self.resto.floor();
            self.resto -= quantas;
            self.soltar(p, emissor, quantas as u32, None);
        } else {
            self.resto = 0.0;
        }
    }
}

/// Um passo de todos os emissores de um objeto.
#[allow(clippy::too_many_arguments)]
fn avancar_objeto(
    principal: &mut Emissor,
    p: &Particulas,
    emissor: &Transform,
    emitindo: Option<bool>,
    gravidade: f32,
    vento_global: Vec3,
    gpu_suportado: bool,
    mut para_gpu: Option<&mut Vec<(Option<u32>, Option<u64>)>>,
    dt: f32,
    toque: Toque,
) {
    principal.outros.truncate(p.outros.len());
    while principal.outros.len() < p.outros.len() {
        let sorte = principal
            .sorte
            .wrapping_add(7919 * (principal.outros.len() as u32 + 1));
        principal.outros.push(Emissor {
            sorte: sorte | 1,
            ..default()
        });
    }
    let usa_gpu = |d: &Particulas| d.modo == ModoSimulacaoParticulas::Gpu && gpu_suportado;
    // Cada rajada pedida vai para quem tem o nome, ou para todos.
    let pedidas = std::mem::take(&mut principal.pendentes);
    for rajada in pedidas {
        let serve = |d: &Particulas| rajada.emissor.is_none_or(|n| n == chave_do_nome(&d.nome));
        if serve(p) {
            if usa_gpu(p) {
                if let Some(lista) = para_gpu.as_deref_mut() {
                    lista.push((rajada.quantas, rajada.emissor));
                }
            } else {
                principal.pendentes.push(rajada);
            }
        }
        for (outro, definido) in principal.outros.iter_mut().zip(&p.outros) {
            if serve(definido) {
                if usa_gpu(definido) {
                    if let Some(lista) = para_gpu.as_deref_mut() {
                        lista.push((rajada.quantas, rajada.emissor));
                    }
                } else {
                    outro.pendentes.push(rajada);
                }
            }
        }
    }
    if usa_gpu(p) {
        principal.particulas.clear();
    } else {
        let ligado = emitindo.unwrap_or(p.emitindo);
        principal.avancar(p, emissor, ligado, gravidade, vento_global, dt, toque);
    }
    for (outro, definido) in principal.outros.iter_mut().zip(&p.outros) {
        if usa_gpu(definido) {
            outro.particulas.clear();
        } else {
            let ligado = emitindo.unwrap_or(definido.emitindo);
            outro.avancar(
                definido,
                emissor,
                ligado,
                gravidade,
                vento_global,
                dt,
                toque,
            );
        }
    }
}

/// As partículas vivas de cada objeto. Nada disto vai para a cena.
#[derive(Resource, Default)]
pub struct Emissores(pub HashMap<Entity, Emissor>);

impl Emissores {
    fn de(&mut self, objeto: Entity) -> &mut Emissor {
        self.0.entry(objeto).or_insert_with(|| Emissor {
            sorte: (objeto.to_bits() as u32).wrapping_mul(2_654_435_761) | 1,
            ..default()
        })
    }

    /// Vale no próximo passo das partículas.
    pub fn pedir(&mut self, objeto: Entity, rajada: Rajada) {
        self.de(objeto).pendentes.push(rajada);
    }
}

/// O objeto que o editor está mostrando fora do Play. No build fica vazio.
#[derive(Resource, Default)]
pub struct PreviaDeParticulas {
    pub objeto: Option<Entity>,
    /// "Repetir rajada".
    pub repetir: bool,
}

type ComParticulas<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static Particulas, &'static Transform),
    Or<(
        With<NaCena>,
        With<crate::visual::clima::PrecipitacaoDoClima>,
    )>,
>;

/// Os triângulos de quem solta partículas pela própria superfície.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Superficies<'w, 's> {
    modelos: Malhas<'w, 's>,
    proprias: Query<'w, 's, &'static Mesh3d, With<NaCena>>,
    malhas: Option<Res<'w, Assets<Mesh>>>,
}

impl Superficies<'_, '_> {
    /// Guarda no emissor a superfície do objeto, se algum deles a usa.
    fn preparar(&self, entidade: Entity, p: &Particulas, emissor: &mut Emissor) {
        let usa = |d: &Particulas| d.emissao == FormaDeEmissao::Malha;
        if !p.emissores().any(usa) || emissor.superficie.is_some() {
            return;
        }
        let triangulos = if let Ok(malha) = self.proprias.get(entidade) {
            let Some(malha) = self.malhas.as_ref().and_then(|m| m.get(&malha.0)) else {
                return;
            };
            let mut tudo = Triangulos::default();
            crate::fisica::juntar(&mut tudo, malha, bevy::math::Affine3A::IDENTITY);
            tudo
        } else {
            match self.modelos.do_modelo(entidade) {
                Modelo::Pronto(t) => t,
                _ => return,
            }
        };
        emissor.superficie = Some(Arc::new(Superficie::de(&triangulos)));
    }

    /// Cada emissor do objeto recebe a mesma.
    fn repartir(emissor: &mut Emissor) {
        let superficie = emissor.superficie.clone();
        for outro in &mut emissor.outros {
            outro.superficie.clone_from(&superficie);
        }
    }
}

/// Depois de `despachar`, para o que foi criado ou pedido no quadro já sair.
#[allow(clippy::too_many_arguments)]
pub(crate) fn avancar(
    passo: Res<Passo>,
    jogo: Res<Jogo>,
    mut emissores: ResMut<Emissores>,
    mut mundo: ResMut<Mundo>,
    scripts: Res<Scripts>,
    objetos: ComParticulas,
    superficies: Superficies,
    config: Option<Res<crate::config::ConfigDoProjeto>>,
    vento: Option<Res<crate::visual::clima::VentoAtivo>>,
    suporte_gpu: Option<Res<SuporteParticulasGpu>>,
    mut rajadas_gpu: Option<ResMut<RajadasGpuPendentes>>,
) {
    let Some(dt_real) = passo.0.filter(|_| !jogo.pausa_do_jogo) else {
        return;
    };
    let gravidade = config.map_or(9.81, |c| c.gravidade);
    let gpu_ok = suporte_gpu
        .as_deref()
        .is_some_and(SuporteParticulasGpu::suportado);
    let vento_vec = vento.as_deref().map_or(Vec3::ZERO, |v| {
        let u = v.uniform();
        Vec3::new(u.x * u.z, 0.0, u.y * u.z)
    });
    let toque = |de: Vec3, ate: Vec3| scripts.primeiro_toque(de, ate);
    emissores.0.retain(|e, _| objetos.contains(*e));
    for (entidade, p, transform) in &objetos {
        let emitindo = mundo
            .estados
            .get(&entidade)
            .and_then(|e| e.variaveis.get("emitindo"))
            .and_then(|v| v.as_bool().ok());
        let dt = if p.tempo_real {
            dt_real
        } else {
            dt_real * jogo.escala_do_tempo
        };
        let emissor = emissores.de(entidade);
        superficies.preparar(entidade, p, emissor);
        if !std::mem::replace(&mut emissor.iniciado, true) {
            // Cada emissor marcado solta a sua ao aparecer.
            for definido in p.emissores().filter(|d| d.ao_iniciar) {
                emissor.pendentes.push(Rajada {
                    quantas: None,
                    ate: None,
                    emissor: (!definido.nome.is_empty()).then(|| chave_do_nome(&definido.nome)),
                });
                if definido.nome.is_empty() {
                    break;
                }
            }
        }
        let mut fila_gpu = Vec::new();
        avancar_objeto(
            emissor,
            p,
            transform,
            emitindo,
            gravidade,
            vento_vec,
            gpu_ok,
            Some(&mut fila_gpu),
            dt,
            &toque,
        );
        if !fila_gpu.is_empty()
            && let Some(rg) = rajadas_gpu.as_deref_mut()
        {
            rg.0.entry(entidade).or_default().extend(fila_gpu);
        }
        Superficies::repartir(emissor);
        let continua = p
            .emissores()
            .any(|d| emitindo.unwrap_or(d.emitindo) && d.por_segundo > 0.0);
        let tem_gpu_ativo = gpu_ok
            && p.emissores()
                .any(|d| d.modo == ModoSimulacaoParticulas::Gpu);
        if p.destruir_ao_acabar
            && !tem_gpu_ativo
            && emissor.emitiu_algo()
            && emissor.vazio()
            && !continua
        {
            mundo.estados.entry(entidade).or_default().destruir = true;
        }
    }
}

/// Fora do Play, o objeto selecionado emite em tempo real.
#[allow(clippy::too_many_arguments)]
fn previa(
    tempo: Res<Time>,
    jogo: Res<Jogo>,
    mut previa: ResMut<PreviaDeParticulas>,
    mut emissores: ResMut<Emissores>,
    objetos: ComParticulas,
    superficies: Superficies,
    vento: Option<Res<crate::visual::clima::VentoAtivo>>,
    suporte_gpu: Option<Res<SuporteParticulasGpu>>,
    mut rajadas_gpu: Option<ResMut<RajadasGpuPendentes>>,
    mut antes: Local<(bool, Option<Entity>)>,
) {
    let rodando = jogo.rodando();
    let objeto = previa.objeto.filter(|_| !rodando);
    // Entrar ou sair do Play, e trocar de seleção, começam do zero.
    let mudou = *antes != (rodando, objeto);
    if mudou {
        emissores.0.clear();
        *antes = (rodando, objeto);
    }
    let repetir = std::mem::take(&mut previa.repetir);
    let Some((entidade, p, transform)) = objeto.and_then(|e| objetos.get(e).ok()) else {
        return;
    };
    let emissor = emissores.de(entidade);
    // A forma ou o tamanho podem ter mudado no Inspetor.
    emissor.superficie = None;
    superficies.preparar(entidade, p, emissor);
    Superficies::repartir(emissor);
    if repetir || mudou {
        emissor.pendentes.push(Rajada {
            quantas: None,
            ate: None,
            emissor: None,
        });
    }
    let dt = tempo.delta_secs().min(0.1);
    let gpu_ok = suporte_gpu
        .as_deref()
        .is_some_and(SuporteParticulasGpu::suportado);
    let vento_vec = vento.as_deref().map_or(Vec3::ZERO, |v| {
        let u = v.uniform();
        Vec3::new(u.x * u.z, 0.0, u.y * u.z)
    });
    // Mostra a emissão contínua mesmo que o jogo só a ligue depois.
    let mut fila_gpu = Vec::new();
    avancar_objeto(
        emissor,
        p,
        transform,
        Some(true),
        9.81,
        vento_vec,
        gpu_ok,
        Some(&mut fila_gpu),
        dt,
        &|_, _| None,
    );
    if !fila_gpu.is_empty()
        && let Some(rg) = rajadas_gpu.as_deref_mut()
    {
        rg.0.entry(entidade).or_default().extend(fila_gpu);
    }
}

/// Chave para cachear a textura resolvida do emissor sem fazer I/O em disco todo quadro.
#[derive(Clone, PartialEq)]
struct ChaveTexturaParticula {
    textura: Option<String>,
    material: Option<String>,
    amostragem: crate::visual::Amostragem,
    versao: u32,
}

/// A entidade que desenha as partículas de um objeto.
#[derive(Component)]
struct Desenho {
    dono: Entity,
    /// Qual dos emissores do objeto.
    indice: usize,
    malha: Handle<Mesh>,
    chave_textura: ChaveTexturaParticula,
    textura_cache: Handle<Image>,
}

/// Um ponto macio: o desenho de toda partícula.
pub(crate) fn ponto_macio() -> Image {
    const LADO: u32 = 32;
    let mut dados = Vec::new();
    for y in 0..LADO {
        for x in 0..LADO {
            let centro = |v: u32| (v as f32 + 0.5) / LADO as f32 * 2.0 - 1.0;
            let longe = Vec2::new(centro(x), centro(y)).length();
            let alfa = (1.0 - longe).clamp(0.0, 1.0);
            let alfa = (alfa * 2.0).min(1.0);
            dados.extend([255, 255, 255, (alfa * 255.0) as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: LADO,
            height: LADO,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        dados,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

#[derive(Default)]
struct Geometria {
    posicoes: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    cores: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Geometria {
    /// Quatro cantos, na ordem: atrás à esquerda, atrás à direita, frente à
    /// direita e frente à esquerda.
    fn quadrado(&mut self, cantos: [Vec3; 4], uv: (Vec2, Vec2), cores: [[f32; 4]; 4]) {
        let base = self.posicoes.len() as u32;
        self.posicoes.extend(cantos.map(|v| v.to_array()));
        let (canto, passo) = uv;
        self.uvs.extend(
            [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)]
                .map(|(x, y)| (canto + Vec2::new(x, y) * passo).to_array()),
        );
        self.cores.extend(cores);
        self.indices
            .extend([0, 1, 2, 0, 2, 3].map(|i| base + i as u32));
    }
}

/// Um quadrado virado para a câmera para cada partícula, e o rastro dela.
fn geometria(
    p: &Particulas,
    emissor: &Emissor,
    onde: &Transform,
    camera: &GlobalTransform,
    fator_brilho: f32,
) -> Geometria {
    let n = emissor.particulas.len();
    let mut g = Geometria {
        posicoes: Vec::with_capacity(n * 4),
        uvs: Vec::with_capacity(n * 4),
        cores: Vec::with_capacity(n * 4),
        indices: Vec::with_capacity(n * 6),
    };
    let brilho = Vec4::new(fator_brilho, fator_brilho, fator_brilho, 1.0);
    let olho = camera.translation();
    let (direita, cima) = (*camera.right(), *camera.up());
    let no_mundo = |v: Vec3| {
        if p.no_mundo {
            v
        } else {
            onde.translation + onde.rotation * v
        }
    };
    for particula in &emissor.particulas {
        let t = (particula.idade / particula.vida).clamp(0.0, 1.0);
        let meio = p.tamanho_em(t) / 2.0;
        let cor = p.cor_em_com_variacao(t, particula.fator_cor) * brilho;
        let posicao = no_mundo(particula.posicao);
        let mut velocidade = particula.velocidade;
        if !p.no_mundo {
            velocidade = onde.rotation * velocidade;
        }
        let uv = p.quadro_em_com_offset(particula.idade, t, particula.quadro_inicial);
        // O rastro é uma fita que afina e some para trás.
        let pontos = particula.trilha.len();
        if pontos > 0 {
            let caminho: Vec<Vec3> = particula
                .trilha
                .iter()
                .map(|q| no_mundo(q.0))
                .chain([posicao])
                .collect();
            let borda = |i: usize| {
                let ao_longo = caminho[(i + 1).min(pontos)] - caminho[i.saturating_sub(1)];
                let lado = ao_longo.cross(olho - caminho[i]).normalize_or_zero();
                let fracao = i as f32 / pontos as f32;
                let cor = (cor * Vec4::new(1.0, 1.0, 1.0, fracao)).to_array();
                (lado * meio * fracao, cor)
            };
            for i in 0..pontos {
                let ((a, cor_a), (b, cor_b)) = (borda(i), borda(i + 1));
                g.quadrado(
                    [
                        caminho[i] - a,
                        caminho[i] + a,
                        caminho[i + 1] + b,
                        caminho[i + 1] - b,
                    ],
                    // O meio da imagem, esticado ao longo da fita.
                    (
                        uv.0 + uv.1 * Vec2::new(0.0, 0.5),
                        uv.1 * Vec2::new(1.0, 0.0),
                    ),
                    [cor_a, cor_a, cor_b, cor_b],
                );
            }
        }
        let esticar = if p.alongamento_velocidade > 0.0 {
            (velocidade.length() * p.alongamento_velocidade).min(particula.andou.max(meio * 2.0))
        } else {
            0.0
        };
        let (mut ao_longo, mut ao_lado, comprimento) = match p.forma {
            FormaDaParticula::Traco { comprimento } => {
                let ao_longo = velocidade.normalize_or_zero();
                let ao_lado = ao_longo.cross(olho - posicao).normalize_or_zero();
                (
                    ao_longo,
                    ao_lado,
                    (comprimento + esticar).min(particula.andou),
                )
            }
            FormaDaParticula::Ponto => match p.orientacao {
                OrientacaoDaParticula::BillboardEsferico => (cima, direita, esticar),
                OrientacaoDaParticula::BillboardCilindrico => {
                    let para_cam = Vec3::new(olho.x - posicao.x, 0.0, olho.z - posicao.z)
                        .try_normalize()
                        .unwrap_or(Vec3::Z);
                    let lado = Vec3::Y.cross(para_cam).normalize_or_zero();
                    (Vec3::Y, lado, esticar)
                }
                OrientacaoDaParticula::PelaVelocidade => {
                    let dir = velocidade.try_normalize().unwrap_or(cima);
                    let lado = dir.cross(olho - posicao).try_normalize().unwrap_or(direita);
                    (dir, lado, esticar)
                }
                OrientacaoDaParticula::FixoNoMundo => {
                    (onde.rotation * Vec3::Y, onde.rotation * Vec3::X, esticar)
                }
            },
        };
        if particula.rotacao.abs() > 1e-4
            && matches!(p.forma, FormaDaParticula::Ponto)
            && !matches!(p.orientacao, OrientacaoDaParticula::PelaVelocidade)
        {
            let (s, c) = particula.rotacao.sin_cos();
            let novo_longo = ao_longo * c + ao_lado * s;
            let novo_lado = ao_lado * c - ao_longo * s;
            ao_longo = novo_longo;
            ao_lado = novo_lado;
        }
        let frente = posicao + ao_longo * meio;
        let atras = posicao - ao_longo * (meio + comprimento.max(0.0));
        g.quadrado(
            [
                atras - ao_lado * meio,
                atras + ao_lado * meio,
                frente + ao_lado * meio,
                frente - ao_lado * meio,
            ],
            uv,
            [cor.to_array(); 4],
        );
    }
    g
}

fn preencher(malha: &mut Mesh, g: Geometria) {
    malha.insert_attribute(Mesh::ATTRIBUTE_POSITION, g.posicoes);
    malha.insert_attribute(Mesh::ATTRIBUTE_UV_0, g.uvs);
    malha.insert_attribute(Mesh::ATTRIBUTE_COLOR, g.cores);
    malha.insert_indices(Indices::U32(g.indices));
}

#[derive(bevy::ecs::system::SystemParam)]
struct AssetsParticulas<'w> {
    malhas: ResMut<'w, Assets<Mesh>>,
    materiais: ResMut<'w, Assets<StandardMaterial>>,
    imagens: ResMut<'w, Assets<Image>>,
    texturas: Option<ResMut<'w, crate::visual::Texturas>>,
    projeto: Option<Res<'w, crate::projeto::Projeto>>,
    versao: Option<Res<'w, crate::cena::VersaoDosMateriais>>,
    bloom_exp: Option<Res<'w, crate::visual::BloomExplicitoAtivo>>,
    servidor: Res<'w, AssetServer>,
}

#[allow(clippy::too_many_arguments)]
fn desenhar(
    mut commands: Commands,
    emissores: Res<Emissores>,
    objetos: ComParticulas,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut desenhos: Query<(
        Entity,
        &mut Desenho,
        &mut Visibility,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    recursos: AssetsParticulas,
    mut ponto: Local<Option<Handle<Image>>>,
) {
    let AssetsParticulas {
        mut malhas,
        mut materiais,
        mut imagens,
        mut texturas,
        projeto,
        versao,
        bloom_exp,
        servidor,
    } = recursos;
    let Some((_, camera)) = cameras.iter().find(|(c, _)| c.is_active) else {
        return;
    };
    let versao_mat = versao.as_deref().map_or(0, |v| v.0);
    let brilho_efetivo = |p: &Particulas| -> f32 {
        let base = p.brilho.max(0.0);
        if let Some(be) = bloom_exp.as_deref()
            && be.ativo
        {
            if p.bloom_explicito {
                base.max(be.limiar_explicito + 1.0)
            } else {
                base.min((be.limiar_explicito - 1.0).max(0.5))
            }
        } else {
            base
        }
    };
    let ponto = ponto
        .get_or_insert_with(|| imagens.add(ponto_macio()))
        .clone();
    let chave_de = |p: &Particulas| ChaveTexturaParticula {
        textura: p.textura.clone(),
        material: p.material.clone(),
        amostragem: p.amostragem.clone(),
        versao: versao_mat,
    };
    let mut textura = |p: &Particulas| {
        if let Some(arquivo) = &p.textura {
            if let (Some(texturas), Some(projeto)) = (texturas.as_deref_mut(), projeto.as_deref())
                && let Some(h) =
                    texturas.carregar_particula(&projeto.raiz, arquivo, &p.amostragem, &mut imagens)
            {
                return h;
            }
            return servidor.load(arquivo.clone());
        }
        if let (Some(mat_arq), Some(projeto)) = (p.material.as_deref(), projeto.as_deref())
            && let Ok(mat) = crate::projeto::Material::ler_resolvido(&projeto.raiz, mat_arq)
            && !mat.textura.is_empty()
            && let Some(texturas) = texturas.as_deref_mut()
            && let Some(h) = texturas.carregar_particula(
                &projeto.raiz,
                &mat.textura,
                &mat.amostragem_de("cor"),
                &mut imagens,
            )
        {
            return h;
        }
        ponto.clone()
    };
    let mut feitos = Vec::new();
    for (entidade, mut desenho, mut visivel, material) in &mut desenhos {
        let Ok((_, p, transform)) = objetos.get(desenho.dono) else {
            commands.entity(entidade).despawn();
            continue;
        };
        let Some(definido) = p.emissores().nth(desenho.indice) else {
            commands.entity(entidade).despawn();
            continue;
        };
        feitos.push((desenho.dono, desenho.indice));
        let emissor = emissores
            .0
            .get(&desenho.dono)
            .and_then(|e| e.emissor(desenho.indice))
            .filter(|e| !e.particulas.is_empty());
        let Some(emissor) = emissor else {
            visivel.set_if_neq(Visibility::Hidden);
            continue;
        };
        visivel.set_if_neq(Visibility::Inherited);
        if desenho.chave_textura.versao != versao_mat
            || desenho.chave_textura.textura != definido.textura
            || desenho.chave_textura.material != definido.material
            || desenho.chave_textura.amostragem != definido.amostragem
        {
            desenho.chave_textura = chave_de(definido);
            desenho.textura_cache = textura(definido);
        }
        let (modo, imagem, bias) = (
            modo_de(definido),
            Some(desenho.textura_cache.clone()),
            definido.suavizar_intersecao.clamp(0.0, 10.0),
        );
        if materiais.get(&material.0).is_some_and(|m| {
            m.alpha_mode != modo
                || m.base_color_texture != imagem
                || (m.depth_bias - bias).abs() > 1e-4
        }) && let Some(mut material) = materiais.get_mut(&material.0)
        {
            material.alpha_mode = modo;
            material.base_color_texture = imagem;
            material.depth_bias = bias;
        }
        if let Some(mut malha) = malhas.get_mut(&desenho.malha) {
            preencher(
                &mut malha,
                geometria(
                    definido,
                    emissor,
                    transform,
                    camera,
                    brilho_efetivo(definido),
                ),
            );
        }
    }
    // O desenho nasce com a primeira partícula, já com a malha preenchida.
    for (entidade, p, transform) in &objetos {
        let Some(principal) = emissores.0.get(&entidade) else {
            continue;
        };
        for (indice, definido) in p.emissores().enumerate() {
            let Some(emissor) = principal.emissor(indice) else {
                continue;
            };
            if feitos.contains(&(entidade, indice)) || emissor.particulas.is_empty() {
                continue;
            }
            let mut malha = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            );
            preencher(
                &mut malha,
                geometria(
                    definido,
                    emissor,
                    transform,
                    camera,
                    brilho_efetivo(definido),
                ),
            );
            let malha = malhas.add(malha);
            let tex_h = textura(definido);
            let material = materiais.add(StandardMaterial {
                base_color_texture: Some(tex_h.clone()),
                unlit: true,
                cull_mode: None,
                alpha_mode: modo_de(definido),
                depth_bias: definido.suavizar_intersecao.clamp(0.0, 10.0),
                ..default()
            });
            commands.spawn((
                Desenho {
                    dono: entidade,
                    indice,
                    malha: malha.clone(),
                    chave_textura: chave_de(definido),
                    textura_cache: tex_h,
                },
                Mesh3d(malha),
                MeshMaterial3d(material),
                Transform::default(),
                Visibility::default(),
                NoFrustumCulling,
                NotShadowCaster,
            ));
        }
    }
}

pub(crate) fn modo_de(p: &Particulas) -> AlphaMode {
    match p.mistura_efetiva() {
        ModoMisturaParticula::Alfa => AlphaMode::Blend,
        ModoMisturaParticula::Aditivo => AlphaMode::Add,
        ModoMisturaParticula::Multiplicativo => AlphaMode::Multiply,
    }
}

// O controle de Bloom foi unificado em `src/visual.rs` (compatível com `brilho_ao_redor`).

pub struct ParticulasPlugin;

impl Plugin for ParticulasPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Emissores>()
            .init_resource::<PreviaDeParticulas>()
            .init_resource::<rastro::RastrosAtivos>()
            .add_plugins(gpu::ParticulasGpuPlugin)
            .add_systems(FixedUpdate, avancar.in_set(FimDoPasso).after(despachar))
            .add_systems(Update, previa)
            .add_systems(
                PostUpdate,
                (desenhar, rastro::atualizar_e_desenhar_rastros).after(TransformSystems::Propagate),
            );
    }
}

#[cfg(test)]
mod testes;
