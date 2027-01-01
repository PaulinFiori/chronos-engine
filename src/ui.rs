//! A interface do jogo, em 2D: `Canvas`, `Imagem`, `Texto`, os controles
//! (botão, barra, caixa de marcar e lista) e o `Grupo`, desenhados por cima da
//! câmera da cena com o `bevy_ui`.
//!
//! Os objetos continuam sendo objetos comuns da cena. No `Transform`, X e Y são
//! pixels a partir da âncora (Y para cima), Z é a ordem de desenho, e rotação Z
//! e escala valem como de costume. Dentro de um Grupo a posição é do grupo, que
//! arruma os filhos. Os nós do `bevy_ui` são entidades à parte, refeitas quando
//! algo muda, como os corpos da física.

pub mod carregamento;
pub mod elementos;
pub mod interacao;
pub mod ponteiro;
#[cfg(test)]
mod testes_entrada;

use std::collections::{HashMap, VecDeque};

use bevy::{
    prelude::*,
    text::FontSize,
    ui::{UiGlobalTransform, UiSystems},
};
use serde::{Deserialize, Serialize};

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use crate::editor::selecao::Selecionado;
use crate::{
    cena::{NaCena, Tipo},
    config::ConfigDoProjeto,
    fisica::Mundo,
    fontes::{FontesDoJogo, FontesPlugin, fonte_do_texto},
    jogo::Jogo,
    logica::Logica,
    opcoes::Opcoes,
    parentesco::Pai,
    projeto::Projeto,
};
use elementos::{Alinhamento, Aparencia, Direcao, Opcao};
use interacao::Menus;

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
    /// Começa escondido (`Logica::oculto`).
    oculto: bool,
    /// No editor: aparece mesmo oculto, porque está se mexendo nele.
    revelado: bool,
}

/// Da referência de um elemento às fontes a tentar, em ordem.
type Fontes<'a> = &'a dyn Fn(&str) -> Vec<Handle<Font>>;

/// O que só quem desenha sabe: o foco, o mouse, as opções e as traduções.
#[derive(Default)]
struct Contexto<'a> {
    menus: Option<&'a Menus>,
    /// `None` fora do Play: os controles mostram o que está na cena.
    opcoes: Option<&'a Opcoes>,
    traducoes: Option<&'a crate::idioma::Traducoes>,
    fontes: Option<Fontes<'a>>,
}

impl Contexto<'_> {
    /// A do elemento, ou a que o script pôs em `tipografia`.
    fn tipografia(&self, elemento: &Elemento) -> Vec<Handle<Font>> {
        let propria = match elemento.tipo {
            Tipo::Texto { tipografia, .. }
            | Tipo::Botao { tipografia, .. }
            | Tipo::Marcacao { tipografia, .. }
            | Tipo::Lista { tipografia, .. } => tipografia,
            _ => return Vec::new(),
        };
        let Some(fontes) = self.fontes else {
            return Vec::new();
        };
        let do_script = elemento
            .variaveis
            .and_then(|v| v.get("tipografia"))
            .map(|v| v.to_string());
        fontes(do_script.as_deref().unwrap_or(propria))
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Peca {
    Botao { texto: String },
    Barra { fracao: f32 },
    Marcacao { texto: String, marcada: bool },
    Lista { texto: String },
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
        tipografia: Vec<Handle<Font>>,
        tamanho: f32,
        cor: [u8; 4],
    },
    Controle {
        tamanho: Vec2,
        fundo: [u8; 4],
        imagem: String,
        /// O foco do teclado e do controle.
        contorno: Option<[u8; 4]>,
        destaque: [u8; 4],
        cor_do_texto: [u8; 4],
        /// Tamanho das letras.
        fonte: f32,
        tipografia: Vec<Handle<Font>>,
        peca: Peca,
    },
    Grupo {
        direcao: Direcao,
        espacamento: f32,
        margem: f32,
        alinhamento: Alinhamento,
        /// Zero em um eixo: do tamanho do que está dentro.
        tamanho: Vec2,
        cor: [u8; 4],
    },
}

/// Como um elemento sai na tela, em pontos da vista do jogo.
#[derive(Debug, Clone, PartialEq)]
struct Desenho {
    ordem: i32,
    /// Na vista; nos de dentro de um Grupo não vale.
    ponto: Vec2,
    ancora: Ancora,
    /// Graus, no sentido anti-horário.
    giro: f32,
    escala: Vec2,
    /// Quantos pontos da vista vale um pixel da referência.
    fator: f32,
    conteudo: Conteudo,
    filhos: Vec<Filho>,
}

#[derive(Debug, Clone, PartialEq)]
struct Filho {
    entidade: Entity,
    /// `None`: o Grupo arruma. `Some`: solto dentro do pai, a partir da âncora.
    solto: Option<Vec2>,
    desenho: Desenho,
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

/// O que um controle está mostrando agora: o da cena, o que o jogador mudou ou o
/// da opção a que está ligado.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Estado {
    pub ativo: bool,
    pub valor: f32,
    pub minimo: f32,
    pub maximo: f32,
    pub passo: f32,
    pub marcada: bool,
    pub opcoes: Vec<String>,
    pub escolhida: usize,
}

impl Estado {
    /// Onde o valor fica na barra, de 0 a 1.
    pub fn fracao(&self) -> f32 {
        let faixa = self.maximo - self.minimo;
        if faixa.abs() < f32::EPSILON {
            return 0.0;
        }
        ((self.valor - self.minimo) / faixa).clamp(0.0, 1.0)
    }
}

