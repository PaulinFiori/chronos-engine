//! A interface do jogo, em 2D: `Canvas`, `Imagem` e `Texto`, desenhados por
//! cima da câmera da cena com o `bevy_ui`.
//!
//! Os objetos continuam sendo objetos comuns da cena. No `Transform`, X e Y são
//! pixels a partir da âncora (Y para cima), Z é a ordem de desenho, e rotação Z
//! e escala valem como de costume. Os nós do `bevy_ui` são entidades à parte,
//! refeitas quando algo muda, como os corpos da física.

use std::collections::HashMap;

use bevy::{
    prelude::*,
    text::{FontSize, FontSource},
    ui::UiSystems,
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::{NaCena, Tipo},
    fisica::Mundo,
    jogo::Jogo,
    parentesco::Pai,
};

/// De que ponto da tela a posição é medida. O mesmo ponto do elemento fica ali:
/// ancorado embaixo à esquerda, é o canto de baixo à esquerda dele.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum Ancora {
    AltoEsquerda,
    Alto,
    AltoDireita,
    Esquerda,
    #[default]
    Centro,
    Direita,
    BaixoEsquerda,
    Baixo,
    BaixoDireita,
}

impl Ancora {
    pub const TODAS: [Self; 9] = [
        Self::AltoEsquerda,
        Self::Alto,
        Self::AltoDireita,
        Self::Esquerda,
        Self::Centro,
        Self::Direita,
        Self::BaixoEsquerda,
        Self::Baixo,
        Self::BaixoDireita,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Self::AltoEsquerda => "Alto à esquerda",
            Self::Alto => "Alto",
            Self::AltoDireita => "Alto à direita",
            Self::Esquerda => "Esquerda",
            Self::Centro => "Centro",
            Self::Direita => "Direita",
            Self::BaixoEsquerda => "Baixo à esquerda",
            Self::Baixo => "Baixo",
            Self::BaixoDireita => "Baixo à direita",
        }
    }

    /// Onde fica na tela, de 0 a 1, com o Y para baixo.
    fn fracao(self) -> Vec2 {
        let i = Self::TODAS.iter().position(|a| *a == self).unwrap_or(4);
        Vec2::new((i % 3) as f32, (i / 3) as f32) / 2.0
    }
}

/// Um elemento da cena, só com o que o desenho usa.
struct Elemento<'a> {
    entidade: Entity,
    numero: u32,
    pai: Option<u32>,
    transform: Transform,
    tipo: &'a Tipo,
    /// As variáveis dos scripts, no Play.
    variaveis: Option<&'a rhai::Map>,
}

#[derive(Debug, Clone, PartialEq)]
enum Conteudo {
    Imagem {
        arquivo: String,
        cor: [u8; 4],
        tamanho: Vec2,
        preenchimento: f32,
    },
    Texto {
        texto: String,
        tamanho: f32,
        cor: [u8; 4],
    },
}

/// Como um elemento sai na tela, em pontos da vista do jogo.
#[derive(Debug, Clone, PartialEq)]
struct Desenho {
    ordem: i32,
    ponto: Vec2,
    ancora: Ancora,
    /// Graus, no sentido anti-horário.
    giro: f32,
    escala: Vec2,
    /// Quantos pontos da vista vale um pixel da referência.
    fator: f32,
    conteudo: Conteudo,
}

fn numero_de(valor: &rhai::Dynamic) -> Option<f32> {
    let n = valor
        .as_float()
        .or_else(|_| valor.as_int().map(|n| n as f64));
    n.ok().map(|n| n as f32).filter(|n| n.is_finite())
}

/// `[r, g, b]` vindo de um script.
fn cor_de(valor: &rhai::Dynamic) -> Option<(u8, u8, u8)> {
    let lista = valor.clone().into_array().ok()?;
    let canal = |i: usize| numero_de(lista.get(i)?).map(|n| n.clamp(0.0, 255.0) as u8);
    Some((canal(0)?, canal(1)?, canal(2)?))
}

