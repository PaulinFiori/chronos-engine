//! Prefabs: um objeto (com o que está dentro) guardado em arquivo, e as cópias
//! ligadas a ele. O arquivo tem o formato da cena, sem câmera, com a raiz
//! primeiro. Cada objeto leva a sua `parte`, que não muda entre as versões.
//!
//! A posição e o giro da raiz são de cada cópia. O resto, medido a partir da
//! raiz, é do prefab: alterar numa cópia e salvar pergunta se as outras mudam.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
};

use bevy::prelude::*;

use crate::{
    animacao::{Animacao, NoOsso},
    audio::Audio,
    cena::{self, Cena, DoPrefab, Instantaneo, Objeto, Tipo, posicionar, transform_de},
    fisica::Fisica,
    logica::Logica,
    navegacao::Nav,
    particulas::Particulas,
    projeto::{Item, Projeto},
    rede::comp::NaRede,
    visual::Visual,
};

/// Uma cena em memória: o número de cada objeto, e `pai` apontando para ele.
pub type Lista = Vec<(u32, Objeto)>;

pub fn lista_de(cena: &Cena) -> Lista {
    (0..).zip(cena.objetos.iter().cloned()).collect()
}

/// A raiz de uma cópia e o que está dentro dela, o pai sempre antes do filho.
#[derive(Debug, Clone, PartialEq)]
pub struct Instancia {
    pub arquivo: String,
    pub numeros: Vec<u32>,
}

impl Instancia {
    pub fn raiz(&self) -> u32 {
        self.numeros[0]
    }
}

fn e_raiz(objeto: &Objeto) -> bool {
    objeto.prefab.as_ref().is_some_and(|p| p.parte == 0)
}

/// `raiz` e os descendentes. A câmera fica de fora; `parar` corta um ramo.
fn ramo(lista: &Lista, raiz: u32, parar: impl Fn(&Objeto) -> bool) -> Vec<u32> {
    let mut numeros = vec![raiz];
    let mut i = 0;
    while i < numeros.len() {
        let pai = numeros[i];
        for (numero, objeto) in lista {
            if objeto.pai == Some(pai)
                && objeto.tipo != Tipo::Camera
                && !parar(objeto)
                && !numeros.contains(numero)
            {
                numeros.push(*numero);
            }
        }
        i += 1;
    }
    numeros
}

/// `raiz`, seus descendentes diretos e as raízes de prefabs aninhados dentro
/// dela (sem entrar nos filhos internos desses prefabs aninhados).
fn ramo_da_instancia(lista: &Lista, raiz: u32) -> Vec<u32> {
    let mut numeros = vec![raiz];
    let mut i = 0;
    while i < numeros.len() {
        let pai = numeros[i];
        if pai != raiz && objeto_de(lista, pai).is_some_and(e_raiz) {
            i += 1;
            continue;
        }
        for (numero, objeto) in lista {
            if objeto.pai == Some(pai) && objeto.tipo != Tipo::Camera && !numeros.contains(numero) {
                numeros.push(*numero);
            }
        }
        i += 1;
    }
    numeros
}

pub fn instancias(lista: &Lista) -> Vec<Instancia> {
    lista
        .iter()
        .filter(|(_, o)| e_raiz(o))
        .filter_map(|(numero, o)| {
            Some(Instancia {
                arquivo: o.prefab.as_ref()?.arquivo.clone(),
                numeros: ramo_da_instancia(lista, *numero),
            })
        })
        .collect()
}

/// Profundidade na árvore de pais (usada para perguntar dos prefabs internos antes dos externos).
fn profundidade_na_arvore(lista: &Lista, mut numero: u32) -> usize {
    let mut prof = 0;
    for _ in 0..lista.len() {
        let Some(pai) = objeto_de(lista, numero).and_then(|o| o.pai) else {
            break;
        };
        numero = pai;
        prof += 1;
    }
    prof
}

/// Uma parte do prefab, com o `Transform` medido a partir da raiz.
#[derive(Debug, Clone)]
pub struct Parte {
    pai: Option<u32>,
    nome: String,
    relativo: Transform,
    tipo: Tipo,
    material: Option<String>,
    scripts: Vec<String>,
    /// Juntas com outra parte guardam `#` e o número dela no lugar do nome.
    fisica: Option<Fisica>,
    audio: Option<Audio>,
    /// Como nas juntas, o alvo de um evento para outra parte vira `#` e o número.
    logica: Option<Logica>,
    animacao: Option<Animacao>,
    particulas: Option<Particulas>,
    visual: Option<Visual>,
    no_osso: Option<NoOsso>,
    navegacao: Option<Nav>,
    rede: Option<NaRede>,
    /// Quando esta parte é a raiz de um prefab aninhado: arquivo e modelo dele.
    aninhado: Option<(String, Modelo)>,
}

/// As partes, pelo número. A raiz é a 0.
pub type Modelo = BTreeMap<u32, Parte>;

fn objeto_de(lista: &Lista, numero: u32) -> Option<&Objeto> {
    lista
        .iter()
        .find(|item| item.0 == numero)
        .map(|item| &item.1)
}