pub fn estado_do_controle(
    tipo: &Tipo,
    variaveis: Option<&rhai::Map>,
    opcoes_do_jogador: Option<&Opcoes>,
    traducoes: Option<&crate::idioma::Traducoes>,
) -> Estado {
    let variavel = |nome: &str| variaveis.and_then(|v| v.get(nome));
    let mut e = Estado {
        ativo: true,
        maximo: 1.0,
        ..default()
    };
    let mut opcao_ligada = None;
    match tipo {
        Tipo::Botao { ativo, opcao, .. } => {
            e.ativo = *ativo;
            opcao_ligada = opcao.as_ref();
        }
        Tipo::Barra {
            valor,
            minimo,
            maximo,
            passo,
            ativo,
            opcao,
            ..
        } => {
            (e.ativo, e.valor, e.minimo, e.maximo) = (*ativo, *valor, *minimo, *maximo);
            e.passo = *passo;
            opcao_ligada = opcao.as_ref();
        }
        Tipo::Marcacao {
            marcada,
            ativo,
            opcao,
            ..
        } => {
            (e.ativo, e.marcada) = (*ativo, *marcada);
            opcao_ligada = opcao.as_ref();
        }
        Tipo::Lista {
            opcoes,
            escolhida,
            ativo,
            opcao,
            ..
        } => {
            (e.ativo, e.opcoes, e.escolhida) = (*ativo, opcoes.clone(), *escolhida as usize);
            opcao_ligada = opcao.as_ref();
        }
        _ => {}
    }
    if let Some(v) = variavel("valor").and_then(numero_de) {
        e.valor = v;
    }
    if let Some(v) = variavel("marcada").and_then(|v| v.as_bool().ok()) {
        e.marcada = v;
    }
    if let Some(v) = variavel("escolhida").and_then(numero_de) {
        e.escolhida = v.max(0.0) as usize;
    }
    if let Some(v) = variavel("ativo").and_then(|v| v.as_bool().ok()) {
        e.ativo = v;
    }
    // Ligado a uma opção do jogo, quem manda é ela.
    match (opcao_ligada, opcoes_do_jogador) {
        (Some(Opcao::Volume), Some(o)) => {
            (e.valor, e.minimo, e.maximo) = (o.volume, 0.0, 1.0);
        }
        (Some(Opcao::VolumeDoGrupo(grupo)), Some(o)) => {
            (e.valor, e.minimo, e.maximo) = (o.grupos.de(*grupo), 0.0, 1.0);
        }
        (Some(Opcao::TelaCheia), Some(o)) => e.marcada = o.tela_cheia,
        (Some(Opcao::Sincronizacao), Some(o)) => e.marcada = o.sincronizacao,
        (Some(Opcao::Resolucao), opcoes) => {
            let lista = opcoes.map_or_else(crate::opcoes::resolucoes_comuns, Opcoes::resolucoes);
            e.escolhida = opcoes
                .and_then(|o| lista.iter().position(|r| *r == (o.largura, o.altura)))
                .unwrap_or(0);
            e.opcoes = lista.iter().map(|(l, a)| format!("{l} x {a}")).collect();
        }
        (Some(Opcao::Idioma), _) => {
            let lista = traducoes
                .map(crate::idioma::Traducoes::opcoes)
                .unwrap_or_default();
            if lista.is_empty() {
                e.opcoes = vec!["—".into()];
                e.escolhida = 0;
            } else {
                let atual = traducoes.map(|t| t.atual.as_str()).unwrap_or("");
                e.escolhida = lista
                    .iter()
                    .position(|(codigo, _)| codigo == atual)
                    .unwrap_or(0);
                e.opcoes = lista.into_iter().map(|(_, nome)| nome).collect();
            }
        }
        (Some(Opcao::Salvamento(espaco)), Some(o)) => e.ativo &= o.existe_salvamento(*espaco),
        _ => {}
    }
    e.escolhida = e.escolhida.min(e.opcoes.len().saturating_sub(1));
    e
}

/// Escondido agora? Vale o que o jogo pediu; sem pedido, como o objeto começa.
fn escondido(e: &Elemento) -> bool {
    match e
        .variaveis
        .and_then(|v| v.get("visivel"))
        .and_then(|v| v.as_bool().ok())
    {
        Some(visivel) => !visivel,
        None => e.oculto && !e.revelado,
    }
}

/// Onde um elemento entra na árvore do desenho.
#[derive(Clone, Copy)]
struct Lugar {
    canvas: Vec2,
    ancora: Ancora,
    /// O elemento de cima em que ele é desenhado, se estiver sob um Grupo.
    dentro_de: Option<u32>,
}

/// Sobe até o Canvas. A âncora é a do elemento mais de cima dentro dele, para um
/// painel e o que está nele medirem do mesmo ponto; sob um Grupo, cada um mede
/// a partir do que o contém.
fn lugar(elemento: &Elemento, por_numero: &HashMap<u32, &Elemento>) -> Option<Lugar> {
    let mut atual = elemento;
    let mut ancora = Ancora::default();
    let mut ancora_propria = None;
    let mut acima = None;
    let mut sob_grupo = false;
    for passo in 0..=por_numero.len() {
        if escondido(atual) {
            return None;
        }
        match atual.tipo {
            Tipo::Canvas { largura, altura } => {
                return Some(Lugar {
                    canvas: Vec2::new(*largura, *altura),
                    ancora: if sob_grupo {
                        ancora_propria.unwrap_or_default()
                    } else {
                        ancora
                    },
                    dentro_de: acima.filter(|_| sob_grupo),
                });
            }
            tipo => {
                if let Some(a) = ancora_de(tipo) {
                    ancora = a;
                    ancora_propria.get_or_insert(a);
                    if passo > 0 {
                        acima.get_or_insert(atual.numero);
                        sob_grupo |= matches!(tipo, Tipo::Grupo { .. });
                    }
                }
            }
        }
        atual = por_numero.get(&atual.pai?)?;
    }
    None
}

pub fn ancora_de(tipo: &Tipo) -> Option<Ancora> {
    match tipo {
        Tipo::Imagem { ancora, .. }
        | Tipo::Texto { ancora, .. }
        | Tipo::Botao { ancora, .. }
        | Tipo::Barra { ancora, .. }
        | Tipo::Marcacao { ancora, .. }
        | Tipo::Lista { ancora, .. }
        | Tipo::Grupo { ancora, .. } => Some(*ancora),
        _ => None,
    }
}

