//! A API de rede dos scripts: o que se lê fica numa vista, que as funções
//! também escrevem (estado compartilhado e privado), e o que pede ação vira um
//! `Pedido`.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, RwLock},
};

use chronos_rede::{Valor, protocolo::InfoDoJogador, valor::PROFUNDIDADE_MAXIMA};
use rhai::{Array, Dynamic, Engine, Map};

use super::{Anfitriao, entrada::Pedido};

const CHAVE_MAXIMA: usize = 64;
const CHAVES_MAXIMAS: usize = 512;

/// O que os scripts sabem da rede neste quadro.
#[derive(Default, Clone)]
pub struct VistaDaRede {
    /// Há uma sessão (hospedando, entrando ou dentro).
    pub ativa: bool,
    /// `"anfitriao"`, `"cliente"`, `"servidor"` ou vazio.
    pub modo: &'static str,
    pub conectado: bool,
    /// A vaga desta máquina; 0 no servidor dedicado.
    pub eu: u8,
    pub jogadores: Vec<InfoDoJogador>,
    pub iniciada: bool,
    pub codigo: String,
    pub ping: u16,
    /// Endereço, nome, jogadores, máximo e se tem senha.
    pub salas: Vec<(String, String, u8, u8, bool)>,
    pub erro: String,
    pub nome_da_sala: String,
    /// Dono de cada objeto sincronizado, pelo nome.
    pub donos: HashMap<String, u8>,
    pub estado: BTreeMap<String, Valor>,
    /// No anfitrião, o de todos; no cliente, só o próprio.
    pub privados: BTreeMap<u8, BTreeMap<String, Valor>>,
    /// Estado e privados escritos desde o último envio.
    pub mudados: BTreeSet<String>,
    pub privados_mudados: BTreeSet<(u8, String)>,
}

impl VistaDaRede {
    pub fn cliente(&self) -> bool {
        self.modo == "cliente"
    }