fn com_opacidade((r, g, b): (u8, u8, u8), opacidade: f32) -> [u8; 4] {
    [r, g, b, (opacidade.clamp(0.0, 1.0) * 255.0).round() as u8]
}

/// O que desenhar numa vista deste tamanho. Só aparece o que está dentro de um
/// Canvas.
fn calcular(elementos: &[Elemento], vista: Vec2) -> Vec<(Entity, Desenho)> {
    let por_numero: HashMap<u32, &Elemento> = elementos.iter().map(|e| (e.numero, e)).collect();
    let variavel = |e: &Elemento, nome: &str| e.variaveis.and_then(|v| v.get(nome)).cloned();
    let mut saida = Vec::new();
    for elemento in elementos {
        if !matches!(elemento.tipo, Tipo::Imagem { .. } | Tipo::Texto { .. }) {
            continue;
        }
        // Sobe até o Canvas. A âncora é a do elemento mais de cima dentro dele,
        // para um painel e o que está nele medirem do mesmo ponto.
        let mut atual = elemento;
        let mut ancora = Ancora::default();
        let mut visivel = true;
        let mut canvas = None;
        for _ in 0..=elementos.len() {
            visivel &= variavel(atual, "visivel").and_then(|v| v.as_bool().ok()) != Some(false);
            match atual.tipo {
                Tipo::Canvas { largura, altura } => {
                    canvas = Some(Vec2::new(*largura, *altura));
                    break;
                }
                Tipo::Imagem { ancora: a, .. } | Tipo::Texto { ancora: a, .. } => ancora = *a,
                _ => {}
            }
            let Some(&acima) = atual.pai.and_then(|p| por_numero.get(&p)) else {
                break;
            };
            atual = acima;
        }
        let Some(referencia) = canvas.filter(|_| visivel) else {
            continue;
        };
        // Cabe a resolução de referência inteira, sem distorcer.
        let fator = (vista / referencia.max(Vec2::ONE)).min_element();
        let cor_do_script = variavel(elemento, "cor").and_then(|v| cor_de(&v));
        let conteudo = match elemento.tipo {
            Tipo::Imagem {
                arquivo,
                cor,
                opacidade,
                tamanho,
                preenchimento,
                ..
            } => Conteudo::Imagem {
                arquivo: arquivo.clone(),
                cor: com_opacidade(cor_do_script.unwrap_or(*cor), *opacidade),
                tamanho: Vec2::new(tamanho.0, tamanho.1).max(Vec2::ZERO) * fator,
                preenchimento: variavel(elemento, "preenchimento")
                    .and_then(|v| numero_de(&v))
                    .unwrap_or(*preenchimento)
                    .clamp(0.0, 1.0),
            },
            Tipo::Texto {
                texto,
                tamanho,
                cor,
                opacidade,
                ..
            } => Conteudo::Texto {
                texto: variavel(elemento, "texto").map_or_else(|| texto.clone(), |v| v.to_string()),
                tamanho: (tamanho * fator).max(1.0),
                cor: com_opacidade(cor_do_script.unwrap_or(*cor), *opacidade),
            },
            _ => continue,
        };
        let t = elemento.transform;
        let deslocamento = Vec2::new(t.translation.x, -t.translation.y) * fator;
        let desenho = Desenho {
            ordem: 0,
            ponto: vista * ancora.fracao() + deslocamento,
            ancora,
            giro: t.rotation.to_euler(EulerRot::YXZ).2.to_degrees(),
            escala: t.scale.truncate(),
            fator,
            conteudo,
        };
        saida.push((t.translation.z, elemento.numero, elemento.entidade, desenho));
    }
    // Z maior na frente; empatados, o que vem depois na lista.
    saida.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    saida
        .into_iter()
        .enumerate()
        .map(|(i, (_, _, entidade, mut desenho))| {
            desenho.ordem = i as i32;
            (entidade, desenho)
        })
        .collect()
}