fn controle_de(
    elemento: &Elemento,
    tamanho: (f32, f32),
    aparencia: &Aparencia,
    fator: f32,
    contexto: &Contexto,
    peca: impl FnOnce(&Estado, Option<String>) -> Peca,
) -> Conteudo {
    let variavel = |nome: &str| elemento.variaveis.and_then(|v| v.get(nome));
    let estado = estado_do_controle(
        elemento.tipo,
        elemento.variaveis,
        contexto.opcoes,
        contexto.traducoes,
    );
    let e = elemento.entidade;
    let menus = contexto.menus;
    let apertado = menus.is_some_and(|m| m.apertado == Some(e) || m.capturando == Some(e));
    let sobre = menus.is_some_and(|m| m.foco == Some(e) || m.sobre == Some(e));
    let opacidade = aparencia.opacidade;
    let cor = if !estado.ativo {
        aparencia.desativado
    } else if apertado {
        aparencia.apertado
    } else if sobre {
        aparencia.sobre
    } else {
        aparencia.normal
    };
    let do_script = variavel("cor").and_then(cor_de);
    // Uma imagem com as cores padrão aparece como é, só mais escura.
    let fundo = if !aparencia.imagem.is_empty() && aparencia.normal == Aparencia::default().normal {
        let tom: u8 = match () {
            () if !estado.ativo => 110,
            () if apertado => 180,
            () if sobre => 255,
            () => 225,
        };
        (tom, tom, tom)
    } else {
        cor
    };
    let texto = variavel("texto").map(|v| v.to_string());
    let mut cor_do_texto = aparencia.cor_do_texto;
    if !estado.ativo {
        let apagar = |c: u8| (u16::from(c) * 5 / 10) as u8;
        cor_do_texto = (
            apagar(cor_do_texto.0),
            apagar(cor_do_texto.1),
            apagar(cor_do_texto.2),
        );
    }
    Conteudo::Controle {
        tamanho: Vec2::new(tamanho.0, tamanho.1).max(Vec2::ZERO) * fator,
        fundo: com_opacidade(do_script.unwrap_or(fundo), opacidade),
        imagem: aparencia.imagem.clone(),
        contorno: menus
            .is_some_and(|m| m.foco == Some(e) && m.mostrar_foco)
            .then(|| com_opacidade(aparencia.destaque, 1.0)),
        destaque: com_opacidade(aparencia.destaque, opacidade),
        cor_do_texto: com_opacidade(cor_do_texto, opacidade),
        fonte: (aparencia.fonte * fator).max(1.0),
        tipografia: contexto.tipografia(elemento),
        peca: peca(&estado, texto),
    }
}

fn conteudo_de(
    elemento: &Elemento,
    vista: Vec2,
    fator: f32,
    contexto: &Contexto,
) -> Option<Conteudo> {
    let variavel = |nome: &str| elemento.variaveis.and_then(|v| v.get(nome));
    let cor_do_script = variavel("cor").and_then(cor_de);
    let texto_do_script = || variavel("texto").map(|v| v.to_string());
    let traduzir = |t: String| match contexto.traducoes {
        Some(tr) => tr.resolver(&t),
        None => t,
    };
    Some(match elemento.tipo {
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
            preenchimento: variavel("preenchimento")
                .and_then(numero_de)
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
            texto: traduzir(texto_do_script().unwrap_or_else(|| texto.clone())),
            tipografia: contexto.tipografia(elemento),
            tamanho: (tamanho * fator).max(1.0),
            cor: com_opacidade(cor_do_script.unwrap_or(*cor), *opacidade),
        },
        Tipo::Botao {
            texto,
            tamanho,
            opcao,
            aparencia,
            ..
        } => controle_de(elemento, *tamanho, aparencia, fator, contexto, |_, novo| {
            let mut texto = traduzir(novo.unwrap_or_else(|| texto.clone()));
            // Um botão de trocar tecla mostra a tecla atual.
            if let Some(Opcao::Tecla(acao)) = opcao {
                let capturando = contexto
                    .menus
                    .is_some_and(|m| m.capturando == Some(elemento.entidade));
                let atual = if capturando {
                    "aperte…".to_string()
                } else {
                    contexto
                        .opcoes
                        .map_or_else(|| "—".to_string(), |o| o.rotulo_da_acao(acao))
                };
                texto = if texto.is_empty() {
                    atual
                } else {
                    format!("{texto}: {atual}")
                };
            }
            Peca::Botao { texto }
        }),
        Tipo::Barra {
            tamanho, aparencia, ..
        } => controle_de(elemento, *tamanho, aparencia, fator, contexto, |e, _| {
            Peca::Barra { fracao: e.fracao() }
        }),
        Tipo::Marcacao {
            texto,
            tamanho,
            aparencia,
            ..
        } => controle_de(elemento, *tamanho, aparencia, fator, contexto, |e, novo| {
            Peca::Marcacao {
                texto: traduzir(novo.unwrap_or_else(|| texto.clone())),
                marcada: e.marcada,
            }
        }),
        Tipo::Lista {
            tamanho, aparencia, ..
        } => controle_de(elemento, *tamanho, aparencia, fator, contexto, |e, _| {
            Peca::Lista {
                texto: traduzir(e.opcoes.get(e.escolhida).cloned().unwrap_or_default()),
            }
        }),
        Tipo::Grupo {
            direcao,
            espacamento,
            margem,
            alinhamento,
            tamanho,
            tela_inteira,
            cor,
            opacidade,
            ..
        } => Conteudo::Grupo {
            direcao: *direcao,
            espacamento: espacamento.max(0.0) * fator,
            margem: margem.max(0.0) * fator,
            alinhamento: *alinhamento,
            tamanho: if *tela_inteira {
                vista
            } else {
                Vec2::new(tamanho.0, tamanho.1).max(Vec2::ZERO) * fator
            },
            cor: com_opacidade(cor_do_script.unwrap_or(*cor), *opacidade),
        },
        _ => return None,
    })
}

