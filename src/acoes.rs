//! Ações prontas que um evento dispara sem script, e o que as executa.

use bevy::prelude::*;
use rhai::Dynamic;
use serde::{Deserialize, Serialize};

use crate::{
    animacao::Comando,
    audio::{AjusteDoSom, Grupo},
    console::Console,
    fisica::Mundo,
    logica::{Ligacao, Logica},
    navegacao::Destino,
    particulas::Rajada,
    scripts::{Pedido, Scripts, rede::PedidoDeRede},
    vibracao::Vibracao,
};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum AcaoPronta {
    TocarSom,
    PararSom,
    /// Toca subindo o volume aos poucos, por estes segundos.
    EntrarSom(f32),
    /// Para sumindo aos poucos.
    SairSom(f32),
    VolumeDoSom {
        volume: f32,
        segundos: f32,
    },
    TomDoSom {
        tom: f32,
        segundos: f32,
    },
    /// Muda um grupo do mixer do jogo (não as opções do jogador).
    VolumeDoGrupo {
        grupo: Grupo,
        volume: f32,
        segundos: f32,
    },
    Animar(String),
    PararAnimacao,
    /// Uma rajada; `None` usa a quantidade do componente.
    Rajada(Option<u32>),
    Emissao(bool),
    /// Liga e desliga os colisores (caixa de dano só durante o golpe).
    Colisor(bool),
    /// O agente vai até um objeto e o segue.
    AndarAte(String),
    Patrulhar,
    PararDeAndar,
    /// Cria o prefab onde o alvo está.
    Criar(String),
    Destruir,
    Mostrar,
    Esconder,
    TrocarCena(String),
    /// O alvo emite o evento.
    Emitir(String),
    Vibrar {
        forca: f32,
        segundos: f32,
    },
    /// Para o mundo; os menus continuam.
    Pausar,
    Continuar,
    AlternarPausa,
    /// Fecha o jogo (no editor, para o Play).
    Sair,
    /// Grava o jogo num espaço; 0 é o atual.
    SalvarJogo(u32),
    CarregarJogo(u32),
    ApagarSalvamento(u32),
    /// Ativa ou desativa um controle da interface.
    Ativar(bool),
    /// Volta o volume, a janela e as teclas ao padrão do projeto.
    RestaurarOpcoes,
    /// Abre uma sala com as configurações do projeto.
    Hospedar,
    /// Entra numa sala pelo endereço ou código.
    EntrarNaSala(String),
    SairDaRede,
    /// Avisa que este jogador está pronto.
    Pronto,
    IniciarPartida,
}

/// Os tipos de ação, para a lista do editor, com valores de partida.
pub fn modelos() -> [AcaoPronta; 37] {
    [
        AcaoPronta::TocarSom,
        AcaoPronta::PararSom,
        AcaoPronta::EntrarSom(1.0),
        AcaoPronta::SairSom(1.0),
        AcaoPronta::VolumeDoSom {
            volume: 0.3,
            segundos: 1.0,
        },
        AcaoPronta::TomDoSom {
            tom: 1.5,
            segundos: 0.5,
        },
        AcaoPronta::VolumeDoGrupo {
            grupo: Grupo::Musica,
            volume: 0.3,
            segundos: 1.0,
        },
        AcaoPronta::Animar(String::new()),
        AcaoPronta::PararAnimacao,
        AcaoPronta::Rajada(None),
        AcaoPronta::Emissao(true),
        AcaoPronta::Colisor(true),
        AcaoPronta::Colisor(false),
        AcaoPronta::AndarAte(String::new()),
        AcaoPronta::Patrulhar,
        AcaoPronta::PararDeAndar,
        AcaoPronta::Criar(String::new()),
        AcaoPronta::Destruir,
        AcaoPronta::Mostrar,
        AcaoPronta::Esconder,
        AcaoPronta::TrocarCena(String::new()),
        AcaoPronta::Emitir(String::new()),
        AcaoPronta::Vibrar {
            forca: 0.7,
            segundos: 0.3,
        },
        AcaoPronta::Pausar,
        AcaoPronta::Continuar,
        AcaoPronta::AlternarPausa,
        AcaoPronta::Sair,
        AcaoPronta::SalvarJogo(0),
        AcaoPronta::CarregarJogo(0),
        AcaoPronta::ApagarSalvamento(0),
        AcaoPronta::Ativar(true),
        AcaoPronta::RestaurarOpcoes,
        AcaoPronta::Hospedar,
        AcaoPronta::EntrarNaSala(String::new()),
        AcaoPronta::SairDaRede,
        AcaoPronta::Pronto,
        AcaoPronta::IniciarPartida,
    ]
}