/// O número de parte de cada objeto da cópia. Quem ainda não tem (ou repete o
/// de outro) recebe um a partir de `proximo`.
fn partes(lista: &Lista, instancia: &Instancia, mut proximo: u32) -> Vec<(u32, u32)> {
    let mut usadas = HashSet::new();
    instancia
        .numeros
        .iter()
        .filter_map(|&numero| {
            let objeto = objeto_de(lista, numero)?;
            let parte = if numero == instancia.raiz() {
                usadas.insert(0);
                0
            } else if e_raiz(objeto) {
                objeto
                    .prefab
                    .as_ref()
                    .and_then(|p| p.no_pai)
                    .filter(|p| usadas.insert(*p))
                    .unwrap_or_else(|| {
                        while !usadas.insert(proximo) {
                            proximo += 1;
                        }
                        proximo
                    })
            } else {
                objeto
                    .prefab
                    .as_ref()
                    .filter(|p| p.arquivo == instancia.arquivo)
                    .map(|p| p.parte)
                    .filter(|p| usadas.insert(*p))
                    .unwrap_or_else(|| {
                        while !usadas.insert(proximo) {
                            proximo += 1;
                        }
                        proximo
                    })
            };
            Some((numero, parte))
        })
        .collect()
}

/// Maior número de parte que aparece na cópia, mais um.
fn depois_de(lista: &Lista, instancia: &Instancia) -> u32 {
    instancia
        .numeros
        .iter()
        .filter_map(|&n| {
            let o = objeto_de(lista, n)?;
            let p = o.prefab.as_ref()?;
            if n != instancia.raiz() && e_raiz(o) {
                p.no_pai.map(|v| v + 1)
            } else if p.arquivo == instancia.arquivo {
                Some(p.parte + 1)
            } else {
                None
            }
        })
        .max()
        .unwrap_or(1)
}

/// A cópia como está na cena.
pub fn modelo(lista: &Lista, instancia: &Instancia, proximo: u32) -> Modelo {
    let proximo = proximo.max(depois_de(lista, instancia));
    let partes = partes(lista, instancia, proximo);
    let de_numero: HashMap<u32, u32> = partes.iter().copied().collect();
    let parte_do_nome: HashMap<&str, u32> = partes
        .iter()
        .filter_map(|&(n, p)| Some((objeto_de(lista, n)?.nome.as_str(), p)))
        .collect();
    let Some(raiz) = objeto_de(lista, instancia.raiz()).map(transform_de) else {
        return Modelo::new();
    };
    let inverso = raiz.rotation.inverse();
    partes
        .iter()
        .filter_map(|&(numero, parte)| {
            let objeto = objeto_de(lista, numero)?;
            let atual = transform_de(objeto);
            let relativo = Transform {
                translation: inverso * (atual.translation - raiz.translation),
                rotation: inverso * atual.rotation,
                scale: atual.scale,
            };
            let mut fisica = objeto.fisica.clone();
            for junta in fisica.iter_mut().flat_map(|f| &mut f.juntas) {
                if let Some(&p) = junta.com.as_deref().and_then(|n| parte_do_nome.get(n)) {
                    junta.com = Some(format!("#{p}"));
                }
            }
            let mut logica = objeto.logica.clone();
            for ligacao in logica.iter_mut().flat_map(|l| &mut l.eventos) {
                if let Some(&p) = parte_do_nome.get(ligacao.alvo.as_str()) {
                    ligacao.alvo = format!("#{p}");
                }
            }
            let parte_do_pai = objeto
                .pai
                .filter(|_| numero != instancia.raiz())
                .and_then(|p| de_numero.get(&p).copied());
            let aninhado = if numero != instancia.raiz() && e_raiz(objeto) {
                objeto.prefab.as_ref().map(|p| {
                    let sub_inst = Instancia {
                        arquivo: p.arquivo.clone(),
                        numeros: ramo_da_instancia(lista, numero),
                    };
                    (p.arquivo.clone(), modelo(lista, &sub_inst, 0))
                })
            } else {
                None
            };
            let dados = Parte {
                pai: parte_do_pai,
                nome: objeto.nome.clone(),
                relativo,
                tipo: objeto.tipo.clone(),
                material: objeto.material.clone(),
                scripts: objeto.scripts.clone(),
                fisica,
                audio: objeto.audio.clone(),
                logica,
                animacao: objeto.animacao.clone(),
                particulas: objeto.particulas.clone(),
                visual: objeto.visual.clone(),
                no_osso: objeto.no_osso.clone(),
                navegacao: objeto.navegacao.clone(),
                rede: objeto.rede.clone(),
                aninhado,
            };
            Some((parte, dados))
        })
        .collect()
}

/// O prefab lido do arquivo, e onde a raiz dele fica.
pub fn ler(caminho: &Path) -> Result<(Modelo, Transform), String> {
    de_cena(&cena::ler_objetos(caminho)?)
}

/// Como `ler`, de uma cena já interpretada.
pub fn de_cena(cena: &Cena) -> Result<(Modelo, Transform), String> {
    let lista = lista_de(cena);
    let instancia = instancias(&lista)
        .into_iter()
        .find(|i| i.raiz() == 0)
        .ok_or("o arquivo não é um prefab")?;
    let raiz = transform_de(&lista[0].1);
    Ok((modelo(&lista, &instancia, 0), raiz))
}

// Sobra dos arredondamentos ao passar de graus para quaternion e voltar.
fn mesma_posicao(a: Vec3, b: Vec3) -> bool {
    a.abs_diff_eq(b, 2e-3)
}

fn mesmo_giro(a: Quat, b: Quat) -> bool {
    a.dot(b).abs() > 1.0 - 1e-6
}

fn mesmo_aninhado(a: &Option<(String, Modelo)>, b: &Option<(String, Modelo)>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some((arq_a, mod_a)), Some((arq_b, mod_b))) => arq_a == arq_b && !diferem(mod_a, mod_b),
        _ => false,
    }
}

