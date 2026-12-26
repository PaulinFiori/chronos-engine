//! A cena como arquivo de texto (RON): formato, carregamento e gravação.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    fisica::Fisica,
    projeto::{Material, Projeto},
};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Cena {
    pub objetos: Vec<Objeto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Objeto {
    pub nome: String,
    /// Arquivo de material, relativo a `assets/`. Substitui a cor do `tipo`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// Scripts Rhai que rodam no Play, em ordem, relativos a `assets/`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<String>,
    /// Formato antigo: lido e convertido em `scripts`, nunca gravado.
    #[serde(default, skip_serializing)]
    pub script: Option<String>,
    #[serde(default, skip_serializing)]
    pub papel: Option<PapelAntigo>,
    #[serde(default)]
    pub posicao: (f32, f32, f32),
    /// Em graus, ordem XYZ.
    #[serde(default)]
    pub rotacao: (f32, f32, f32),
    #[serde(default = "escala_padrao")]
    pub escala: (f32, f32, f32),
    pub tipo: Tipo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fisica: Option<Fisica>,
}

/// O antigo campo `papel`, que virou um script.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum PapelAntigo {
    Jogador,
    Inimigo,
}

impl Objeto {
    /// Converte os campos antigos, para cenas já salvas continuarem abrindo.
    fn atualizar_formato(&mut self) {
        self.scripts.extend(self.script.take());
        if let Some(papel) = self.papel.take() {
            let arquivo = match papel {
                PapelAntigo::Jogador => "scripts/jogador.rhai",
                PapelAntigo::Inimigo => "scripts/inimigo.rhai",
            };
            if !self.scripts.iter().any(|s| s == arquivo) {
                self.scripts.push(arquivo.to_string());
            }
        }
    }
}

/// O que o objeto é. Cores em RGB de 0 a 255.
#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Tipo {
    Plano {
        tamanho: f32,
        cor: (u8, u8, u8),
    },
    Capsula {
        raio: f32,
        comprimento: f32,
        cor: (u8, u8, u8),
    },
    Caixa {
        tamanho: (f32, f32, f32),
        cor: (u8, u8, u8),
    },
    Esfera {
        raio: f32,
        cor: (u8, u8, u8),
    },
    Sol {
        lux: f32,
    },
    Camera,
}

fn escala_padrao() -> (f32, f32, f32) {
    (1.0, 1.0, 1.0)
}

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
        Cena {
            objetos: self.0.iter().map(|(_, o)| o.clone()).collect(),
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
}

#[derive(Message, Clone)]
pub enum PedidoDeCena {
    Salvar,
    Carregar,
    Abrir(PathBuf),
    Restaurar(Instantaneo),
}

pub struct CenaPlugin;

impl Plugin for CenaPlugin {
    fn build(&self, app: &mut App) {
        let caminho = std::env::var_os("CHRONOS_CENA")
            .map(PathBuf::from)
            .unwrap_or_else(|| Projeto::default().raiz.join("cenas/principal.ron"));
        app.init_resource::<Projeto>()
            .init_resource::<VersaoDosMateriais>();
        app.insert_resource(ArquivoDaCena {
            caminho,
            salvo: None,
            pode_salvar: false,
            aviso: String::new(),
        })
        .add_message::<PedidoDeCena>()
        .add_systems(Startup, pedir_carregamento)
        .add_systems(PreUpdate, aplicar_tipo)
        .add_systems(Last, atender_pedidos);
    }
}

fn pedir_carregamento(mut pedidos: MessageWriter<PedidoDeCena>) {
    pedidos.write(PedidoDeCena::Carregar);
}

fn ler(caminho: &Path) -> Result<Cena, String> {
    let texto = std::fs::read_to_string(caminho).map_err(|e| e.to_string())?;
    let mut cena: Cena = ron::from_str(&texto).map_err(|e| e.to_string())?;
    cena.objetos.iter_mut().for_each(Objeto::atualizar_formato);
    let cameras = cena
        .objetos
        .iter()
        .filter(|o| o.tipo == Tipo::Camera)
        .count();
    if cameras != 1 {
        return Err(format!("a cena precisa de 1 câmera, mas tem {cameras}"));
    }
    Ok(cena)
}

