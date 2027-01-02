//! Os controles da interface no jogo: mouse, teclado e controle, com um foco
//! que anda pelas direções.

use std::collections::HashMap;

use bevy::{ecs::system::SystemParam, input::InputSystems, prelude::*, window::PrimaryWindow};

use super::{
    Caixa, Desenhados, Estado,
    elementos::Opcao,
    estado_do_controle,
    ponteiro::{ARRASTO, Dados, Fase, Ponteiro, fica_com_o_mouse},
};
use crate::{
    cena::{NaCena, Tipo},
    config::ConfigDoProjeto,
    console::Console,
    entrada::Entradas,
    fisica::Mundo,
    jogo::{Jogo, Modo},
    logica::Logica,
    opcoes::{Ajuste, Opcoes},
    parentesco::{Pai, descende},
    scripts::{Interacao, Pedido, Scripts},
    visual::EstadoResolucaoInterna,
};

/// Segundos segurando uma direção antes de repetir, e entre as repetições.
const ESPERA: f32 = 0.45;
const REPETICAO: f32 = 0.09;
/// Quadros de tela que um `focar()` espera o controle aparecer.
const ESPERA_DO_PEDIDO: u32 = 30;

#[derive(Resource, Default)]
pub struct Menus {
    /// O controle escolhido.
    pub foco: Option<Entity>,
    /// O que está debaixo do mouse.
    pub sobre: Option<Entity>,
    /// O que está sendo apertado.
    pub apertado: Option<Entity>,
    /// O botão que espera a tecla nova.
    pub capturando: Option<Entity>,
    /// O foco veio do teclado ou do controle: aparece o contorno.
    pub mostrar_foco: bool,
    /// Há um menu aberto: o foco não fica vazio.
    em_menu: bool,
    /// O nome pedido por `focar()` e há quantos quadros espera.
    pedido: Option<(String, u32)>,
    mouse: Option<Vec2>,
    /// As próprias entradas, um quadro de tela por vez.
    entradas: Entradas,
    segurando: f32,
    /// O elemento que recebeu o aperto, de qualquer tipo.
    captura: Option<(Entity, Dados)>,
    /// O aperto foi cancelado: nada mais vale até soltar.
    cancelado: bool,
}

impl Menus {
    /// Esquece o que estava em andamento. O `focar()` continua esperando.
    fn soltar_tudo(&mut self) {
        let pedido = self.pedido.take();
        *self = Self {
            pedido,
            ..default()
        };
    }

    /// `focar()`: vale assim que o controle estiver na tela e ativo.
    pub fn focar(&mut self, nome: String) {
        self.pedido = Some((nome, 0));
    }

    /// Desiste do aperto em andamento e avisa quem o recebeu.
    fn cancelar(&mut self, ponteiro: &mut Ponteiro, scripts: &Scripts) {
        if ponteiro.segurado {
            ponteiro.segurado = false;
            ponteiro.cancelou = true;
            self.cancelado = true;
        }
        self.apertado = None;
        if let Some((e, mut dados)) = self.captura.take() {
            dados.movimento = Vec2::ZERO;
            avisar(scripts, e, Fase::Cancelar, &dados);
        }
    }
}

fn avisar(scripts: &Scripts, e: Entity, fase: Fase, dados: &Dados) {
    scripts.pedir(Pedido::Interface(
        e,
        Interacao::Ponteiro(fase, dados.mapa()),
    ));
}

type Objeto = (
    Entity,
    &'static Tipo,
    &'static Name,
    &'static NaCena,
    &'static Transform,
    Option<&'static Pai>,
    Option<&'static Logica>,
);

/// O elemento da frente que fica com o mouse em `p`, sem contar o `menos` e o
/// que está dentro dele.
fn na_frente(
    caixas: &[Caixa],
    objetos: &Query<Objeto, With<NaCena>>,
    p: Vec2,
    menos: Option<Entity>,
) -> Option<Entity> {
    let fora = menos.and_then(|e| objetos.get(e).ok()).map(|o| o.3.0);
    let pai_de: HashMap<u32, u32> = objetos
        .iter()
        .filter_map(|o| Some((o.3.0, o.5?.numero)))
        .collect();
    caixas
        .iter()
        .rev()
        .find(|c| {
            let Ok(o) = objetos.get(c.entidade) else {
                return false;
            };
            let excluido = fora.is_some_and(|n| o.3.0 == n || descende(&pai_de, o.3.0, n));
            !excluido && fica_com_o_mouse(o.1, o.6.map_or_default(|l| l.mouse)) && c.contem(p)
        })
        .map(|c| c.entidade)
}

