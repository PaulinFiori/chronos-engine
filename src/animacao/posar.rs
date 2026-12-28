//! O que mexe nos modelos da tela: os grafos de animação (com uma máscara por
//! camada), a raiz parada no lugar e os objetos presos a ossos.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use bevy::{
    animation::{AnimatedBy, AnimationTargetId},
    gltf::Gltf,
    prelude::*,
};
use serde::{Deserialize, Serialize};

use super::{
    Animacao, Animados, Clipes, DoModelo, Parte, Previa, QUADROS, Raizes, Tocadores, lista_de,
    modelo_de, quadros_de, raiz,
};
use crate::{
    cena::{self, NaCena, Tipo},
    console::Console,
    jogo::Jogo,
    parentesco::Pai,
    projeto::Projeto,
};

/// Um grafo: os nós da base e, por camada, os que só mexem nos ossos dela.
struct Grafo {
    grafo: Handle<AnimationGraph>,
    base: Vec<AnimationNodeIndex>,
    camadas: Vec<Vec<AnimationNodeIndex>>,
}

/// Os modelos que estão carregando e os grafos prontos.
#[derive(Resource, Default)]
pub struct Grafos {
    pedidos: HashMap<String, Handle<Gltf>>,
    /// As animações de cada arquivo.
    prontos: HashMap<String, Vec<Handle<AnimationClip>>>,
    /// Por arquivo e ossos das camadas.
    grafos: HashMap<(String, Vec<String>), Arc<Grafo>>,
}

/// A posição de um osso como veio do arquivo.
#[derive(Component)]
pub struct PoseOriginal(Transform);

/// Um `AnimationPlayer` cujos ossos a engine já mexeu.
#[derive(Component)]
pub struct Posado;

/// O objeto já foi posto no osso pelo menos uma vez. Até lá ele está na origem,
/// e a física não o monta.
#[derive(Component)]
pub struct NoLugar;

/// Prende o objeto a um osso do modelo que é o pai dele (a arma na mão, ou uma
/// caixa de dano).
#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct NoOsso {
    pub osso: String,
    /// Em relação ao osso, em unidades do mundo.
    pub posicao: (f32, f32, f32),
    /// Graus, ordem YXZ.
    pub giro: (f32, f32, f32),
}

#[allow(clippy::too_many_arguments)]
pub fn carregar(
    objetos: Query<(&Tipo, Option<&Animacao>), With<NaCena>>,
    servidor: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    animacoes: Res<Assets<AnimationClip>>,
    projeto: Res<Projeto>,
    mut grafos: ResMut<Grafos>,
    mut clipes: ResMut<Clipes>,
    mut raizes: ResMut<Raizes>,
    mut console: ResMut<Console>,
    mut mudancas: MessageReader<AssetEvent<Gltf>>,
) {
    // Um modelo relido do disco pode ter outras animações.
    for mudanca in mudancas.read() {
        if let AssetEvent::Modified { id } = mudanca {
            let relidos: Vec<String> = grafos
                .pedidos
                .iter()
                .filter(|(_, h)| h.id() == *id)
                .map(|(arquivo, _)| arquivo.clone())
                .collect();
            for arquivo in relidos {
                grafos.prontos.remove(&arquivo);
                grafos.grafos.retain(|(a, _), _| *a != arquivo);
                clipes.0.remove(&arquivo);
                raizes.0.remove(&arquivo);
            }
        }
    }
    for (tipo, animacao) in &objetos {
        let Some(arquivo) = modelo_de(tipo) else {
            continue;
        };
        // O caminho da raiz só se lê para quem o usa.
        if animacao.is_some_and(|a| a.movimento_da_raiz) && !raizes.0.contains_key(arquivo) {
            let trilhos = raiz::ler(&projeto.raiz.join(arquivo)).unwrap_or_else(|erro| {
                console.escrever(format!("Movimento da raiz em {arquivo}: {erro}"));
                Vec::new()
            });
            raizes.0.insert(arquivo.to_string(), Arc::new(trilhos));
        }
        if grafos.prontos.contains_key(arquivo) {
            continue;
        }
        let handle = grafos
            .pedidos
            .entry(arquivo.to_string())
            .or_insert_with(|| cena::carregar_gltf(&servidor, arquivo))
            .clone();
        let Some(gltf) = gltfs.get(&handle) else {
            continue;
        };
        let mut modelo = Vec::new();
        for (i, clipe) in gltf.animations.iter().enumerate() {
            let Some(animacao) = animacoes.get(clipe) else {
                break;
            };
            let nome = gltf
                .named_animations
                .iter()
                .find(|(_, h)| h.id() == clipe.id())
                .map_or_else(|| format!("Animação {}", i + 1), |(n, _)| n.to_string());
            modelo.push(DoModelo {
                nome,
                duracao: animacao.duration(),
            });
        }
        if modelo.len() != gltf.animations.len() {
            continue;
        }
        grafos
            .prontos
            .insert(arquivo.to_string(), gltf.animations.clone());
        clipes.0.insert(arquivo.to_string(), Arc::new(modelo));
    }
}

