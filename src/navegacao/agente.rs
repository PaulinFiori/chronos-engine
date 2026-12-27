//! O componente de navegação (agente, obstáculo, salto e área) e o agente que
//! anda sozinho até o destino.

use std::collections::HashMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::{
    Extras, MapaAtual, Trecho,
    grade::{Caixa, Salto},
};
use crate::{
    cena::{NaCena, Tipo},
    fisica::{Fisica, Forma, Mundo},
    jogo::{Jogo, Passo},
    scripts::{Pedido, Scripts},
};

/// Para onde o agente vai.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub enum Destino {
    #[default]
    Parado,
    /// Segue um objeto pelo nome.
    Objeto(String),
    Ponto((f32, f32, f32)),
    /// Percorre os pontos da patrulha, em volta.
    Patrulha,
}

/// O NavMesh Agent da Unity.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Agente {
    pub destino: Destino,
    /// Nomes dos objetos visitados na patrulha, em ordem.
    pub patrulha: Vec<String>,
    /// Segundos parado em cada ponto da patrulha.
    pub espera: f32,
    pub velocidade: f32,
    /// A que distância do destino ele já chegou.
    pub parada: f32,
    pub raio: f32,
    pub altura: f32,
    /// Contorna os outros agentes.
    pub desviar: bool,
    /// Vira a frente (+Z) para onde anda.
    pub girar: bool,
}

impl Default for Agente {
    fn default() -> Self {
        Self {
            destino: Destino::Parado,
            patrulha: Vec::new(),
            espera: 1.0,
            velocidade: 3.5,
            parada: 0.5,
            raio: 0.4,
            altura: 1.8,
            desviar: true,
            girar: true,
        }
    }
}

/// Uma ligação de salto ou descida, deste objeto até outro.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct SaltoNav {
    pub ate: String,
    pub ida_e_volta: bool,
    /// Quanto o arco sobe acima da linha reta.
    pub altura: f32,
}

impl Default for SaltoNav {
    fn default() -> Self {
        Self {
            ate: String::new(),
            ida_e_volta: true,
            altura: 1.0,
        }
    }
}

/// Tudo de navegação de um objeto.
#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Nav {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agente: Option<Agente>,
    /// Fecha a passagem onde estiver, mesmo em movimento.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub obstaculo: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub salto: Option<SaltoNav>,
    /// Multiplica o custo de andar dentro da caixa do objeto.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area: Option<f32>,
}

/// Metade das medidas do objeto, já com a escala.
fn meia_de(tipo: &Tipo, escala: Vec3) -> Vec3 {
    let e = escala.abs();
    let meia = match *tipo {
        Tipo::Plano { tamanho, .. } => Vec3::new(tamanho / 2.0, 0.05, tamanho / 2.0),
        Tipo::Caixa {
            tamanho: (x, y, z), ..
        } => Vec3::new(x, y, z) / 2.0,
        Tipo::Esfera { raio, .. } => Vec3::splat(raio),
        Tipo::Capsula {
            raio, comprimento, ..
        } => Vec3::new(raio, comprimento / 2.0 + raio, raio),
        // Um objeto vazio é um cubo de 1: a escala diz o tamanho.
        _ => Vec3::splat(0.5),
    };
    meia * e
}

/// A caixa de uma área com custo, para a grade e para o desenho no editor.
pub fn area_de(tipo: &Tipo, transform: &Transform) -> Caixa {
    Caixa {
        centro: transform.translation,
        meia: meia_de(tipo, transform.scale),
        giro: transform.rotation,
    }
}

/// As caixas de um obstáculo: os colisores sólidos ou, sem eles, o objeto.
fn obstaculos(tipo: &Tipo, transform: &Transform, fisica: Option<&Fisica>) -> Vec<Caixa> {
    let escala = transform.scale.abs();
    let mut caixas: Vec<Caixa> = fisica
        .into_iter()
        .flat_map(|f| &f.colisores)
        .filter(|c| !c.gatilho && !c.desligado)
        .filter_map(|c| {
            let meia = match c.forma {
                Forma::Caixa { tamanho } => Vec3::from(tamanho) / 2.0,
                Forma::Esfera { raio } => Vec3::splat(raio),
                Forma::Capsula { raio, altura } | Forma::Cilindro { raio, altura } => {
                    Vec3::new(raio, altura / 2.0, raio)
                }
                Forma::Malha { .. } | Forma::Decomposta => return None,
            };
            Some(Caixa {
                centro: transform.translation
                    + transform.rotation * (Vec3::from(c.centro) * transform.scale),
                meia: meia * escala,
                giro: transform.rotation,
            })
        })
        .collect();
    if caixas.is_empty() {
        caixas.push(area_de(tipo, transform));
    }
    caixas
}

