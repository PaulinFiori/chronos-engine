//! A tela de carregamento entre uma cena e outra: cobre a vista e segura o jogo
//! até os modelos e as imagens da cena nova chegarem.

use bevy::{
    asset::{LoadState, RecursiveDependencyLoadState},
    prelude::*,
    text::FontSize,
    world_serialization::WorldAssetRoot,
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::NaCena,
    config::ConfigDoProjeto,
    fontes::{FontesDoJogo, fonte_do_texto},
    jogo::Jogo,
    projeto::Projeto,
};

/// Fica em `carregamento`, no `projeto.ron` (só se mudado).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Carregamento {
    pub ligada: bool,
    pub cor: (u8, u8, u8),
    /// Imagem de fundo, relativa a `assets/`; vazia usa só a cor.
    pub imagem: String,
    pub texto: String,
    /// Segundos mínimos à mostra.
    pub minimo: f32,
}

impl Default for Carregamento {
    fn default() -> Self {
        Self {
            ligada: true,
            cor: (12, 13, 18),
            imagem: String::new(),
            texto: "Carregando…".into(),
            minimo: 0.0,
        }
    }
}

/// Os quadros que a tela fica mesmo sem nada para carregar: é o que dá tempo de
/// a cena nova nascer e pedir os arquivos.
const QUADROS: u32 = 3;

#[derive(Component)]
struct Tela;

#[derive(Default)]
struct Estado {
    trocas: u32,
    quadros: u32,
    segundos: f32,
}

#[allow(clippy::too_many_arguments)]
fn mostrar(
    mut commands: Commands,
    mut jogo: ResMut<Jogo>,
    config: Option<Res<ConfigDoProjeto>>,
    traducoes: Option<Res<crate::idioma::Traducoes>>,
    servidor: Option<Res<AssetServer>>,
    cache: Option<ResMut<FontesDoJogo>>,
    arquivos_de_fonte: Option<ResMut<Assets<Font>>>,
    projeto: Option<Res<Projeto>>,
    tempo: Res<Time<Real>>,
    telas: Query<Entity, With<Tela>>,
    cameras: Query<Entity, (With<Camera>, With<NaCena>)>,
    modelos: Query<&WorldAssetRoot, With<NaCena>>,
    imagens: Query<&ImageNode>,
    mut estado: Local<Estado>,
) {
    let padrao = Carregamento::default();
    let definida = config.as_ref().map_or(&padrao, |c| &c.carregamento);
    if jogo.cenas_trocadas != estado.trocas {
        let trocou = jogo.cenas_trocadas > estado.trocas;
        estado.trocas = jogo.cenas_trocadas;
        if trocou && jogo.rodando() && definida.ligada {
            *estado = Estado {
                trocas: estado.trocas,
                ..default()
            };
            jogo.carregando = true;
            for antiga in &telas {
                commands.entity(antiga).despawn();
            }
            let texto = traducoes
                .as_deref()
                .map_or_else(|| definida.texto.clone(), |t| t.resolver(&definida.texto));
            // A tela de carregamento usa a fonte do projeto.
            let cadeia = match (cache, arquivos_de_fonte, &projeto) {
                (Some(mut cache), Some(mut fontes), Some(projeto)) => {
                    let padrao = config.as_ref().map_or("", |c| &c.tipografia_padrao);
                    cache.cadeia(&projeto.raiz, "", padrao, &mut fontes)
                }
                _ => Vec::new(),
            };
            criar(
                &mut commands,
                definida,
                &texto,
                servidor.as_deref(),
                &cadeia,
            );
            return;
        }
    }
    if !jogo.carregando {
        // O Parar também passa por aqui.
        for tela in &telas {
            commands.entity(tela).despawn();
        }
        return;
    }
    estado.quadros += 1;
    estado.segundos += tempo.delta_secs();
    // A câmera da cena nova: é onde a tela aparece.
    if let Some(camera) = cameras.iter().next() {
        for tela in &telas {
            commands.entity(tela).insert(UiTargetCamera(camera));
        }
    }
    let faltando = servidor.as_ref().is_some_and(|servidor| {
        modelos.iter().any(|m| {
            matches!(
                servidor.recursive_dependency_load_state(&m.0),
                RecursiveDependencyLoadState::Loading
            )
        }) || imagens
            .iter()
            .any(|i| matches!(servidor.load_state(&i.image), LoadState::Loading))
    });
    if !faltando && estado.quadros >= QUADROS && estado.segundos >= definida.minimo {
        jogo.carregando = false;
    }
}

fn criar(
    commands: &mut Commands,
    definida: &Carregamento,
    texto: &str,
    servidor: Option<&AssetServer>,
    cadeia: &[Handle<Font>],
) {
    let (r, g, b) = definida.cor;
    let mut tela = commands.spawn((
        Tela,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgb_u8(r, g, b)),
        GlobalZIndex(i32::MAX),
    ));
    if !definida.imagem.is_empty()
        && let Some(servidor) = servidor
    {
        tela.insert(ImageNode {
            image: servidor.load(definida.imagem.clone()),
            image_mode: NodeImageMode::Stretch,
            ..default()
        });
    }
    if let Some(reserva) = cadeia.last() {
        tela.with_child((
            Text::new(texto.to_string()),
            TextFont {
                font: fonte_do_texto(cadeia, reserva),
                font_size: FontSize::Px(32.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
    }
}

pub struct CarregamentoPlugin;

impl Plugin for CarregamentoPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, mostrar);
    }
}