/// Se há o que propagar. Nomes não contam: as cópias ganham números.
pub fn diferem(a: &Modelo, b: &Modelo) -> bool {
    a.len() != b.len()
        || a.iter().any(|(parte, x)| {
            b.get(parte).is_none_or(|y| {
                x.pai != y.pai
                    || !mesma_posicao(x.relativo.translation, y.relativo.translation)
                    || !mesmo_giro(x.relativo.rotation, y.relativo.rotation)
                    || !mesma_posicao(x.relativo.scale, y.relativo.scale)
                    || x.tipo != y.tipo
                    || x.material != y.material
                    || x.scripts != y.scripts
                    || x.fisica != y.fisica
                    || x.audio != y.audio
                    || x.logica != y.logica
                    || x.animacao != y.animacao
                    || x.particulas != y.particulas
                    || x.visual != y.visual
                    || x.no_osso != y.no_osso
                    || x.navegacao != y.navegacao
                    || x.rede != y.rede
                    || !mesmo_aninhado(&x.aninhado, &y.aninhado)
            })
        })
}

/// Leva `novo` para uma cópia sem passar por cima do que ela personalizou: cada
/// campo só muda se a cópia ainda o tinha como no prefab `antigo`.
pub fn mesclar(antigo: &Modelo, novo: &Modelo, copia: &Modelo) -> Modelo {
    let mut saida = Modelo::new();
    for (&parte, novo) in novo {
        let antes = antigo.get(&parte);
        let Some(minha) = copia.get(&parte) else {
            // Parte nova entra; a que a cópia tinha tirado continua de fora.
            if antes.is_none() {
                saida.insert(parte, novo.clone());
            }
            continue;
        };
        let mut junta = novo.clone();
        junta.nome = minha.nome.clone();
        if let Some(antes) = antes {
            macro_rules! manter {
                ($($campo:ident).+, $igual:expr) => {
                    if !$igual(minha.$($campo).+.clone(), antes.$($campo).+.clone()) {
                        junta.$($campo).+ = minha.$($campo).+.clone();
                    }
                };
            }
            manter!(pai, |a, b| a == b);
            manter!(relativo.translation, mesma_posicao);
            manter!(relativo.rotation, mesmo_giro);
            manter!(relativo.scale, mesma_posicao);
            manter!(tipo, |a, b| a == b);
            manter!(material, |a, b| a == b);
            manter!(scripts, |a, b| a == b);
            manter!(fisica, |a, b| a == b);
            manter!(audio, |a, b| a == b);
            manter!(logica, |a, b| a == b);
            manter!(animacao, |a, b| a == b);
            manter!(particulas, |a, b| a == b);
            manter!(visual, |a, b| a == b);
            manter!(no_osso, |a, b| a == b);
            manter!(navegacao, |a, b| a == b);
            manter!(rede, |a, b| a == b);
            junta.aninhado = match (&antes.aninhado, &novo.aninhado, &minha.aninhado) {
                (Some((aa, ma)), Some((an, mn)), Some((am, mm))) if aa == an && an == am => {
                    Some((an.clone(), mesclar(ma, mn, mm)))
                }
                _ if !mesmo_aninhado(&minha.aninhado, &antes.aninhado) => minha.aninhado.clone(),
                _ => novo.aninhado.clone(),
            };
        }
        saida.insert(parte, junta);
    }
    // O que só a cópia tem fica; o que o prefab perdeu, sai.
    for (&parte, minha) in copia {
        if !novo.contains_key(&parte) && !antigo.contains_key(&parte) {
            saida.insert(parte, minha.clone());
        }
    }
    saida
}

/// "Caixa", "Caixa 2"... sem repetir nome na lista.
fn nome_livre(lista: &Lista, base: &str) -> String {
    let base = base
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .trim_end();
    let existe = |nome: &str| lista.iter().any(|item| item.1.nome == nome);
    if !existe(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|nome| !existe(nome))
        .expect("sempre há um número livre")
}

