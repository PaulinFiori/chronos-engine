//! Fases grandes carregadas aos poucos: um objeto Trecho põe no jogo os
//! objetos de outra cena quando o alvo chega perto, e os tira quando ele se
//! afasta. O arquivo é lido fora do quadro, e os objetos entram em lotes.

#[cfg(test)]
mod testes;

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::PathBuf,
};

use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
    world_serialization::WorldAsset,
};

use crate::{
    cena::{self, NaCena, Objeto, Tipo},
    console::Console,
    jogo::{Jogo, PassoDoJogo},
    projeto::Projeto,
    scripts::Scripts,
};

/// Quantos objetos entram por passo do jogo.
const LOTE: usize = 100;

/// O alvo precisa passar do raio por esta fração para o trecho sair, senão
/// quem anda na borda o faz entrar e sair sem parar.
const FOLGA: f32 = 1.15;

enum Estado {
    /// Fora do jogo.
    Fora,
    Lendo(Task<Result<Vec<Objeto>, String>>),
    Entrando {
        fila: Vec<Objeto>,
        primeiro: u32,
        proximo: usize,
    },
    Dentro,
    /// Lido e com os modelos carregando, antes de o alvo chegar (G27).
    Pronto {
        fila: Vec<Objeto>,
        /// Segura os modelos na memória até o trecho entrar ou ficar longe.
        _modelos: Vec<Handle<WorldAsset>>,
    },
    /// O arquivo não presta: não tenta de novo neste Play.
    Ruim,
}

struct Trecho {
    arquivo: String,
    estado: Estado,
    /// Os objetos postos, com a posição de cada um no arquivo.
    postos: Vec<(usize, Entity)>,
    /// Os que sumiram enquanto ele estava dentro: não voltam.
    destruidos: BTreeSet<usize>,
}

impl Default for Trecho {
    fn default() -> Self {
        Self {
            arquivo: String::new(),
            estado: Estado::Fora,
            postos: Vec::new(),
            destruidos: BTreeSet::new(),
        }
    }
}

/// Os trechos do Play.
#[derive(Resource, Default)]
pub struct Trechos {
    lista: HashMap<Entity, Trecho>,
    /// Pedidos dos scripts: nome do objeto e se deve estar dentro.
    pub forcados: HashMap<String, bool>,
    /// Muda quando um trecho entra ou sai, para a navegação refazer a área.
    pub versao: u32,
}

impl Trechos {
    /// Se todos os objetos do trecho com este objeto já entraram.
    #[cfg(test)]
    pub fn dentro(&self, objeto: Entity) -> bool {
        matches!(
            self.lista.get(&objeto).map(|t| &t.estado),
            Some(Estado::Dentro)
        )
    }
}

/// Os objetos de um trecho, sem a câmera e o Sol da cena dele (quem vale é o
/// da cena aberta), deslocados para a posição do Trecho.
fn ler(caminho: PathBuf, deslocamento: Vec3) -> Result<Vec<Objeto>, String> {
    let objetos = cena::ler_objetos(&caminho)?.objetos;
    let sai = |o: &Objeto| matches!(o.tipo, Tipo::Camera | Tipo::Sol { .. });
    // Um trecho dentro de outro não carrega: evita uma cadeia sem fim.
    let sai = |o: &Objeto| sai(o) || matches!(o.tipo, Tipo::Trecho { .. });
    // A posição de cada um na lista sem os que saíram.
    let mut novo_indice = Vec::with_capacity(objetos.len());
    let mut ficam = 0u32;
    for objeto in &objetos {
        novo_indice.push((!sai(objeto)).then_some(ficam));
        ficam += u32::from(!sai(objeto));
    }
    Ok(objetos
        .into_iter()
        .filter(|o| !sai(o))
        .map(|mut o| {
            o.pai = o.pai.and_then(|p| novo_indice[p as usize]);
            o.posicao = (Vec3::from(o.posicao) + deslocamento).into();
            o
        })
        .collect())
}