    pub fn eu_sou(&self) -> u8 {
        // Sozinho, quem joga é o jogador 1.
        if self.ativa { self.eu } else { 1 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hospedagem {
    pub nome: String,
    pub senha: String,
    pub maximo: Option<u8>,
    pub porta: Option<u16>,
    /// Anunciar na rede local.
    pub anunciar: bool,
    /// Pedir um código de sala ao servidor de encontro.
    pub encontro: bool,
}

impl Default for Hospedagem {
    fn default() -> Self {
        Self {
            nome: String::new(),
            senha: String::new(),
            maximo: None,
            porta: None,
            anunciar: true,
            encontro: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PedidoDeRede {
    Hospedar(Hospedagem),
    Entrar {
        endereco: String,
        senha: String,
    },
    Sair,
    Procurar,
    Pronto(bool),
    Iniciar,
    Expulsar(u8),
    AdicionarBot,
    MeuNome(String),
    Dono {
        objeto: String,
        jogador: u8,
    },
    Enviar {
        para: Para,
        nome: String,
        valor: Valor,
    },
}

/// O destino de uma mensagem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Para {
    /// Quem manda no jogo (se for esta máquina, chega a ela mesma).
    Anfitriao,
    /// Só quem tem autoridade envia a todos, inclusive a si.
    Todos,
    Jogador(u8),
}

/// Um inteiro de `minimo` a `maximo`, com os dois.
fn sortear(minimo: i64, maximo: i64) -> i64 {
    if maximo <= minimo {
        return minimo;
    }
    let mut bytes = [0u8; 8];
    if getrandom::fill(&mut bytes).is_err() {
        return minimo;
    }
    let faixa = (maximo as i128 - minimo as i128 + 1) as u128;
    (minimo as i128 + (u128::from(u64::from_le_bytes(bytes)) % faixa) as i128) as i64
}

pub fn para_valor(d: &Dynamic) -> Valor {
    converter(d, 0)
}

fn converter(d: &Dynamic, nivel: usize) -> Valor {
    if nivel > PROFUNDIDADE_MAXIMA {
        return Valor::Nada;
    }
    if let Ok(v) = d.as_bool() {
        Valor::Logico(v)
    } else if let Ok(v) = d.as_int() {
        Valor::Inteiro(v)
    } else if let Ok(v) = d.as_float() {
        Valor::Real(v)
    } else if let Some(t) = d.read_lock::<rhai::ImmutableString>() {
        Valor::Texto(t.to_string())
    } else if let Some(a) = d.read_lock::<Array>() {
        Valor::Lista(a.iter().map(|v| converter(v, nivel + 1)).collect())
    } else if let Some(m) = d.read_lock::<Map>() {
        Valor::Mapa(
            m.iter()
                .map(|(k, v)| (k.to_string(), converter(v, nivel + 1)))
                .collect(),
        )
    } else {
        Valor::Nada
    }
}

pub fn para_dinamico(v: &Valor) -> Dynamic {
    match v {
        Valor::Nada => Dynamic::UNIT,
        Valor::Logico(v) => (*v).into(),
        Valor::Inteiro(v) => (*v).into(),
        Valor::Real(v) => Dynamic::from_float(*v),
        Valor::Texto(t) => t.clone().into(),
        Valor::Lista(l) => l.iter().map(para_dinamico).collect::<Array>().into(),
        Valor::Mapa(m) => m
            .iter()
            .map(|(k, v)| (k.as_str().into(), para_dinamico(v)))
            .collect::<Map>()
            .into(),
    }
}

/// `jogo.rede`.
pub fn mapa_da_rede(v: &VistaDaRede) -> Map {
    let mut mapa = Map::new();
    mapa.insert("ativa".into(), v.ativa.into());
    mapa.insert("modo".into(), v.modo.to_string().into());
    mapa.insert("conectado".into(), v.conectado.into());
    mapa.insert("eu".into(), i64::from(v.eu_sou()).into());
    mapa.insert("iniciada".into(), v.iniciada.into());
    mapa.insert("codigo".into(), v.codigo.clone().into());
    mapa.insert("ping".into(), i64::from(v.ping).into());
    mapa.insert("erro".into(), v.erro.clone().into());
    mapa.insert("sala".into(), v.nome_da_sala.clone().into());
    let jogadores: Array = v
        .jogadores
        .iter()
        .map(|j| jogador_em_mapa(j).into())
        .collect();
    mapa.insert("jogadores".into(), jogadores.into());
    let salas: Array = v
        .salas
        .iter()
        .map(|(endereco, nome, jogadores, maximo, senha)| {
            let mut s = Map::new();
            s.insert("endereco".into(), endereco.clone().into());
            s.insert("nome".into(), nome.clone().into());
            s.insert("jogadores".into(), i64::from(*jogadores).into());
            s.insert("maximo".into(), i64::from(*maximo).into());
            s.insert("senha".into(), (*senha).into());
            s.into()
        })
        .collect();
    mapa.insert("salas".into(), salas.into());
    mapa
}

fn jogador_em_mapa(j: &InfoDoJogador) -> Map {
    let mut m = Map::new();
    m.insert("id".into(), i64::from(j.id).into());
    m.insert("nome".into(), j.nome.clone().into());
    m.insert("pronto".into(), j.pronto.into());
    m.insert("bot".into(), j.bot.into());
    m.insert("conectado".into(), j.conectado.into());
    m.insert("ping".into(), i64::from(j.ping_ms).into());
    m
}

fn vaga(jogador: i64) -> Option<u8> {
    u8::try_from(jogador)
        .ok()
        .filter(|j| *j >= 1 && *j <= crate::rede::comp::JOGADORES_MAXIMOS)
}

fn chave_valida(chave: &str) -> bool {
    !chave.is_empty() && chave.len() <= CHAVE_MAXIMA
}

/// Guarda no mapa; `()` apaga. Falso se nada mudou.
fn guardar(mapa: &mut BTreeMap<String, Valor>, chave: &str, valor: Valor) -> bool {
    if valor == Valor::Nada {
        return mapa.remove(chave).is_some();
    }
    if !mapa.contains_key(chave) && mapa.len() >= CHAVES_MAXIMAS {
        return false;
    }
    if mapa.get(chave) == Some(&valor) {
        return false;
    }
    mapa.insert(chave.to_string(), valor);
    true
}

pub(super) fn registrar_rede(motor: &mut Engine, anfitriao: &Arc<RwLock<Anfitriao>>) {
    macro_rules! registrar {
        ($nome:literal, |$h:ident $(, $arg:ident: $tipo:ty)*| $corpo:expr) => {{
            let anfitriao = anfitriao.clone();
            motor.register_fn($nome, move |$($arg: $tipo),*| {
                #[allow(unused_mut)]
                let mut $h = anfitriao.write().unwrap_or_else(|e| e.into_inner());
                $corpo
            });
        }};
    }
    fn pedir(h: &mut Anfitriao, p: PedidoDeRede) {
        h.pedidos.push(Pedido::Rede(p));
    }
    fn hospedar(h: &mut Anfitriao, opcoes: &Map) {
        let texto = |c: &str| {
            opcoes
                .get(c)
                .map_or_else(String::new, |v| v.clone().to_string())
        };
        let numero = |c: &str| opcoes.get(c).and_then(|v| v.as_int().ok());
        let logico = |c: &str| opcoes.get(c).and_then(|v| v.as_bool().ok());
        let p = Hospedagem {
            nome: texto("nome"),
            senha: texto("senha"),
            maximo: numero("maximo").and_then(vaga),
            porta: numero("porta").and_then(|n| u16::try_from(n).ok()),
            anunciar: logico("anunciar").unwrap_or(true),
            encontro: logico("encontro").unwrap_or(false),
        };
        pedir(h, PedidoDeRede::Hospedar(p));
    }
    motor.register_fn("sortear", |minimo: i64, maximo: i64| -> i64 {
        sortear(minimo, maximo)
    });
    motor.register_fn("embaralhar", |mut lista: Array| -> Array {
        for i in (1..lista.len()).rev() {
            lista.swap(i, sortear(0, i as i64) as usize);
        }
        lista
    });

    registrar!("hospedar", |h| pedir(
        &mut h,
        PedidoDeRede::Hospedar(Hospedagem::default())
    ));
    registrar!("hospedar", |h, opcoes: Map| hospedar(&mut h, &opcoes));
    registrar!("entrar", |h, endereco: &str| pedir(
        &mut h,
        PedidoDeRede::Entrar {
            endereco: endereco.into(),
            senha: String::new()
        }
    ));
    registrar!("entrar", |h, endereco: &str, senha: &str| pedir(
        &mut h,
        PedidoDeRede::Entrar {
            endereco: endereco.into(),
            senha: senha.into()
        }
    ));
    registrar!("sair_da_rede", |h| pedir(&mut h, PedidoDeRede::Sair));
    registrar!("procurar_salas", |h| pedir(&mut h, PedidoDeRede::Procurar));
    registrar!("pronto", |h| pedir(&mut h, PedidoDeRede::Pronto(true)));
    registrar!("pronto", |h, sim: bool| pedir(
        &mut h,
        PedidoDeRede::Pronto(sim)
    ));
    registrar!("iniciar_partida", |h| pedir(&mut h, PedidoDeRede::Iniciar));
    registrar!("expulsar", |h, jogador: i64| {
        if let Some(j) = vaga(jogador) {
            pedir(&mut h, PedidoDeRede::Expulsar(j));
        }
    });
    registrar!("adicionar_bot", |h| pedir(
        &mut h,
        PedidoDeRede::AdicionarBot
    ));
    registrar!("nome_do_jogador", |h, nome: &str| pedir(
        &mut h,
        PedidoDeRede::MeuNome(nome.into())
    ));

    registrar!("na_rede", |h| h.rede.ativa);
    registrar!("tem_autoridade", |h| !h.rede.cliente());
    registrar!("sou_anfitriao", |h| h.rede.modo == "anfitriao"
        || h.rede.modo == "servidor");
    registrar!("quem_sou", |h| i64::from(h.rede.eu_sou()));
    registrar!("jogadores", |h| h
        .rede
        .jogadores
        .iter()
        .map(|j| Dynamic::from(jogador_em_mapa(j)))
        .collect::<Array>());
    registrar!("eh_bot", |h, jogador: i64| h
        .rede
        .jogadores
        .iter()
        .any(|j| i64::from(j.id) == jogador && j.bot));
    fn dono(h: &Anfitriao, nome: &str) -> i64 {
        i64::from(h.rede.donos.get(nome).copied().unwrap_or(0))
    }
    registrar!("quem_manda", |h, nome: &str| dono(&h, nome));
    registrar!("quem_manda", |h| dono(&h, &h.nome.clone()));
    registrar!("eh_meu", |h, nome: &str| dono(&h, nome)
        == i64::from(h.rede.eu_sou()));
    registrar!("meu", |h| dono(&h, &h.nome.clone())
        == i64::from(h.rede.eu_sou()));
    registrar!("definir_dono", |h, objeto: &str, jogador: i64| {
        let jogador = vaga(jogador).unwrap_or(0);
        if !h.rede.cliente() {
            h.rede.donos.insert(objeto.to_string(), jogador);
            pedir(
                &mut h,
                PedidoDeRede::Dono {
                    objeto: objeto.to_string(),
                    jogador,
                },
            );
        }
    });

    // Só o anfitrião escreve o estado; no cliente a chamada não faz nada.
    registrar!("definir_estado", |h, chave: &str, valor: Dynamic| {
        if !h.rede.cliente()
            && chave_valida(chave)
            && guardar(&mut h.rede.estado, chave, para_valor(&valor))
        {
            h.rede.mudados.insert(chave.to_string());
        }
    });
    registrar!("estado", |h, chave: &str| h
        .rede
        .estado
        .get(chave)
        .map_or(Dynamic::UNIT, para_dinamico));
    registrar!(
        "definir_privado",
        |h, jogador: i64, chave: &str, valor: Dynamic| {
            if let Some(j) = vaga(jogador)
                && !h.rede.cliente()
                && chave_valida(chave)
                && guardar(
                    h.rede.privados.entry(j).or_default(),
                    chave,
                    para_valor(&valor),
                )
            {
                h.rede.privados_mudados.insert((j, chave.to_string()));
            }
        }
    );
    fn privado(h: &Anfitriao, jogador: u8, chave: &str) -> Dynamic {
        h.rede
            .privados
            .get(&jogador)
            .and_then(|m| m.get(chave))
            .map_or(Dynamic::UNIT, para_dinamico)
    }
    registrar!("privado", |h, chave: &str| privado(
        &h,
        h.rede.eu_sou(),
        chave
    ));
    registrar!("privado_de", |h, jogador: i64, chave: &str| vaga(jogador)
        .map_or(Dynamic::UNIT, |j| privado(&h, j, chave)));

    fn enviar(h: &mut Anfitriao, para: Para, nome: &str, valor: &Dynamic) {
        if (para == Para::Anfitriao || !h.rede.cliente()) && chave_valida(nome) {
            let valor = para_valor(valor);
            pedir(
                h,
                PedidoDeRede::Enviar {
                    para,
                    nome: nome.into(),
                    valor,
                },
            );
        }
    }
    registrar!("enviar", |h, nome: &str| enviar(
        &mut h,
        Para::Anfitriao,
        nome,
        &Dynamic::UNIT
    ));
    registrar!("enviar", |h, nome: &str, valor: Dynamic| enviar(
        &mut h,
        Para::Anfitriao,
        nome,
        &valor
    ));
    registrar!("enviar_a_todos", |h, nome: &str, valor: Dynamic| enviar(
        &mut h,
        Para::Todos,
        nome,
        &valor
    ));
    registrar!(
        "enviar_para",
        |h, jogador: i64, nome: &str, valor: Dynamic| {
            if let Some(j) = vaga(jogador) {
                enviar(&mut h, Para::Jogador(j), nome, &valor);
            }
        }
    );
}