/// O que desenhar numa vista deste tamanho. Só aparece o que está dentro de um
/// Canvas.
fn calcular(elementos: &[Elemento], vista: Vec2, contexto: &Contexto) -> Vec<(Entity, Desenho)> {
    let por_numero: HashMap<u32, &Elemento> = elementos.iter().map(|e| (e.numero, e)).collect();
    // Z maior na frente; empatados, o que vem depois na lista.
    let mut em_ordem: Vec<&Elemento> = elementos.iter().filter(|e| e.tipo.e_elemento()).collect();
    em_ordem.sort_by(|a, b| {
        let z = |e: &Elemento| e.transform.translation.z;
        z(a).total_cmp(&z(b)).then(a.numero.cmp(&b.numero))
    });
    let mut raizes = Vec::new();
    let mut dentro: HashMap<u32, Vec<Filho>> = HashMap::new();
    // Quantos elementos há até o Canvas: os de dentro são montados antes.
    let fundura = |e: &Elemento| {
        let mut n = 0;
        let mut atual = e.pai;
        while let Some(acima) = atual.and_then(|p| por_numero.get(&p)) {
            n += 1;
            if n > elementos.len() {
                break;
            }
            atual = acima.pai;
        }
        n
    };
    let mut montagem: Vec<(usize, usize, &Elemento)> = em_ordem
        .into_iter()
        .enumerate()
        .map(|(i, e)| (fundura(e), i, e))
        .collect();
    montagem.sort_by_key(|m| (std::cmp::Reverse(m.0), m.1));
    for (_, indice, elemento) in montagem {
        let Some(lugar) = lugar(elemento, &por_numero) else {
            continue;
        };
        // Cabe a resolução de referência inteira, sem distorcer.
        let fator = (vista / lugar.canvas.max(Vec2::ONE)).min_element();
        let Some(conteudo) = conteudo_de(elemento, vista, fator, contexto) else {
            continue;
        };
        let t = elemento.transform;
        let tela_inteira = matches!(
            elemento.tipo,
            Tipo::Grupo {
                tela_inteira: true,
                ..
            }
        );
        let ancora = if tela_inteira {
            Ancora::Centro
        } else {
            lugar.ancora
        };
        let base = match lugar.dentro_de.and_then(|p| por_numero.get(&p)) {
            Some(pai) => (t.translation - pai.transform.translation).truncate(),
            None => t.translation.truncate(),
        };
        let deslocamento = Vec2::new(base.x, -base.y) * fator;
        let desenho = Desenho {
            ordem: indice as i32,
            ponto: if tela_inteira {
                vista / 2.0
            } else {
                vista * ancora.fracao() + deslocamento
            },
            ancora,
            giro: t.rotation.to_euler(EulerRot::YXZ).2.to_degrees(),
            escala: t.scale.truncate(),
            fator,
            conteudo,
            filhos: dentro
                .remove(&elemento.numero)
                .map_or_else(Vec::new, |mut f| {
                    f.sort_by_key(|f| f.desenho.ordem);
                    f
                }),
        };
        match lugar.dentro_de {
            Some(pai) => {
                let no_grupo = por_numero
                    .get(&pai)
                    .is_some_and(|p| matches!(p.tipo, Tipo::Grupo { .. }));
                // Só o que está direto no Grupo é arrumado por ele.
                let arrumado = no_grupo && elemento.pai == Some(pai);
                dentro.entry(pai).or_default().push(Filho {
                    entidade: elemento.entidade,
                    solto: (!arrumado).then_some(deslocamento),
                    desenho,
                });
            }
            None => raizes.push((elemento.entidade, desenho)),
        }
    }
    raizes.sort_by_key(|r| r.1.ordem);
    raizes
}

/// O retângulo de um elemento na vista, para o editor selecionar e arrastar e
/// para o mouse do jogo.
#[derive(Debug, Clone, Copy)]
pub struct Caixa {
    pub entidade: Entity,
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
    /// Um Grupo decide onde ele fica: arrastar não move.
    pub arrumado: bool,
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

/// Um nó de um objeto, para medir depois.
struct No {
    dono: Entity,
    no: Entity,
    /// Posição na árvore: `None` é uma raiz, que sabe o ponto dela.
    ponto: Option<(Vec2, Vec2)>,
    giro: f32,
    escala: Vec2,
    fator: f32,
    texto: bool,
    arrumado: bool,
    /// O tamanho já conhecido; `None` é o que o layout medir.
    tamanho: Option<Vec2>,
}

struct Desenhado {
    raiz: Entity,
    camera: Entity,
    nos: Vec<No>,
    /// Todos os nós de dentro, para reaproveitar no próximo desenho.
    criados: Vec<Entity>,
    desenho: Desenho,
}

/// Os nós desenhados de cada objeto do alto da interface.
#[derive(Resource, Default)]
pub struct Desenhados(HashMap<Entity, Desenhado>);

impl Desenhados {
    /// O objeto tem nós na tela, mesmo que o layout ainda não os tenha medido.
    pub fn desenha(&self, dono: Entity) -> bool {
        self.0
            .values()
            .any(|feito| feito.nos.iter().any(|no| no.dono == dono))
    }

    /// As caixas, da mais de trás para a mais da frente. A de um texto, e a do
    /// que um Grupo arruma, só existe depois que o layout mede.
    pub fn caixas(&self, nos: &Query<(&ComputedNode, &UiGlobalTransform)>) -> Vec<Caixa> {
        let mut caixas: Vec<(i32, usize, Caixa)> = self
            .0
            .values()
            .flat_map(|feito| {
                feito.nos.iter().enumerate().filter_map(|(i, no)| {
                    let medido = || {
                        let (calculado, onde) = nos.get(no.no).ok()?;
                        let escala = calculado.inverse_scale_factor();
                        Some((calculado.size() * escala, onde.translation * escala))
                    };
                    let (tamanho, ponto, fracao) = match (no.ponto, no.tamanho) {
                        (Some((ponto, fracao)), Some(tamanho)) => (tamanho, ponto, fracao),
                        (Some((ponto, fracao)), None) => (medido()?.0, ponto, fracao),
                        (None, _) => {
                            let (tamanho, centro) = medido()?;
                            (tamanho, centro, Vec2::splat(0.5))
                        }
                    };
                    let caixa = Caixa {
                        entidade: no.dono,
                        ponto,
                        fracao,
                        giro: no.giro,
                        escala: no.escala,
                        tamanho,
                        fator: no.fator,
                        texto: no.texto,
                        arrumado: no.arrumado,
                    };
                    // Cada árvore fica junta; dentro dela, a ordem do desenho: o
                    // Z só vale entre irmãos, e os de dentro ficam na frente.
                    Some((feito.desenho.ordem, i, caixa))
                })
            })
            .filter(|c| c.2.tamanho.min_element() > 0.0 && c.2.fator > 0.0)
            .collect();
        caixas.sort_by_key(|c| (c.0, c.1));
        caixas.into_iter().map(|(_, _, caixa)| caixa).collect()
    }
}

fn cor([r, g, b, a]: [u8; 4]) -> Color {
    Color::srgba_u8(r, g, b, a)
}

struct Montador<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    reserva: &'a Handle<Font>,
    servidor: &'a AssetServer,
    nos: Vec<No>,
    /// Os nós do desenho anterior, na ordem em que foram criados.
    reuso: VecDeque<Entity>,
    criados: Vec<Entity>,
}

