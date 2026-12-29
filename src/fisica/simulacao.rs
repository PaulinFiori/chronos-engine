//! A física durante o Play. No primeiro quadro, cada objeto com física ganha um
//! corpo do Avian separado dele; ao parar, os corpos são descartados. Assim a
//! cena editada nunca guarda estado da simulação.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use avian3d::{prelude::*, schedule::PhysicsSchedulePlugin};
use bevy::{ecs::schedule::ScheduleLabel, ecs::system::SystemParam, prelude::*};
use chronos_rede::protocolo::Proprio;
use rhai::Dynamic;

use super::{
    Colisor, Corpo, Fisica, Forma, Malhas, Modelo, Personagem, TipoDeCorpo, TipoDeJunta,
    Triangulos, personagem,
};
use crate::{
    animacao::{NoLugar, NoOsso},
    cena::{NaCena, Tipo, UsaScripts},
    config::ConfigDoProjeto,
    console::Console,
    jogo::{FimDoPasso, Jogo, PassoDoJogo, chamar_nos_scripts},
    mapa::{Mapas, MapasNoPlay},
    navegacao::Nav,
    parentesco::Pai,
    parentesco::seguir_pais,
    projeto::Projeto,
    scripts::{Alvo, DoObjeto, Dono, Pedido, Scripts},
};

/// O Avian só avança quando a engine manda: assim pausa, "Quadro" e câmera lenta valem.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct PassoDaFisica;

/// Liga um objeto da cena ao corpo que o representa na física.
struct Ligacao {
    objeto: Entity,
    nome: String,
    corpo: Entity,
    tipo: TipoDeCorpo,
    colisores: Vec<(Entity, Colisor, Collider)>,
    personagem: Option<Personagem>,
    travar_posicao: (bool, bool, bool),
    /// Com o que o corpo foi montado; mudou no Inspetor, monta de novo.
    origem: (Fisica, Vec3, Tipo),
    /// Como a física deixou o objeto. Se ele mudou depois, foi um script.
    ultima: Transform,
    /// Quem não se acerta: a caixa de osso e o dono têm o mesmo.
    grupo: u32,
    de_osso: bool,
    /// O que o script ou o evento pediu; sem pedido vale o do colisor.
    ligado: Option<bool>,
    /// Física presa ao plano XY (projetos 2D, Sprites e Mapas de blocos).
    no_plano: bool,
    /// Versão do MapaDeBlocos em `MapasNoPlay` usada ao montar este corpo.
    versao_mapa: u64,
}

/// Extrai apenas o giro em volta de Z (para objetos no plano 2D).
fn rotacao_z(rotacao: Quat) -> Quat {
    let (_, _, z) = rotacao.to_euler(EulerRot::XYZ);
    Quat::from_rotation_z(z)
}

#[derive(SystemParam)]
struct DadosDeMapas<'w> {
    mapas: Option<Res<'w, Mapas>>,
    no_play: Option<Res<'w, MapasNoPlay>>,
    projeto: Option<Res<'w, Projeto>>,
}

impl DadosDeMapas<'_> {
    fn versao(&self, entidade: Entity) -> u64 {
        self.no_play
            .as_ref()
            .and_then(|p| p.alterados.get(&entidade))
            .map_or(0, |(_, v)| *v)
    }

    fn retangulos(&self, entidade: Entity, arquivo: &str) -> Option<Vec<(Vec2, Vec2)>> {
        if let Some((mapa, _)) = self
            .no_play
            .as_ref()
            .and_then(|p| p.alterados.get(&entidade))
        {
            return Some(mapa.retangulos_solidos());
        }
        let mapas = self.mapas.as_ref()?;
        let projeto = self.projeto.as_ref()?;
        let (mapa, _) = mapas.obter(&projeto.raiz, arquivo)?;
        Some(mapa.retangulos_solidos())
    }
}

/// O que a física sabe de cada objeto e os pedidos dos scripts.
#[derive(Resource, Default)]
pub struct Mundo {
    ligacoes: Vec<Ligacao>,
    /// Âncoras e juntas, descartadas junto com os corpos. A junta guarda os
    /// dois corpos que une.
    extras: Vec<(Entity, Option<[Entity; 2]>)>,
    ativo: bool,
    pub estados: HashMap<Entity, DoObjeto>,
    /// Pares (objeto, outro, é gatilho) que se tocavam no quadro anterior.
    toques: BTreeSet<(Entity, Entity, bool)>,
    /// Rede: objetos que só seguem o que o anfitrião manda.
    pub remotos: HashSet<Entity>,
    /// Rede: os que esta máquina move na hora e o anfitrião corrige.
    pub previstos: HashSet<Entity>,
    /// Número da entrada deste passo.
    pub seq: u32,
    /// Onde o anfitrião diz que um previsto estava depois da entrada `u32`.
    pub correcoes: Vec<(Entity, Proprio, u32)>,
    previsoes: HashMap<Entity, VecDeque<PassoPrevisto>>,
}

/// O que um passo de um objeto previsto pediu e onde ele parou.
#[derive(Debug, Clone, Copy)]
struct PassoPrevisto {
    seq: u32,
    andar: Vec3,
    /// O `vy` definido pelo script neste passo (um pulo).
    vy: Option<f32>,
    impulso_y: f32,
    dt: f32,
    posicao: Vec3,
}

/// Passos guardados para refazer: 2 segundos.
const PASSOS_GUARDADOS: usize = 120;
/// Diferença que não vale a correção, em metros.
const TOLERANCIA: f32 = 0.03;

impl Mundo {
    /// Descarta corpos, juntas e o estado de todos os objetos (troca de cena).
    pub fn recomecar(&mut self, commands: &mut Commands) {
        for ligacao in &self.ligacoes {
            commands.entity(ligacao.corpo).despawn();
        }
        for (entidade, _) in &self.extras {
            commands.entity(*entidade).despawn();
        }
        *self = Self::default();
    }
}

pub struct FisicaPlugin;

impl Plugin for FisicaPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<PhysicsSchedulePlugin>() {
            app.add_plugins(PhysicsPlugins::new(PassoDaFisica));
        }
        app.init_resource::<Mundo>()
            .add_systems(
                FixedUpdate,
                (
                    montar.before(PassoDoJogo).after(crate::rede::PassoDaRede),
                    (
                        ligar_colisores,
                        mover,
                        avancar_fisica,
                        devolver,
                        avisar_toques,
                        seguir_pais,
                    )
                        .chain()
                        .after(PassoDoJogo)
                        .after(crate::navegacao::PassoDosAgentes)
                        .before(FimDoPasso),
                ),
            )
            .add_systems(Update, (desmontar, super::gerar::atender));
    }
}