/// Faz a cópia na lista ficar como `modelo`. `conhecidas` são as partes que o
/// prefab tem: só elas levam a ligação.
pub fn aplicar(lista: &mut Lista, instancia: &Instancia, modelo: &Modelo, conhecidas: &Modelo) {
    let proximo = modelo.keys().last().map_or(0, |p| p + 1);
    let proximo = proximo.max(depois_de(lista, instancia));
    let atuais = partes(lista, instancia, proximo);
    let Some(raiz) = objeto_de(lista, instancia.raiz()).map(transform_de) else {
        return;
    };
    let no_pai_da_raiz = objeto_de(lista, instancia.raiz()).and_then(|o| o.prefab.as_ref()?.no_pai);
    let mut numero_de: HashMap<u32, u32> = atuais.iter().map(|&(n, p)| (p, n)).collect();
    // Os que saem levam consigo só o que é da cópia; um prefab aninhado que sai
    // leva toda a sua sub-árvore.
    let mut saem: HashSet<u32> = HashSet::new();
    for &(n, p) in &atuais {
        if !modelo.contains_key(&p) {
            if n != instancia.raiz() && objeto_de(lista, n).is_some_and(e_raiz) {
                saem.extend(ramo(lista, n, |_| false));
            } else {
                saem.insert(n);
            }
        }
    }
    lista.retain(|(n, _)| !saem.contains(n));
    for (_, objeto) in lista.iter_mut() {
        if objeto.pai.is_some_and(|p| saem.contains(&p)) {
            objeto.pai = Some(instancia.raiz());
        }
    }
    // Primeiro os objetos novos, para os pais e as juntas terem a quem apontar.
    let mut proximo_numero = lista.iter().map(|i| i.0 + 1).max().unwrap_or(0);
    for (&parte, dados) in modelo {
        if atuais.iter().any(|a| a.1 == parte) {
            continue;
        }
        let objeto = Objeto {
            nome: nome_livre(lista, &dados.nome),
            pai: None,
            material: None,
            scripts: Vec::new(),
            script: None,
            papel: None,
            posicao: default(),
            rotacao: default(),
            escala: (1.0, 1.0, 1.0),
            tipo: dados.tipo.clone(),
            fisica: None,
            audio: None,
            animacao: None,
            particulas: None,
            visual: None,
            no_osso: None,
            navegacao: None,
            rede: None,
            prefab: None,
            logica: None,
        };
        numero_de.insert(parte, proximo_numero);
        lista.push((proximo_numero, objeto));
        proximo_numero += 1;
    }
    let nomes: HashMap<u32, String> = modelo
        .keys()
        .filter_map(|p| Some((*p, objeto_de(lista, *numero_de.get(p)?)?.nome.clone())))
        .collect();
    let mut mover_filhos: Vec<(u32, Transform, Transform)> = Vec::new();
    let mut aplicar_aninhados: Vec<(u32, String, Modelo, Modelo)> = Vec::new();
    for (numero, objeto) in lista.iter_mut() {
        let Some((&parte, dados)) = modelo
            .iter()
            .find(|(p, _)| numero_de.get(p) == Some(numero))
        else {
            continue;
        };
        let e_a_raiz = *numero == instancia.raiz();
        let atual = transform_de(objeto);
        let mut novo = Transform {
            translation: raiz.translation + raiz.rotation * dados.relativo.translation,
            rotation: raiz.rotation * dados.relativo.rotation,
            scale: dados.relativo.scale,
        };
        if e_a_raiz {
            novo.translation = atual.translation;
            novo.rotation = atual.rotation;
        }
        let moveu = !mesma_posicao(atual.translation, novo.translation)
            || !mesmo_giro(atual.rotation, novo.rotation);
        // Sem mudança de verdade, o arquivo fica como estava.
        if moveu || !mesma_posicao(atual.scale, novo.scale) {
            posicionar(objeto, &novo);
        }
        if !e_a_raiz {
            objeto.pai = dados.pai.and_then(|p| numero_de.get(&p).copied());
        }
        objeto.tipo = dados.tipo.clone();
        objeto.material = dados.material.clone();
        objeto.scripts = dados.scripts.clone();
        objeto.audio = dados.audio.clone();
        objeto.animacao = dados.animacao.clone();
        objeto.particulas = dados.particulas.clone();
        objeto.visual = dados.visual.clone();
        objeto.no_osso = dados.no_osso.clone();
        objeto.navegacao = dados.navegacao.clone();
        objeto.rede = dados.rede.clone();
        objeto.fisica = dados.fisica.clone();
        for junta in objeto.fisica.iter_mut().flat_map(|f| &mut f.juntas) {
            let parte = junta.com.as_deref().and_then(|c| c.strip_prefix('#'));
            if let Some(nome) = parte.and_then(|p| nomes.get(&p.parse().ok()?)) {
                junta.com = Some(nome.clone());
            }
        }
        objeto.logica = dados.logica.clone();
        for ligacao in objeto.logica.iter_mut().flat_map(|l| &mut l.eventos) {
            let parte = ligacao.alvo.strip_prefix('#');
            if let Some(nome) = parte.and_then(|p| nomes.get(&p.parse().ok()?)) {
                ligacao.alvo = nome.clone();
            }
        }
        if let Some((sub_arq, sub_mod)) = &dados.aninhado
            && !e_a_raiz
        {
            let era_existente = atuais.iter().any(|&(n, _)| n == *numero);
            if era_existente && moveu {
                mover_filhos.push((*numero, atual, novo));
            }
            objeto.prefab = Some(DoPrefab {
                arquivo: sub_arq.clone(),
                parte: 0,
                no_pai: conhecidas.contains_key(&parte).then_some(parte),
            });
            let sub_conhecidas = conhecidas
                .get(&parte)
                .and_then(|p| p.aninhado.as_ref().map(|(_, m)| m.clone()))
                .unwrap_or_else(|| sub_mod.clone());
            aplicar_aninhados.push((*numero, sub_arq.clone(), sub_mod.clone(), sub_conhecidas));
        } else {
            objeto.prefab = conhecidas.contains_key(&parte).then(|| DoPrefab {
                arquivo: instancia.arquivo.clone(),
                parte,
                no_pai: if e_a_raiz { no_pai_da_raiz } else { None },
            });
        }
    }
    for (sub_raiz, antes, depois) in mover_filhos {
        let filhos = ramo(lista, sub_raiz, |_| false);
        let inv = antes.rotation.inverse();
        for n in filhos.into_iter().skip(1) {
            if let Some((_, obj)) = lista.iter_mut().find(|i| i.0 == n) {
                let t = transform_de(obj);
                let novo = Transform {
                    translation: depois.translation
                        + depois.rotation * (inv * (t.translation - antes.translation)),
                    rotation: depois.rotation * (inv * t.rotation),
                    scale: t.scale,
                };
                posicionar(obj, &novo);
            }
        }
    }
    for (sub_raiz, sub_arq, sub_mod, sub_conhecidas) in aplicar_aninhados {
        let sub_inst = Instancia {
            arquivo: sub_arq,
            numeros: ramo_da_instancia(lista, sub_raiz),
        };
        aplicar(lista, &sub_inst, &sub_mod, &sub_conhecidas);
    }
}