/// Da origem do objeto até os pés. A origem de um modelo já fica neles.
pub fn altura_do_pe(tipo: &Tipo, fisica: Option<&Fisica>, escala: Vec3) -> f32 {
    if let Some(p) = fisica.and_then(|f| f.personagem) {
        return p.altura / 2.0;
    }
    match tipo {
        Tipo::Caixa { .. } | Tipo::Esfera { .. } | Tipo::Capsula { .. } => meia_de(tipo, escala).y,
        _ => 0.0,
    }
}

#[derive(Default)]
struct Andando {
    ordem: Destino,
    rota: Vec<Trecho>,
    proximo: usize,
    planejado_para: Vec3,
    /// Passos desde o último planejamento.
    idade: u32,
    /// Onde os pés estavam no último passo.
    pes: Vec3,
    ponto: usize,
    esperando: f32,
    chegou: bool,
    /// Início, fim, altura do arco, quanto já foi e quanto dura.
    saltando: Option<(Vec3, Vec3, f32, f32, f32)>,
}

/// O andamento de cada agente no Play.
#[derive(Resource, Default)]
pub struct Agentes(HashMap<Entity, Andando>);

impl Agentes {
    /// O que falta do caminho, para o editor desenhar.
    pub fn caminho(&self, objeto: Entity) -> Option<Vec<Vec3>> {
        let andando = self.0.get(&objeto)?;
        let resto = andando.rota.get(andando.proximo..)?;
        if resto.is_empty() {
            return None;
        }
        Some(
            std::iter::once(andando.pes)
                .chain(resto.iter().map(|t| t.ponto))
                .collect(),
        )
    }
}

pub fn limpar(jogo: Res<Jogo>, mut agentes: ResMut<Agentes>) {
    if !jogo.rodando() && !agentes.0.is_empty() {
        agentes.0.clear();
    }
}

type Objetos<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static NaCena,
        &'static Name,
        &'static mut Transform,
        &'static Tipo,
        Option<&'static Fisica>,
        Option<&'static Nav>,
    ),
>;

/// O que os outros agentes precisam saber de um, para desviar.
struct Vizinho {
    entidade: Entity,
    pes: Vec3,
    raio: f32,
}

/// Desvia de quem está perto e à frente: cada um passa pela própria direita.
fn desviar(eu: &Vizinho, passo: Vec2, outros: &[Vizinho]) -> Vec2 {
    let rapidez = passo.length();
    let rumo = passo.normalize_or_zero();
    let direita = Vec2::new(-rumo.y, rumo.x);
    let mut lado = Vec2::ZERO;
    let mut afastar = Vec2::ZERO;
    for o in outros {
        if o.entidade == eu.entidade || (o.pes.y - eu.pes.y).abs() > 1.0 {
            continue;
        }
        let ate = o.pes.xz() - eu.pes.xz();
        let distancia = ate.length();
        let folga = distancia - eu.raio - o.raio;
        if folga < 0.0 {
            // Um em cima do outro: cada um vai para um lado.
            let fora = ate.try_normalize().map_or_else(
                || {
                    if eu.entidade < o.entidade {
                        Vec2::X
                    } else {
                        -Vec2::X
                    }
                },
                |d| -d,
            );
            afastar += fora * (-folga).min(0.05);
        }
        if rapidez > 0.0 && folga < 1.0 && ate.dot(rumo) > 0.0 {
            let para = if ate.dot(direita) > 0.1 * distancia {
                -direita
            } else {
                direita
            };
            lado += para * (1.0 - folga.max(0.0));
        }
    }
    (rumo + lado * 1.5).normalize_or_zero() * rapidez + afastar
}