/// `obj.colisor_ligado = false` tira os colisores do objeto da física.
fn ligar_colisores(mut commands: Commands, mut mundo: ResMut<Mundo>) {
    let mundo = &mut *mundo;
    for ligacao in &mut mundo.ligacoes {
        let pedido = mundo
            .estados
            .get(&ligacao.objeto)
            .and_then(|e| e.variaveis.get("colisor_ligado"))
            .and_then(|v| v.as_bool().ok());
        if pedido == ligacao.ligado {
            continue;
        }
        ligacao.ligado = pedido;
        for (colisor, definicao, _) in &ligacao.colisores {
            if pedido.unwrap_or(!definicao.desligado) {
                commands.entity(*colisor).remove::<ColliderDisabled>();
            } else {
                commands.entity(*colisor).insert(ColliderDisabled);
            }
        }
    }
}

impl Ligacao {
    fn ativo(&self, colisor: &Colisor) -> bool {
        self.ligado.unwrap_or(!colisor.desligado)
    }
}

fn desmontar(mut commands: Commands, jogo: Res<Jogo>, mut mundo: ResMut<Mundo>) {
    if jogo.rodando() || !mundo.ativo {
        return;
    }
    mundo.recomecar(&mut commands);
}

/// Medidas do colisor já com a escala do objeto.
fn criar_forma(
    colisor: &Colisor,
    escala: Vec3,
    tipo: &Tipo,
    dinamico: bool,
    modelo: Option<&Triangulos>,
    no_plano: bool,
) -> Option<Collider> {
    let e = escala.abs();
    let h = if no_plano { e.x } else { e.x.max(e.z) };
    let min = |v: f32| v.max(0.001);
    Some(match colisor.forma {
        Forma::Caixa { tamanho: (x, y, z) } => {
            let prof = if no_plano { 1.0 } else { min(z * e.z) };
            Collider::cuboid(min(x * e.x), min(y * e.y), prof)
        }
        Forma::Esfera { raio } => {
            let esc = if no_plano {
                e.x.max(e.y)
            } else {
                e.max_element()
            };
            Collider::sphere(min(raio * esc))
        }
        Forma::Capsula { raio, altura } => capsula(raio * h, altura * e.y),
        Forma::Cilindro { raio, altura } => Collider::cylinder(min(raio * h), min(altura * e.y)),
        Forma::Malha { convexa } if matches!(tipo, Tipo::Modelo { .. }) => {
            return do_modelo(modelo?, escala, convexa || dinamico);
        }
        Forma::Decomposta if matches!(tipo, Tipo::Modelo { .. }) => {
            let modelo = modelo?;
            let vertices: Vec<Vec3> = modelo.vertices.iter().map(|&v| v * escala).collect();
            Collider::convex_decomposition(&vertices, &modelo.indices)
        }
        Forma::Malha { .. } | Forma::Decomposta
            if matches!(tipo, Tipo::Terreno { .. } | Tipo::Vegetacao { .. }) =>
        {
            return do_modelo(modelo?, escala, dinamico);
        }
        // As formas primitivas já são convexas.
        Forma::Decomposta => {
            let convexa = Colisor::novo(Forma::Malha { convexa: true });
            return criar_forma(&convexa, escala, tipo, dinamico, modelo, no_plano);
        }
        Forma::Malha { convexa } => match da_malha(tipo, escala, convexa || dinamico) {
            Some(forma) => forma,
            // Um plano não tem volume para o casco convexo: vira uma placa.
            None => {
                return criar_forma(
                    &Colisor::do_tipo(tipo),
                    escala,
                    tipo,
                    dinamico,
                    modelo,
                    no_plano,
                );
            }
        },
    })
}

fn do_modelo(modelo: &Triangulos, escala: Vec3, convexa: bool) -> Option<Collider> {
    let vertices: Vec<Vec3> = modelo.vertices.iter().map(|&v| v * escala).collect();
    if convexa {
        Collider::convex_hull(&vertices)
    } else {
        Collider::try_trimesh(vertices, modelo.indices.clone()).ok()
    }
}

fn capsula(raio: f32, altura: f32) -> Collider {
    let raio = raio.max(0.001);
    Collider::capsule(raio, (altura - 2.0 * raio).max(0.0))
}

fn da_malha(tipo: &Tipo, escala: Vec3, convexa: bool) -> Option<Collider> {
    let malha: Mesh = match *tipo {
        Tipo::Plano { tamanho, .. } if !convexa => {
            Plane3d::default().mesh().size(tamanho, tamanho).into()
        }
        Tipo::Capsula {
            raio, comprimento, ..
        } => Capsule3d::new(raio, comprimento).into(),
        Tipo::Caixa {
            tamanho: (x, y, z), ..
        } => Cuboid::new(x, y, z).into(),
        Tipo::Esfera { raio, .. } => Sphere::new(raio).into(),
        _ => return None,
    };
    let malha = malha.scaled_by(escala);
    if convexa {
        Collider::convex_hull_from_mesh(&malha)
    } else {
        Collider::trimesh_from_mesh(&malha)
    }
}

type ParaMontar<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static NaCena,
        &'static Name,
        &'static Transform,
        &'static Tipo,
        &'static Fisica,
        Has<UsaScripts>,
        Has<NoOsso>,
        Option<&'static Pai>,
        Has<NoLugar>,
        Option<&'static Nav>,
    ),
>;