/// A mesma fonte do editor, com os acentos, também no build.
#[derive(Resource)]
struct FonteDaInterface(Handle<Font>);

fn carregar_fonte(mut commands: Commands, mut fontes: ResMut<Assets<Font>>) {
    let bytes = include_bytes!("../fontes/NotoSans-Regular.ttf").to_vec();
    commands.insert_resource(FonteDaInterface(fontes.add(Font::from_bytes(bytes))));
}

/// O retângulo de um elemento na vista, para o editor selecionar e arrastar.
#[derive(Debug, Clone, Copy)]
pub struct Caixa {
    pub entidade: Entity,
    /// Quanto maior, mais na frente.
    pub ordem: i32,
    /// Onde a posição do objeto fica na vista.
    pub ponto: Vec2,
    /// A parte da caixa que fica no `ponto`, de 0 a 1.
    pub fracao: Vec2,
    /// Graus, no sentido anti-horário.
    pub giro: f32,
    pub escala: Vec2,
    /// Antes da escala.
    pub tamanho: Vec2,
    pub fator: f32,
    pub texto: bool,
}

/// Girar na tela, onde o Y aponta para baixo.
fn girar(graus: f32, v: Vec2) -> Vec2 {
    Vec2::from_angle(-graus.to_radians()).rotate(v)
}

impl Caixa {
    /// Um ponto da caixa na vista: (0, 0) é o canto de cima à esquerda.
    pub fn na_vista(&self, parte: Vec2) -> Vec2 {
        let local = (parte - self.fracao) * self.tamanho * self.escala;
        self.ponto + girar(self.giro, local)
    }

    pub fn contem(&self, p: Vec2) -> bool {
        let local = girar(-self.giro, p - self.ponto);
        let a = (-self.fracao) * self.tamanho * self.escala;
        let b = (Vec2::ONE - self.fracao) * self.tamanho * self.escala;
        local.cmpge(a.min(b)).all() && local.cmple(a.max(b)).all()
    }

    /// Puxar a alça `parte` por `delta` (na vista), com o lado oposto parado.
    /// Devolve o tamanho novo, em pixels da referência, e quanto a posição anda
    /// (Y para cima). O texto muda por igual nos dois eixos.
    pub fn redimensionar(&self, parte: Vec2, delta: Vec2) -> (Vec2, Vec2) {
        let escala = self.escala.abs().max(Vec2::splat(0.001)) * self.escala.signum();
        let local = girar(-self.giro, delta) / escala;
        // -1 puxa o lado de cima ou da esquerda; 0 não mexe no eixo.
        let lado = (parte - Vec2::splat(0.5)) * 2.0;
        let lado = lado.round();
        let minimo = Vec2::splat(self.fator);
        let mut tamanho = (self.tamanho + local * lado).max(minimo);
        if self.texto {
            tamanho = self.tamanho * (tamanho.y / self.tamanho.y.max(0.001));
        }
        let cresceu = tamanho - self.tamanho;
        // Do lado parado até o ponto da posição.
        let parado = |l: f32, f: f32| match l {
            l if l > 0.0 => f,
            l if l < 0.0 => f - 1.0,
            _ => 0.0,
        };
        let anda =
            Vec2::new(parado(lado.x, self.fracao.x), parado(lado.y, self.fracao.y)) * cresceu;
        let anda = girar(self.giro, anda * self.escala) / self.fator;
        (tamanho / self.fator, Vec2::new(anda.x, -anda.y))
    }
}

struct Desenhado {
    raiz: Entity,
    texto: Option<Entity>,
    camera: Entity,
    desenho: Desenho,
}

/// Os nós desenhados de cada objeto.
#[derive(Resource, Default)]
pub struct Desenhados(HashMap<Entity, Desenhado>);