impl AcaoPronta {
    pub fn nome(&self) -> &'static str {
        match self {
            Self::TocarSom => "Tocar som",
            Self::PararSom => "Parar som",
            Self::EntrarSom(_) => "Tocar som aos poucos",
            Self::SairSom(_) => "Parar som aos poucos",
            Self::VolumeDoSom { .. } => "Volume do som",
            Self::TomDoSom { .. } => "Tom do som",
            Self::VolumeDoGrupo { .. } => "Volume do grupo",
            Self::Animar(_) => "Animar",
            Self::PararAnimacao => "Parar animação",
            Self::Rajada(_) => "Soltar partículas",
            Self::Emissao(true) => "Ligar emissão",
            Self::Emissao(false) => "Desligar emissão",
            Self::Colisor(true) => "Ligar colisor",
            Self::Colisor(false) => "Desligar colisor",
            Self::AndarAte(_) => "Andar até",
            Self::Patrulhar => "Patrulhar",
            Self::PararDeAndar => "Parar de andar",
            Self::Criar(_) => "Criar",
            Self::Destruir => "Destruir",
            Self::Mostrar => "Mostrar",
            Self::Esconder => "Esconder",
            Self::TrocarCena(_) => "Trocar de cena",
            Self::Emitir(_) => "Emitir evento",
            Self::Vibrar { .. } => "Vibrar o controle",
            Self::Pausar => "Pausar o jogo",
            Self::Continuar => "Continuar o jogo",
            Self::AlternarPausa => "Alternar a pausa",
            Self::Sair => "Sair do jogo",
            Self::SalvarJogo(_) => "Salvar o jogo",
            Self::CarregarJogo(_) => "Carregar o jogo",
            Self::ApagarSalvamento(_) => "Apagar salvamento",
            Self::Ativar(true) => "Ativar controle",
            Self::Ativar(false) => "Desativar controle",
            Self::RestaurarOpcoes => "Restaurar opções",
            Self::Hospedar => "Rede: hospedar",
            Self::EntrarNaSala(_) => "Rede: entrar",
            Self::SairDaRede => "Rede: sair",
            Self::Pronto => "Rede: estou pronto",
            Self::IniciarPartida => "Rede: iniciar a partida",
        }
    }

    /// Como a ligação aparece na lista de eventos.
    pub fn descricao(&self) -> String {
        match self {
            Self::Animar(x)
            | Self::Criar(x)
            | Self::TrocarCena(x)
            | Self::Emitir(x)
            | Self::EntrarNaSala(x) => {
                format!("{} \"{x}\"", self.nome())
            }
            Self::EntrarSom(s) | Self::SairSom(s) => format!("{} ({s:.1} s)", self.nome()),
            Self::VolumeDoSom { volume, segundos } => {
                format!("{} ({volume:.2} em {segundos:.1} s)", self.nome())
            }
            Self::TomDoSom { tom, segundos } => {
                format!("{} ({tom:.2} em {segundos:.1} s)", self.nome())
            }
            Self::VolumeDoGrupo {
                grupo,
                volume,
                segundos,
            } => format!(
                "{} {} ({volume:.2} em {segundos:.1} s)",
                self.nome(),
                grupo.nome()
            ),
            Self::Rajada(Some(n)) => format!("{} ({n})", self.nome()),
            Self::SalvarJogo(n) | Self::CarregarJogo(n) | Self::ApagarSalvamento(n) if *n > 0 => {
                format!("{} (espaço {n})", self.nome())
            }
            Self::Vibrar { forca, segundos } => {
                format!("{} ({forca:.1} por {segundos:.1} s)", self.nome())
            }
            _ => self.nome().into(),
        }
    }

    /// Falta escolher alguma coisa.
    pub fn incompleta(&self) -> bool {
        matches!(
            self,
            Self::Animar(x) | Self::Criar(x) | Self::TrocarCena(x) | Self::Emitir(x) | Self::AndarAte(x) | Self::EntrarNaSala(x)
                if x.is_empty()
        )
    }
}