/// Cria os corpos, colisores e juntas no começo do Play.
#[allow(clippy::too_many_arguments)]
fn montar(
    mut commands: Commands,
    mut jogo: ResMut<Jogo>,
    mut mundo: ResMut<Mundo>,
    cena: ParaMontar,
    config: Option<Res<ConfigDoProjeto>>,
    malhas: Malhas,
    mut console: ResMut<Console>,
    familia: Query<(&NaCena, Option<&Pai>, Has<Fisica>)>,
    dados_de_mapas: DadosDeMapas,
) {
    if !jogo.rodando() {
        return;
    }
    let projeto_2d = config.as_deref().is_some_and(|c| c.modo_2d);
    if !std::mem::replace(&mut mundo.ativo, true)
        && let Some(config) = &config
    {
        commands.insert_resource(Gravity(Vec3::NEG_Y * config.gravidade));
    }
    // Scripts criam e destroem objetos no meio do Play: acompanha os dois.
    let mut sumiram = HashSet::new();
    mundo.ligacoes.retain(|l| {
        let existe = cena.contains(l.objeto);
        if !existe {
            commands.entity(l.corpo).despawn();
            sumiram.insert(l.corpo);
        }
        existe
    });
    if !sumiram.is_empty() {
        mundo.extras.retain(|(entidade, corpos)| {
            let solta = corpos.is_some_and(|c| c.iter().any(|c| sumiram.contains(c)));
            if solta {
                commands.entity(*entidade).despawn();
            }
            !solta
        });
    }
    let mut mantidas = desmontar_mudados(&mut commands, &mut mundo, &cena, &dados_de_mapas);
    let montados: HashSet<Entity> = mundo.ligacoes.iter().map(|l| l.objeto).collect();
    if cena.iter().all(|item| montados.contains(&item.0)) {
        jogo.esperando_modelos = false;
        return;
    }
    let mut lista: Vec<_> = cena.iter().collect();
    lista.sort_by_key(|item| item.1.0);
    type Item<'a> = (
        Entity,
        &'a NaCena,
        &'a Name,
        &'a Transform,
        &'a Tipo,
        &'a Fisica,
        bool,
        bool,
        Option<&'a Pai>,
        bool,
        Option<&'a Nav>,
    );
    // O que segue um osso só entra depois de posto nele.
    let novos = |item: &&Item| !montados.contains(&item.0) && (!item.7 || item.9);

    // Quem usa a malha de um modelo só é montado com ele carregado, e até lá
    // o jogo não anda: o chão ainda não existiria.
    let mut modelos = HashMap::new();
    let mut esperando = HashSet::new();
    for item in lista.iter().filter(novos) {
        let usa_a_malha = matches!(item.4, Tipo::Modelo { .. })
            && item
                .5
                .colisores
                .iter()
                .any(|c| matches!(c.forma, Forma::Malha { .. } | Forma::Decomposta));
        if !usa_a_malha {
            continue;
        }
        match malhas.do_modelo(item.0) {
            Modelo::Carregando => {
                esperando.insert(item.0);
            }
            Modelo::Vazio => console.escrever(format!(
                "{}: o modelo não tem malha para o Mesh Collider",
                item.2
            )),
            Modelo::Pronto(triangulos) => {
                modelos.insert(item.0, triangulos);
            }
        }
    }
    jogo.esperando_modelos = !esperando.is_empty();
    for item in lista.iter().filter(novos) {
        if let Some(triangulos) = malhas.dos_dados(item.4) {
            modelos.insert(item.0, triangulos);
        }
    }

    for (objeto, ordem, nome, transform, tipo, fisica, tem_scripts, no_osso, pai, _, nav) in lista
        .iter()
        .filter(novos)
        .filter(|item| !esperando.contains(&item.0))
    {
        let escala = transform.scale;
        let no_plano =
            projeto_2d || matches!(tipo, Tipo::Sprite { .. } | Tipo::MapaDeBlocos { .. });
        let tipo_do_corpo = match (fisica.personagem, fisica.corpo) {
            _ if mundo.remotos.contains(objeto) => TipoDeCorpo::Cinematico,
            (Some(_), _) => TipoDeCorpo::Cinematico,
            (None, Some(corpo)) => corpo.tipo,
            // Colisor sem Rigidbody é cenário, a não ser que um script ou um
            // osso o mova.
            (None, None) if *tem_scripts || *no_osso => TipoDeCorpo::Cinematico,
            (None, None) if nav.is_some_and(|n| n.agente.is_some()) => TipoDeCorpo::Cinematico,
            (None, None) => TipoDeCorpo::Estatico,
        };
        let dinamico = tipo_do_corpo == TipoDeCorpo::Dinamico;
        let mut definidos = fisica.colisores.clone();
        if let Some(p) = fisica.personagem {
            // A cápsula do personagem usa as medidas dele, sem a escala.
            let h_esc = if no_plano {
                escala.x.abs()
            } else {
                escala.x.abs().max(escala.z.abs())
            };
            definidos.push(Colisor::novo(Forma::Capsula {
                raio: p.raio / h_esc.max(0.001),
                altura: p.altura / escala.y.abs().max(0.001),
            }));
        }
        let mut formas: Vec<(Colisor, Collider)> = Vec::new();
        for c in definidos {
            if let Tipo::MapaDeBlocos { arquivo, .. } = tipo
                && matches!(c.forma, Forma::Malha { .. } | Forma::Decomposta)
            {
                if let Some(retangulos) = dados_de_mapas.retangulos(*objeto, arquivo) {
                    let e = escala.abs();
                    for (centro, tam) in retangulos {
                        let mut parte = c;
                        parte.centro = (c.centro.0 + centro.x, c.centro.1 + centro.y, 0.0);
                        let forma = Collider::cuboid(
                            (tam.x * e.x).max(0.001),
                            (tam.y * e.y).max(0.001),
                            1.0,
                        );
                        formas.push((parte, forma));
                    }
                }
                continue;
            }
            let modelo = modelos.get(objeto);
            if let Some(forma) = criar_forma(&c, escala, tipo, dinamico, modelo, no_plano) {
                formas.push((c, forma));
            }
        }

        let pos_fisica = if no_plano {
            Vec3::new(transform.translation.x, transform.translation.y, 0.0)
        } else {
            transform.translation
        };
        let rot_fisica = if no_plano {
            rotacao_z(transform.rotation)
        } else {
            transform.rotation
        };

        let corpo = commands
            .spawn((
                match tipo_do_corpo {
                    TipoDeCorpo::Dinamico => RigidBody::Dynamic,
                    TipoDeCorpo::Cinematico => RigidBody::Kinematic,
                    TipoDeCorpo::Estatico => RigidBody::Static,
                },
                Transform::from_translation(pos_fisica).with_rotation(rot_fisica),
                Position(pos_fisica),
                Rotation(rot_fisica),
            ))
            .id();

        if let Some(ajustes) = fisica.corpo.filter(|_| dinamico) {
            ajustar_corpo(&mut commands, corpo, &ajustes, no_plano);
        }
        if let Some(forca) = fisica.forca {
            let f = if no_plano {
                Vec3::new(forca.forca.0, forca.forca.1, 0.0)
            } else {
                forca.forca.into()
            };
            let t = if no_plano {
                Vec3::new(0.0, 0.0, forca.torque.2)
            } else {
                forca.torque.into()
            };
            commands
                .entity(corpo)
                .insert((ConstantForce(f), ConstantTorque(t)));
        }

        // A densidade distribui a massa do Rigidbody pelos colisores sólidos.
        let massa = fisica.corpo.map_or(1.0, |c| c.massa).max(0.001);
        let volume: f32 = formas
            .iter()
            .filter(|(c, _)| !c.gatilho)
            .map(|(_, forma)| forma.mass_properties(1.0).mass)
            .sum();
        let densidade = if volume > 1e-6 { massa / volume } else { 1.0 };
        if dinamico && volume <= 1e-6 {
            commands.entity(corpo).insert(Mass(massa));
        }

        let colisores = formas
            .into_iter()
            .map(|(c, forma)| {
                let centro = if no_plano {
                    Vec3::new(c.centro.0 * escala.x, c.centro.1 * escala.y, 0.0)
                } else {
                    Vec3::from(c.centro) * escala
                };
                let mut filho = commands.spawn((
                    ChildOf(corpo),
                    forma.clone(),
                    Transform::from_translation(centro),
                    ColliderDensity(if c.gatilho { 0.0 } else { densidade }),
                    Friction::new(c.atrito),
                    Restitution::new(c.elasticidade),
                    CollisionLayers::new(1u32 << c.camada.min(7), u32::from(c.colide_com)),
                ));
                if c.gatilho {
                    filho.insert(Sensor);
                }
                if c.desligado {
                    filho.insert(ColliderDisabled);
                }
                (filho.id(), c, forma)
            })
            .collect();

        let mut travar_posicao = fisica
            .corpo
            .map_or((false, false, false), |c| c.travar_posicao);
        if no_plano {
            travar_posicao.2 = true;
        }
        mundo.ligacoes.push(Ligacao {
            objeto: *objeto,
            nome: nome.to_string(),
            corpo,
            tipo: tipo_do_corpo,
            colisores,
            personagem: fisica.personagem,
            origem: ((*fisica).clone(), escala, (*tipo).clone()),
            grupo: topo_com_fisica(
                &familia,
                pai.filter(|_| *no_osso).map_or(ordem.0, |p| p.numero),
            ),
            de_osso: *no_osso,
            ligado: None,
            no_plano,
            versao_mapa: dados_de_mapas.versao(*objeto),
            travar_posicao,
            ultima: **transform,
        });
        let velocidade = fisica.corpo.filter(|_| dinamico);
        let mantida = mantidas.remove(objeto);
        if let Some(mantida) = mantida.filter(|_| dinamico) {
            commands.entity(corpo).insert(LinearVelocity(mantida));
        }
        mundo.estados.entry(*objeto).or_default().velocidade = mantida
            .unwrap_or_else(|| velocidade.map_or(Vec3::ZERO, |c| c.velocidade_inicial.into()));
    }

    for (objeto, _, _, transform, _, fisica, ..) in lista
        .iter()
        .filter(novos)
        .filter(|item| !esperando.contains(&item.0))
    {
        for junta in &fisica.juntas {
            let Some(meu) = corpo_de(&mundo, *objeto) else {
                continue;
            };
            let ancora = transform.translation
                + transform.rotation * (Vec3::from(junta.ancora) * transform.scale);
            let (outro, centro_do_outro) = match &junta.com {
                Some(nome) => {
                    let Some((alvo, t)) = lista
                        .iter()
                        .find(|item| item.2.as_str() == nome && item.0 != *objeto)
                        .map(|item| (item.0, item.3))
                    else {
                        continue;
                    };
                    let Some(corpo) = corpo_de(&mundo, alvo) else {
                        continue;
                    };
                    (corpo, t.translation)
                }
                None => {
                    let fixo = commands
                        .spawn((
                            RigidBody::Static,
                            Transform::from_translation(ancora),
                            Position(ancora),
                            Rotation::default(),
                        ))
                        .id();
                    mundo.extras.push((fixo, Some([meu, meu])));
                    (fixo, ancora)
                }
            };
            let graus = |(a, b): (f32, f32)| (a.to_radians(), b.to_radians());
            let eixo = |e: (f32, f32, f32)| {
                transform.rotation * Vec3::from(e).try_normalize().unwrap_or(Vec3::X)
            };
            let mut nova = commands.spawn(JointCollisionDisabled);
            match junta.tipo {
                TipoDeJunta::Fixa => {
                    nova.insert(FixedJoint::new(outro, meu).with_anchor(ancora));
                }
                TipoDeJunta::Esferica => {
                    nova.insert(SphericalJoint::new(outro, meu).with_anchor(ancora));
                }
                TipoDeJunta::Dobradica { eixo: e, limites } => {
                    let mut j = RevoluteJoint::new(outro, meu)
                        .with_anchor(ancora)
                        .with_hinge_axis(eixo(e));
                    if let Some((min, max)) = limites.map(graus) {
                        j = j.with_angle_limits(min, max);
                    }
                    nova.insert(j);
                }
                TipoDeJunta::Deslizante { eixo: e, limites } => {
                    let mut j = PrismaticJoint::new(outro, meu)
                        .with_anchor(ancora)
                        .with_slider_axis(eixo(e));
                    j.limits = limites.map(|(min, max)| DistanceLimit::new(min, max));
                    nova.insert(j);
                }
                TipoDeJunta::Mola { .. } | TipoDeJunta::Distancia { .. } => {
                    // Do centro do outro objeto (ou do ponto no mundo) até a âncora.
                    let j = DistanceJoint::new(outro, meu)
                        .with_local_anchor1(match junta.com {
                            Some(_) => Vec3::ZERO,
                            None => centro_do_outro - ancora,
                        })
                        .with_local_anchor2(Vec3::from(junta.ancora) * transform.scale);
                    nova.insert(match junta.tipo {
                        TipoDeJunta::Mola { distancia, rigidez } => j
                            .with_limits(distancia, distancia)
                            .with_compliance(1.0 / rigidez.max(0.1)),
                        TipoDeJunta::Distancia { minima, maxima } => {
                            j.with_limits(minima, maxima.max(minima))
                        }
                        _ => j,
                    });
                }
            }
            let id = nova.id();
            mundo.extras.push((id, Some([outro, meu])));
        }
    }
}