/// Dá aos objetos nomes livres e aponta juntas e eventos entre eles.
fn renomear(objetos: &mut [Objeto], ocupados: &mut BTreeSet<String>) {
    let mut nomes = HashMap::new();
    for objeto in objetos.iter() {
        let mut novo = objeto.nome.clone();
        let mut n = 1;
        while !ocupados.insert(novo.clone()) {
            n += 1;
            novo = format!("{} {n}", objeto.nome);
        }
        nomes.insert(objeto.nome.clone(), novo);
    }
    for objeto in objetos {
        objeto.nome = nomes[&objeto.nome].clone();
        for junta in objeto.fisica.iter_mut().flat_map(|f| &mut f.juntas) {
            if let Some(novo) = junta.com.as_ref().and_then(|c| nomes.get(c)) {
                junta.com = Some(novo.clone());
            }
        }
        for ligacao in objeto.logica.iter_mut().flat_map(|l| &mut l.eventos) {
            if let Some(novo) = nomes.get(&ligacao.alvo) {
                ligacao.alvo = novo.clone();
            }
        }
    }
}

#[derive(SystemParam)]
pub struct Mundo<'w, 's> {
    objetos: Query<
        'w,
        's,
        (
            Entity,
            &'static Name,
            &'static Transform,
            &'static Tipo,
            &'static NaCena,
        ),
    >,
}

/// Até quantas vezes o raio o trecho vai sendo lido e carregado de antemão.
const ANTECIPA: f32 = 1.6;

/// Pede os modelos do trecho antes, para não engasgar quando ele entrar.
fn pedir_modelos(servidor: &AssetServer, fila: &[Objeto]) -> Vec<Handle<WorldAsset>> {
    let mut arquivos = BTreeSet::new();
    for objeto in fila {
        if let Tipo::Modelo { arquivo } = &objeto.tipo {
            arquivos.insert(arquivo.as_str());
        }
    }
    arquivos
        .into_iter()
        .map(|a| cena::carregar_cena_do_modelo(servidor, a))
        .collect()
}

