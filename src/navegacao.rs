//! Navegação: junta o cenário parado numa grade (`grade.rs`) e responde ao
//! `caminho()` dos scripts. Quem decide para onde ir, e anda, é o script.

mod agente;
mod grade;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock, RwLock},
};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

pub use agente::{Agente, Agentes, Destino, Nav, SaltoNav, area_de};
pub use grade::{Extras, Grade, Trecho};

use crate::{
    cena::{NaCena, Tipo, UsaScripts},
    config::ConfigDoProjeto,
    fisica::{Colisor, Fisica, Forma, Malhas, Modelo, TipoDeCorpo, Triangulos, juntar},
    jogo::{FimDoPasso, Jogo, PassoDoJogo},
    scripts::Scripts,
    trechos::Trechos,
};

/// O inimigo que a área navegável considera, no `projeto.ron`.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct ConfigDaNavegacao {
    /// Lado de cada quadrado da grade.
    pub celula: f32,
    pub raio: f32,
    pub altura: f32,
    pub degrau: f32,
    /// Em graus.
    pub inclinacao: f32,
}

impl Default for ConfigDaNavegacao {
    fn default() -> Self {
        Self {
            celula: 0.25,
            raio: 0.4,
            altura: 1.8,
            degrau: 0.3,
            inclinacao: 45.0,
        }
    }
}

/// A geometria de um momento. A grade só é calculada se alguém pedir, uma para
/// cada tamanho de agente.
pub struct Mapa {
    geometria: Triangulos,
    pub config: ConfigDaNavegacao,
    grade: OnceLock<Grade>,
    outras: Mutex<HashMap<(u32, u32), Arc<Grade>>>,
    /// Obstáculos, áreas e saltos como estão agora.
    extras: RwLock<Extras>,
}

impl Mapa {
    pub fn novo(geometria: Triangulos, config: ConfigDaNavegacao) -> Self {
        Self {
            geometria,
            config,
            grade: OnceLock::new(),
            outras: Mutex::default(),
            extras: RwLock::default(),
        }
    }

    /// A grade do tamanho das configurações do projeto.
    pub fn grade(&self) -> &Grade {
        self.grade
            .get_or_init(|| Grade::construir(&self.geometria, &self.config))
    }

    pub fn definir_extras(&self, extras: Extras) {
        if let Ok(mut atuais) = self.extras.write() {
            *atuais = extras;
        }
    }

    fn com_grade<T>(&self, raio: f32, altura: f32, usar: impl FnOnce(&Grade) -> T) -> T {
        if raio == self.config.raio && altura == self.config.altura {
            return usar(self.grade());
        }
        let grade = self.outras.lock().ok().map(|mut outras| {
            outras
                .entry((raio.to_bits(), altura.to_bits()))
                .or_insert_with(|| {
                    let config = ConfigDaNavegacao {
                        raio,
                        altura,
                        ..self.config
                    };
                    Arc::new(Grade::construir(&self.geometria, &config))
                })
                .clone()
        });
        match grade {
            Some(grade) => usar(&grade),
            None => usar(self.grade()),
        }
    }

    /// O caminho (dos pés) de um agente deste tamanho.
    pub fn rota(&self, de: Vec3, ate: Vec3, raio: f32, altura: f32) -> Option<Vec<Trecho>> {
        let acima = altura / 2.0 + self.config.degrau + 0.1;
        let extras = self.extras.read().ok()?;
        self.com_grade(raio, altura, |g| g.rota(de, ate, acima, &extras))
    }

    pub fn tem_chao(&self, pes: Vec3, raio: f32, altura: f32) -> bool {
        self.com_grade(raio, altura, |g| g.tem_chao(pes))
    }

    /// De um objeto a um ponto, nas alturas do meio do corpo.
    pub fn caminho(&self, de: Vec3, ate: Vec3) -> Option<Vec<Vec3>> {
        let meia = Vec3::Y * self.config.altura / 2.0;
        let rota = self.rota(de - meia, ate - meia, self.config.raio, self.config.altura)?;
        Some(rota.into_iter().map(|t| t.ponto + meia).collect())
    }
}

/// O mapa do Play, para os agentes.
#[derive(Resource, Default)]
pub struct MapaAtual(pub Option<Arc<Mapa>>);

pub type Objetos<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Transform,
        &'static Tipo,
        &'static Fisica,
        Has<UsaScripts>,
        Option<&'static Nav>,
    ),
    With<NaCena>,
>;

/// Entra na área o que não se move: colisores sólidos sem Rigidbody nem script,
/// ou de um Rigidbody estático.
pub fn e_cenario(fisica: &Fisica, tem_scripts: bool) -> bool {
    let parado = match fisica.corpo {
        Some(corpo) => corpo.tipo == TipoDeCorpo::Estatico,
        None => !tem_scripts,
    };
    fisica.personagem.is_none() && parado && fisica.colisores.iter().any(|c| !c.gatilho)
}