/// O ancestral mais alto com física, ou o próprio. A caixa de um osso não
/// acerta quem tem o mesmo topo: o modelo e a cápsula que o carrega.
fn topo_com_fisica(familia: &Query<(&NaCena, Option<&Pai>, Has<Fisica>)>, numero: u32) -> u32 {
    let todos: HashMap<u32, (Option<u32>, bool)> = familia
        .iter()
        .map(|(n, pai, fisica)| (n.0, (pai.map(|p| p.numero), fisica)))
        .collect();
    let (mut atual, mut topo) = (numero, numero);
    // O limite protege de um ciclo.
    for _ in 0..todos.len() {
        let Some(&(pai, fisica)) = todos.get(&atual) else {
            break;
        };
        if fisica {
            topo = atual;
        }
        let Some(pai) = pai else {
            break;
        };
        atual = pai;
    }
    topo
}

/// Descarta os corpos de quem teve a física, a escala ou a forma mudada, e os
/// de quem está preso a eles por junta. Devolve as velocidades, para continuarem.
fn desmontar_mudados(
    commands: &mut Commands,
    mundo: &mut Mundo,
    cena: &ParaMontar,
    dados_de_mapas: &DadosDeMapas,
) -> HashMap<Entity, Vec3> {
    let mut velhos: HashSet<Entity> = mundo
        .ligacoes
        .iter()
        .filter(|l| {
            cena.get(l.objeto)
                .is_ok_and(|(_, _, _, transform, tipo, fisica, ..)| {
                    let (antes, escala, forma) = &l.origem;
                    antes != fisica
                        || *escala != transform.scale
                        || forma != tipo
                        || l.versao_mapa != dados_de_mapas.versao(l.objeto)
                })
        })
        .map(|l| l.corpo)
        .collect();
    let mut mantidas = HashMap::new();
    if velhos.is_empty() {
        return mantidas;
    }
    // Cada junta guarda (outro, meu): refazer o outro obriga a refazer o meu.
    loop {
        let presos: Vec<Entity> = mundo
            .extras
            .iter()
            .filter_map(|(_, corpos)| *corpos)
            .filter(|[outro, meu]| velhos.contains(outro) && !velhos.contains(meu))
            .map(|[_, meu]| meu)
            .filter(|meu| mundo.ligacoes.iter().any(|l| l.corpo == *meu))
            .collect();
        if presos.is_empty() {
            break;
        }
        velhos.extend(presos);
    }
    mundo.extras.retain(|(entidade, corpos)| {
        let solta = corpos.is_some_and(|c| velhos.contains(&c[1]));
        if solta {
            commands.entity(*entidade).despawn();
        }
        !solta
    });
    let estados = &mundo.estados;
    mundo.ligacoes.retain(|l| {
        let fica = !velhos.contains(&l.corpo);
        if !fica {
            commands.entity(l.corpo).despawn();
            if let Some(estado) = estados.get(&l.objeto) {
                mantidas.insert(l.objeto, estado.velocidade);
            }
        }
        fica
    });
    mantidas
}