impl Montador<'_, '_, '_> {
    /// Um nó: o próximo do desenho anterior, ou um novo. Reaproveitar evita
    /// que a tela pisque, porque um nó recém-criado ainda não tem medidas.
    fn novo(&mut self, partes: impl Bundle) -> EntityCommands<'_> {
        let no = match self.reuso.pop_front() {
            Some(no) => {
                self.commands.entity(no).insert(partes);
                no
            }
            None => self.commands.spawn(partes).id(),
        };
        self.criados.push(no);
        self.commands.entity(no)
    }

    fn texto(
        &mut self,
        texto: &str,
        tipografia: &[Handle<Font>],
        tamanho: f32,
        tinta: [u8; 4],
    ) -> Entity {
        let font = fonte_do_texto(tipografia, self.reserva);
        self.novo((
            Text::new(texto.to_string()),
            TextFont {
                font,
                font_size: FontSize::Px(tamanho),
                ..default()
            },
            TextColor(cor(tinta)),
            TextLayout::no_wrap(),
            Node {
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .id()
    }

    /// Uma caixa sem tamanho no ponto: o conteúdo se alinha em volta dela, seja
    /// qual for a medida.
    fn ancora(&mut self, desenho: &Desenho, mut no: Node) -> Entity {
        let fracao = desenho.ancora.fracao();
        let alinhar = |f: f32| match f {
            0.0 => (JustifyContent::FlexStart, AlignItems::FlexStart),
            1.0 => (JustifyContent::FlexEnd, AlignItems::FlexEnd),
            _ => (JustifyContent::Center, AlignItems::Center),
        };
        no.position_type = PositionType::Absolute;
        no.width = Val::Px(0.0);
        no.height = Val::Px(0.0);
        no.justify_content = alinhar(fracao.x).0;
        no.align_items = alinhar(fracao.y).1;
        self.novo(no).id()
    }

    /// O nó com o tamanho do elemento, e o que está dentro dele.
    fn conteudo(&mut self, desenho: &Desenho) -> Entity {
        let fixo = |largura: f32, altura: f32| Node {
            width: Val::Px(largura),
            height: Val::Px(altura),
            flex_shrink: 0.0,
            ..default()
        };
        let no = match &desenho.conteudo {
            Conteudo::Imagem {
                arquivo,
                cor: tinta,
                tamanho,
                preenchimento,
            } => {
                let servidor = self.servidor;
                let mut imagem = self.novo(fixo(tamanho.x, tamanho.y));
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
                let mut corte = fixo(tamanho.x * preenchimento, tamanho.y);
                corte.overflow = Overflow::clip();
                let corte = self.novo(corte).add_child(imagem).id();
                let caixa = fixo(tamanho.x, tamanho.y);
                self.novo(caixa).add_child(corte).id()
            }
            Conteudo::Texto {
                texto,
                tipografia,
                tamanho,
                cor,
            } => self.texto(texto, tipografia, *tamanho, *cor),
            Conteudo::Controle { .. } => self.controle(desenho),
            Conteudo::Grupo {
                direcao,
                espacamento,
                margem,
                alinhamento,
                tamanho,
                cor: fundo,
            } => {
                let medida = |v: f32| if v > 0.0 { Val::Px(v) } else { Val::Auto };
                let (flex_direction, row_gap, column_gap) = match direcao {
                    Direcao::Coluna => (FlexDirection::Column, Val::Px(*espacamento), Val::Px(0.0)),
                    Direcao::Linha => (FlexDirection::Row, Val::Px(0.0), Val::Px(*espacamento)),
                };
                let no = Node {
                    width: medida(tamanho.x),
                    height: medida(tamanho.y),
                    flex_shrink: 0.0,
                    flex_direction,
                    row_gap,
                    column_gap,
                    padding: UiRect::all(Val::Px(*margem)),
                    justify_content: JustifyContent::Center,
                    align_items: match alinhamento {
                        Alinhamento::Inicio => AlignItems::FlexStart,
                        Alinhamento::Centro => AlignItems::Center,
                        Alinhamento::Fim => AlignItems::FlexEnd,
                        Alinhamento::Esticar => AlignItems::Stretch,
                    },
                    ..default()
                };
                self.novo((no, BackgroundColor(cor(*fundo)))).id()
            }
        };
        self.commands.entity(no).insert(UiTransform {
            scale: desenho.escala,
            rotation: Rot2::degrees(-desenho.giro),
            ..default()
        });
        for filho in &desenho.filhos {
            let d = &filho.desenho;
            let lugar_dele = self.nos.len();
            let dele = self.conteudo(d);
            self.anotar(filho.entidade, dele, d, None, filho.solto.is_none());
            self.na_frente_dos_de_dentro(lugar_dele);
            let preso = match filho.solto {
                None => dele,
                Some(deslocamento) => {
                    let fracao = d.ancora.fracao();
                    let base = Node {
                        left: Val::Percent(fracao.x * 100.0),
                        top: Val::Percent(fracao.y * 100.0),
                        margin: UiRect {
                            left: Val::Px(deslocamento.x),
                            top: Val::Px(deslocamento.y),
                            ..default()
                        },
                        ..default()
                    };
                    let ancora = self.ancora(d, base);
                    self.commands.entity(ancora).add_child(dele);
                    ancora
                }
            };
            self.commands.entity(no).add_child(preso);
        }
        no
    }

    fn controle(&mut self, desenho: &Desenho) -> Entity {
        let Conteudo::Controle {
            tamanho,
            fundo,
            imagem,
            contorno,
            destaque,
            cor_do_texto,
            fonte,
            tipografia,
            peca,
        } = &desenho.conteudo
        else {
            unreachable!("só os controles chegam aqui");
        };
        let borda = if contorno.is_some() {
            (tamanho.y * 0.06).max(2.0)
        } else {
            0.0
        };
        let base = Node {
            width: Val::Px(tamanho.x),
            height: Val::Px(tamanho.y),
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(borda)),
            border_radius: BorderRadius::all(Val::Px(tamanho.y * 0.18)),
            ..default()
        };
        let no = self
            .novo((base, BorderColor::all(contorno.map_or(Color::NONE, cor))))
            .id();
        // A barra e a caixa de marcar pintam as peças, não o fundo todo.
        let pinta_tudo = matches!(peca, Peca::Botao { .. } | Peca::Lista { .. });
        if !imagem.is_empty() {
            self.commands.entity(no).insert(ImageNode {
                image: self.servidor.load(imagem.clone()),
                color: cor(*fundo),
                image_mode: NodeImageMode::Stretch,
                ..default()
            });
        } else if pinta_tudo {
            self.commands
                .entity(no)
                .insert(BackgroundColor(cor(*fundo)));
        }
        let pintado = |largura: Val, altura: Val, tinta: [u8; 4], raio: f32| {
            (
                Node {
                    width: largura,
                    height: altura,
                    flex_shrink: 0.0,
                    border_radius: BorderRadius::all(Val::Px(raio)),
                    ..default()
                },
                BackgroundColor(cor(tinta)),
            )
        };
        let filhos = match peca {
            Peca::Botao { texto } => vec![self.texto(texto, tipografia, *fonte, *cor_do_texto)],
            Peca::Lista { texto } => vec![
                self.texto("<", tipografia, *fonte, *cor_do_texto),
                {
                    let meio = self.texto(texto, tipografia, *fonte, *cor_do_texto);
                    let caixa = Node {
                        flex_grow: 1.0,
                        justify_content: JustifyContent::Center,
                        ..default()
                    };
                    self.novo(caixa).add_child(meio).id()
                },
                self.texto(">", tipografia, *fonte, *cor_do_texto),
            ],
            Peca::Barra { fracao } => {
                let grossura = tamanho.y * 0.34;
                let botao = tamanho.y * 0.8;
                let cheio = self
                    .novo(pintado(
                        Val::Percent(fracao * 100.0),
                        Val::Percent(100.0),
                        *destaque,
                        grossura / 2.0,
                    ))
                    .id();
                let mut trilho = pintado(
                    Val::Px(tamanho.x - botao),
                    Val::Px(grossura),
                    *fundo,
                    grossura / 2.0,
                );
                trilho.0.flex_direction = FlexDirection::Row;
                let trilho = self.novo(trilho).add_child(cheio).id();
                let mut pino = pintado(Val::Px(botao), Val::Px(botao), *cor_do_texto, botao / 2.0);
                pino.0.position_type = PositionType::Absolute;
                pino.0.left = Val::Px((tamanho.x - botao - 2.0 * borda) * fracao);
                pino.0.top = Val::Px((tamanho.y - botao) / 2.0 - borda);
                vec![trilho, self.novo(pino).id()]
            }
            Peca::Marcacao { texto, marcada } => {
                let lado = tamanho.y * 0.72;
                let mut quadrado = pintado(Val::Px(lado), Val::Px(lado), *fundo, lado * 0.2);
                quadrado.0.justify_content = JustifyContent::Center;
                quadrado.0.align_items = AlignItems::Center;
                let quadrado = self.novo(quadrado).id();
                // Existe sempre, só sem cor: marcar não refaz os nós.
                let tinta = if *marcada { *destaque } else { [0; 4] };
                let marca = pintado(
                    Val::Px(lado * 0.56),
                    Val::Px(lado * 0.56),
                    tinta,
                    lado * 0.12,
                );
                let marca = self.novo(marca).id();
                self.commands.entity(quadrado).add_child(marca);
                let rotulo = self.texto(texto, tipografia, *fonte, *cor_do_texto);
                let mut margem = Node {
                    margin: UiRect::left(Val::Px(lado * 0.35)),
                    flex_grow: 1.0,
                    ..default()
                };
                margem.overflow = Overflow::clip();
                let rotulo = self.novo(margem).add_child(rotulo).id();
                vec![quadrado, rotulo]
            }
        };
        if matches!(peca, Peca::Lista { .. }) {
            let folga = Val::Px(tamanho.y * 0.25);
            self.commands
                .entity(no)
                .entry::<Node>()
                .and_modify(move |mut n| {
                    n.padding = UiRect::horizontal(folga);
                });
        }
        self.commands.entity(no).add_children(&filhos);
        no
    }

    /// Põe o último anotado antes dos de dentro dele, a partir de `lugar`:
    /// `nos` fica na ordem em que se desenha, de trás para a frente.
    fn na_frente_dos_de_dentro(&mut self, lugar: usize) {
        if let Some(no) = self.nos.pop() {
            self.nos.insert(lugar, no);
        }
    }

    fn anotar(
        &mut self,
        dono: Entity,
        no: Entity,
        desenho: &Desenho,
        ponto: Option<(Vec2, Vec2)>,
        arrumado: bool,
    ) {
        self.nos.push(No {
            dono,
            no,
            ponto,
            giro: desenho.giro,
            escala: desenho.escala,
            fator: desenho.fator,
            texto: matches!(desenho.conteudo, Conteudo::Texto { .. }),
            arrumado,
            tamanho: match &desenho.conteudo {
                Conteudo::Imagem { tamanho, .. } | Conteudo::Controle { tamanho, .. } => {
                    Some(*tamanho)
                }
                Conteudo::Texto { .. } | Conteudo::Grupo { .. } => None,
            },
        });
    }
}

fn criar_nos(
    commands: &mut Commands,
    camera: Entity,
    dono: Entity,
    desenho: &Desenho,
    reserva: &Handle<Font>,
    servidor: &AssetServer,
    reuso: Vec<Entity>,
) -> (Entity, Vec<No>, Vec<Entity>) {
    let mut montador = Montador {
        commands,
        reserva,
        servidor,
        nos: Vec::new(),
        reuso: reuso.into(),
        criados: Vec::new(),
    };
    let conteudo = montador.conteudo(desenho);
    let ponto = Some((desenho.ponto, desenho.ancora.fracao()));
    montador.anotar(dono, conteudo, desenho, ponto, false);
    montador.na_frente_dos_de_dentro(0);
    let base = Node {
        left: Val::Px(desenho.ponto.x),
        top: Val::Px(desenho.ponto.y),
        ..default()
    };
    let raiz = montador.ancora(desenho, base);
    montador
        .commands
        .entity(raiz)
        .insert((UiTargetCamera(camera), GlobalZIndex(desenho.ordem)))
        .add_child(conteudo);
    (raiz, montador.nos, montador.criados)
}

/// Se os dois desenhos saem com os mesmos nós: aí basta atualizar os que há.
fn mesma_forma(a: &Desenho, b: &Desenho) -> bool {
    use Conteudo::{Controle, Grupo, Imagem, Texto};
    let conteudo = match (&a.conteudo, &b.conteudo) {
        (Imagem { arquivo: a, .. }, Imagem { arquivo: b, .. })
        | (Controle { imagem: a, .. }, Controle { imagem: b, .. })
            if a.is_empty() != b.is_empty() =>
        {
            false
        }
        (Controle { peca: a, .. }, Controle { peca: b, .. }) => {
            std::mem::discriminant(a) == std::mem::discriminant(b)
        }
        (Imagem { .. }, Imagem { .. }) | (Texto { .. }, Texto { .. }) => true,
        (Grupo { .. }, Grupo { .. }) => true,
        _ => false,
    };
    conteudo
        && a.filhos.len() == b.filhos.len()
        && a.filhos.iter().zip(&b.filhos).all(|(a, b)| {
            a.entidade == b.entidade
                && a.solto.is_some() == b.solto.is_some()
                && mesma_forma(&a.desenho, &b.desenho)
        })
}

/// O que dos objetos o desenho lê.
pub type ElementosDaCena<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static NaCena,
        &'static Transform,
        &'static Tipo,
        Option<&'static Pai>,
        Option<&'static Logica>,
    ),