impl Desenhados {
    /// As caixas, da mais de trás para a mais da frente. A de um texto só
    /// existe depois que ele é medido.
    pub fn caixas(&self, nos: &Query<&ComputedNode>) -> Vec<Caixa> {
        let mut caixas: Vec<Caixa> = self
            .0
            .iter()
            .filter_map(|(&entidade, feito)| {
                let d = &feito.desenho;
                let (tamanho, texto) = match d.conteudo {
                    Conteudo::Imagem { tamanho, .. } => (tamanho, false),
                    Conteudo::Texto { .. } => {
                        let no = nos.get(feito.texto?).ok()?;
                        (no.size() * no.inverse_scale_factor(), true)
                    }
                };
                Some(Caixa {
                    entidade,
                    ordem: d.ordem,
                    ponto: d.ponto,
                    fracao: d.ancora.fracao(),
                    giro: d.giro,
                    escala: d.escala,
                    tamanho,
                    fator: d.fator,
                    texto,
                })
            })
            .filter(|c| c.tamanho.min_element() > 0.0 && c.fator > 0.0)
            .collect();
        caixas.sort_by_key(|c| c.ordem);
        caixas
    }
}

fn criar_nos(
    commands: &mut Commands,
    camera: Entity,
    desenho: &Desenho,
    fonte: &Handle<Font>,
    servidor: &AssetServer,
) -> (Entity, Option<Entity>) {
    let mut no_do_texto = None;
    let fracao = desenho.ancora.fracao();
    let alinhar = |f: f32| match f {
        0.0 => (JustifyContent::FlexStart, AlignItems::FlexStart),
        1.0 => (JustifyContent::FlexEnd, AlignItems::FlexEnd),
        _ => (JustifyContent::Center, AlignItems::Center),
    };
    // Uma caixa sem tamanho no ponto da âncora: o conteúdo se alinha em volta
    // dela, seja qual for a medida, e gira em torno desse ponto.
    let raiz = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(desenho.ponto.x),
                top: Val::Px(desenho.ponto.y),
                width: Val::Px(0.0),
                height: Val::Px(0.0),
                justify_content: alinhar(fracao.x).0,
                align_items: alinhar(fracao.y).1,
                ..default()
            },
            UiTransform {
                scale: desenho.escala,
                rotation: Rot2::degrees(-desenho.giro),
                ..default()
            },
            UiTargetCamera(camera),
            GlobalZIndex(desenho.ordem),
        ))
        .id();
    let cor = |[r, g, b, a]: [u8; 4]| Color::srgba_u8(r, g, b, a);
    match &desenho.conteudo {
        Conteudo::Imagem {
            arquivo,
            cor: tinta,
            tamanho,
            preenchimento,
        } => {
            let fixo = |largura: f32| Node {
                width: Val::Px(largura),
                height: Val::Px(tamanho.y),
                flex_shrink: 0.0,
                ..default()
            };
            let mut imagem = commands.spawn(fixo(tamanho.x));
            if arquivo.is_empty() {
                imagem.insert(BackgroundColor(cor(*tinta)));
            } else {
                imagem.insert(ImageNode {
                    image: servidor.load(arquivo.clone()),
                    color: cor(*tinta),
                    image_mode: NodeImageMode::Stretch,
                    ..default()
                });
            }
            let imagem = imagem.id();
            // O preenchimento corta a imagem, sem espremê-la.
            let mut corte = fixo(tamanho.x * preenchimento);
            corte.overflow = Overflow::clip();
            let corte = commands.spawn(corte).add_child(imagem).id();
            let caixa = commands.spawn(fixo(tamanho.x)).add_child(corte).id();
            commands.entity(raiz).add_child(caixa);
        }
        Conteudo::Texto {
            texto,
            tamanho,
            cor: tinta,
        } => {
            let texto = commands
                .spawn((
                    Text::new(texto.clone()),
                    TextFont {
                        font: FontSource::Handle(fonte.clone()),
                        font_size: FontSize::Px(*tamanho),
                        ..default()
                    },
                    TextColor(cor(*tinta)),
                    TextLayout::no_wrap(),
                    Node {
                        flex_shrink: 0.0,
                        ..default()
                    },
                ))
                .id();
            commands.entity(raiz).add_child(texto);
            no_do_texto = Some(texto);
        }
    }
    (raiz, no_do_texto)
}