impl Mundo {
    /// O Inspetor mudou a posição no Play: vai direto, sem colidir no caminho.
    pub fn teleportar(&mut self, objeto: Entity) {
        self.estados.entry(objeto).or_default().pedido.teleportar = true;
    }
}

fn corpo_de(mundo: &Mundo, objeto: Entity) -> Option<Entity> {
    mundo
        .ligacoes
        .iter()
        .find(|l| l.objeto == objeto)
        .map(|l| l.corpo)
}

fn ajustar_corpo(commands: &mut Commands, corpo: Entity, c: &Corpo, no_plano: bool) {
    let mut travas = LockedAxes::new();
    let (mut p, mut r) = (c.travar_posicao, c.travar_rotacao);
    if no_plano {
        p.2 = true;
        r.0 = true;
        r.1 = true;
    }
    if p.0 {
        travas = travas.lock_translation_x();
    }
    if p.1 {
        travas = travas.lock_translation_y();
    }
    if p.2 {
        travas = travas.lock_translation_z();
    }
    if r.0 {
        travas = travas.lock_rotation_x();
    }
    if r.1 {
        travas = travas.lock_rotation_y();
    }
    if r.2 {
        travas = travas.lock_rotation_z();
    }
    let mut entidade = commands.entity(corpo);
    entidade.insert((
        travas,
        LinearDamping(c.arrasto),
        AngularDamping(c.arrasto_angular),
        GravityScale(c.gravidade),
        LinearVelocity(sem_eixos_travados(c.velocidade_inicial.into(), p)),
    ));
    if c.deteccao_continua {
        entidade.insert(SweptCcd::default());
    }
}

/// O eixo travado não se move nem por velocidade definida à mão.
fn sem_eixos_travados(v: Vec3, travas: (bool, bool, bool)) -> Vec3 {
    let livre = |travado: bool| if travado { 0.0 } else { 1.0 };
    v * Vec3::new(livre(travas.0), livre(travas.1), livre(travas.2))
}

/// Filtro do personagem: só o que ele pode tocar, sem ele mesmo nem gatilhos.
fn filtro_de(ligacao: &Ligacao, ignorar: &HashSet<Entity>) -> SpatialQueryFilter {
    let mascara = ligacao
        .colisores
        .iter()
        .find(|(_, c, _)| !c.gatilho)
        .map_or(u8::MAX, |(_, c, _)| c.colide_com);
    let proprios = ligacao.colisores.iter().map(|c| c.0);
    SpatialQueryFilter::from_mask(u32::from(mascara))
        .with_excluded_entities(proprios.chain(ignorar.iter().copied()))
}

/// As duas consultas tocam em `Position`, por isso o `ParamSet`.
type Corpos<'w, 's> = ParamSet<
    'w,
    's,
    (
        Query<
            'static,
            'static,
            (
                &'static mut Position,
                &'static mut Rotation,
                &'static mut Transform,
            ),
            Without<NaCena>,
        >,
        Query<'static, 'static, Forces>,
    ),
>;

