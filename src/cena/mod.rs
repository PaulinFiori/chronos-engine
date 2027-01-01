//! A cena como arquivo de texto (RON): formato, carregamento e gravação.

mod comparar;
mod formato;
mod montar;
#[cfg(test)]
mod testes;

use std::path::{Path, PathBuf};

use bevy::prelude::*;

pub use comparar::{clima_gira_o_sol, iguais};
use formato::escala_padrao;
pub use formato::{
    Cena, DoPrefab, Objeto, Tipo, conferir, gravar, interpretar, ler, ler_objetos, texto,
};
pub(crate) use montar::MaterialDoModelo;
use montar::{aplicar_material_em_modelos, aplicar_tipo, atualizar_luzes_no_play, medir_modelos};
pub use montar::{
    carregar_cena_do_modelo, carregar_gltf, listar_materiais_do_glb, material_padrao,
};

use crate::{
    animacao::{Animacao, NoOsso},
    audio::Audio,
    config::ConfigDoProjeto,
    fisica::Fisica,
    logica::Logica,
    navegacao::Nav,
    parentesco::{self, Pai},
    particulas::Particulas,
    projeto::Projeto,
    rede::comp::NaRede,
    visual::Visual,
};

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Limites {
    pub centro: Vec3,
    pub meia: Vec3,
}

/// Junta as caixas das malhas que o modelo criou dentro do objeto.

#[derive(Component, Debug, Clone, PartialEq)]
pub struct UsaMaterial(pub String);

#[derive(Component, Debug, Clone, PartialEq)]
pub struct UsaScripts(pub Vec<String>);

/// Muda quando um arquivo de material é editado, para os objetos se atualizarem.
#[derive(Resource, Default)]
pub struct VersaoDosMateriais(pub u32);

/// Marca o que pertence à cena. O número guarda a ordem do arquivo.
#[derive(Component)]
pub struct NaCena(pub u32);

/// Retrato da cena em memória, com o número de cada objeto. Usado no desfazer e no Play.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Instantaneo(pub Vec<(u32, Objeto)>);

impl Instantaneo {
    pub fn cena(&self) -> Cena {
        // No arquivo o pai é a posição na lista, que não tem os buracos dos números.
        let indice = |numero: u32| self.0.iter().position(|(n, _)| *n == numero);
        let objetos = self.0.iter().map(|(_, o)| Objeto {
            pai: o.pai.and_then(indice).map(|i| i as u32),
            ..o.clone()
        });
        Cena {
            objetos: objetos.collect(),
        }
    }
}

#[derive(Resource)]
pub struct ArquivoDaCena {
    /// Como a cena está no disco, para saber se há mudanças não salvas.
    pub salvo: Option<Cena>,
    pub caminho: PathBuf,
    /// Falso se a última leitura falhou: salvar apagaria o arquivo com erro.
    pub pode_salvar: bool,
    pub aviso: String,
    /// O texto do arquivo como o editor o conhece; `None` sem ter lido.
    pub no_disco: Option<String>,
    /// Outro programa mexeu na cena e o editor ainda não resolveu.
    pub mudou_fora: bool,
    /// Um salvamento foi recusado por causa disso.
    pub recusou: bool,
    /// Lida há pouco: o editor ainda precisa refazer a seleção.
    pub assentar: bool,
}

impl ArquivoDaCena {
    pub fn novo(caminho: PathBuf) -> Self {
        Self {
            caminho,
            salvo: None,
            pode_salvar: false,
            aviso: String::new(),
            no_disco: None,
            mudou_fora: false,
            recusou: false,
            assentar: false,
        }
    }

    /// Se gravar agora apagaria algo que o editor não leu. Sem arquivo, não.
    pub fn mudou_no_disco(&self) -> bool {
        match crate::arquivos::ler_texto(&self.caminho) {
            Ok(texto) => self.no_disco.as_ref() != Some(&texto),
            Err(erro) => erro.kind() != std::io::ErrorKind::NotFound,
        }
    }

    /// Recusa o salvamento e pede para o editor resolver.
    pub fn recusar(&mut self) -> String {
        self.mudou_fora = true;
        self.recusou = true;
        "não salvo: a cena mudou no disco".to_string()
    }