fn sincronizar(
    mut commands: Commands,
    objetos: Query<(Entity, &NaCena, &Transform, &Tipo, Option<&Pai>)>,
    cameras: Query<&Camera>,
    jogo: Res<Jogo>,
    mundo: Res<Mundo>,
    fonte: Res<FonteDaInterface>,
    servidor: Res<AssetServer>,
    mut desenhados: ResMut<Desenhados>,
) {
    // A interface é a da câmera da cena: a do editor não a mostra.
    let camera = objetos
        .iter()
        .find(|o| *o.3 == Tipo::Camera)
        .and_then(|o| Some((o.0, cameras.get(o.0).ok()?.logical_viewport_size()?)));
    let novos = camera.map_or_else(Vec::new, |(_, vista)| {
        let elementos: Vec<Elemento> = objetos
            .iter()
            .map(|(entidade, numero, transform, tipo, pai)| Elemento {
                entidade,
                numero: numero.0,
                pai: pai.map(|p| p.numero),
                transform: *transform,
                tipo,
                variaveis: mundo
                    .estados
                    .get(&entidade)
                    .filter(|_| jogo.rodando())
                    .map(|e| &e.variaveis),
            })
            .collect();
        calcular(&elementos, vista)
    });
    let mut velhos = std::mem::take(&mut desenhados.0);
    for (dono, desenho) in novos {
        let Some((camera, _)) = camera else { break };
        let feito = match velhos.remove(&dono) {
            Some(feito) if feito.camera == camera && feito.desenho == desenho => feito,
            atual => {
                let (raiz, texto) = criar_nos(&mut commands, camera, &desenho, &fonte.0, &servidor);
                if let Some(velho) = atual {
                    commands.entity(velho.raiz).despawn();
                }
                Desenhado {
                    raiz,
                    texto,
                    camera,
                    desenho,
                }
            }
        };
        desenhados.0.insert(dono, feito);
    }
    for velho in velhos.into_values() {
        commands.entity(velho.raiz).despawn();
    }
}

pub struct InterfacePlugin;