/// Leva para a física o que os scripts fizeram e move os personagens.
#[allow(clippy::too_many_arguments)]
fn mover(
    jogo: Res<Jogo>,
    passo: Res<crate::jogo::Passo>,
    mut mundo: ResMut<Mundo>,
    mut cena: Query<&mut Transform, With<NaCena>>,
    mut corpos: ParamSet<(MoveAndSlide, Corpos)>,
    gravidade: Res<Gravity>,
) {
    let Some(dt_real) = passo.0.filter(|_| !jogo.pausa_do_jogo) else {
        return;
    };
    let dt = dt_real * jogo.escala_do_tempo;
    let mundo = &mut *mundo;
    let gatilhos: HashSet<Entity> = mundo
        .ligacoes
        .iter()
        .flat_map(|l| &l.colisores)
        .filter(|(_, c, _)| c.gatilho)
        .map(|c| c.0)
        .collect();

    reconciliar(mundo, &mut cena, &corpos.p0(), &gatilhos, gravidade.0.y);

    // Colisor -> corpo, dos que um personagem pode empurrar.
    let empurraveis: HashMap<Entity, Entity> = mundo
        .ligacoes
        .iter()
        .filter(|l| l.tipo == TipoDeCorpo::Dinamico)
        .flat_map(|l| l.colisores.iter().map(move |c| (c.0, l.corpo)))
        .collect();

    for ligacao in &mut mundo.ligacoes {
        let Ok(mut objeto) = cena.get_mut(ligacao.objeto) else {
            continue;
        };
        let estado = mundo.estados.entry(ligacao.objeto).or_default();
        let mut pedido = std::mem::take(&mut estado.pedido);
        // O que segue um osso vai direto para onde o osso está.
        pedido.teleportar |= ligacao.de_osso;

        // O que vem da rede não simula aqui: o corpo só acompanha.
        if mundo.remotos.contains(&ligacao.objeto) {
            let mut corpos = corpos.p1();
            if let Ok((mut pos, mut rot, mut t)) = corpos.p0().get_mut(ligacao.corpo) {
                let destino = objeto.translation;
                let pf = if ligacao.no_plano {
                    destino.with_z(0.0)
                } else {
                    destino
                };
                pos.0 = pf;
                rot.0 = objeto.rotation;
                t.translation = pf;
                t.rotation = objeto.rotation;
            }
            if let Ok(mut forcas) = corpos.p1().get_mut(ligacao.corpo) {
                *forcas.linear_velocity_mut() = Vec3::ZERO;
            }
            ligacao.ultima = *objeto;
            continue;
        }
        let previsto = mundo.previstos.contains(&ligacao.objeto);

        if let Some(p) = ligacao.personagem {
            let dt = if p.ignora_camera_lenta { dt_real } else { dt };
            let z_visual = objeto.translation.z;
            let vy_pedido = pedido.velocidade_mudou.then_some(estado.velocidade.y);
            let tocando_chao = estado.no_chao;
            if pedido.velocidade_mudou && estado.velocidade.y > 0.0 {
                estado.no_chao = false;
            }
            if p.gravidade {
                if estado.no_chao && estado.velocidade.y <= 0.0 {
                    estado.velocidade.y = 0.0;
                } else {
                    estado.velocidade.y += gravidade.0.y * dt;
                }
            }
            estado.velocidade.y += pedido.impulso.y;
            // O que o script andou neste quadro, mais a velocidade.
            let andou = objeto.translation - ligacao.ultima.translation;
            let de_lado = if pedido.velocidade_mudou {
                if ligacao.no_plano && !p.gravidade {
                    Vec3::new(estado.velocidade.x, estado.velocidade.y, 0.0) * dt
                } else if ligacao.no_plano {
                    Vec3::new(estado.velocidade.x, 0.0, 0.0) * dt
                } else {
                    Vec3::new(estado.velocidade.x, 0.0, estado.velocidade.z) * dt
                }
            } else {
                Vec3::ZERO
            };
            let vertical = Vec3::Y * estado.velocidade.y * dt;
            let mut inicio = if pedido.teleportar {
                objeto.translation
            } else {
                ligacao.ultima.translation
            };
            if ligacao.no_plano {
                inicio.z = 0.0;
            }
            let andar = if pedido.teleportar {
                Vec3::ZERO
            } else {
                andou + de_lado
            };
            let forma = capsula(p.raio, p.altura);
            let filtro = filtro_de(ligacao, &gatilhos);
            let apoiado =
                p.gravidade && tocando_chao && estado.velocidade.y <= 0.0 && !pedido.teleportar;
            let (posicao, chao, empurrados) = {
                let fisica = corpos.p0();
                let mut passo = personagem::Passo {
                    fisica: &fisica,
                    personagem: p,
                    forma: &forma,
                    filtro: &filtro,
                    dt,
                    tocados: Vec::new(),
                };
                if ligacao.no_plano && !p.gravidade {
                    let pos = passo.mover_livre_2d(inicio, andar);
                    (pos, false, passo.tocados)
                } else {
                    let lado = if ligacao.no_plano {
                        Vec3::new(andar.x, 0.0, 0.0)
                    } else {
                        andar * Vec3::new(1.0, 0.0, 1.0)
                    };
                    let (mut posicao, chao) = passo.mover(
                        inicio,
                        lado,
                        andar.y + vertical.y,
                        apoiado && andar.y <= 0.0,
                    );
                    if ligacao.no_plano {
                        posicao.z = 0.0;
                    }
                    (posicao, chao, passo.tocados)
                }
            };
            estado.no_chao = chao && estado.velocidade.y <= 0.0;
            if estado.no_chao && !tocando_chao {
                estado.velocidade.y = 0.0;
            }
            objeto.translation = if ligacao.no_plano {
                Vec3::new(posicao.x, posicao.y, z_visual)
            } else {
                posicao
            };
            ligacao.ultima = *objeto;
            if previsto {
                let passos = mundo.previsoes.entry(ligacao.objeto).or_default();
                passos.push_back(PassoPrevisto {
                    seq: mundo.seq,
                    andar,
                    vy: vy_pedido,
                    impulso_y: pedido.impulso.y,
                    dt,
                    posicao,
                });
                if passos.len() > PASSOS_GUARDADOS {
                    passos.pop_front();
                }
            }
            let mut corpos = corpos.p1();
            let mut forcas = corpos.p1();
            for (colisor, normal) in empurrados {
                let de_lado = if ligacao.no_plano {
                    Vec3::new(-normal.x, if p.gravidade { 0.0 } else { -normal.y }, 0.0)
                } else {
                    Vec3::new(-normal.x, 0.0, -normal.z)
                };
                let Some(alvo) = empurraveis.get(&colisor) else {
                    continue;
                };
                if let Ok(mut alvo) = forcas.get_mut(*alvo) {
                    alvo.apply_linear_impulse(de_lado * p.empurrao * dt * 10.0);
                }
            }
            if let Ok((mut pos, mut rot, mut t)) = corpos.p0().get_mut(ligacao.corpo) {
                let pf = if ligacao.no_plano {
                    Vec3::new(posicao.x, posicao.y, 0.0)
                } else {
                    objeto.translation
                };
                let rf = if ligacao.no_plano {
                    rotacao_z(objeto.rotation)
                } else {
                    objeto.rotation
                };
                pos.0 = pf;
                rot.0 = rf;
                t.translation = pf;
                t.rotation = rf;
            }
            continue;
        }

        if previsto {
            let passos = mundo.previsoes.entry(ligacao.objeto).or_default();
            passos.push_back(PassoPrevisto {
                seq: mundo.seq,
                andar: Vec3::ZERO,
                vy: None,
                impulso_y: 0.0,
                dt,
                posicao: objeto.translation,
            });
            if passos.len() > PASSOS_GUARDADOS {
                passos.pop_front();
            }
        }
        let mut corpos = corpos.p1();
        let moveu = objeto.translation != ligacao.ultima.translation;
        let girou = objeto.rotation != ligacao.ultima.rotation;
        let cinematico = ligacao.tipo == TipoDeCorpo::Cinematico;
        let pos_alvo = if ligacao.no_plano {
            Vec3::new(objeto.translation.x, objeto.translation.y, 0.0)
        } else {
            objeto.translation
        };
        let rot_alvo = if ligacao.no_plano {
            rotacao_z(objeto.rotation)
        } else {
            objeto.rotation
        };
        if let Ok((mut pos, mut rot, mut t)) = corpos.p0().get_mut(ligacao.corpo) {
            // O cinemático vai até lá com velocidade, para empurrar no caminho.
            if (moveu && (!cinematico || pedido.teleportar)) || girou {
                if moveu && !cinematico || pedido.teleportar {
                    pos.0 = pos_alvo;
                    t.translation = pos_alvo;
                }
                rot.0 = rot_alvo;
                t.rotation = rot_alvo;
            }
        }
        if let Ok(mut forcas) = corpos.p1().get_mut(ligacao.corpo) {
            if cinematico {
                let mut por_script = if moveu && !pedido.teleportar {
                    (objeto.translation - ligacao.ultima.translation) / dt
                } else {
                    Vec3::ZERO
                };
                let mut propria = if pedido.velocidade_mudou {
                    estado.velocidade
                } else {
                    Vec3::ZERO
                };
                if ligacao.no_plano {
                    por_script.z = 0.0;
                    propria.z = 0.0;
                }
                *forcas.linear_velocity_mut() = por_script + propria;
            } else if ligacao.tipo == TipoDeCorpo::Dinamico {
                if pedido.velocidade_mudou {
                    *forcas.linear_velocity_mut() =
                        sem_eixos_travados(estado.velocidade, ligacao.travar_posicao);
                }
                if pedido.forca != Vec3::ZERO {
                    let f = if ligacao.no_plano {
                        pedido.forca.with_z(0.0)
                    } else {
                        pedido.forca
                    };
                    forcas.apply_force(f);
                }
                if pedido.torque != Vec3::ZERO {
                    let t = if ligacao.no_plano {
                        Vec3::new(0.0, 0.0, pedido.torque.z)
                    } else {
                        pedido.torque
                    };
                    forcas.apply_torque(t);
                }
                if pedido.impulso != Vec3::ZERO {
                    let i = if ligacao.no_plano {
                        pedido.impulso.with_z(0.0)
                    } else {
                        pedido.impulso
                    };
                    forcas.apply_linear_impulse(i);
                }
            }
        }
    }
}