/// Uma ligação que vai acontecer: quem emitiu, o que foi ligado e com quê.
#[derive(Clone)]
pub struct Disparo {
    pub origem: String,
    pub ligacao: Ligacao,
    pub outro: String,
    pub args: Vec<Dynamic>,
}

/// O objeto que recebe a ação.
pub struct Alvo<'a> {
    pub entidade: Entity,
    pub nome: &'a str,
    pub posicao: Vec3,
}

pub fn executar(
    acao: &AcaoPronta,
    alvo: Alvo,
    scripts: &Scripts,
    mundo: &mut Mundo,
    console: &mut Console,
) {
    let Alvo {
        entidade,
        nome,
        posicao,
    } = alvo;
    match acao {
        AcaoPronta::Hospedar => {
            scripts.pedir(Pedido::Rede(PedidoDeRede::Hospedar(Default::default())))
        }
        AcaoPronta::EntrarNaSala(endereco) => scripts.pedir(Pedido::Rede(PedidoDeRede::Entrar {
            endereco: endereco.clone(),
            senha: String::new(),
        })),
        AcaoPronta::SairDaRede => scripts.pedir(Pedido::Rede(PedidoDeRede::Sair)),
        AcaoPronta::Pronto => scripts.pedir(Pedido::Rede(PedidoDeRede::Pronto(true))),
        AcaoPronta::IniciarPartida => scripts.pedir(Pedido::Rede(PedidoDeRede::Iniciar)),
        AcaoPronta::TocarSom => mundo.estados.entry(entidade).or_default().som = Some(true),
        AcaoPronta::PararSom => mundo.estados.entry(entidade).or_default().som = Some(false),
        AcaoPronta::EntrarSom(segundos) => {
            scripts.pedir(Pedido::TocarSom(entidade, true, *segundos))
        }
        AcaoPronta::SairSom(segundos) => {
            scripts.pedir(Pedido::TocarSom(entidade, false, *segundos))
        }
        AcaoPronta::VolumeDoSom { volume, segundos } => scripts.pedir(Pedido::Som(
            entidade,
            AjusteDoSom::Volume(*volume, *segundos),
        )),
        AcaoPronta::TomDoSom { tom, segundos } => {
            scripts.pedir(Pedido::Som(entidade, AjusteDoSom::Tom(*tom, *segundos)))
        }
        AcaoPronta::VolumeDoGrupo {
            grupo,
            volume,
            segundos,
        } => scripts.pedir(Pedido::Mixer(*grupo, *volume, *segundos)),
        AcaoPronta::Animar(animacao) => scripts.animar(
            entidade,
            Comando::Animar {
                nome: animacao.clone(),
                reiniciar: false,
                transicao: None,
                velocidade: None,
                repetir: None,
            },
        ),
        AcaoPronta::PararAnimacao => scripts.animar(entidade, Comando::Parar),
        AcaoPronta::Rajada(quantas) => scripts.pedir(Pedido::Particulas(
            entidade,
            Rajada {
                quantas: *quantas,
                ate: None,
                emissor: None,
            },
        )),
        AcaoPronta::Emissao(ligada) => {
            let estado = mundo.estados.entry(entidade).or_default();
            estado.variaveis.insert("emitindo".into(), (*ligada).into());
        }
        AcaoPronta::Colisor(ligado) => {
            let estado = mundo.estados.entry(entidade).or_default();
            estado
                .variaveis
                .insert("colisor_ligado".into(), (*ligado).into());
        }
        AcaoPronta::AndarAte(objeto) => {
            mundo.estados.entry(entidade).or_default().destino =
                Some(Destino::Objeto(objeto.clone()))
        }
        AcaoPronta::Patrulhar => {
            mundo.estados.entry(entidade).or_default().destino = Some(Destino::Patrulha)
        }
        AcaoPronta::PararDeAndar => {
            mundo.estados.entry(entidade).or_default().destino = Some(Destino::Parado)
        }
        AcaoPronta::Mostrar | AcaoPronta::Esconder => {
            let visivel = *acao == AcaoPronta::Mostrar;
            let estado = mundo.estados.entry(entidade).or_default();
            estado.variaveis.insert("visivel".into(), visivel.into());
        }
        AcaoPronta::Criar(arquivo) => {
            if arquivo.is_empty() {
                console.escrever(format!("Evento de \"{nome}\": nenhum prefab escolhido"));
            } else {
                scripts.criar(arquivo, posicao);
            }
        }
        AcaoPronta::Destruir => scripts.pedir(Pedido::Destruir(nome.to_string())),
        AcaoPronta::TrocarCena(arquivo) => scripts.pedir(Pedido::TrocarCena(arquivo.clone())),
        AcaoPronta::Emitir(evento) => scripts.pedir(Pedido::Emitir {
            origem: nome.to_string(),
            evento: evento.clone(),
            outro: nome.to_string(),
            args: Vec::new(),
        }),
        AcaoPronta::Vibrar { forca, segundos } => scripts.pedir(Pedido::Vibrar(Vibracao {
            jogador: scripts.jogador_de(entidade),
            forca: *forca,
            segundos: *segundos,
        })),
        AcaoPronta::Pausar => scripts.pedir(Pedido::Pausar(Some(true))),
        AcaoPronta::Continuar => scripts.pedir(Pedido::Pausar(Some(false))),
        AcaoPronta::AlternarPausa => scripts.pedir(Pedido::Pausar(None)),
        AcaoPronta::Sair => scripts.pedir(Pedido::Sair),
        AcaoPronta::SalvarJogo(n) => scripts.pedir(Pedido::SalvarJogo(*n)),
        AcaoPronta::CarregarJogo(n) => scripts.pedir(Pedido::CarregarJogo(*n)),
        AcaoPronta::ApagarSalvamento(n) => scripts.pedir(Pedido::ApagarSalvamento(*n)),
        AcaoPronta::Ativar(ativo) => {
            let estado = mundo.estados.entry(entidade).or_default();
            estado.variaveis.insert("ativo".into(), (*ativo).into());
        }
        AcaoPronta::RestaurarOpcoes => {
            scripts.pedir(Pedido::Ajuste(crate::opcoes::Ajuste::Restaurar))
        }
    }
}