>;

#[allow(clippy::too_many_arguments)]
fn sincronizar(
    mut commands: Commands,
    objetos: ElementosDaCena,
    cameras: Query<&Camera>,
    jogo: Res<Jogo>,
    mundo: Res<Mundo>,
    mut cache: ResMut<FontesDoJogo>,
    mut arquivos_de_fonte: ResMut<Assets<Font>>,
    projeto: Option<Res<Projeto>>,
    config: Option<Res<ConfigDoProjeto>>,
    servidor: Res<AssetServer>,
    menus: Res<Menus>,
    opcoes: Res<Opcoes>,
    traducoes: Option<Res<crate::idioma::Traducoes>>,
    resolucao: Option<Res<crate::visual::EstadoResolucaoInterna>>,
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))] selecionado: Option<
        Res<Selecionado>,
    >,
    mut desenhados: ResMut<Desenhados>,
) {
    // A interface é a da câmera da cena (ou da câmera de apresentação em resolução nativa).
    let camera = objetos.iter().find(|o| *o.3 == Tipo::Camera).and_then(|o| {
        let alvo = resolucao.as_deref().map_or(o.0, |r| r.camera_da_ui(o.0));
        Some((alvo, cameras.get(alvo).ok()?.logical_viewport_size()?))
    });
    let rodando = jogo.rodando();
    // No editor, o que está escondido aparece enquanto se mexe nele (ou no que
    // está dentro ou em volta dele).
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let revelados = match &selecionado {
        Some(selecionado) if !rodando => ramos(&objetos, selecionado.todos()),
        _ => Default::default(),
    };
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    let revelados = std::collections::HashSet::<u32>::new();
    let raiz = projeto.as_deref().map(|p| p.raiz.as_path());
    let padrao = config
        .as_deref()
        .map_or("", |c| c.tipografia_padrao.as_str());
    let carga = std::cell::RefCell::new((&mut *cache, &mut *arquivos_de_fonte));
    let fontes = |referencia: &str| {
        let (cache, arquivos) = &mut *carga.borrow_mut();
        cache.cadeia(
            raiz.unwrap_or(std::path::Path::new("assets")),
            referencia,
            padrao,
            arquivos,
        )
    };
    let reserva = fontes(crate::fontes::EMBUTIDA).remove(0);
    let contexto = Contexto {
        fontes: Some(&fontes),
        menus: rodando.then_some(&*menus),
        opcoes: rodando.then_some(&*opcoes),
        traducoes: traducoes.as_deref(),
    };
    let novos = camera.map_or_else(Vec::new, |(_, vista)| {
        let elementos: Vec<Elemento> = objetos
            .iter()
            .map(
                |(entidade, numero, transform, tipo, pai, logica)| Elemento {
                    entidade,
                    numero: numero.0,
                    pai: pai.map(|p| p.numero),
                    transform: *transform,
                    tipo,
                    variaveis: mundo
                        .estados
                        .get(&entidade)
                        .filter(|_| rodando)
                        .map(|e| &e.variaveis),
                    oculto: logica.is_some_and(|l| l.oculto),
                    revelado: revelados.contains(&numero.0),
                },
            )
            .collect();
        calcular(&elementos, vista, &contexto)
    });
    let mut velhos = std::mem::take(&mut desenhados.0);
    for (dono, desenho) in novos {
        let Some((camera, _)) = camera else { break };
        let feito = match velhos.remove(&dono) {
            Some(feito) if feito.camera == camera && feito.desenho == desenho => feito,
            atual => {
                let reuso = atual
                    .as_ref()
                    .filter(|v| v.camera == camera && mesma_forma(&v.desenho, &desenho))
                    .map(|v| v.criados.clone());
                if let Some(velho) = &atual
                    && reuso.is_none()
                {
                    commands.entity(velho.raiz).despawn();
                }
                // A raiz é o último nó criado: reaproveitado, volta a ser ela.
                let (raiz, nos, criados) = criar_nos(
                    &mut commands,
                    camera,
                    dono,
                    &desenho,
                    &reserva,
                    &servidor,
                    reuso.unwrap_or_default(),
                );
                Desenhado {
                    raiz,
                    camera,
                    nos,
                    criados,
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

/// Os números dos escolhidos, dos que os contêm e dos que estão dentro deles.
fn ramos(objetos: &ElementosDaCena, escolhidos: &[Entity]) -> std::collections::HashSet<u32> {
    let pai_de: HashMap<u32, u32> = objetos
        .iter()
        .filter_map(|o| Some((o.1.0, o.4?.numero)))
        .collect();
    let numeros: Vec<u32> = escolhidos
        .iter()
        .filter_map(|&e| objetos.get(e).ok().map(|o| o.1.0))
        .collect();
    objetos
        .iter()
        .map(|o| o.1.0)
        .filter(|&n| {
            numeros.iter().any(|&escolhido| {
                crate::parentesco::descende(&pai_de, n, escolhido)
                    || crate::parentesco::descende(&pai_de, escolhido, n)
            })
        })
        .collect()
}

pub struct InterfacePlugin;

impl Plugin for InterfacePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Desenhados>()
            .init_resource::<Opcoes>()
            .add_plugins((
                interacao::InteracaoPlugin,
                carregamento::CarregamentoPlugin,
                FontesPlugin,
            ))
            .add_systems(
                PostUpdate,
                sincronizar
                    .before(UiSystems::Prepare)
                    .before(bevy::text::load_font_assets_into_font_collection),
            );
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
            oculto: false,
            revelado: false,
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
            &Contexto::default(),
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
            ponto: Vec2::new(100.0, 100.0),
            fracao: Vec2::splat(0.5),
            giro: 0.0,
            escala: Vec2::ONE,
            tamanho: Vec2::new(40.0, 20.0),
            fator: 0.5,
            texto: false,
            arrumado: false,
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
        let saida = calcular(&todos, Vec2::new(1000.0, 500.0), &Contexto::default());
        let donos: Vec<Entity> = saida.iter().map(|s| s.0).collect();
        assert_eq!(donos, [todos[3].entidade, todos[2].entidade]);
    }

    #[test]
    fn o_script_muda_o_texto_o_preenchimento_e_esconde() {
        let canvas = canvas();
        let barra = imagem(Ancora::Centro);
        let texto = Tipo::Texto {
            texto: "Vida".into(),
            tipografia: String::new(),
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
            &Contexto::default(),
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
        assert!(calcular(&todos, Vec2::new(1000.0, 500.0), &Contexto::default()).is_empty());
    }

    #[test]
    fn a_fonte_segue_o_elemento_o_script_e_a_recarga() {
        let mut assets = Assets::<Font>::default();
        let [propria, script, relida] =
            [0; 3].map(|_| assets.add(Font::from_bytes(crate::fontes::BYTES_EMBUTIDA.to_vec())));
        let canvas = canvas();
        let texto = Tipo::Texto {
            texto: "Vida".into(),
            tipografia: "fontes/a.ttf".into(),
            tamanho: 20.0,
            cor: (255, 255, 255),
            opacidade: 1.0,
            ancora: Ancora::Alto,
        };
        let desenhar = |variaveis: Option<&rhai::Map>, a: &Handle<Font>| {
            let fontes = |referencia: &str| {
                vec![if referencia == "fontes/a.ttf" {
                    a.clone()
                } else {
                    script.clone()
                }]
            };
            let contexto = Contexto {
                fontes: Some(&fontes),
                ..default()
            };
            let mut t = elemento(1, Some(0), &texto);
            t.variaveis = variaveis;
            calcular(
                &[elemento(0, None, &canvas), t],
                Vec2::new(1000.0, 500.0),
                &contexto,
            )
        };
        let fonte_de = |saida: &[(Entity, Desenho)]| match &saida[0].1.conteudo {
            Conteudo::Texto { tipografia, .. } => tipografia.clone(),
            _ => panic!("é um texto"),
        };
        let normal = desenhar(None, &propria);
        assert_eq!(fonte_de(&normal), std::slice::from_ref(&propria));
        let mut v = rhai::Map::new();
        v.insert("tipografia".into(), "fontes/b.ttf".into());
        assert_eq!(
            fonte_de(&desenhar(Some(&v), &propria)),
            std::slice::from_ref(&script)
        );
        // Um handle novo (arquivo relido) muda o desenho e refaz o texto.
        let depois = desenhar(None, &relida);
        assert_ne!(normal, depois);
        assert!(mesma_forma(&normal[0].1, &depois[0].1));
    }

    fn grupo() -> Tipo {
        Tipo::Grupo {
            direcao: Direcao::Coluna,
            espacamento: 10.0,
            margem: 0.0,
            alinhamento: Alinhamento::Centro,
            tamanho: (0.0, 0.0),
            tela_inteira: false,
            cor: (0, 0, 0),
            opacidade: 0.0,
            ancora: Ancora::Alto,
        }
    }

    #[test]
    fn o_grupo_arruma_os_filhos_e_o_escondido_nao_ocupa_lugar() {
        let (canvas, grupo) = (canvas(), grupo());
        let (a, b) = (imagem(Ancora::Centro), imagem(Ancora::Centro));
        let mut oculta = elemento(3, Some(1), &a);
        oculta.oculto = true;
        let todos = [
            elemento(0, None, &canvas),
            elemento(1, Some(0), &grupo),
            elemento(2, Some(1), &b),
            oculta,
        ];
        let vista = Vec2::new(1000.0, 500.0);
        let saida = calcular(&todos, vista, &Contexto::default());
        assert_eq!(saida.len(), 1, "só o grupo é uma raiz");
        let (dono, desenho) = &saida[0];
        assert_eq!(*dono, todos[1].entidade);
        assert_eq!(desenho.ponto, Vec2::new(500.0, 0.0));
        let dentro: Vec<Entity> = desenho.filhos.iter().map(|f| f.entidade).collect();
        assert_eq!(dentro, [todos[2].entidade]);
        assert!(desenho.filhos[0].solto.is_none());

        // Escondendo o grupo, some tudo.
        let mut todos = todos;
        todos[1].oculto = true;
        assert!(calcular(&todos, vista, &Contexto::default()).is_empty());
        todos[1].revelado = true;
        assert_eq!(calcular(&todos, vista, &Contexto::default()).len(), 1);
    }
}