/// Compara com o que o anfitrião viu e, se diferir, volta para lá e refaz os
/// passos que ele ainda não tinha visto.
fn reconciliar(
    mundo: &mut Mundo,
    cena: &mut Query<&mut Transform, With<NaCena>>,
    fisica: &MoveAndSlide,
    gatilhos: &HashSet<Entity>,
    gravidade: f32,
) {
    for (entidade, host, visto) in std::mem::take(&mut mundo.correcoes) {
        let Some(passos) = mundo.previsoes.get_mut(&entidade) else {
            continue;
        };
        while passos.front().is_some_and(|p| p.seq < visto) {
            passos.pop_front();
        }
        let Some(antes) = passos.front().copied().filter(|p| p.seq == visto) else {
            continue;
        };
        let certo = Vec3::from(host.posicao);
        let erro = (certo - antes.posicao).with_z(certo.z - antes.posicao.z);
        let ligacao = mundo.ligacoes.iter_mut().find(|l| l.objeto == entidade);
        let (Some(ligacao), Ok(mut objeto)) = (ligacao, cena.get_mut(entidade)) else {
            continue;
        };
        let distancia = if ligacao.no_plano {
            erro.truncate().length()
        } else {
            erro.length()
        };
        if distancia < TOLERANCIA {
            continue;
        }
        // O que o script já andou neste passo continua valendo.
        let deste_passo = objeto.translation - ligacao.ultima.translation;
        let estado = mundo.estados.entry(entidade).or_default();
        let z = objeto.translation.z;
        let posicao = match ligacao.personagem {
            Some(p) => {
                let forma = capsula(p.raio, p.altura);
                let filtro = filtro_de(ligacao, gatilhos);
                let mut posicao = certo;
                if ligacao.no_plano {
                    posicao.z = 0.0;
                }
                let mut vy = host.velocidade[1];
                let mut chao = host.no_chao;
                for passo in passos.iter_mut().skip(1) {
                    let tocando = chao;
                    if let Some(novo) = passo.vy {
                        vy = novo;
                        if novo > 0.0 {
                            chao = false;
                        }
                    }
                    if p.gravidade {
                        if chao && vy <= 0.0 {
                            vy = 0.0;
                        } else {
                            vy += gravidade * passo.dt;
                        }
                    }
                    vy += passo.impulso_y;
                    let mut refazer = personagem::Passo {
                        fisica,
                        personagem: p,
                        forma: &forma,
                        filtro: &filtro,
                        dt: passo.dt,
                        tocados: Vec::new(),
                    };
                    if ligacao.no_plano && !p.gravidade {
                        posicao = refazer.mover_livre_2d(posicao, passo.andar);
                        chao = false;
                    } else {
                        let lado = if ligacao.no_plano {
                            Vec3::new(passo.andar.x, 0.0, 0.0)
                        } else {
                            passo.andar * Vec3::new(1.0, 0.0, 1.0)
                        };
                        let apoiado = p.gravidade && tocando && vy <= 0.0 && passo.andar.y <= 0.0;
                        let (nova, no_chao) =
                            refazer.mover(posicao, lado, passo.andar.y + vy * passo.dt, apoiado);
                        posicao = nova;
                        chao = no_chao && vy <= 0.0;
                        if ligacao.no_plano {
                            posicao.z = 0.0;
                        }
                    }
                    passo.posicao = posicao;
                }
                estado.velocidade.y = vy;
                estado.no_chao = chao;
                posicao
            }
            None => {
                for passo in passos.iter_mut() {
                    passo.posicao += erro;
                }
                ligacao.ultima.translation + erro
            }
        };
        let posicao = if ligacao.no_plano {
            posicao.with_z(z)
        } else {
            posicao
        };
        ligacao.ultima.translation = posicao;
        objeto.translation = posicao + deste_passo;
    }
}

fn avancar_fisica(world: &mut World) {
    let Some(dt) = world.resource::<crate::jogo::Passo>().0 else {
        return;
    };
    if dt <= 0.0 || world.resource::<Jogo>().pausa_do_jogo {
        return;
    }
    let escala = world.resource::<Jogo>().escala_do_tempo;
    world
        .resource_mut::<Time<Physics>>()
        .set_relative_speed(escala);
    world.run_schedule(PassoDaFisica);
}

/// Traz para a cena o resultado da simulação.
fn devolver(
    passo: Res<crate::jogo::Passo>,
    mut mundo: ResMut<Mundo>,
    mut cena: Query<&mut Transform, With<NaCena>>,
    corpos: Query<(&Position, &Rotation, Option<&LinearVelocity>)>,
) {
    if passo.0.is_none() {
        return;
    }
    let mundo = &mut *mundo;
    for ligacao in &mut mundo.ligacoes {
        let (Ok(mut objeto), Ok((posicao, rotacao, velocidade))) =
            (cena.get_mut(ligacao.objeto), corpos.get(ligacao.corpo))
        else {
            continue;
        };
        if ligacao.personagem.is_none() {
            let mut novo = *objeto;
            if ligacao.tipo != TipoDeCorpo::Estatico {
                // Evita reescrever a rotação por diferença de arredondamento.
                novo.translation = if ligacao.no_plano {
                    Vec3::new(posicao.0.x, posicao.0.y, objeto.translation.z)
                } else {
                    posicao.0
                };
                let rot_alvo = if ligacao.no_plano {
                    rotacao_z(rotacao.0)
                } else {
                    rotacao.0
                };
                if novo.rotation.angle_between(rot_alvo) > 1e-4 {
                    novo.rotation = rot_alvo;
                }
            }
            objeto.set_if_neq(novo);
            if let Some(estado) = mundo.estados.get_mut(&ligacao.objeto) {
                let mut v = velocidade.map_or(Vec3::ZERO, |v| v.0);
                if ligacao.no_plano {
                    v.z = 0.0;
                }
                estado.velocidade = v;
            }
        }
        ligacao.ultima = *objeto;
    }
}