/// `Mostrar`, `Esconder` e `obj.visivel` nos objetos da cena 3D: valem também
/// para o que está dentro (a interface cuida da dela).
type VisibilidadeObjeto<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static crate::cena::NaCena,
        Option<&'static crate::parentesco::Pai>,
        &'static crate::cena::Tipo,
        Option<&'static Visibility>,
    ),
>;

pub fn aplicar_visibilidade(
    mut commands: Commands,
    jogo: Res<crate::jogo::Jogo>,
    mundo: Res<Mundo>,
    objetos: VisibilidadeObjeto,
    logicas: Query<&Logica>,
) {
    if !jogo.rodando() {
        return;
    }
    let escondido = |e: Entity| {
        mundo
            .estados
            .get(&e)
            .and_then(|estado| estado.variaveis.get("visivel"))
            .and_then(|v| v.as_bool().ok())
            .map_or_else(
                || logicas.get(e).is_ok_and(|l| l.oculto),
                |visivel| !visivel,
            )
    };
    let por_numero: std::collections::HashMap<u32, (Entity, Option<u32>)> = objetos
        .iter()
        .map(|(e, n, p, ..)| (n.0, (e, p.map(|p| p.numero))))
        .collect();
    for (entidade, _, pai, tipo, atual) in &objetos {
        if tipo.e_interface() {
            continue;
        }
        let mut some = escondido(entidade);
        let mut acima = pai.map(|p| p.numero);
        // O limite cobre um arquivo com pais em círculo.
        for _ in 0..objetos.iter().len() {
            let Some(&(e, proximo)) = acima.and_then(|n| por_numero.get(&n)) else {
                break;
            };
            some |= escondido(e);
            acima = proximo;
        }
        let querida = if some {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if atual.map_or(some, |v| *v != querida) {
            commands.entity(entidade).try_insert(querida);
        }
    }
}

/// A cor que o Play deu a um objeto 3D: o material dele passa a ser só dele.
#[derive(Component)]
pub struct CorDoPlay {
    original: Handle<StandardMaterial>,
    cor: [u8; 3],
}

type MaterialObjeto<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Option<&'static mut MeshMaterial3d<StandardMaterial>>,
        Option<&'static mut crate::cena::MaterialDoModelo>,
        Option<&'static CorDoPlay>,
    ),
    With<crate::cena::NaCena>,