/// O que o script do elemento `e` fica sabendo com o ponteiro em `p`.
fn dados_de(caixas: &[Caixa], objetos: &Query<Objeto, With<NaCena>>, e: Entity, p: Vec2) -> Dados {
    let mut dados = Dados {
        posicao: p,
        inicio: p,
        fator: 1.0,
        ..default()
    };
    if let (Some(caixa), Ok(o)) = (caixas.iter().find(|c| c.entidade == e), objetos.get(e)) {
        let desvio = (p - caixa.ponto) / caixa.fator.max(0.001);
        dados.no_canvas = o.4.translation.truncate() + Vec2::new(desvio.x, -desvio.y);
        dados.fator = caixa.fator;
    }
    dados
}

/// Um controle na tela.
#[derive(Clone)]
struct Item {
    caixa: Caixa,
    estado: Estado,
    tipo: Tipo,
}

impl Item {
    fn centro(&self) -> Vec2 {
        self.caixa.na_vista(Vec2::splat(0.5))
    }
}

/// O próximo na direção: o mais perto, contando dobrado o desvio para o lado.
/// Sem nenhum, dá a volta.
fn vizinho(itens: &[(Entity, Vec2)], atual: Entity, direcao: Vec2) -> Option<Entity> {
    let de = itens.iter().find(|i| i.0 == atual)?.1;
    let medir = |para: Vec2| {
        let d = para - de;
        let adiante = d.dot(direcao);
        let lado = d.perp_dot(direcao).abs();
        (adiante, lado)
    };
    let outros = || itens.iter().filter(|i| i.0 != atual);
    outros()
        .filter_map(|i| {
            let (adiante, lado) = medir(i.1);
            (adiante > 1.0).then_some((adiante + lado * 2.0, i.0))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .or_else(|| {
            // O que está mais longe no sentido contrário.
            outros()
                .filter_map(|i| {
                    let (adiante, lado) = medir(i.1);
                    (adiante < -1.0).then_some((adiante + lado * 2.0, i.0))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
        })
        .map(|(_, e)| e)
}

/// Onde começa o foco: o de cima, depois o da esquerda.
fn primeiro(itens: &[(Entity, Vec2)]) -> Option<Entity> {
    itens
        .iter()
        .min_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)))
        .map(|i| i.0)
}

/// Os controles de um menu: os de dentro de um Grupo de tela inteira. Sem
/// nenhum, com o jogo pausado, valem todos. Botão solto sobre o jogo não conta,
/// para Enter e Espaço não serem tirados dele.
fn do_menu(
    ativos: &[(Entity, Vec2)],
    objetos: &Query<Objeto, With<NaCena>>,
    pausado: bool,
) -> Vec<(Entity, Vec2)> {
    let pai_de: HashMap<u32, u32> = objetos
        .iter()
        .filter_map(|o| Some((o.3.0, o.5?.numero)))
        .collect();
    let telas: Vec<u32> = objetos
        .iter()
        .filter(|o| {
            matches!(
                o.1,
                Tipo::Grupo {
                    tela_inteira: true,
                    ..
                }
            )
        })
        .map(|o| o.3.0)
        .collect();
    let numero = |e| objetos.get(e).ok().map(|o| o.3.0);
    let dentro: Vec<(Entity, Vec2)> = ativos
        .iter()
        .filter(|a| numero(a.0).is_some_and(|n| telas.iter().any(|&t| descende(&pai_de, n, t))))
        .copied()
        .collect();
    if dentro.is_empty() && pausado {
        ativos.to_vec()
    } else {
        dentro
    }
}

/// O valor da barra com o mouse em `x`, já no passo dela.
fn valor_em(item: &Item, p: Vec2) -> f32 {
    let e = &item.estado;
    let esquerda = item.caixa.na_vista(Vec2::new(0.0, 0.5));
    let direita = item.caixa.na_vista(Vec2::new(1.0, 0.5));
    let eixo = direita - esquerda;
    let fracao = ((p - esquerda).dot(eixo) / eixo.length_squared().max(0.001)).clamp(0.0, 1.0);
    encaixar(e, e.minimo + (e.maximo - e.minimo) * fracao)
}

fn encaixar(e: &Estado, valor: f32) -> f32 {
    let (a, b) = (e.minimo.min(e.maximo), e.minimo.max(e.maximo));
    let valor = if e.passo > 0.0 {
        e.minimo + ((valor - e.minimo) / e.passo).round() * e.passo
    } else {
        valor
    };
    ((valor * 1000.0).round() / 1000.0).clamp(a, b)
}

/// Guarda o valor novo, avisa a opção ligada e emite o evento.
struct Mudancas<'a> {
    mundo: &'a mut Mundo,
    opcoes: &'a mut Opcoes,
    traducoes: Option<&'a crate::idioma::Traducoes>,
    config: &'a ConfigDoProjeto,
    scripts: &'a Scripts,
}