impl Plugin for InterfacePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Desenhados>()
            .add_systems(Startup, carregar_fonte)
            .add_systems(PostUpdate, sincronizar.before(UiSystems::Prepare));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn elemento<'a>(numero: u32, pai: Option<u32>, tipo: &'a Tipo) -> Elemento<'a> {
        Elemento {
            entidade: Entity::from_raw_u32(numero + 1).unwrap(),
            numero,
            pai,
            transform: Transform::default(),
            tipo,
            variaveis: None,
        }
    }

    fn canvas() -> Tipo {
        Tipo::Canvas {
            largura: 1000.0,
            altura: 500.0,
        }
    }

    fn imagem(ancora: Ancora) -> Tipo {
        Tipo::Imagem {
            arquivo: String::new(),
            cor: (255, 0, 0),
            opacidade: 1.0,
            tamanho: (100.0, 20.0),
            preenchimento: 1.0,
            ancora,
        }
    }

    #[test]
    fn a_ancora_e_a_escala_do_canvas_posicionam_o_elemento() {
        let (canvas, barra) = (canvas(), imagem(Ancora::BaixoEsquerda));
        let mut filho = elemento(1, Some(0), &barra);
        filho.transform.translation = Vec3::new(10.0, 30.0, 0.0);
        let saida = calcular(
            &[elemento(0, None, &canvas), filho],
            Vec2::new(500.0, 250.0),
        );
        assert_eq!(saida.len(), 1);
        assert_eq!(saida[0].1.ponto, Vec2::new(5.0, 235.0));
        assert!(matches!(
            saida[0].1.conteudo,
            Conteudo::Imagem { tamanho, .. } if tamanho == Vec2::new(50.0, 10.0)
        ));
    }

    #[test]
    fn redimensionar_mantem_o_lado_oposto_parado() {
        let caixa = Caixa {
            entidade: Entity::from_raw_u32(1).unwrap(),
            ordem: 0,
            ponto: Vec2::new(100.0, 100.0),
            fracao: Vec2::splat(0.5),
            giro: 0.0,
            escala: Vec2::ONE,
            tamanho: Vec2::new(40.0, 20.0),
            fator: 0.5,
            texto: false,
        };
        assert!(caixa.contem(Vec2::new(119.0, 91.0)));
        assert!(!caixa.contem(Vec2::new(121.0, 100.0)));
        // Canto de baixo à direita: cresce e o centro anda metade.
        let (tamanho, anda) = caixa.redimensionar(Vec2::ONE, Vec2::new(10.0, 10.0));
        assert_eq!(tamanho, Vec2::new(100.0, 60.0));
        assert_eq!(anda, Vec2::new(10.0, -10.0));
        // Lado esquerdo: só a largura.
        let (tamanho, anda) = caixa.redimensionar(Vec2::new(0.0, 0.5), Vec2::new(-10.0, 9.0));
        assert_eq!(tamanho, Vec2::new(100.0, 40.0));
        assert_eq!(anda, Vec2::new(-10.0, 0.0));
    }

    #[test]
    fn fora_de_um_canvas_nao_aparece_e_o_z_ordena() {
        let (canvas, centro) = (canvas(), imagem(Ancora::Centro));
        let solto = elemento(1, None, &centro);
        let mut frente = elemento(2, Some(0), &centro);
        frente.transform.translation.z = 1.0;
        let atras = elemento(3, Some(0), &centro);
        let todos = [elemento(0, None, &canvas), solto, frente, atras];
        let saida = calcular(&todos, Vec2::new(1000.0, 500.0));
        let donos: Vec<Entity> = saida.iter().map(|s| s.0).collect();
        assert_eq!(donos, [todos[3].entidade, todos[2].entidade]);
    }

    #[test]
    fn o_script_muda_o_texto_o_preenchimento_e_esconde() {
        let canvas = canvas();
        let barra = imagem(Ancora::Centro);
        let texto = Tipo::Texto {
            texto: "Vida".into(),
            tamanho: 20.0,
            cor: (255, 255, 255),
            opacidade: 1.0,
            ancora: Ancora::Alto,
        };
        let mut meio = rhai::Map::new();
        meio.insert("preenchimento".into(), 0.5_f64.into());
        meio.insert("texto".into(), 7_i64.into());
        let mut escondido = rhai::Map::new();
        escondido.insert("visivel".into(), false.into());

        let mut a = elemento(1, Some(0), &barra);
        a.variaveis = Some(&meio);
        let mut b = elemento(2, Some(0), &texto);
        b.variaveis = Some(&meio);
        let saida = calcular(
            &[elemento(0, None, &canvas), a, b],
            Vec2::new(1000.0, 500.0),
        );
        assert!(matches!(
            saida[0].1.conteudo,
            Conteudo::Imagem { preenchimento, .. } if preenchimento == 0.5
        ));
        assert!(matches!(&saida[1].1.conteudo, Conteudo::Texto { texto, .. } if texto == "7"));

        // Esconder o Canvas esconde o que está nele.
        let mut raiz = elemento(0, None, &canvas);
        raiz.variaveis = Some(&escondido);
        let todos = [raiz, elemento(1, Some(0), &barra)];
        assert!(calcular(&todos, Vec2::new(1000.0, 500.0)).is_empty());
    }
}