/// Grava o modelo como arquivo de prefab, com a raiz em `raiz`.
pub fn gravar(
    caminho: &Path,
    arquivo: &str,
    modelo: &Modelo,
    raiz: &Transform,
) -> Result<(), String> {
    cena::gravar(caminho, &em_cena(arquivo, modelo, raiz)?)
}

/// O modelo como o arquivo de prefab o guarda.
fn em_cena(arquivo: &str, modelo: &Modelo, raiz: &Transform) -> Result<Cena, String> {
    let base = Objeto {
        nome: modelo.get(&0).ok_or("prefab sem raiz")?.nome.clone(),
        pai: None,
        material: None,
        scripts: Vec::new(),
        script: None,
        papel: None,
        posicao: default(),
        rotacao: default(),
        escala: (1.0, 1.0, 1.0),
        tipo: Tipo::Vazio,
        fisica: None,
        audio: None,
        animacao: None,
        particulas: None,
        visual: None,
        no_osso: None,
        navegacao: None,
        rede: None,
        logica: None,
        prefab: Some(DoPrefab {
            arquivo: arquivo.to_string(),
            parte: 0,
            no_pai: None,
        }),
    };
    let mut raiz_na_lista = base;
    posicionar(&mut raiz_na_lista, raiz);
    let mut lista = vec![(0, raiz_na_lista)];
    let instancia = Instancia {
        arquivo: arquivo.to_string(),
        numeros: vec![0],
    };
    aplicar(&mut lista, &instancia, modelo, modelo);
    // A raiz primeiro e o pai antes do filho já valem pela ordem de criação.
    Ok(Instantaneo(lista).cena())
}

/// Guarda o objeto `raiz` (com o que está dentro) num prefab novo em
/// `assets/prefabs/`, e devolve o que cada objeto passa a ser.
pub fn criar(projeto: &Projeto, lista: &Lista, raiz: u32) -> Result<Criado, String> {
    let (arquivo, ligacoes, cena) = preparar(projeto, lista, raiz)?;
    let caminho = projeto.raiz.join(&arquivo);
    let pasta = caminho.parent().ok_or("sem pasta")?;
    std::fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
    cena::gravar(&caminho, &cena)?;
    Ok((arquivo, ligacoes))
}

/// O arquivo novo e o que cada objeto passa a ser.
type Criado = (String, Vec<(u32, DoPrefab)>);

/// Como `criar`, sem gravar: quem chama escreve a cena no arquivo devolvido.
pub type Preparado = (String, Vec<(u32, DoPrefab)>, Cena);

pub fn preparar(projeto: &Projeto, lista: &Lista, raiz: u32) -> Result<Preparado, String> {
    let objeto = objeto_de(lista, raiz).ok_or("objeto não encontrado")?;
    if objeto.tipo == Tipo::Camera {
        return Err("a câmera não vira prefab".into());
    }
    let pasta = projeto.raiz.join("prefabs");
    let nome = objeto.nome.replace(['/', '\\', ':'], "-");
    let nome = nome.trim_start_matches('.');
    if nome.is_empty() {
        return Err("dê um nome ao objeto antes".into());
    }
    let caminho = (1..)
        .map(|n| match n {
            1 => pasta.join(format!("{nome}.ron")),
            n => pasta.join(format!("{nome} {n}.ron")),
        })
        .find(|c| !c.exists())
        .ok_or("sem nome livre")?;
    let arquivo = projeto.relativo(&caminho);
    // Cópias de outros prefabs dentro de `raiz` permanecem ligadas aos seus
    // próprios arquivos como prefabs aninhados (`no_pai: Some(parte)`).
    let numeros = ramo_da_instancia(lista, raiz);
    let ligacoes: Vec<(u32, DoPrefab)> = numeros
        .iter()
        .zip(0u32..)
        .map(|(&n, parte)| {
            if n != raiz
                && let Some(sub) = objeto_de(lista, n).and_then(|o| o.prefab.as_ref())
                && sub.parte == 0
            {
                (
                    n,
                    DoPrefab {
                        arquivo: sub.arquivo.clone(),
                        parte: 0,
                        no_pai: Some(parte),
                    },
                )
            } else {
                (
                    n,
                    DoPrefab {
                        arquivo: arquivo.clone(),
                        parte,
                        no_pai: None,
                    },
                )
            }
        })
        .collect();
    let mut ligada = lista.clone();
    for (numero, objeto) in &mut ligada {
        if let Some((_, l)) = ligacoes.iter().find(|l| l.0 == *numero) {
            objeto.prefab = Some(l.clone());
        }
    }
    let instancia = Instancia {
        arquivo: arquivo.clone(),
        numeros,
    };
    let posicao = transform_de(objeto);
    let modelo_novo = modelo(&ligada, &instancia, 0);
    validar_sem_ciclo(projeto, &arquivo, &modelo_novo)?;
    let cena = em_cena(&arquivo, &modelo_novo, &posicao)?;
    Ok((arquivo, ligacoes, cena))
}

/// Cópias que a IA acabou de propagar: nome da raiz, prefab e como ficaram.
pub type Copias = Vec<(String, String, Modelo)>;

pub fn copias(lista: &Lista, arquivo: &str) -> Copias {
    instancias(lista)
        .iter()
        .filter(|i| i.arquivo == arquivo)
        .filter_map(|i| {
            let nome = objeto_de(lista, i.raiz())?.nome.clone();
            Some((nome, i.arquivo.clone(), modelo(lista, i, 0)))
        })
        .collect()
}