#[allow(clippy::too_many_arguments)]
pub fn mover(
    jogo: Res<Jogo>,
    passo: Res<Passo>,
    mapa: Res<MapaAtual>,
    mut mundo: ResMut<Mundo>,
    scripts: ResMut<Scripts>,
    mut agentes: ResMut<Agentes>,
    mut objetos: Objetos,
) {
    let Some(dt) = passo.0.filter(|_| !jogo.pausa_do_jogo) else {
        return;
    };
    let dt = dt * jogo.escala_do_tempo;
    let Some(mapa) = &mapa.0 else {
        return;
    };

    // Onde está cada um (os pés), e o que fecha ou encarece o caminho.
    let mut por_nome: HashMap<String, Vec3> = HashMap::new();
    let mut vizinhos = Vec::new();
    let mut extras = Extras::default();
    for (entidade, _, nome, transform, tipo, fisica, nav) in &objetos {
        let pes = transform.translation - Vec3::Y * altura_do_pe(tipo, fisica, transform.scale);
        por_nome.insert(nome.to_string(), pes);
        let Some(nav) = nav else {
            continue;
        };
        if let Some(agente) = &nav.agente {
            vizinhos.push(Vizinho {
                entidade,
                pes,
                raio: agente.raio,
            });
        }
        let ligado = mundo
            .estados
            .get(&entidade)
            .and_then(|e| e.variaveis.get("colisor_ligado"))
            .and_then(|v| v.as_bool().ok())
            .unwrap_or(true);
        if nav.obstaculo && ligado {
            extras
                .obstaculos
                .extend(obstaculos(tipo, &transform, fisica));
        }
        if let Some(custo) = nav.area {
            extras.areas.push((area_de(tipo, &transform), custo));
        }
    }
    for (_, _, nome, _, _, _, nav) in &objetos {
        let Some(salto) = nav.and_then(|n| n.salto.as_ref()) else {
            continue;
        };
        if let (Some(&de), Some(&ate)) = (por_nome.get(nome.as_str()), por_nome.get(&salto.ate)) {
            extras.saltos.push(Salto {
                de,
                ate,
                ida_e_volta: salto.ida_e_volta,
                altura: salto.altura,
            });
        }
    }
    mapa.definir_extras(extras);

    let mut ordenados: Vec<(u32, Entity)> = objetos
        .iter()
        .filter(|o| o.6.is_some_and(|n| n.agente.is_some()))
        .map(|o| (o.1.0, o.0))
        .collect();
    ordenados.sort();
    for (numero, entidade) in ordenados {
        let Ok((_, _, _, mut transform, tipo, fisica, Some(nav))) = objetos.get_mut(entidade)
        else {
            continue;
        };
        let Some(agente) = &nav.agente else {
            continue;
        };
        let estado = mundo.estados.entry(entidade).or_default();
        let ordem = estado
            .destino
            .clone()
            .unwrap_or_else(|| agente.destino.clone());
        let velocidade = estado
            .variaveis
            .get("velocidade_do_agente")
            .and_then(|v| v.as_float().ok())
            .map_or(agente.velocidade, |v| v as f32);
        let andando = agentes.0.entry(entidade).or_insert_with(|| Andando {
            ordem: ordem.clone(),
            ..default()
        });
        if andando.ordem != ordem {
            *andando = Andando {
                ordem: ordem.clone(),
                saltando: andando.saltando,
                ..default()
            };
        }
        let base = altura_do_pe(tipo, fisica, transform.scale);
        let no_personagem = fisica.is_some_and(|f| f.personagem.is_some());
        let mut pes = transform.translation - Vec3::Y * base;

        andando.pes = pes;
        // No meio de um salto, só o salto.
        if let Some((de, ate, arco, feito, dura)) = andando.saltando {
            let feito = (feito + dt).min(dura);
            let t = if dura > 0.0 { feito / dura } else { 1.0 };
            pes = de.lerp(ate, t) + Vec3::Y * arco * 4.0 * t * (1.0 - t);
            andando.saltando = (t < 1.0).then_some((de, ate, arco, feito, dura));
            transform.translation = pes + Vec3::Y * base;
            if no_personagem {
                estado.pedido.teleportar = true;
                estado.velocidade = Vec3::ZERO;
            }
            continue;
        }

        let alvo = match &andando.ordem {
            Destino::Parado => None,
            Destino::Objeto(nome) => por_nome.get(nome).copied(),
            Destino::Ponto(p) => Some(Vec3::from(*p) - Vec3::Y * base),
            Destino::Patrulha => {
                let total = agente.patrulha.len().max(1);
                agente
                    .patrulha
                    .get(andando.ponto % total)
                    .and_then(|nome| por_nome.get(nome))
                    .copied()
            }
        };
        let mut passo_xz = Vec2::ZERO;
        let mut altura_nova = pes.y;
        if let Some(alvo) = alvo {
            let de_lado = alvo.xz().distance(pes.xz());
            // O fim da rota vale como chegada quando o alvo fica fora da área.
            let parada = agente.parada.max(0.05);
            let chegou = de_lado <= parada && (alvo.y - pes.y).abs() < agente.altura;
            if chegou {
                if !andando.chegou {
                    andando.chegou = true;
                    andando.rota.clear();
                    andando.esperando = agente.espera;
                    scripts.pedir(Pedido::Chegou(entidade));
                } else if andando.ordem == Destino::Patrulha {
                    andando.esperando -= dt;
                    if andando.esperando <= 0.0 {
                        andando.ponto = (andando.ponto + 1) % agente.patrulha.len().max(1);
                        andando.chegou = false;
                    }
                }
            } else {
                andando.chegou = false;
                andando.idade += 1;
                let mudou = andando.planejado_para.distance(alvo) > 0.25;
                // Espaça o replanejamento e não faz todos no mesmo passo.
                let vencido = andando.idade >= 20 + numero % 5;
                if andando.proximo >= andando.rota.len() || mudou || vencido {
                    andando.rota = mapa
                        .rota(pes, alvo, agente.raio, agente.altura)
                        .unwrap_or_default();
                    andando.proximo = 0;
                    andando.planejado_para = alvo;
                    andando.idade = 0;
                }
                let mut resto = velocidade.max(0.0) * dt;
                let mut onde = pes;
                while resto > 0.0 {
                    let Some(trecho) = andando.rota.get(andando.proximo).copied() else {
                        break;
                    };
                    if let Some(arco) = trecho.salto {
                        let dura = (onde.distance(trecho.ponto) / velocidade.max(0.1)).max(0.3);
                        andando.saltando = Some((onde, trecho.ponto, arco, 0.0, dura));
                        andando.proximo += 1;
                        break;
                    }
                    let falta = trecho.ponto.xz() - onde.xz();
                    let comprimento = falta.length();
                    // No último trecho ele para antes de encostar no destino.
                    let ultimo = andando.proximo + 1 == andando.rota.len();
                    if ultimo {
                        resto = resto.min((onde.xz().distance(alvo.xz()) - parada * 0.9).max(0.0));
                    }
                    if comprimento <= resto {
                        onde = trecho.ponto;
                        resto -= comprimento;
                        andando.proximo += 1;
                    } else {
                        let fracao = resto / comprimento;
                        onde = onde.lerp(trecho.ponto, fracao);
                        resto = 0.0;
                    }
                }
                passo_xz = onde.xz() - pes.xz();
                altura_nova = onde.y;
            }
        }
        estado
            .variaveis
            .insert("chegou".into(), andando.chegou.into());

        if agente.desviar {
            let eu = Vizinho {
                entidade,
                pes,
                raio: agente.raio,
            };
            let desviado = desviar(&eu, passo_xz, &vizinhos);
            let destino = pes + Vec3::new(desviado.x, 0.0, desviado.y);
            // O desvio não pode jogar ninguém para fora do chão.
            if desviado != passo_xz && mapa.tem_chao(destino, agente.raio, agente.altura) {
                passo_xz = desviado;
            }
        }
        if passo_xz == Vec2::ZERO && altura_nova == pes.y {
            continue;
        }
        pes.x += passo_xz.x;
        pes.z += passo_xz.y;
        if no_personagem {
            // A altura é do Character Controller.
            transform.translation.x = pes.x;
            transform.translation.z = pes.z;
        } else {
            transform.translation = Vec3::new(pes.x, altura_nova + base, pes.z);
        }
        if agente.girar && passo_xz.length_squared() > 1e-8 {
            let rumo = Quat::from_rotation_y(passo_xz.x.atan2(passo_xz.y));
            transform.rotation = transform.rotation.slerp(rumo, (12.0 * dt).min(1.0));
        }
    }
}