#[derive(SystemParam)]
struct Toques<'w, 's> {
    contatos: Collisions<'w>,
    consulta: SpatialQuery<'w, 's>,
    colisores: Query<'w, 's, (&'static Position, &'static Rotation)>,
}

/// Descobre quem está encostado em quem e chama os scripts.
#[allow(clippy::too_many_arguments)]
fn avisar_toques(
    mut jogo: ResMut<Jogo>,
    passo: Res<crate::jogo::Passo>,
    mut mundo: ResMut<Mundo>,
    toques: Toques,
    mut cena: Query<(&NaCena, &mut Transform, Option<&UsaScripts>)>,
    projeto: Res<Projeto>,
    mut scripts: ResMut<Scripts>,
    mut console: ResMut<Console>,
) {
    if passo.0.is_none() {
        return;
    }
    let mundo = &mut *mundo;
    let dono: HashMap<Entity, Entity> = mundo
        .ligacoes
        .iter()
        .flat_map(|l| l.colisores.iter().map(move |c| (c.0, l.objeto)))
        .collect();
    let gatilhos: HashSet<Entity> = mundo
        .ligacoes
        .iter()
        .flat_map(|l| &l.colisores)
        .filter(|(_, c, _)| c.gatilho)
        .map(|c| c.0)
        .collect();

    let desligados: HashSet<Entity> = mundo
        .ligacoes
        .iter()
        .flat_map(|l| l.colisores.iter().filter(|c| !l.ativo(&c.1)))
        .map(|c| c.0)
        .collect();
    // (grupo, preso a osso) de cada objeto.
    let familia: HashMap<Entity, (u32, bool)> = mundo
        .ligacoes
        .iter()
        .map(|l| (l.objeto, (l.grupo, l.de_osso)))
        .collect();
    let mut agora = BTreeSet::new();
    let mut anotar = |a: Entity, b: Entity, gatilho: bool| {
        if desligados.contains(&a) || desligados.contains(&b) {
            return;
        }
        let (Some(&a), Some(&b)) = (dono.get(&a), dono.get(&b)) else {
            return;
        };
        let (Some(&(grupo_a, osso_a)), Some(&(grupo_b, osso_b))) =
            (familia.get(&a), familia.get(&b))
        else {
            return;
        };
        // Uma caixa presa a um osso não acerta o próprio dono nem as irmãs.
        let do_mesmo = (osso_a || osso_b) && grupo_a == grupo_b;
        if a != b && !do_mesmo {
            agora.insert((a, b, gatilho));
            agora.insert((b, a, gatilho));
        }
    };
    for par in toques.contatos.iter() {
        let (a, b) = (par.collider1, par.collider2);
        if !gatilhos.contains(&a) && !gatilhos.contains(&b) {
            anotar(a, b, false);
        }
    }
    // Gatilhos e personagens são conferidos por sobreposição, que vale para
    // qualquer combinação de corpos.
    for ligacao in &mundo.ligacoes {
        for (colisor, definicao, forma) in &ligacao.colisores {
            let personagem = ligacao.personagem.is_some() && !definicao.gatilho;
            if !definicao.gatilho && !personagem {
                continue;
            }
            let Ok((posicao, rotacao)) = toques.colisores.get(*colisor) else {
                continue;
            };
            let filtro = SpatialQueryFilter::from_mask(u32::from(definicao.colide_com))
                .with_excluded_entities(ligacao.colisores.iter().map(|c| c.0));
            // O personagem para um pouco antes de encostar: procura com folga.
            let inflada;
            let forma = match ligacao.personagem.filter(|_| personagem) {
                Some(p) => {
                    inflada = capsula(p.raio + 0.08, p.altura + 0.16);
                    &inflada
                }
                None => forma,
            };
            for outro in toques
                .consulta
                .shape_intersections(forma, posicao.0, rotacao.0, &filtro)
            {
                let gatilho = definicao.gatilho || gatilhos.contains(&outro);
                anotar(*colisor, outro, gatilho);
            }
        }
    }

    let antes = std::mem::replace(&mut mundo.toques, agora);
    let mut avisos = Vec::new();
    for &(a, b, gatilho) in &mundo.toques {
        let funcao = match (antes.contains(&(a, b, gatilho)), gatilho) {
            (false, false) => "ao_colidir",
            (false, true) => "ao_entrar_gatilho",
            (true, false) => "ao_continuar_colisao",
            (true, true) => "ao_ficar_gatilho",
        };
        avisos.push((a, b, funcao));
    }
    for &(a, b, gatilho) in antes.difference(&mundo.toques) {
        let funcao = if gatilho {
            "ao_sair_gatilho"
        } else {
            "ao_sair_colisao"
        };
        avisos.push((a, b, funcao));
    }
    for (objeto, outro, funcao) in avisos {
        let nome_de = |e: Entity| {
            mundo
                .ligacoes
                .iter()
                .find(|l| l.objeto == e)
                .map(|l| l.nome.clone())
        };
        let (Some(nome), Some(nome_do_outro)) = (nome_de(objeto), nome_de(outro)) else {
            continue;
        };
        let Ok((_, mut transform, usados)) = cena.get_mut(objeto) else {
            continue;
        };
        let estado = mundo.estados.entry(objeto).or_default();
        chamar_nos_scripts(
            &mut scripts,
            &projeto,
            &mut console,
            Dono {
                objeto,
                nome: &nome,
            },
            usados,
            funcao,
            &[Dynamic::from(nome_do_outro.clone())],
            &mut transform,
            estado,
        );
        scripts.pedir(Pedido::Emitir {
            origem: nome,
            evento: funcao.into(),
            outro: nome_do_outro,
            args: Vec::new(),
        });
    }
    if let Some(escala) = scripts.pedido_de_escala() {
        jogo.escala_do_tempo = escala;
    }
}

/// Os colisores como estão agora, para o `raio()` dos scripts.
pub fn alvos_do_raio(mundo: &Mundo, cena: impl Fn(Entity) -> Option<Transform>) -> Vec<Alvo> {
    let mut alvos = Vec::new();
    for ligacao in &mundo.ligacoes {
        let Some(t) = cena(ligacao.objeto) else {
            continue;
        };
        for (_, c, forma) in &ligacao.colisores {
            if c.gatilho || !ligacao.ativo(c) {
                continue;
            }
            let (base, rot, centro) = if ligacao.no_plano {
                (
                    t.translation.with_z(0.0),
                    rotacao_z(t.rotation),
                    Vec3::new(c.centro.0 * t.scale.x, c.centro.1 * t.scale.y, 0.0),
                )
            } else {
                (t.translation, t.rotation, Vec3::from(c.centro) * t.scale)
            };
            alvos.push(Alvo {
                nome: ligacao.nome.clone(),
                forma: forma.clone(),
                posicao: base + rot * centro,
                rotacao: rot,
            });
        }
    }
    alvos
}