    /// Chame depois de ler ou gravar o arquivo.
    pub fn conhecer_o_disco(&mut self) {
        self.no_disco = crate::arquivos::ler_texto(&self.caminho).ok();
        self.mudou_fora = false;
        self.recusou = false;
    }
}

#[derive(Message, Clone)]
pub enum PedidoDeCena {
    Salvar,
    /// Grava em outro arquivo, que passa a ser o da cena aberta.
    SalvarComo(PathBuf),
    Carregar,
    Abrir(PathBuf),
    Restaurar(Instantaneo),
    /// Troca os objetos pelos desta cena, lida do arquivo aberto (o texto).
    Substituir(Cena, String),
}

pub struct CenaPlugin;

/// Onde a cena é salva, aberta e restaurada, em `Last`.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CenaNoFimDoQuadro;

impl Plugin for CenaPlugin {
    fn build(&self, app: &mut App) {
        let caminho = std::env::var_os("CHRONOS_CENA")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let projeto = Projeto::default();
                let inicial = ConfigDoProjeto::carregar(&projeto).cena_inicial;
                projeto.raiz.join(inicial)
            });
        app.init_resource::<Projeto>()
            .init_resource::<VersaoDosMateriais>();
        app.insert_resource(ArquivoDaCena::novo(caminho))
            .add_message::<PedidoDeCena>()
            .add_systems(Startup, pedir_carregamento)
            .add_systems(PreUpdate, aplicar_tipo)
            .add_systems(
                Update,
                (
                    medir_modelos,
                    aplicar_material_em_modelos,
                    atualizar_luzes_no_play,
                ),
            )
            .add_systems(
                Last,
                (parentesco::seguir_pais, atender_pedidos)
                    .chain()
                    .in_set(CenaNoFimDoQuadro),
            );
    }
}

fn pedir_carregamento(mut pedidos: MessageWriter<PedidoDeCena>) {
    pedidos.write(PedidoDeCena::Carregar);
}

pub type DadosDaCena<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static NaCena,
        &'static Name,
        &'static Transform,
        &'static Tipo,
        Option<&'static UsaMaterial>,
        Option<&'static UsaScripts>,
        Option<&'static Fisica>,
        Option<&'static Pai>,
        Option<&'static Audio>,
        Option<&'static DoPrefab>,
        Option<&'static Logica>,
        Option<&'static Animacao>,
        Option<&'static Particulas>,
        (
            Option<&'static NoOsso>,
            Option<&'static Nav>,
            Option<&'static Visual>,
            Option<&'static NaRede>,
        ),
    ),
>;

fn atender_pedidos(
    mut pedidos: MessageReader<PedidoDeCena>,
    mut arquivo: ResMut<ArquivoDaCena>,
    mut commands: Commands,
    objetos: DadosDaCena,
) {
    for pedido in pedidos.read() {
        let resultado = match pedido {
            PedidoDeCena::Restaurar(retrato) => {
                restaurar(&mut commands, &objetos, retrato);
                continue;
            }
            PedidoDeCena::Salvar if !arquivo.pode_salvar => {
                Err("não salvo por cima de um arquivo que não foi lido".to_string())
            }
            PedidoDeCena::Salvar if arquivo.mudou_no_disco() => Err(arquivo.recusar()),
            PedidoDeCena::Salvar => {
                let mut cena = capturar(&objetos).cena();
                if let Some(salva) = &arquivo.salvo {
                    cena.conservar(salva);
                }
                gravar(&arquivo.caminho, &cena).map(|()| {
                    arquivo.salvo = Some(cena);
                    arquivo.conhecer_o_disco();
                    "Cena salva"
                })
            }
            PedidoDeCena::SalvarComo(caminho) => {
                let mut cena = capturar(&objetos).cena();
                if let Some(salva) = &arquivo.salvo {
                    cena.conservar(salva);
                }
                gravar(caminho, &cena).map(|()| {
                    arquivo.caminho = caminho.clone();
                    arquivo.salvo = Some(cena);
                    arquivo.pode_salvar = true;
                    arquivo.conhecer_o_disco();
                    "Cena salva"
                })
            }
            PedidoDeCena::Carregar | PedidoDeCena::Abrir(_) => {
                if let PedidoDeCena::Abrir(caminho) = pedido {
                    arquivo.caminho = caminho.clone();
                }
                let lido = crate::arquivos::ler_texto(&arquivo.caminho)
                    .map_err(|e| e.to_string())
                    .and_then(|t| Ok((interpretar(&t).and_then(conferir)?, t)));
                match lido {
                    Ok((cena, texto)) => {
                        povoar(&mut commands, &objetos, &mut arquivo, cena, texto);
                        Ok("Cena carregada")
                    }
                    Err(erro) => {
                        arquivo.pode_salvar = false;
                        arquivo.no_disco = None;
                        Err(erro)
                    }
                }
            }
            PedidoDeCena::Substituir(cena, texto) => {
                let (cena, texto) = (cena.clone(), texto.clone());
                povoar(&mut commands, &objetos, &mut arquivo, cena, texto);
                Ok("Cena recarregada do disco")
            }
        };
        arquivo.aviso = match resultado {
            Ok(texto) => texto.to_string(),
            Err(erro) => {
                error!("{}: {erro}", arquivo.caminho.display());
                format!("Erro: {erro}")
            }
        };
    }
}