>;

/// `obj.cor = [r, g, b]` e a cor das animações, nos objetos 3D e modelos com material.
pub fn aplicar_cor(
    mut commands: Commands,
    jogo: Res<crate::jogo::Jogo>,
    mundo: Res<Mundo>,
    materiais: Option<ResMut<Assets<StandardMaterial>>>,
    mut objetos: MaterialObjeto,
) {
    let Some(mut materiais) = materiais else {
        return;
    };
    for (entidade, mut material, mut do_modelo, pintado) in &mut objetos {
        // Só lê aqui: pegar o componente como `&mut` o marcaria como mudado a cada quadro.
        let atual = match (&material, do_modelo.as_deref()) {
            (Some(material), _) => material.0.clone(),
            (None, Some(crate::cena::MaterialDoModelo::Padrao(h))) => h.clone(),
            _ => continue,
        };
        let mut trocar = None;
        let pedida = mundo
            .estados
            .get(&entidade)
            .filter(|_| jogo.rodando())
            .and_then(|e| e.variaveis.get("cor"))
            .and_then(|v| v.clone().try_cast::<rhai::Array>())
            .filter(|c| c.len() == 3)
            .map(|c| [0, 1, 2].map(|i| c[i].as_int().unwrap_or(0).clamp(0, 255) as u8));
        match (pedida, pintado) {
            (Some(cor), pintado) if pintado.is_none_or(|p| p.cor != cor) => {
                let original = pintado.map_or_else(|| atual.clone(), |p| p.original.clone());
                let Some(mut novo) = materiais.get(&original).cloned() else {
                    continue;
                };
                novo.base_color = Color::srgb_u8(cor[0], cor[1], cor[2]);
                if pintado.is_none() {
                    trocar = Some(materiais.add(novo));
                } else if let Some(mut dele) = materiais.get_mut(&atual) {
                    *dele = novo;
                }
                commands
                    .entity(entidade)
                    .insert(CorDoPlay { original, cor });
            }
            (None, Some(pintado)) => {
                trocar = Some(pintado.original.clone());
                commands.entity(entidade).remove::<CorDoPlay>();
            }
            _ => {}
        }
        if let Some(novo) = trocar {
            if let Some(material) = &mut material {
                material.0 = novo;
            } else if let Some(crate::cena::MaterialDoModelo::Padrao(h)) = do_modelo.as_deref_mut()
            {
                *h = novo;
            }
        }
    }
}

#[cfg(test)]
mod testes;