impl Mudancas<'_> {
    fn guardar(&mut self, dono: Entity, chave: &str, valor: rhai::Dynamic) {
        let estado = self.mundo.estados.entry(dono).or_default();
        estado.variaveis.insert(chave.into(), valor);
    }

    fn mudou(&mut self, dono: Entity, chave: &str, valor: rhai::Dynamic) {
        self.guardar(dono, chave, valor.clone());
        self.scripts
            .pedir(Pedido::Interface(dono, Interacao::Mudou(valor)));
    }

    fn barra(&mut self, item: &Item, valor: f32) {
        if (valor - item.estado.valor).abs() < 1e-6 {
            return;
        }
        match &item.tipo {
            Tipo::Barra {
                opcao: Some(Opcao::Volume),
                ..
            } => self.opcoes.ajustar(Ajuste::Volume(valor), self.config),
            Tipo::Barra {
                opcao: Some(Opcao::VolumeDoGrupo(grupo)),
                ..
            } => self
                .opcoes
                .ajustar(Ajuste::VolumeDoGrupo(*grupo, valor), self.config),
            _ => {}
        }
        let numero = rhai::Dynamic::from_float(f64::from(valor));
        self.mudou(item.caixa.entidade, "valor", numero);
    }

    fn lista(&mut self, item: &Item, passo: isize) {
        let total = item.estado.opcoes.len() as isize;
        if total == 0 {
            return;
        }
        let nova = (item.estado.escolhida as isize + passo).rem_euclid(total) as usize;
        match &item.tipo {
            Tipo::Lista {
                opcao: Some(Opcao::Resolucao),
                ..
            } => {
                if let Some(&(l, a)) = self.opcoes.resolucoes().get(nova) {
                    self.opcoes.ajustar(Ajuste::Resolucao(l, a), self.config);
                }
            }
            Tipo::Lista {
                opcao: Some(Opcao::Idioma),
                ..
            } => {
                if let Some((codigo, _)) = self
                    .traducoes
                    .and_then(|t| t.opcoes().into_iter().nth(nova))
                {
                    self.opcoes.ajustar(Ajuste::Idioma(codigo), self.config);
                }
            }
            _ => {}
        }
        self.mudou(item.caixa.entidade, "escolhida", (nova as i64).into());
    }

    /// Um clique (ou Enter, ou o botão A). Devolve se é para capturar a tecla.
    fn ativar(&mut self, item: &Item, passo: isize) -> bool {
        match &item.tipo {
            Tipo::Botao { opcao, .. } => {
                self.scripts
                    .pedir(Pedido::Interface(item.caixa.entidade, Interacao::Clique));
                return matches!(opcao, Some(Opcao::Tecla(_)));
            }
            Tipo::Marcacao { opcao, .. } => {
                let nova = !item.estado.marcada;
                match opcao {
                    Some(Opcao::TelaCheia) => {
                        self.opcoes.ajustar(Ajuste::TelaCheia(nova), self.config)
                    }
                    Some(Opcao::Sincronizacao) => self
                        .opcoes
                        .ajustar(Ajuste::Sincronizacao(nova), self.config),
                    _ => {}
                }
                self.mudou(item.caixa.entidade, "marcada", nova.into());
            }
            Tipo::Lista { .. } => self.lista(item, passo),
            _ => {}
        }
        false
    }
}