/// Troca os objetos da tela pelos de uma cena lida do arquivo aberto.
fn povoar(
    commands: &mut Commands,
    objetos: &DadosDaCena,
    arquivo: &mut ArquivoDaCena,
    cena: Cena,
    texto: String,
) {
    for (entidade, ..) in objetos {
        commands.entity(entidade).despawn();
    }
    for (ordem, objeto) in cena.objetos.iter().enumerate() {
        criar(commands, ordem as u32, objeto.clone());
    }
    arquivo.salvo = Some(cena);
    arquivo.pode_salvar = true;
    arquivo.no_disco = Some(texto);
    arquivo.mudou_fora = false;
    arquivo.recusou = false;
    arquivo.assentar = true;
}

/// Altera os objetos no lugar, para a seleção e as câmeras não serem recriadas.
pub fn restaurar(commands: &mut Commands, objetos: &DadosDaCena, retrato: &Instantaneo) {
    let mut faltando: Vec<_> = retrato.0.iter().collect();
    for (entidade, ordem, _, _, tipo, ..) in objetos {
        let achado = faltando.iter().position(|(n, o)| {
            *n == ordem.0 && std::mem::discriminant(&o.tipo) == std::mem::discriminant(tipo)
        });
        let Some(indice) = achado else {
            commands.entity(entidade).despawn();
            continue;
        };
        let (_, objeto) = faltando.remove(indice);
        let mut alvo = commands.entity(entidade);
        alvo.insert((Name::new(objeto.nome.clone()), transform_de(objeto)));
        // Reinserir o mesmo `Tipo` recriaria a malha sem necessidade.
        if objeto.tipo != *tipo {
            alvo.insert(objeto.tipo.clone());
        }
        // O Play pode ter escondido o objeto.
        if !objeto.tipo.e_interface() {
            alvo.insert(Visibility::Inherited);
        }
        // Sempre reinserido: esquece onde o pai estava antes de restaurar.
        match objeto.pai {
            Some(pai) => alvo.insert(Pai::novo(pai)),
            None => alvo.remove::<Pai>(),
        };
        match &objeto.prefab {
            Some(prefab) => alvo.insert(prefab.clone()),
            None => alvo.remove::<DoPrefab>(),
        };
        match &objeto.audio {
            Some(audio) => alvo.insert(audio.clone()),
            None => alvo.remove::<Audio>(),
        };
        match &objeto.animacao {
            Some(animacao) => alvo.insert(animacao.clone()),
            None => alvo.remove::<Animacao>(),
        };
        match &objeto.no_osso {
            Some(no_osso) => alvo.insert(no_osso.clone()),
            None => alvo.remove::<NoOsso>(),
        };
        match &objeto.navegacao {
            Some(nav) => alvo.insert(nav.clone()),
            None => alvo.remove::<Nav>(),
        };
        match &objeto.rede {
            Some(rede) => alvo.insert(rede.clone()),
            None => alvo.remove::<NaRede>(),
        };
        match &objeto.visual {
            Some(visual) => alvo.insert(visual.clone()),
            None => alvo.remove::<Visual>(),
        };
        match &objeto.particulas {
            Some(particulas) => alvo.insert(particulas.clone()),
            None => alvo.remove::<Particulas>(),
        };
        match &objeto.material {
            Some(arquivo) => alvo.insert(UsaMaterial(arquivo.clone())),
            None => alvo.remove::<UsaMaterial>(),
        };
        match &objeto.fisica {
            Some(fisica) => alvo.insert(fisica.clone()),
            None => alvo.remove::<Fisica>(),
        };
        match &objeto.logica {
            Some(logica) => alvo.insert(logica.clone()),
            None => alvo.remove::<Logica>(),
        };
        match objeto.scripts.is_empty() {
            false => alvo.insert(UsaScripts(objeto.scripts.clone())),
            true => alvo.remove::<UsaScripts>(),
        };
    }
    for (ordem, objeto) in faltando {
        criar(commands, *ordem, objeto.clone());
    }
}