/// As cópias que este salvamento alterou e que ficaram diferentes do prefab.
/// `salvo` é a cena antes de salvar. As `propagadas` que continuam iguais não
/// contam.
pub fn alteradas(
    projeto: &Projeto,
    atual: &Lista,
    salvo: Option<&Cena>,
    propagadas: &Copias,
) -> Vec<(u32, String)> {
    let salvo = salvo.map(lista_de).unwrap_or_default();
    let anteriores = instancias(&salvo);
    let mut resultado: Vec<(u32, String)> = instancias(atual)
        .into_iter()
        .filter(|i| {
            let Ok((prefab, _)) = ler(&projeto.raiz.join(&i.arquivo)) else {
                return false;
            };
            let proximo = prefab.keys().last().map_or(0, |p| p + 1);
            let agora = modelo(atual, i, proximo);
            if !diferem(&agora, &prefab) {
                return false;
            }
            // A mesma cópia no último salvamento é a que tem o mesmo nome.
            let nome = objeto_de(atual, i.raiz()).map(|o| &o.nome);
            let ja_propagada = propagadas.iter().any(|(n, a, m)| {
                Some(n) == nome && *a == i.arquivo && !diferem(&modelo(atual, i, 0), m)
            });
            if ja_propagada {
                return false;
            }
            anteriores
                .iter()
                .find(|a| {
                    a.arquivo == i.arquivo && objeto_de(&salvo, a.raiz()).map(|o| &o.nome) == nome
                })
                .is_none_or(|a| diferem(&modelo(&salvo, a, proximo), &agora))
        })
        .map(|i| (i.raiz(), i.arquivo))
        .collect();
    // Prefabs mais internos primeiro: propagar o filho já atualiza o pai.
    resultado.sort_by(|a, b| {
        profundidade_na_arvore(atual, b.0).cmp(&profundidade_na_arvore(atual, a.0))
    });
    resultado
}

/// Os outros prefabs do projeto, menos `proprio` (caminho relativo a `assets/`).
pub fn outros_prefabs(projeto: &Projeto, proprio: &str) -> Vec<std::path::PathBuf> {
    projeto
        .todos(Item::Prefab)
        .into_iter()
        .filter(|p| p != proprio)
        .map(|p| projeto.raiz.join(p))
        .collect()
}

fn coletar_aninhados(modelo: &Modelo, saida: &mut Vec<String>) {
    for parte in modelo.values() {
        if let Some((arq, sub)) = &parte.aninhado {
            saida.push(arq.clone());
            coletar_aninhados(sub, saida);
        }
    }
}

/// Garante que `arquivo` (com o conteúdo `modelo`) não referencia a si mesmo,
/// direta ou indiretamente através de outros prefabs no projeto.
pub fn validar_sem_ciclo(projeto: &Projeto, arquivo: &str, modelo: &Modelo) -> Result<(), String> {
    let mut fila = Vec::new();
    coletar_aninhados(modelo, &mut fila);
    let mut vistos = HashSet::new();
    while let Some(atual) = fila.pop() {
        if atual == arquivo {
            return Err(format!(
                "ciclo de prefabs: {arquivo} não pode conter a si mesmo"
            ));
        }
        if !vistos.insert(atual.clone()) {
            continue;
        }
        if let Ok((sub, _)) = ler(&projeto.raiz.join(&atual)) {
            coletar_aninhados(&sub, &mut fila);
        }
    }
    Ok(())
}

/// Se a cópia `raiz` ainda difere do prefab (outra resposta pode ter igualado).
pub fn difere(projeto: &Projeto, lista: &Lista, raiz: u32, arquivo: &str) -> bool {
    let Ok((prefab, _)) = ler(&projeto.raiz.join(arquivo)) else {
        return false;
    };
    let proximo = prefab.keys().last().map_or(0, |p| p + 1);
    instancias(lista)
        .iter()
        .any(|i| i.raiz() == raiz && diferem(&modelo(lista, i, proximo), &prefab))
}

/// Quantas cópias do prefab a lista tem.
pub fn contar(lista: &Lista, arquivo: &str) -> usize {
    instancias(lista)
        .iter()
        .filter(|i| i.arquivo == arquivo)
        .count()
}

/// As outras cenas do projeto, menos a aberta.
pub fn outras_cenas(projeto: &Projeto, aberta: &Path) -> Vec<std::path::PathBuf> {
    projeto
        .todos(Item::Cena)
        .into_iter()
        .map(|c| projeto.raiz.join(c))
        .filter(|c| c != aberta)
        .collect()
}

/// Põe nas cópias de `lista` o que mudou de `antigo` para `novo`.
pub fn atualizar(
    lista: &mut Lista,
    arquivo: &str,
    antigo: &Modelo,
    novo: &Modelo,
    menos: Option<u32>,
) {
    let proximo = novo.keys().chain(antigo.keys()).max().map_or(0, |p| p + 1);
    for instancia in instancias(lista) {
        if instancia.arquivo != arquivo || Some(instancia.raiz()) == menos {
            continue;
        }
        let copia = modelo(lista, &instancia, proximo);
        let junta = mesclar(antigo, novo, &copia);
        if diferem(&junta, &copia) {
            aplicar(lista, &instancia, &junta, novo);
        }
    }
}