/// Grava em um arquivo temporário e renomeia, para nunca deixar a cena pela metade.
fn gravar(caminho: &Path, cena: &Cena) -> Result<(), String> {
    let formato = ron::ser::PrettyConfig::default().struct_names(false);
    let texto = ron::ser::to_string_pretty(cena, formato).map_err(|e| e.to_string())?;
    let temporario = caminho.with_extension("ron.tmp");
    std::fs::write(&temporario, texto + "\n").map_err(|e| e.to_string())?;
    std::fs::rename(&temporario, caminho).map_err(|e| e.to_string())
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
            PedidoDeCena::Salvar => {
                let cena = capturar(&objetos).cena();
                gravar(&arquivo.caminho, &cena).map(|()| {
                    arquivo.salvo = Some(cena);
                    "Cena salva"
                })
            }
            PedidoDeCena::Carregar | PedidoDeCena::Abrir(_) => {
                if let PedidoDeCena::Abrir(caminho) = pedido {
                    arquivo.caminho = caminho.clone();
                }
                match ler(&arquivo.caminho) {
                    Ok(cena) => {
                        for (entidade, ..) in &objetos {
                            commands.entity(entidade).despawn();
                        }
                        for (ordem, objeto) in cena.objetos.iter().enumerate() {
                            criar(&mut commands, ordem as u32, objeto.clone());
                        }
                        arquivo.salvo = Some(cena);
                        arquivo.pode_salvar = true;
                        Ok("Cena carregada")
                    }
                    Err(erro) => {
                        arquivo.pode_salvar = false;
                        Err(erro)
                    }
                }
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

/// Altera os objetos no lugar, para a seleção e as câmeras não serem recriadas.
fn restaurar(commands: &mut Commands, objetos: &DadosDaCena, retrato: &Instantaneo) {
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
        match &objeto.material {
            Some(arquivo) => alvo.insert(UsaMaterial(arquivo.clone())),
            None => alvo.remove::<UsaMaterial>(),
        };
        match &objeto.fisica {
            Some(fisica) => alvo.insert(fisica.clone()),
            None => alvo.remove::<Fisica>(),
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

fn transform_de(objeto: &Objeto) -> Transform {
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

fn criar(commands: &mut Commands, ordem: u32, objeto: Objeto) {
    let transform = transform_de(&objeto);
    let mut entidade = commands.spawn((
        NaCena(ordem),
        Name::new(objeto.nome),
        transform,
        objeto.tipo,
    ));
    if let Some(arquivo) = objeto.material {
        entidade.insert(UsaMaterial(arquivo));
    }
    if !objeto.scripts.is_empty() {
        entidade.insert(UsaScripts(objeto.scripts));
    }
    if let Some(fisica) = objeto.fisica {
        entidade.insert(fisica);
    }
}

/// Cria ou atualiza malha, material e luz quando o `Tipo` ou o material mudam.
/// Assim o editor só precisa alterar os componentes.
fn aplicar_tipo(
    mut commands: Commands,
    objetos: Query<(Entity, Ref<Tipo>, Option<Ref<UsaMaterial>>)>,
    mut removidos: RemovedComponents<UsaMaterial>,
    versao: Res<VersaoDosMateriais>,
    projeto: Res<Projeto>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materiais: ResMut<Assets<StandardMaterial>>,
) {
    let removidos: Vec<Entity> = removidos.read().collect();
    for (entidade, tipo, usa) in &objetos {
        let mudou = tipo.is_changed()
            || removidos.contains(&entidade)
            || usa
                .as_ref()
                .is_some_and(|m| m.is_changed() || versao.is_changed());
        if !mudou {
            continue;
        }
        // Sem arquivo (ou com arquivo quebrado), vale a cor do `Tipo`.
        let do_arquivo = usa
            .as_ref()
            .and_then(|m| Material::ler(&projeto.raiz.join(&m.0)).ok());
        let mut material = |(r, g, b): (u8, u8, u8)| {
            let novo = match &do_arquivo {
                Some(m) => StandardMaterial {
                    base_color: Color::srgb_u8(m.cor.0, m.cor.1, m.cor.2),
                    metallic: m.metalico,
                    perceptual_roughness: m.rugosidade,
                    ..default()
                },
                None => Color::srgb_u8(r, g, b).into(),
            };
            MeshMaterial3d(materiais.add(novo))
        };
        let mut entidade = commands.entity(entidade);
        match *tipo {
            Tipo::Plano { tamanho, cor } => entidade.insert((
                Mesh3d(meshes.add(Plane3d::default().mesh().size(tamanho, tamanho))),
                material(cor),
            )),
            Tipo::Capsula {
                raio,
                comprimento,
                cor,
            } => entidade.insert((
                Mesh3d(meshes.add(Capsule3d::new(raio, comprimento))),
                material(cor),
            )),
            Tipo::Caixa {
                tamanho: (x, y, z),
                cor,
            } => entidade.insert((Mesh3d(meshes.add(Cuboid::new(x, y, z))), material(cor))),
            Tipo::Esfera { raio, cor } => {
                entidade.insert((Mesh3d(meshes.add(Sphere::new(raio))), material(cor)))
            }
            Tipo::Sol { lux } => entidade.insert(DirectionalLight {
                illuminance: lux,
                shadow_maps_enabled: true,
                ..default()
            }),
            Tipo::Camera => entidade.insert(Camera3d::default()),
        };
    }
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

/// Monta a descrição da cena a partir do que está na tela.
pub fn capturar(objetos: &DadosDaCena) -> Instantaneo {
    let mut lista: Vec<_> = objetos.iter().collect();
    lista.sort_by_key(|item| item.1.0);

    let objetos = lista
        .into_iter()
        .map(
            |(_, ordem, nome, transform, tipo, material, scripts, fisica)| {
                let (x, y, z) = transform.rotation.to_euler(EulerRot::XYZ);
                let objeto = Objeto {
                    nome: nome.to_string(),
                    papel: None,
                    material: material.map(|m| m.0.clone()),
                    scripts: scripts.map_or_else(Vec::new, |s| s.0.clone()),
                    script: None,
                    posicao: arredondar(transform.translation),
                    rotacao: sem_menos_180(arredondar(
                        Vec3::new(x, y, z) * 180.0 / std::f32::consts::PI,
                    )),
                    escala: arredondar(transform.scale),
                    tipo: tipo.clone(),
                    fisica: fisica.filter(|f| !f.vazia()).cloned(),
                };
                (ordem.0, objeto)
            },
        )
        .collect();
    Instantaneo(objetos)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn app_sem_janela(caminho: &Path) -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .add_plugins(CenaPlugin);
        app.world_mut().resource_mut::<ArquivoDaCena>().caminho = caminho.into();
        app.update();
        app
    }

    fn pedir(app: &mut App, pedido: PedidoDeCena) {
        app.world_mut().write_message(pedido);
        app.update();
    }

    fn temporario(nome: &str) -> PathBuf {
        std::env::temp_dir().join(format!("chronos-{}-{nome}.ron", std::process::id()))
    }

    #[test]
    fn edicao_salva_volta_ao_recarregar() {
        let caminho = temporario("ida-e-volta");
        let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
        std::fs::copy(&original, &caminho).unwrap();
        let mut app = app_sem_janela(&caminho);

        // Sem mexer em nada, salvar mantém o mesmo conteúdo.
        pedir(&mut app, PedidoDeCena::Salvar);
        assert_eq!(ler(&caminho).unwrap(), ler(&original).unwrap());

        let mut consulta = app.world_mut().query::<(&Name, &mut Transform)>();
        for (nome, mut transform) in consulta.iter_mut(app.world_mut()) {
            if nome.as_str() == "Jogador" {
                transform.translation.x = 3.5;
            }
        }
        pedir(&mut app, PedidoDeCena::Salvar);
        pedir(&mut app, PedidoDeCena::Carregar);
        pedir(&mut app, PedidoDeCena::Salvar);

        let salva = ler(&caminho).unwrap();
        assert_eq!(salva.objetos.len(), 5);
        assert_eq!(salva.objetos[1].posicao.0, 3.5);
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn mudar_o_tipo_atualiza_a_malha_e_e_salvo() {
        let caminho = temporario("tipo");
        let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
        std::fs::copy(original, &caminho).unwrap();
        let mut app = app_sem_janela(&caminho);
        app.update();

        let mut consulta = app
            .world_mut()
            .query::<(Entity, &mut Tipo, &Mesh3d, &Name)>();
        let (jogador, malha_antes) = {
            let (entidade, mut tipo, malha, _) = consulta
                .iter_mut(app.world_mut())
                .find(|item| item.3.as_str() == "Jogador")
                .unwrap();
            *tipo = Tipo::Caixa {
                tamanho: (1.0, 2.0, 3.0),
                cor: (1, 2, 3),
            };
            (entidade, malha.0.id())
        };
        app.update();
        assert_ne!(
            app.world().get::<Mesh3d>(jogador).unwrap().0.id(),
            malha_antes
        );

        pedir(&mut app, PedidoDeCena::Salvar);
        let salva = ler(&caminho).unwrap();
        assert_eq!(
            salva.objetos[1].tipo,
            Tipo::Caixa {
                tamanho: (1.0, 2.0, 3.0),
                cor: (1, 2, 3),
            }
        );
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn restaurar_traz_de_volta_o_que_foi_excluido() {
        use bevy::ecs::system::RunSystemOnce;

        let caminho = temporario("restaurar");
        let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
        std::fs::copy(original, &caminho).unwrap();
        let mut app = app_sem_janela(&caminho);
        let retrato = |app: &mut App| {
            app.world_mut()
                .run_system_once(|objetos: DadosDaCena| capturar(&objetos))
                .unwrap()
        };
        let antes = retrato(&mut app);

        let mut consulta = app.world_mut().query::<(Entity, &Name)>();
        let (jogador, _) = consulta
            .iter(app.world())
            .find(|(_, n)| n.as_str() == "Jogador")
            .unwrap();
        app.world_mut().despawn(jogador);
        assert_eq!(retrato(&mut app).0.len(), antes.0.len() - 1);

        pedir(&mut app, PedidoDeCena::Restaurar(antes.clone()));
        assert_eq!(retrato(&mut app), antes);
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn papel_antigo_vira_script_e_some_do_arquivo() {
        let caminho = temporario("papel");
        let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
        std::fs::copy(original, &caminho).unwrap();
        let mut app = app_sem_janela(&caminho);

        pedir(&mut app, PedidoDeCena::Salvar);
        let salva = ler(&caminho).unwrap();
        assert_eq!(salva.objetos[1].scripts, ["scripts/jogador.rhai"]);
        assert_eq!(salva.objetos[2].scripts, ["scripts/inimigo.rhai"]);
        assert!(!std::fs::read_to_string(&caminho).unwrap().contains("papel"));
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn arquivo_com_erro_nao_e_sobrescrito() {
        let caminho = temporario("com-erro");
        std::fs::write(&caminho, "(objetos: [").unwrap();
        let mut app = app_sem_janela(&caminho);

        pedir(&mut app, PedidoDeCena::Salvar);
        assert_eq!(std::fs::read_to_string(&caminho).unwrap(), "(objetos: [");
        std::fs::remove_file(caminho).unwrap();
    }
}