pub fn transform_de(objeto: &Objeto) -> Transform {
    let (x, y, z) = objeto.rotacao;
    Transform {
        translation: objeto.posicao.into(),
        rotation: Quat::from_euler(
            EulerRot::XYZ,
            x.to_radians(),
            y.to_radians(),
            z.to_radians(),
        ),
        scale: objeto.escala.into(),
    }
}

pub fn criar(commands: &mut Commands, ordem: u32, objeto: Objeto) -> Entity {
    let transform = transform_de(&objeto);
    let mut entidade = commands.spawn((
        NaCena(ordem),
        Name::new(objeto.nome),
        transform,
        objeto.tipo,
    ));
    if let Some(pai) = objeto.pai {
        entidade.insert(Pai::novo(pai));
    }
    if let Some(prefab) = objeto.prefab {
        entidade.insert(prefab);
    }
    if let Some(audio) = objeto.audio {
        entidade.insert(audio);
    }
    if let Some(arquivo) = objeto.material {
        entidade.insert(UsaMaterial(arquivo));
    }
    if !objeto.scripts.is_empty() {
        entidade.insert(UsaScripts(objeto.scripts));
    }
    if let Some(fisica) = objeto.fisica {
        entidade.insert(fisica);
    }
    if let Some(animacao) = objeto.animacao {
        entidade.insert(animacao);
    }
    if let Some(particulas) = objeto.particulas {
        entidade.insert(particulas);
    }
    if let Some(no_osso) = objeto.no_osso {
        entidade.insert(no_osso);
    }
    if let Some(nav) = objeto.navegacao {
        entidade.insert(nav);
    }
    if let Some(rede) = objeto.rede {
        entidade.insert(rede);
    }
    if let Some(logica) = objeto.logica {
        entidade.insert(logica);
    }
    if let Some(visual) = objeto.visual {
        entidade.insert(visual);
    }
    entidade.id()
}

/// A última leitura boa de cada prefab.
pub type PrefabsBons = std::collections::HashMap<std::path::PathBuf, Vec<Objeto>>;

/// Os objetos do prefab. Enquanto outro programa o escreve (existe, mas não se
/// lê), vale a última leitura boa.
fn ler_prefab(caminho: &Path, bons: &mut PrefabsBons) -> Result<Vec<Objeto>, String> {
    match ler_objetos(caminho) {
        Ok(cena) => {
            bons.insert(caminho.to_path_buf(), cena.objetos.clone());
            Ok(cena.objetos)
        }
        Err(erro) if caminho.exists() => bons.get(caminho).cloned().ok_or(erro),
        Err(erro) => {
            bons.remove(caminho);
            Err(erro)
        }
    }
}