/// Os nomes dos ossos de um modelo, para as listas do editor.
pub fn ossos_de(
    modelo: Entity,
    filhos: &Query<&Children>,
    nomes: &Query<&Name, (With<AnimationTargetId>, Without<NaCena>)>,
) -> Vec<String> {
    let mut fila = vec![modelo];
    let mut achados = Vec::new();
    while let Some(atual) = fila.pop() {
        fila.extend(filhos.get(atual).into_iter().flatten().copied());
        if let Ok(nome) = nomes.get(atual) {
            achados.push(nome.to_string());
        }
    }
    achados.sort();
    achados.dedup();
    achados
}

/// Monta o grafo, pondo cada osso no grupo das camadas que o alcançam.
fn montar(
    clipes: &[Handle<AnimationClip>],
    ossos: &[(AnimationTargetId, u32)],
    camadas: usize,
    ativos: &mut Assets<AnimationGraph>,
) -> Grafo {
    let mut grafo = AnimationGraph::new();
    let raiz = grafo.root;
    let base = clipes
        .iter()
        .map(|c| grafo.add_clip(c.clone(), 1.0, raiz))
        .collect();
    let camadas = (0..camadas)
        .map(|camada| {
            // Fora da camada ficam os grupos sem o bit dela.
            let mascara = (0..1u64 << camadas)
                .filter(|grupo| grupo & (1 << camada) == 0)
                .fold(0u64, |m, grupo| m | 1 << grupo);
            clipes
                .iter()
                .map(|c| grafo.add_clip_with_mask(c.clone(), mascara, 1.0, raiz))
                .collect()
        })
        .collect();
    for &(alvo, grupo) in ossos {
        grafo.add_target_to_mask_group(alvo, grupo);
    }
    Grafo {
        grafo: ativos.add(grafo),
        base,
        camadas,
    }
}

/// Mais que isso não cabe nos 64 grupos de máscara.
pub const MAXIMO_DE_CAMADAS: usize = 5;

/// Cada osso do modelo e o grupo dele. `None` enquanto o modelo não apareceu.
fn grupos_dos_ossos(
    modelo: Entity,
    ossos_das_camadas: &[String],
    filhos: &Query<&Children>,
    nos: &Query<(Option<&Name>, Option<&AnimationTargetId>)>,
) -> Option<Vec<(AnimationTargetId, u32)>> {
    let mut saida = Vec::new();
    let mut fila = vec![(modelo, 0u32)];
    while let Some((atual, mut grupo)) = fila.pop() {
        if let Ok((nome, alvo)) = nos.get(atual) {
            for (i, osso) in ossos_das_camadas.iter().enumerate() {
                if nome.is_some_and(|n| n.as_str() == osso) && atual != modelo {
                    grupo |= 1 << i;
                }
            }
            if let Some(&alvo) = alvo {
                saida.push((alvo, grupo));
            }
        }
        fila.extend(filhos.get(atual).into_iter().flatten().map(|&f| (f, grupo)));
    }
    (!saida.is_empty()).then_some(saida)
}