pub fn atualizar(
    mut commands: Commands,
    jogo: Res<Jogo>,
    projeto: Res<Projeto>,
    mundo: Mundo,
    mut trechos: ResMut<Trechos>,
    mut scripts: ResMut<Scripts>,
    mut console: ResMut<Console>,
    servidor: Option<Res<AssetServer>>,
) {
    if !jogo.rodando() || jogo.pausa_do_jogo {
        return;
    }
    let comecando = jogo.comecando();
    let trechos = &mut *trechos;
    // Quem sumiu (a cena trocou) leva o registro junto.
    trechos.lista.retain(|e, _| mundo.objetos.contains(*e));
    let camera = mundo
        .objetos
        .iter()
        .find(|o| *o.3 == Tipo::Camera)
        .map(|o| o.2.translation);
    let mut ocupados: Option<BTreeSet<String>> = None;
    let vivos: HashSet<Entity> = mundo.objetos.iter().map(|o| o.0).collect();
    let mut vagas = LOTE;

    for (entidade, nome, transform, tipo, _) in &mundo.objetos {
        let Tipo::Trecho {
            cena: arquivo,
            raio,
            alvo,
        } = tipo
        else {
            continue;
        };
        let trecho = trechos.lista.entry(entidade).or_default();
        let posicao = if alvo.is_empty() {
            camera
        } else {
            mundo
                .objetos
                .iter()
                .find(|o| o.1.as_str() == alvo)
                .map(|o| o.2.translation)
        };
        let distancia = posicao.map(|p| p.xz().distance(transform.translation.xz()));
        let fora = matches!(trecho.estado, Estado::Fora);
        let limite = if fora { *raio } else { *raio * FOLGA };
        let forcado = trechos.forcados.get(nome.as_str()).copied();
        let quer = forcado.unwrap_or_else(|| distancia.is_some_and(|d| d <= limite));
        // Perto o bastante para ir preparando, sem pôr nada na cena.
        let perto = !quer && forcado.is_none() && distancia.is_some_and(|d| d <= *raio * ANTECIPA);
        let posto = matches!(trecho.estado, Estado::Entrando { .. } | Estado::Dentro);

        if !quer && (posto || !perto) {
            if !posto {
                if !matches!(trecho.estado, Estado::Ruim) {
                    trecho.estado = Estado::Fora;
                }
                continue;
            }
            for (indice, objeto) in trecho.postos.drain(..) {
                if vivos.contains(&objeto) {
                    commands.entity(objeto).despawn();
                } else {
                    trecho.destruidos.insert(indice);
                }
            }
            trecho.estado = Estado::Fora;
            trechos.versao += 1;
            continue;
        }

        if matches!(trecho.estado, Estado::Fora) {
            trecho.arquivo = arquivo.clone();
            let caminho = projeto.raiz.join(arquivo);
            let onde = transform.translation;
            let tarefa =
                AsyncComputeTaskPool::get_or_init(default).spawn(async move { ler(caminho, onde) });
            trecho.estado = Estado::Lendo(tarefa);
        }
        if let Estado::Lendo(tarefa) = &mut trecho.estado {
            // No primeiro passo o chão precisa existir: espera o arquivo.
            let lido = if comecando && quer {
                Some(block_on(tarefa))
            } else {
                block_on(poll_once(tarefa))
            };
            match lido {
                None => {}
                Some(Err(erro)) => {
                    console.escrever(format!("Erro no trecho {}: {erro}", trecho.arquivo));
                    trecho.estado = Estado::Ruim;
                }
                Some(Ok(fila)) => {
                    let _modelos = servidor
                        .as_deref()
                        .map_or_else(Vec::new, |s| pedir_modelos(s, &fila));
                    trecho.estado = Estado::Pronto { fila, _modelos };
                }
            }
        }
        if quer && let Estado::Pronto { fila, .. } = &mut trecho.estado {
            let mut fila = std::mem::take(fila);
            let ocupados = ocupados
                .get_or_insert_with(|| mundo.objetos.iter().map(|o| o.1.to_string()).collect());
            renomear(&mut fila, ocupados);
            let primeiro = scripts.proximo_numero;
            scripts.proximo_numero += fila.len() as u32;
            for objeto in &mut fila {
                objeto.pai = objeto.pai.map(|p| primeiro + p);
            }
            trecho.estado = Estado::Entrando {
                fila,
                primeiro,
                proximo: 0,
            };
        }
        if let Estado::Entrando {
            fila,
            primeiro,
            proximo,
        } = &mut trecho.estado
        {
            let quantos = if comecando { fila.len() } else { vagas };
            let ate = (*proximo + quantos).min(fila.len());
            vagas = vagas.saturating_sub(ate - *proximo);
            for (i, obj) in fila.iter().enumerate().take(ate).skip(*proximo) {
                if trecho.destruidos.contains(&i) {
                    continue;
                }
                let novo = cena::criar(&mut commands, *primeiro + i as u32, obj.clone());
                trecho.postos.push((i, novo));
            }
            *proximo = ate;
            if ate == fila.len() {
                trecho.estado = Estado::Dentro;
                trechos.versao += 1;
            }
        }
    }
}

/// No Parar não sobra registro: os objetos somem com a restauração da cena.
fn limpar(jogo: Res<Jogo>, mut trechos: ResMut<Trechos>) {
    if !jogo.rodando() && (!trechos.lista.is_empty() || !trechos.forcados.is_empty()) {
        trechos.lista.clear();
        trechos.forcados.clear();
    }
}

pub struct TrechosPlugin;

impl Plugin for TrechosPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Trechos>()
            .add_systems(FixedUpdate, atualizar.before(PassoDoJogo))
            .add_systems(Update, limpar);
    }
}