/// Uma cópia de prefab criada por um script: a raiz vai para `posicao` com o
/// nome dado, e os de dentro mantêm a distância dela.
pub fn instanciar(
    commands: &mut Commands,
    caminho: &Path,
    nome: &str,
    posicao: Vec3,
    primeiro: u32,
    ocupados: &mut std::collections::BTreeSet<String>,
    bons: &mut PrefabsBons,
) -> Result<u32, String> {
    let mut objetos = ler_prefab(caminho, bons)?;
    if objetos.iter().any(|o| o.tipo == Tipo::Camera) {
        return Err("um prefab com câmera não pode ser criado".into());
    }
    let raiz = objetos.iter().position(|o| o.pai.is_none());
    let raiz = raiz.ok_or("o prefab está vazio")?;
    let deslocamento = posicao - Vec3::from(objetos[raiz].posicao);
    // Os nomes de antes, para juntas e eventos entre eles apontarem para a cópia.
    let mut nomes = std::collections::HashMap::new();
    for (i, objeto) in objetos.iter().enumerate() {
        let novo = if i == raiz {
            nome.to_string()
        } else {
            let mut novo = objeto.nome.clone();
            let mut n = 1;
            while !ocupados.insert(novo.clone()) {
                n += 1;
                novo = format!("{} {n}", objeto.nome);
            }
            novo
        };
        nomes.insert(objeto.nome.clone(), novo);
    }
    let total = objetos.len() as u32;
    for (i, objeto) in objetos.iter_mut().enumerate() {
        objeto.nome = nomes[&objeto.nome].clone();
        objeto.pai = objeto.pai.map(|p| primeiro + p);
        objeto.posicao = (Vec3::from(objeto.posicao) + deslocamento).into();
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
        criar(commands, primeiro + i as u32, objeto.clone());
    }
    Ok(total)
}

/// Quatro casas decimais bastam e evitam ruído como `-0.0000001` no arquivo.
fn arredondar(v: Vec3) -> (f32, f32, f32) {
    let f = |n: f32| (n * 10_000.0).round() / 10_000.0 + 0.0;
    (f(v.x), f(v.y), f(v.z))
}

/// -180 e 180 são o mesmo ângulo: grava sempre 180, para o arquivo não oscilar.
fn sem_menos_180((x, y, z): (f32, f32, f32)) -> (f32, f32, f32) {
    let f = |n: f32| if n == -180.0 { 180.0 } else { n };
    (f(x), f(y), f(z))
}

/// Grava o `Transform` no formato do arquivo.
pub fn posicionar(objeto: &mut Objeto, transform: &Transform) {
    let (x, y, z) = transform.rotation.to_euler(EulerRot::XYZ);
    objeto.posicao = arredondar(transform.translation);
    objeto.rotacao = sem_menos_180(arredondar(
        Vec3::new(x, y, z) * 180.0 / std::f32::consts::PI,
    ));
    objeto.escala = arredondar(transform.scale);
}

/// Monta a descrição da cena a partir do que está na tela.
pub fn capturar(objetos: &DadosDaCena) -> Instantaneo {
    let mut lista: Vec<_> = objetos.iter().collect();
    lista.sort_by_key(|item| item.1.0);

    let objetos = lista
        .into_iter()
        .map(
            |(
                _,
                ordem,
                nome,
                transform,
                tipo,
                material,
                scripts,
                fisica,
                pai,
                audio,
                prefab,
                logica,
                animacao,
                particulas,
                (no_osso, nav, visual, rede),
            )| {
                let mut objeto = Objeto {
                    nome: nome.to_string(),
                    pai: pai.map(|p| p.numero),
                    papel: None,
                    material: material.map(|m| m.0.clone()),
                    scripts: scripts.map_or_else(Vec::new, |s| s.0.clone()),
                    script: None,
                    posicao: default(),
                    rotacao: default(),
                    escala: escala_padrao(),
                    tipo: tipo.clone(),
                    fisica: fisica.filter(|f| !f.vazia()).cloned(),
                    audio: audio.cloned(),
                    animacao: animacao.cloned(),
                    particulas: particulas.cloned(),
                    no_osso: no_osso.cloned(),
                    navegacao: nav.cloned(),
                    rede: rede.cloned(),
                    prefab: prefab.cloned(),
                    logica: logica.filter(|l| !l.vazia()).cloned(),
                    visual: visual.filter(|v| !v.vazio()).cloned(),
                };
                posicionar(&mut objeto, transform);
                // Quem segue um osso tem a posição recalculada a cada quadro:
                // gravá-la deixaria a cena sempre "não salva".
                if objeto.no_osso.is_some() {
                    objeto.posicao = default();
                    objeto.rotacao = default();
                }
                (ordem.0, objeto)
            },
        )
        .collect();
    Instantaneo(objetos)
}