/// Leva cada modelo ao ponto da animação que ele deve mostrar.
#[allow(clippy::too_many_arguments)]
pub fn posar(
    mut commands: Commands,
    jogo: Res<Jogo>,
    tempo: Res<Time>,
    clipes: Res<Clipes>,
    mut grafos: ResMut<Grafos>,
    mut ativos: ResMut<Assets<AnimationGraph>>,
    tocadores: Res<Tocadores>,
    mut previa: ResMut<Previa>,
    objetos: Animados,
    filhos: Query<&Children>,
    nos: Query<(Option<&Name>, Option<&AnimationTargetId>)>,
    mut players: Query<(
        &mut AnimationPlayer,
        Option<&AnimationGraphHandle>,
        Has<Posado>,
    )>,
    alvos: Query<(Entity, &AnimatedBy), With<AnimationTargetId>>,
    mut ossos: Query<(&mut Transform, Option<&PoseOriginal>)>,
) {
    let padrao = Animacao::default();
    for (entidade, _, _, tipo, animacao) in &objetos {
        let Some(arquivo) = modelo_de(tipo) else {
            continue;
        };
        let animacao = animacao.unwrap_or(&padrao);
        let Some((lista, do_arquivo)) = lista_de(tipo, animacao, &clipes) else {
            continue;
        };
        let ossos_das_camadas: Vec<String> = animacao
            .camadas
            .iter()
            .take(MAXIMO_DE_CAMADAS)
            .map(|c| c.osso.clone())
            .collect();
        let chave = (arquivo.to_string(), ossos_das_camadas);
        let grafo = match grafos.grafos.get(&chave) {
            Some(grafo) => grafo.clone(),
            None => {
                let Some(prontos) = grafos.prontos.get(arquivo) else {
                    continue;
                };
                let grupos = if chave.1.is_empty() {
                    Vec::new()
                } else {
                    let Some(grupos) = grupos_dos_ossos(entidade, &chave.1, &filhos, &nos) else {
                        continue;
                    };
                    grupos
                };
                let grafo = Arc::new(montar(prontos, &grupos, chave.1.len(), &mut ativos));
                grafos.grafos.insert(chave, grafo.clone());
                grafo
            }
        };
        let parada = |indice: usize, segundos: f32| Parte {
            camada: None,
            indice,
            segundos,
            total: segundos,
            repete: false,
            peso: 1.0,
        };
        let pose = if jogo.rodando() {
            tocadores
                .0
                .get(&entidade)
                .map_or_else(Vec::new, |t| t.partes(animacao, &lista))
        } else if previa.entidade == Some(entidade)
            && let Some(i) = lista.iter().position(|c| c.nome == previa.clipe)
        {
            if previa.tocando {
                let velocidade = animacao.clipes.get(&previa.clipe).map(|c| c.velocidade);
                let total = quadros_de(lista[i].duracao) as f32;
                let quadro =
                    previa.quadro + tempo.delta_secs() * velocidade.unwrap_or(1.0) * QUADROS as f32;
                previa.quadro = quadro % total;
            }
            vec![parada(i, previa.quadro / QUADROS as f32)]
        } else {
            // Parado, o editor mostra o começo da animação inicial.
            let inicial = animacao.inicial.as_ref().map(|nome| {
                let mistura = animacao.misturas.get(nome);
                mistura
                    .and_then(|m| m.pontos.first())
                    .map_or(nome, |p| &p.1)
            });
            lista
                .iter()
                .position(|c| Some(&c.nome) == inicial)
                .map_or_else(Vec::new, |i| vec![parada(i, 0.0)])
        };
        // As animações do editor não passam pelo modelo.
        let pose: Vec<(AnimationNodeIndex, f32, f32)> = pose
            .iter()
            .filter(|p| p.indice < do_arquivo)
            .filter_map(|p| {
                let nos = match p.camada {
                    None => &grafo.base,
                    Some(c) => grafo.camadas.get(c)?,
                };
                Some((*nos.get(p.indice)?, p.segundos, p.peso))
            })
            .collect();

        let mut fila = vec![entidade];
        while let Some(atual) = fila.pop() {
            fila.extend(filhos.get(atual).into_iter().flatten().copied());
            let Ok((mut player, usado, posado)) = players.get_mut(atual) else {
                continue;
            };
            if usado.is_none_or(|u| u.0 != grafo.grafo) {
                commands
                    .entity(atual)
                    .insert(AnimationGraphHandle(grafo.grafo.clone()));
                player.stop_all();
            }
            if pose.is_empty() {
                // Sem animação, os ossos voltam ao que o arquivo diz.
                if posado {
                    player.stop_all();
                    for (osso, _) in alvos.iter().filter(|(_, por)| por.0 == atual) {
                        if let Ok((mut transform, Some(original))) = ossos.get_mut(osso) {
                            *transform = original.0;
                        }
                    }
                    commands.entity(atual).remove::<Posado>();
                }
                continue;
            }
            if !posado {
                for (osso, _) in alvos.iter().filter(|(_, por)| por.0 == atual) {
                    if let Ok((transform, None)) = ossos.get(osso) {
                        commands.entity(osso).insert(PoseOriginal(*transform));
                    }
                }
                commands.entity(atual).insert(Posado);
            }
            let usados: HashSet<AnimationNodeIndex> = pose.iter().map(|p| p.0).collect();
            let sobram: Vec<AnimationNodeIndex> = player
                .playing_animations()
                .map(|(no, _)| *no)
                .filter(|no| !usados.contains(no))
                .collect();
            for no in sobram {
                player.stop(no);
            }
            for &(no, segundos, peso) in &pose {
                player
                    .play(no)
                    .set_seek_time(segundos)
                    .set_weight(peso)
                    .pause();
            }
        }
    }
}