/// Os triângulos de todo o cenário, no mundo. `None` enquanto algum modelo
/// ainda carrega.
pub fn reunir(objetos: &Objetos, malhas: &Malhas) -> Option<Triangulos> {
    let mut tudo = Triangulos::default();
    for (entidade, transform, tipo, fisica, tem_scripts, nav) in objetos {
        // Agentes e obstáculos se movem: não fazem parte do chão.
        let se_move = nav.is_some_and(|n| n.agente.is_some() || n.obstaculo);
        if se_move || !e_cenario(fisica, tem_scripts) {
            continue;
        }
        for colisor in fisica.colisores.iter().filter(|c| !c.gatilho) {
            let mut parte = Triangulos::default();
            let de_malha = matches!(colisor.forma, Forma::Malha { .. } | Forma::Decomposta);
            let de_dados =
                de_malha && matches!(tipo, Tipo::Terreno { .. } | Tipo::Vegetacao { .. });
            if de_dados || de_malha && matches!(tipo, Tipo::Modelo { .. }) {
                if de_dados {
                    let Some(triangulos) = malhas.dos_dados(tipo) else {
                        continue;
                    };
                    parte = triangulos;
                } else {
                    match malhas.do_modelo(entidade) {
                        Modelo::Carregando => return None,
                        Modelo::Vazio => continue,
                        Modelo::Pronto(modelo) => parte = modelo,
                    }
                }
                for v in &mut parte.vertices {
                    *v *= transform.scale;
                }
                if transform.scale.element_product() < 0.0 {
                    inverter(&mut parte);
                }
            } else {
                da_forma(&mut parte, colisor, transform.scale, tipo);
            }
            let centro = Vec3::from(colisor.centro) * transform.scale;
            let base = tudo.vertices.len() as u32;
            tudo.vertices.extend(
                parte
                    .vertices
                    .iter()
                    .map(|&v| transform.translation + transform.rotation * (v + centro)),
            );
            tudo.indices
                .extend(parte.indices.iter().map(|t| t.map(|i| base + i)));
        }
    }
    Some(tudo)
}

/// Uma escala espelhada vira os triângulos do avesso.
fn inverter(parte: &mut Triangulos) {
    for t in &mut parte.indices {
        t.swap(1, 2);
    }
}

/// As mesmas medidas do colisor que a física cria.
fn da_forma(parte: &mut Triangulos, colisor: &Colisor, escala: Vec3, tipo: &Tipo) {
    let e = escala.abs();
    let h = e.x.max(e.z);
    let capsula = |raio: f32, altura: f32| {
        let meio = (altura - 2.0 * raio).max(0.0);
        Mesh::from(Capsule3d::new(raio, meio))
    };
    let (malha, escala): (Mesh, Vec3) = match colisor.forma {
        Forma::Caixa { tamanho: (x, y, z) } => (Cuboid::new(x, y, z).into(), e),
        Forma::Esfera { raio } => (Sphere::new(raio * e.max_element()).into(), Vec3::ONE),
        Forma::Capsula { raio, altura } => (capsula(raio * h, altura * e.y), Vec3::ONE),
        Forma::Cilindro { raio, altura } => {
            (Cylinder::new(raio * h, altura * e.y).into(), Vec3::ONE)
        }
        Forma::Malha { .. } | Forma::Decomposta => match *tipo {
            Tipo::Plano { tamanho, .. } => {
                let plano = Plane3d::default().mesh().size(tamanho, tamanho);
                (plano.into(), escala)
            }
            Tipo::Capsula {
                raio, comprimento, ..
            } => (Capsule3d::new(raio, comprimento).into(), escala),
            Tipo::Caixa {
                tamanho: (x, y, z), ..
            } => (Cuboid::new(x, y, z).into(), escala),
            Tipo::Esfera { raio, .. } => (Sphere::new(raio).into(), escala),
            _ => return,
        },
    };
    juntar(parte, &malha, bevy::math::Affine3A::from_scale(escala));
    if escala.element_product() < 0.0 {
        inverter(parte);
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct DadosPreparacao<'w, 's> {
    jogo: Res<'w, Jogo>,
    scripts: ResMut<'w, Scripts>,
    objetos: Objetos<'w, 's>,
    malhas: Malhas<'w, 's>,
    config: Option<Res<'w, ConfigDoProjeto>>,
    atual: ResMut<'w, MapaAtual>,
    trechos: Option<Res<'w, Trechos>>,
}

/// Entrega o cenário aos scripts no começo do Play e a cada troca de cena.
fn preparar(dados: DadosPreparacao, mut feito: Local<Option<(u32, u32)>>) {
    let DadosPreparacao {
        jogo,
        mut scripts,
        objetos,
        malhas,
        config,
        mut atual,
        trechos,
    } = dados;
    if !jogo.rodando() {
        *feito = None;
        return;
    }
    // No começo, sempre: entre um Play e outro a cena pode ter mudado.
    // Um trecho que entra ou sai muda o chão.
    let momento = (jogo.cenas_trocadas, trechos.map_or(0, |t| t.versao));
    if (!jogo.comecando() && *feito == Some(momento)) || objetos.is_empty() {
        return;
    }
    let Some(geometria) = reunir(&objetos, &malhas) else {
        return;
    };
    let config = config.map(|c| c.navegacao).unwrap_or_default();
    let mapa = Arc::new(Mapa::novo(geometria, config));
    atual.0 = Some(mapa.clone());
    scripts.definir_mapa(mapa);
    *feito = Some(momento);
}

/// Os agentes andam depois dos scripts e antes da física.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PassoDosAgentes;

pub struct NavegacaoPlugin;

impl Plugin for NavegacaoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapaAtual>()
            .init_resource::<Agentes>()
            .add_systems(
                FixedUpdate,
                (
                    preparar
                        .before(PassoDoJogo)
                        .after(crate::trechos::atualizar),
                    agente::mover
                        .in_set(PassoDosAgentes)
                        .after(PassoDoJogo)
                        .before(FimDoPasso),
                ),
            )
            .add_systems(Update, agente::limpar);
    }
}

#[cfg(test)]
mod testes;