/// `CHRONOS_CLICAR=Jogar,Voltar` clica nesses objetos, um a cada meio segundo,
/// para conferir na tela sem o mouse.
fn clique_pedido(quadro: u32) -> Option<String> {
    let pedidos = std::env::var("CHRONOS_CLICAR").ok()?;
    let vez = quadro.checked_sub(50)?;
    if vez % 25 != 0 {
        return None;
    }
    pedidos
        .split(',')
        .nth((vez / 25) as usize)
        .map(str::to_string)
}

/// O que o jogador tem na mão.
#[derive(SystemParam)]
struct Aparelhos<'w, 's> {
    teclado: Option<Res<'w, ButtonInput<KeyCode>>>,
    botoes: Option<Res<'w, ButtonInput<MouseButton>>>,
    toques: Option<Res<'w, Touches>>,
    controles: Query<'w, 's, (Entity, &'static Gamepad, Option<&'static Name>)>,
    janela: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    ponteiro: ResMut<'w, Ponteiro>,
    resolucao: Option<Res<'w, EstadoResolucaoInterna>>,
    cameras: Query<'w, 's, (Entity, &'static Camera, Has<NaCena>)>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn usar(
    mut menus: ResMut<Menus>,
    jogo: Res<Jogo>,
    desenhados: Res<Desenhados>,
    nos: Query<(&ComputedNode, &UiGlobalTransform)>,
    objetos: Query<Objeto, With<NaCena>>,
    aparelhos: Aparelhos,
    tempo: Res<Time>,
    config: Option<Res<ConfigDoProjeto>>,
    scripts: Res<Scripts>,
    mut mundo: ResMut<Mundo>,
    mut opcoes: ResMut<Opcoes>,
    traducoes: Option<Res<crate::idioma::Traducoes>>,
    mut do_jogo: Option<ResMut<Entradas>>,
    mut quadro: Local<u32>,
    mut console: Option<ResMut<Console>>,
) {
    let Aparelhos {
        teclado,
        botoes,
        toques,
        controles,
        janela,
        mut ponteiro,
        resolucao,
        cameras,
    } = aparelhos;
    if !jogo.rodando() {
        menus.soltar_tudo();
        *ponteiro = Ponteiro::default();
        menus.pedido = None;
        *quadro = 0;
        return;
    }
    // O MCP joga com o jogo pausado, avançando quadros: entre um avanço e outro
    // o menu fica como estava.
    let simulada = do_jogo.as_ref().and_then(|e| e.simulada().cloned());
    let avancando = simulada.is_some() && jogo.avancando();
    if jogo.carregando || jogo.modo == Modo::Pausado && !avancando {
        if simulada.is_none() || jogo.carregando {
            menus.cancelar(&mut ponteiro, &scripts);
            // O cancelamento vale: o próximo aperto começa do zero.
            menus.soltar_tudo();
        }
        return;
    }
    let clique_simulado = do_jogo
        .as_mut()
        .filter(|_| simulada.is_some())
        .and_then(|e| e.simulada_mut()?.clicar.take());
    menus.entradas.simular(simulada);
    *quadro += 1;
    let padrao = ConfigDoProjeto::default();
    let config = config.as_deref().unwrap_or(&padrao);
    let janela = janela.iter().next();
    let simulando = menus.entradas.simulada().is_some();
    let em_foco = janela.is_none_or(|j| j.focused);
    let travado = jogo.trava.travada();
    let mouse_vale = (jogo.mouse_livre || simulando) && !travado;
    menus.entradas.juntar(
        teclado.as_deref().filter(|_| jogo.teclado_livre),
        botoes.as_deref().filter(|_| mouse_vale),
        controles
            .iter()
            .filter(|_| em_foco)
            .map(|(e, c, n)| (e, c, n.map_or("", Name::as_str))),
        config.zona_morta,
    );
    if menus.entradas.conectado {
        opcoes.marca = menus.entradas.marca;
    }

    let tipos: HashMap<Entity, &Tipo> = objetos.iter().map(|o| (o.0, o.1)).collect();
    let caixas = desenhados.caixas(&nos);
    let itens: Vec<Item> = caixas
        .iter()
        .filter_map(|caixa| {
            let tipo = *tipos.get(&caixa.entidade)?;
            tipo.e_clicavel().then(|| Item {
                caixa: *caixa,
                estado: estado_do_controle(
                    tipo,
                    mundo.estados.get(&caixa.entidade).map(|e| &e.variaveis),
                    Some(&opcoes),
                    traducoes.as_deref(),
                ),
                tipo: tipo.clone(),
            })
        })
        .collect();
    let ativos: Vec<(Entity, Vec2)> = itens
        .iter()
        .filter(|i| i.estado.ativo)
        .map(|i| (i.caixa.entidade, i.centro()))
        .collect();
    let item = |e: Entity| {
        itens
            .iter()
            .find(|i| i.caixa.entidade == e && i.estado.ativo)
    };

    // Um controle ligado a uma opção mostra ao script o que ela vale.
    for i in &itens {
        let chave_e_valor = match &i.tipo {
            Tipo::Barra { opcao: Some(_), .. } => Some((
                "valor",
                rhai::Dynamic::from_float(f64::from(i.estado.valor)),
            )),
            Tipo::Marcacao { opcao: Some(_), .. } => Some(("marcada", i.estado.marcada.into())),
            Tipo::Lista { opcao: Some(_), .. } => {
                Some(("escolhida", (i.estado.escolhida as i64).into()))
            }
            _ => None,
        };
        if let Some((chave, valor)) = chave_e_valor {
            let estado = mundo.estados.entry(i.caixa.entidade).or_default();
            estado.variaveis.insert(chave.into(), valor);
        }
    }

    // O foco que sumiu (tela fechada, controle desativado) passa adiante.
    let mut capturando = menus.capturando;
    if capturando.is_some_and(|e| item(e).is_none()) {
        capturando = None;
    }
    menus.capturando = capturando;
    // Um menu já vem com o foco, para a primeira seta andar e o Enter apertar.
    let menu = do_menu(&ativos, &objetos, jogo.pausa_do_jogo);
    let abriu = !menu.is_empty() && !menus.em_menu;
    menus.em_menu = !menu.is_empty();
    let perdeu = menus.foco.is_some_and(|e| item(e).is_none());
    if perdeu {
        menus.foco = (menus.mostrar_foco && !menus.em_menu)
            .then(|| primeiro(&ativos))
            .flatten();
    }
    // Ao abrir, o foco também sai de um botão que ficou por baixo.
    let fora = abriu && menus.foco.is_some_and(|e| menu.iter().all(|m| m.0 != e));
    if menus.em_menu && (menus.foco.is_none() || fora) {
        menus.foco = primeiro(&menu);
        menus.mostrar_foco = true;
    }
    if let Some((nome, espera)) = menus.pedido.take() {
        let achado = objetos
            .iter()
            .find(|o| o.2.as_str() == nome && item(o.0).is_some());
        match achado {
            Some(o) => {
                menus.foco = Some(o.0);
                menus.mostrar_foco = true;
            }
            None if espera < ESPERA_DO_PEDIDO => menus.pedido = Some((nome, espera + 1)),
            None => {
                if let Some(console) = &mut console {
                    console.escrever(format!("focar: \"{nome}\" não é um controle ativo na tela"));
                }
            }
        }
    }

    let mut mudancas = Mudancas {
        mundo: &mut mundo,
        opcoes: &mut opcoes,
        traducoes: traducoes.as_deref(),
        config,
        scripts: &scripts,
    };
    let mut engolir: Vec<String> = Vec::new();

    if let Some(nome) = clique_simulado.clone().or_else(|| clique_pedido(*quadro)) {
        let achado = objetos.iter().find(|o| o.2.as_str() == nome);
        // Como o mouse de verdade: precisa de um ponto que nada esteja tapando.
        let alvo = achado.and_then(|o| item(o.0)).and_then(|i| {
            [
                (0.5, 0.5),
                (0.25, 0.5),
                (0.75, 0.5),
                (0.5, 0.25),
                (0.5, 0.75),
            ]
            .into_iter()
            .map(|(x, y)| i.caixa.na_vista(Vec2::new(x, y)))
            .find(|&p| na_frente(&caixas, &objetos, p, None) == Some(i.caixa.entidade))
            .map(|p| (i, p))
        });
        match alvo {
            Some((i, p)) => {
                let dados = dados_de(&caixas, &objetos, i.caixa.entidade, p);
                for fase in [Fase::Pressionar, Fase::Soltar] {
                    avisar(mudancas.scripts, i.caixa.entidade, fase, &dados);
                }
                if mudancas.ativar(i, 1) {
                    menus.capturando = Some(i.caixa.entidade);
                }
                menus.foco = Some(i.caixa.entidade);
                menus.mostrar_foco = true;
            }
            None if clique_simulado.is_some() => {
                if let Some(simulada) = do_jogo.as_mut().and_then(|e| e.simulada_mut()) {
                    simulada.sem_alvo = Some(nome);
                }
            }
            None => warn!("CHRONOS_CLICAR: \"{nome}\" não está na tela ou está coberto"),
        }
    } else if let Some(e) = menus.capturando {
        // Esc desiste; qualquer outra entrada vira a da ação.
        if menus.entradas.apertou("esc") {
            menus.capturando = None;
            engolir.push("esc".into());
        } else if let Some(entrada) = menus.entradas.apertada_agora(false) {
            if let Some(Tipo::Botao {
                opcao: Some(Opcao::Tecla(acao)),
                ..
            }) = tipos.get(&e)
            {
                let ajuste = Ajuste::Tecla(acao.clone(), entrada.clone());
                mudancas.opcoes.ajustar(ajuste, config);
            }
            menus.capturando = None;
            engolir.push(entrada);
        }
    } else {
        // A vista é a da câmera que desenha a interface.
        let camera = cameras
            .iter()
            .find(|c| c.2)
            .map(|c| resolucao.as_deref().map_or(c.0, |r| r.camera_da_ui(c.0)));
        let canto = camera
            .and_then(|e| cameras.get(e).ok())
            .and_then(|c| c.1.logical_viewport_rect())
            .map_or(Vec2::ZERO, |r| r.min);
        let toques = toques.as_deref().filter(|_| !simulando);
        let toque_ativo = toques.and_then(|t| t.iter().next());
        let toque_solto = toques.and_then(|t| t.iter_just_released().next());
        let toque_apertou = toques.is_some_and(|t| t.any_just_pressed());
        let toque_cancelado = toques.is_some_and(|t| t.iter_just_canceled().next().is_some());
        // Com o MCP jogando, o cursor da pessoa não conta.
        let lido = match menus.entradas.simulada() {
            Some(s) => s.mouse.map(|m| m.posicao),
            None => toque_ativo
                .or(toque_solto)
                .map(|d| d.position() - canto)
                .or_else(|| janela.and_then(Window::cursor_position).map(|p| p - canto)),
        };
        // Arrastando para fora da janela, vale o último lugar.
        let mouse = lido
            .or(menus.mouse.filter(|_| ponteiro.segurado))
            .filter(|_| mouse_vale);
        let captura = menus.captura.as_ref().map(|c| c.0);
        let sob = mouse.and_then(|p| na_frente(&caixas, &objetos, p, None));
        let mexeu = mouse != menus.mouse;
        if let (Some(p), Some(antes)) = (mouse, menus.mouse) {
            ponteiro.movimento += p - antes;
        }
        menus.mouse = mouse;
        menus.sobre = sob.filter(|&e| item(e).is_some());
        if mexeu {
            match menus.sobre {
                Some(e) => {
                    menus.foco = Some(e);
                    menus.mostrar_foco = false;
                }
                // No menu o foco fica onde estava, agora com o contorno.
                None if menus.em_menu => menus.mostrar_foco = true,
                None if !menus.mostrar_foco => menus.foco = None,
                None => {}
            }
        }
        let apertou_ponteiro =
            menus.entradas.apertou("mouse_esquerdo") || (mouse_vale && toque_apertou);
        let segurando_ponteiro =
            menus.entradas.segurada("mouse_esquerdo") || (mouse_vale && toque_ativo.is_some());
        if !segurando_ponteiro && !apertou_ponteiro {
            menus.cancelado = false;
        }
        if ponteiro.segurado {
            let desistiu = ["esc", "mouse_direito", "controle_b"]
                .into_iter()
                .find(|n| menus.entradas.apertou(n));
            let sumiu = captura.is_some_and(|e| !desenhados.desenha(e));
            if desistiu.is_some()
                || sumiu
                || toque_cancelado
                || !mouse_vale
                || (!em_foco && !simulando)
            {
                // A tecla que desistiu não faz mais nada no jogo.
                if let Some(nome) = desistiu.filter(|_| captura.is_some()) {
                    engolir.push(nome.into());
                }
                if captura.is_some() {
                    engolir.push("mouse_esquerdo".into());
                }
                menus.cancelar(&mut ponteiro, mudancas.scripts);
            }
        }
        if apertou_ponteiro && !menus.cancelado {
            menus.apertado = menus.sobre;
            if sob.is_some() {
                engolir.push("mouse_esquerdo".into());
            }
            if let Some(p) = mouse {
                ponteiro.apertou = true;
                ponteiro.segurado = true;
                ponteiro.inicio = p;
                ponteiro.pressionado = sob
                    .and_then(|e| objetos.get(e).ok())
                    .map_or_else(String::new, |o| o.2.to_string());
                // Um controle desativado segura o clique, mas não responde.
                let responde = sob.filter(|&e| {
                    itens
                        .iter()
                        .all(|i| i.caixa.entidade != e || i.estado.ativo)
                });
                menus.captura = responde.map(|e| (e, dados_de(&caixas, &objetos, e, p)));
                if let Some((e, dados)) = &menus.captura {
                    avisar(mudancas.scripts, *e, Fase::Pressionar, dados);
                }
            }
        }
        let captura = menus.captura.as_ref().map(|c| c.0);
        let alvo = mouse.and_then(|p| na_frente(&caixas, &objetos, p, captura));
        ponteiro.sobre = alvo
            .and_then(|e| objetos.get(e).ok())
            .map_or_else(String::new, |o| o.2.to_string());
        if let Some(p) = mouse {
            ponteiro.posicao = p;
        }
        if let (Some((e, dados)), Some(p)) = (&mut menus.captura, mouse) {
            let anterior = dados.posicao;
            let arrastou = dados.arrastou || p.distance(dados.inicio) >= ARRASTO;
            let novos = dados_de(&caixas, &objetos, *e, p);
            dados.sobre = ponteiro.sobre.clone();
            dados.no_canvas = novos.no_canvas;
            dados.fator = novos.fator;
            if arrastou && (p != anterior || !dados.arrastou) {
                // O primeiro leva tudo desde o aperto.
                let de = if dados.arrastou {
                    anterior
                } else {
                    dados.inicio
                };
                dados.arrastou = true;
                dados.posicao = p;
                dados.movimento = p - de;
                avisar(mudancas.scripts, *e, Fase::Arrastar, dados);
            } else if dados.arrastou {
                dados.posicao = p;
            }
        }
        if ponteiro.segurado && !segurando_ponteiro {
            ponteiro.segurado = false;
            ponteiro.soltou = true;
            if let Some((e, mut dados)) = menus.captura.take() {
                dados.movimento = Vec2::ZERO;
                avisar(mudancas.scripts, e, Fase::Soltar, &dados);
            }
        }
        if let Some(e) = menus.apertado {
            let barra = item(e).filter(|i| matches!(i.tipo, Tipo::Barra { .. }));
            if let (Some(i), Some(p)) = (barra, mouse) {
                mudancas.barra(i, valor_em(i, p));
            }
            if !segurando_ponteiro {
                // Vale se soltou em cima do mesmo.
                if menus.sobre == Some(e)
                    && let Some(i) = item(e)
                {
                    // Na lista, a ponta esquerda volta.
                    let volta = mouse.is_some_and(|p| {
                        let meio = i.centro();
                        matches!(i.tipo, Tipo::Lista { .. }) && p.x < meio.x
                    });
                    if mudancas.ativar(i, if volta { -1 } else { 1 }) {
                        menus.capturando = Some(e);
                    }
                }
                menus.apertado = None;
            }
        }

        let direcoes = [
            (["cima", "controle_cima", "lstick_cima"], Vec2::NEG_Y),
            (["baixo", "controle_baixo", "lstick_baixo"], Vec2::Y),
            (
                ["esquerda", "controle_esquerda", "lstick_esquerda"],
                Vec2::NEG_X,
            ),
            (["direita", "controle_direita", "lstick_direita"], Vec2::X),
        ];
        let segurada = direcoes
            .iter()
            .find(|d| d.0.iter().any(|n| menus.entradas.segurada(n)));
        let mut repetiu = false;
        if segurada.is_some() {
            menus.segurando += tempo.delta_secs();
            if menus.segurando > ESPERA {
                menus.segurando -= REPETICAO;
                repetiu = true;
            }
        } else {
            menus.segurando = 0.0;
        }
        let apertada = direcoes
            .iter()
            .find(|d| d.0.iter().any(|n| menus.entradas.apertou(n)));
        let direcao = apertada.or(segurada.filter(|_| repetiu)).map(|d| d.1);
        let tab = menus.entradas.apertou("tab");
        if (direcao.is_some() || tab) && !ativos.is_empty() {
            match menus.foco.and_then(item) {
                None => menus.foco = primeiro(&ativos),
                Some(i) if tab => {
                    let atual = ativos.iter().position(|a| a.0 == i.caixa.entidade);
                    let proximo = atual.map_or(0, |n| (n + 1) % ativos.len());
                    menus.foco = Some(ativos[proximo].0);
                }
                Some(i) => {
                    let direcao = direcao.unwrap_or_default();
                    let lado = direcao.x as isize;
                    match i.tipo {
                        Tipo::Barra { .. } if lado != 0 => {
                            let e = &i.estado;
                            let passo = if e.passo > 0.0 {
                                e.passo
                            } else {
                                (e.maximo - e.minimo) / 20.0
                            };
                            mudancas.barra(i, encaixar(e, e.valor + passo * lado as f32));
                        }
                        Tipo::Lista { .. } if lado != 0 => mudancas.lista(i, lado),
                        _ => {
                            if let Some(novo) = vizinho(&ativos, i.caixa.entidade, direcao) {
                                menus.foco = Some(novo);
                            }
                        }
                    }
                }
            }
            menus.mostrar_foco = true;
        }
        for tecla in ["enter", "espaco", "controle_a"] {
            if menus.entradas.apertou(tecla)
                && let Some(i) = menus.foco.and_then(item)
            {
                if mudancas.ativar(i, 1) {
                    menus.capturando = Some(i.caixa.entidade);
                }
                engolir.push(tecla.into());
                break;
            }
        }
    }
    // O que a interface usou não chega aos scripts nem vira ação.
    if let Some(entradas) = &mut do_jogo {
        for nome in engolir {
            entradas.engolir(&nome);
        }
    }
    menus.entradas.consumir();
}

pub struct InteracaoPlugin;

impl Plugin for InteracaoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Menus>()
            .init_resource::<Ponteiro>()
            .add_systems(
                PreUpdate,
                usar.after(InputSystems).after(crate::jogo::juntar_entradas),
            );
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_foco_anda_pelas_direcoes_e_da_a_volta() {
        let e = |i| Entity::from_raw_u32(i).unwrap();
        // Dois em coluna e um ao lado do primeiro.
        let itens = [
            (e(1), Vec2::new(0.0, 0.0)),
            (e(2), Vec2::new(0.0, 100.0)),
            (e(3), Vec2::new(200.0, 0.0)),
        ];
        assert_eq!(primeiro(&itens), Some(e(1)));
        assert_eq!(vizinho(&itens, e(1), Vec2::Y), Some(e(2)));
        assert_eq!(vizinho(&itens, e(1), Vec2::X), Some(e(3)));
        assert_eq!(vizinho(&itens, e(2), Vec2::Y), Some(e(1)), "dá a volta");
        assert_eq!(vizinho(&itens, e(3), Vec2::X), Some(e(1)));
    }

    #[test]
    fn a_barra_respeita_o_passo_e_os_limites() {
        let estado = Estado {
            minimo: 0.0,
            maximo: 10.0,
            passo: 2.0,
            ..Default::default()
        };
        assert_eq!(encaixar(&estado, 4.9), 4.0);
        assert_eq!(encaixar(&estado, 99.0), 10.0);
        assert_eq!(encaixar(&estado, -3.0), 0.0);
    }
}