/// "Alterar todas": a cópia `raiz` vira o prefab, e as outras acompanham, nesta
/// cena (devolvida em `lista`) e nas outras (regravadas em disco).
pub fn propagar(
    projeto: &Projeto,
    aberta: &Path,
    lista: &mut Lista,
    raiz: u32,
    arquivo: &str,
) -> Result<(), String> {
    let caminho = projeto.raiz.join(arquivo);
    let (antigo, posicao) = ler(&caminho)?;
    let origem = instancias(lista)
        .into_iter()
        .find(|i| i.raiz() == raiz && i.arquivo == arquivo)
        .ok_or("a cópia não existe mais")?;
    let proximo = antigo.keys().last().map_or(0, |p| p + 1);
    let mut novo = modelo(lista, &origem, proximo);
    // Os nomes do arquivo continuam: os da cópia têm números.
    for (parte, dados) in &mut novo {
        if let Some(antes) = antigo.get(parte) {
            dados.nome = antes.nome.clone();
        }
    }
    validar_sem_ciclo(projeto, arquivo, &novo)?;
    gravar(&caminho, arquivo, &novo, &posicao)?;
    // Na origem, só as ligações: partes novas passam a ser do prefab (e sub-prefabs ganham `no_pai`).
    for (numero, parte) in partes(lista, &origem, proximo) {
        if let Some((_, objeto)) = lista.iter_mut().find(|i| i.0 == numero) {
            if numero != origem.raiz() && e_raiz(objeto) {
                if let Some(p) = &mut objeto.prefab {
                    p.no_pai = Some(parte);
                }
            } else {
                let no_pai = if numero == origem.raiz() {
                    objeto.prefab.as_ref().and_then(|p| p.no_pai)
                } else {
                    None
                };
                objeto.prefab = Some(DoPrefab {
                    arquivo: arquivo.to_string(),
                    parte,
                    no_pai,
                });
            }
        }
    }
    atualizar(lista, arquivo, &antigo, &novo, Some(raiz));
    let destinos = outras_cenas(projeto, aberta)
        .into_iter()
        .chain(outros_prefabs(projeto, arquivo));
    for outra in destinos {
        let Ok(cena) = cena::ler_objetos(&outra) else {
            continue;
        };
        let mut objetos = lista_de(&cena);
        let antes = objetos.clone();
        atualizar(&mut objetos, arquivo, &antigo, &novo, None);
        if objetos != antes {
            cena::gravar(&outra, &Instantaneo(objetos).cena())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn objeto(nome: &str, pai: Option<u32>, x: f32) -> Objeto {
        Objeto {
            nome: nome.into(),
            pai,
            material: None,
            scripts: Vec::new(),
            script: None,
            papel: None,
            posicao: (x, 0.0, 0.0),
            rotacao: (0.0, 0.0, 0.0),
            escala: (1.0, 1.0, 1.0),
            tipo: Tipo::Vazio,
            fisica: None,
            audio: None,
            animacao: None,
            particulas: None,
            visual: None,
            no_osso: None,
            navegacao: None,
            rede: None,
            prefab: None,
            logica: None,
        }
    }

    fn projeto(nome: &str) -> Projeto {
        let raiz = std::env::temp_dir().join(format!("chronos-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(&raiz).unwrap();
        Projeto { raiz }
    }

    /// Uma torre com um topo, e uma segunda cópia dela em x = 10.
    fn duas_torres(projeto: &Projeto) -> (Lista, String) {
        let mut lista = vec![
            (0, objeto("Torre", None, 0.0)),
            (1, objeto("Topo", Some(0), 1.0)),
        ];
        let (arquivo, ligacoes) = criar(projeto, &lista, 0).unwrap();
        for (numero, ligacao) in ligacoes {
            lista[numero as usize].1.prefab = Some(ligacao);
        }
        let mut segunda = lista.clone();
        for (numero, o) in &mut segunda {
            *numero += 2;
            o.pai = o.pai.map(|p| p + 2);
            o.posicao.0 += 10.0;
            o.nome += " 2";
        }
        lista.extend(segunda);
        (lista, arquivo)
    }

    #[test]
    fn mudar_o_lugar_da_copia_nao_pergunta_mas_mudar_o_resto_sim() {
        let projeto = projeto("prefab-pergunta");
        let (mut lista, arquivo) = duas_torres(&projeto);
        assert_eq!(arquivo, "prefabs/Torre.ron");
        assert_eq!(Item::de(&projeto.raiz.join(&arquivo)), Some(Item::Prefab));
        let salvo = Instantaneo(lista.clone()).cena();
        // A raiz e o filho andam juntos: continua igual ao prefab.
        lista[2].1.posicao.0 += 5.0;
        lista[3].1.posicao.0 += 5.0;
        assert!(alteradas(&projeto, &lista, Some(&salvo), &Vec::new()).is_empty());
        lista[3].1.escala = (2.0, 2.0, 2.0);
        assert_eq!(
            alteradas(&projeto, &lista, Some(&salvo), &Vec::new()),
            [(2, arquivo.clone())]
        );
        // Depois de salvar sem propagar, não pergunta de novo.
        let salvo = Instantaneo(lista.clone()).cena();
        assert!(alteradas(&projeto, &lista, Some(&salvo), &Vec::new()).is_empty());
        std::fs::remove_dir_all(projeto.raiz).unwrap();
    }

    #[test]
    fn alterar_todas_leva_a_mudanca_e_mantem_o_que_era_de_cada_uma() {
        let projeto = projeto("prefab-todas");
        let (mut lista, arquivo) = duas_torres(&projeto);
        // A segunda tem um material só dela; a primeira cresce e ganha um filho.
        lista[2].1.material = Some("materiais/a.ron".into());
        lista[1].1.escala = (3.0, 3.0, 3.0);
        lista.push((4, objeto("Luz", Some(0), 0.5)));
        let aberta = projeto.raiz.join("cenas/aberta.ron");
        propagar(&projeto, &aberta, &mut lista, 0, &arquivo).unwrap();

        let achar = |nome: &str| lista.iter().find(|i| i.1.nome == nome).unwrap().1.clone();
        assert_eq!(achar("Topo 2").escala, (3.0, 3.0, 3.0));
        assert_eq!(
            achar("Torre 2").material.as_deref(),
            Some("materiais/a.ron")
        );
        let nova = achar("Luz 2");
        assert_eq!(nova.posicao.0, 10.5);
        assert_eq!(nova.pai, Some(2));
        assert_eq!(nova.prefab.unwrap().parte, 2);
        assert_eq!(achar("Luz").prefab.unwrap().parte, 2);
        assert_eq!(ler(&projeto.raiz.join(&arquivo)).unwrap().0.len(), 3);

        // Tirar a parte e propagar tira das outras também.
        lista.retain(|i| i.1.nome != "Luz");
        propagar(&projeto, &aberta, &mut lista, 0, &arquivo).unwrap();
        assert!(!lista.iter().any(|i| i.1.nome == "Luz 2"));
        std::fs::remove_dir_all(projeto.raiz).unwrap();
    }

    #[test]
    fn prefab_dentro_de_prefab_propaga_filho_e_pai_e_recusa_ciclo() {
        let projeto = projeto("prefab-aninhado");
        // 1. Cria prefab filho: Canhao com Cano dentro.
        let mut lista = vec![
            (0, objeto("Canhao", None, 1.0)),
            (1, objeto("Cano", Some(0), 2.0)),
        ];
        let (arq_canhao, lig_canhao) = criar(&projeto, &lista, 0).unwrap();
        for (n, l) in lig_canhao {
            lista.iter_mut().find(|i| i.0 == n).unwrap().1.prefab = Some(l);
        }

        // 2. Cria Nave contendo Canhao como filho, e transforma Nave em prefab.
        lista.push((2, objeto("Nave", None, 0.0)));
        lista.push((3, objeto("Casco", Some(2), 0.5)));
        lista[0].1.pai = Some(2);
        let (arq_nave, lig_nave) = criar(&projeto, &lista, 2).unwrap();
        for (n, l) in lig_nave {
            lista.iter_mut().find(|i| i.0 == n).unwrap().1.prefab = Some(l);
        }
        // Canhao mantém ligação com Canhao.ron e ganha `no_pai: Some(...)` dentro de Nave.
        let pref_canhao = lista[0].1.prefab.as_ref().unwrap();
        assert_eq!(pref_canhao.arquivo, arq_canhao);
        assert_eq!(pref_canhao.parte, 0);
        assert!(pref_canhao.no_pai.is_some());
        assert_eq!(lista[1].1.prefab.as_ref().unwrap().arquivo, arq_canhao);

        // 3. Instancia uma segunda cópia da Nave em x = 20.
        let cena_nave = cena::ler_objetos(&projeto.raiz.join(&arq_nave)).unwrap();
        let base = 10u32;
        for (i, mut o) in cena_nave.objetos.into_iter().enumerate() {
            o.pai = o.pai.map(|p| base + p);
            o.posicao.0 += 20.0;
            o.nome += " 2";
            lista.push((base + i as u32, o));
        }

        // 4. Muda o Cano dentro da primeira Nave e propaga Canhao.ron:
        //    deve atualizar o Cano na segunda Nave E o arquivo Nave.ron!
        lista[1].1.escala = (2.0, 2.0, 2.0);
        let aberta = projeto.raiz.join("cenas/aberta.ron");
        propagar(&projeto, &aberta, &mut lista, 0, &arq_canhao).unwrap();
        let achar =
            |lista: &Lista, nome: &str| lista.iter().find(|i| i.1.nome == nome).unwrap().1.clone();
        assert_eq!(achar(&lista, "Cano 2").escala, (2.0, 2.0, 2.0));
        let nave_no_disco = cena::ler_objetos(&projeto.raiz.join(&arq_nave)).unwrap();
        let cano_no_disco = nave_no_disco
            .objetos
            .iter()
            .find(|o| o.nome == "Cano")
            .unwrap();
        assert_eq!(cano_no_disco.escala, (2.0, 2.0, 2.0));

        // 5. Move o Canhao dentro da primeira Nave (e seu Cano junto) e propaga Nave.ron:
        //    o Canhao 2 e o Cano 2 na segunda Nave devem acompanhar e continuar ligados a Canhao.ron!
        lista[0].1.posicao.0 += 3.0;
        lista[1].1.posicao.0 += 3.0;
        propagar(&projeto, &aberta, &mut lista, 2, &arq_nave).unwrap();
        assert!((achar(&lista, "Canhao 2").posicao.0 - 24.0).abs() < 1e-2);
        assert!((achar(&lista, "Cano 2").posicao.0 - 25.0).abs() < 1e-2);
        assert_eq!(
            achar(&lista, "Canhao 2").prefab.as_ref().unwrap().arquivo,
            arq_canhao
        );

        // 6. Ciclo: tentar enfiar Nave dentro de Canhao e propagar Canhao.ron é recusado!
        let mut ciclo = lista.clone();
        let num_nave2 = ciclo.iter().find(|i| i.1.nome == "Nave 2").unwrap().0;
        ciclo.iter_mut().find(|i| i.0 == num_nave2).unwrap().1.pai = Some(0);
        let err = propagar(&projeto, &aberta, &mut ciclo, 0, &arq_canhao).unwrap_err();
        assert!(err.contains("ciclo"), "{err}");

        std::fs::remove_dir_all(projeto.raiz).unwrap();
    }
}