/// Com o movimento da raiz, o osso fica no lugar: quem anda é o objeto.
pub fn prender_raiz(
    raizes: Res<Raizes>,
    objetos: Animados,
    filhos: Query<&Children>,
    mut ossos: Query<(&Name, &mut Transform), With<AnimationTargetId>>,
) {
    for (entidade, _, _, tipo, animacao) in &objetos {
        if !animacao.is_some_and(|a| a.movimento_da_raiz) {
            continue;
        }
        let Some(trilho) = modelo_de(tipo)
            .and_then(|m| raizes.0.get(m))
            .and_then(|t| t.iter().flatten().next())
        else {
            continue;
        };
        let mut fila = vec![entidade];
        while let Some(atual) = fila.pop() {
            fila.extend(filhos.get(atual).into_iter().flatten().copied());
            if let Ok((nome, mut transform)) = ossos.get_mut(atual)
                && nome.as_str() == trilho.osso
            {
                transform.translation = trilho.parado(transform.translation);
            }
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct AlvosOssos<'w, 's> {
    lugar: Query<'w, 's, (), With<NoLugar>>,
    filhos: Query<'w, 's, &'static Children>,
    acima: Query<'w, 's, &'static ChildOf>,
    nomes: Query<'w, 's, &'static Name>,
    modelos: Query<'w, 's, (Entity, &'static NaCena)>,
    presos: Query<'w, 's, (Entity, &'static Pai, &'static NoOsso)>,
    transforms: Query<'w, 's, &'static mut Transform>,
}

/// Leva quem está preso a um osso até ele. A pose é a do último quadro de tela.
pub fn seguir_ossos(
    mut commands: Commands,
    jogo: Res<Jogo>,
    previa: Res<Previa>,
    alvos: AlvosOssos,
) {
    let AlvosOssos {
        lugar,
        filhos,
        acima,
        nomes,
        modelos,
        presos,
        mut transforms,
    } = alvos;
    // A prévia tocando mudaria a cena a cada quadro, e o desfazer com ela.
    if !jogo.rodando() && previa.tocando {
        return;
    }
    for (entidade, pai, preso) in &presos {
        let Some((modelo, _)) = modelos.iter().find(|(_, n)| n.0 == pai.numero) else {
            continue;
        };
        let mut fila = vec![modelo];
        let mut osso = None;
        while let Some(atual) = fila.pop() {
            if atual != modelo && nomes.get(atual).is_ok_and(|n| n.as_str() == preso.osso) {
                osso = Some(atual);
                break;
            }
            fila.extend(filhos.get(atual).into_iter().flatten().copied());
        }
        let Some(osso) = osso else {
            continue;
        };
        // O `GlobalTransform` ainda é o do quadro anterior: compõe a cadeia.
        let mut mundo = Transform::IDENTITY;
        let mut atual = Some(osso);
        while let Some(e) = atual {
            if let Ok(t) = transforms.get(e) {
                mundo = t.mul_transform(mundo);
            }
            atual = acima.get(e).ok().map(ChildOf::parent);
        }
        let g = preso.giro;
        let giro = Quat::from_euler(
            EulerRot::YXZ,
            g.1.to_radians(),
            g.0.to_radians(),
            g.2.to_radians(),
        );
        let Ok(mut transform) = transforms.get_mut(entidade) else {
            continue;
        };
        let novo = Transform {
            translation: mundo.translation + mundo.rotation * Vec3::from(preso.posicao),
            rotation: mundo.rotation * giro,
            scale: transform.scale,
        };
        transform.set_if_neq(novo);
        if !lugar.contains(entidade) {
            commands.entity(entidade).try_insert(NoLugar);
        }
    }
}
