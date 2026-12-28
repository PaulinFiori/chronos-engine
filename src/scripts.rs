//! Scripts Rhai, executados em cada quadro do Play.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::Path,
    sync::{
        Arc, LazyLock, RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

use avian3d::prelude::Collider;
use bevy::prelude::*;
use rhai::{AST, ASTNode, Array, Dynamic, Engine, Map, Scope, debugger::DebuggerCommand};

use crate::visual::Ajuste as Visual;
use crate::{
    acoes::Disparo,
    animacao::{Aviso, Comando},
    audio::{AjusteDoSom, Grupo, Rampa},
    entrada::{Acao, BOTOES, CONTROLE, Entradas, JOGADORES, TECLAS},
    logica::{Ligacao, Valor},
    navegacao::{Destino, Mapa},
    opcoes::{Ajuste, Opcoes},
    particulas::Rajada,
    salvar::ProgressoPartilhado,
    vibracao::Vibracao,
};

/// Campos do `obj` que a engine controla; os outros são variáveis do script.
const DA_ENGINE: [&str; 26] = [
    "x",
    "y",
    "z",
    "rot_x",
    "rot_y",
    "rot_z",
    "vx",
    "vy",
    "vz",
    "forca_x",
    "forca_y",
    "forca_z",
    "impulso_x",
    "impulso_y",
    "impulso_z",
    "torque_x",
    "torque_y",
    "torque_z",
    "no_chao",
    "teleportar",
    "tocar_som",
    "parar_som",
    "destruir",
    "nome",
    "animacao",
    "quadro_da_animacao",
];
/// Passos guardados depois de um ponto de parada.
const MAXIMO_DE_PASSOS: usize = 2000;

/// O que o jogador está fazendo neste quadro.
pub struct Comandos<'a> {
    pub entradas: &'a Entradas,
    /// Falso enquanto o editor usa o teclado ou o mouse.
    pub teclado: bool,
    pub botoes: bool,
    /// Posição na vista do jogo, movimento e rolagem.
    pub mouse: (Vec2, Vec2, f32),
    /// Toques ativos na tela (celular / touchscreen).
    pub toques: &'a [crate::entrada::Toque],
    pub acoes: &'a [Acao],
}

impl Comandos<'_> {
    /// (segurada, apertada agora, solta agora, valor de 0 a 1)
    fn estado(&self, nome: &str) -> (bool, bool, bool, f32) {
        let vale = if TECLAS.iter().any(|t| t.0 == nome) {
            self.teclado
        } else if BOTOES.iter().any(|b| b.0 == nome) {
            self.botoes
        } else {
            true
        };
        if !vale {
            return (false, false, false, 0.0);
        }
        let e = self.entradas;
        (
            e.segurada(nome),
            e.apertou(nome),
            e.soltou(nome),
            e.valor(nome),
        )
    }
}

/// Mapa somente-leitura compartilhado entre scripts (`jogo.tecla`, `jogo.objetos`, etc.).
/// Clonar um `MapaLeitura` incrementa só o contador do `Arc`, evitando cópias profundas por objeto.
#[derive(Clone, Default)]
struct MapaLeitura(Arc<Map>);

impl MapaLeitura {
    fn de(mapa: Map) -> Self {
        Self(Arc::new(mapa))
    }
}

fn registrar_mapa_leitura(motor: &mut Engine) {
    motor.register_type_with_name::<MapaLeitura>("MapaLeitura");
    motor.register_indexer_get(|m: &mut MapaLeitura, chave: &str| {
        m.0.get(chave).cloned().unwrap_or(Dynamic::UNIT)
    });
    motor.register_fn("contains", |m: &mut MapaLeitura, chave: &str| {
        m.0.contains_key(chave)
    });
    motor.register_fn("len", |m: &mut MapaLeitura| m.0.len() as i64);
    motor.register_fn("is_empty", |m: &mut MapaLeitura| m.0.is_empty());
    motor.register_fn("keys", |m: &mut MapaLeitura| -> Array {
        m.0.keys().map(|k| Dynamic::from(k.to_string())).collect()
    });
    motor.register_fn("values", |m: &mut MapaLeitura| -> Array {
        m.0.values().cloned().collect()
    });
    motor.register_fn("get", |m: &mut MapaLeitura, chave: &str| {
        m.0.get(chave).cloned().unwrap_or(Dynamic::UNIT)
    });
    motor.register_fn("to_string", |m: &mut MapaLeitura| format!("{:?}", m.0));
    motor.register_fn("to_debug", |m: &mut MapaLeitura| format!("{:?}", m.0));
}

/// Mapa de teclas todas soltas, reutilizado sem alocação nos quadros sem tecla ativa.
static TECLAS_SOLTAS: LazyLock<MapaLeitura> = LazyLock::new(|| {
    let mut mapa = Map::new();
    for &(nome, _) in TECLAS {
        mapa.insert(nome.into(), false.into());
    }
    MapaLeitura::de(mapa)
});

/// Mapa de controle desconectado, reutilizado sem alocação quando não há gamepad ligado.
static CONTROLE_DESCONECTADO: LazyLock<MapaLeitura> = LazyLock::new(|| {
    let mut controle = Map::new();
    controle.insert("conectado".into(), false.into());
    controle.insert(
        "tipo".into(),
        crate::entrada::Marca::default().codigo().into(),
    );
    controle.insert("nome".into(), String::new().into());
    for chave in ["lx", "ly", "rx", "ry", "lt", "rt"] {
        controle.insert(chave.into(), Dynamic::from_float(0.0));
    }
    let (mut segurado, mut agora, mut depois, mut nomes) =
        (Map::new(), Map::new(), Map::new(), Map::new());
    let marca = crate::entrada::Marca::default();
    for &(nome, ..) in CONTROLE {
        let chave = nome.strip_prefix("controle_").unwrap_or(nome);
        segurado.insert(chave.into(), false.into());
        agora.insert(chave.into(), false.into());
        depois.insert(chave.into(), false.into());
        nomes.insert(chave.into(), marca.rotulo(nome).into());
        if !matches!(chave, "lt" | "rt") && nome.starts_with("controle_") {
            controle.insert(chave.into(), false.into());
        }
    }
    controle.insert("segurado".into(), Dynamic::from(MapaLeitura::de(segurado)));
    controle.insert("apertou".into(), Dynamic::from(MapaLeitura::de(agora)));
    controle.insert("soltou".into(), Dynamic::from(MapaLeitura::de(depois)));
    controle.insert("nomes".into(), Dynamic::from(MapaLeitura::de(nomes)));
    MapaLeitura::de(controle)
});

/// As partes do `jogo` que mudam de jogador para jogador: ações e controle. E
/// as ações que acabaram de ser apertadas.
fn acoes_e_controle(comandos: &Comandos) -> (Map, Vec<String>) {
    let (mut acao, mut apertou, mut soltou) = (Map::new(), Map::new(), Map::new());
    let mut apertadas = Vec::new();
    let mut valores = Map::new();
    for definida in comandos.acoes {
        let mut seg = false;
        let mut agora = false;
        let mut sol = false;
        let mut valor = 0.0f32;
        for entrada in &definida.entradas {
            let (s, a, so, v) = comandos.estado(entrada);
            seg |= s;
            agora |= a;
            sol |= so;
            valor = valor.max(v);
        }
        let nome = definida.nome.as_str();
        acao.insert(nome.into(), seg.into());
        apertou.insert(nome.into(), agora.into());
        soltou.insert(nome.into(), sol.into());
        valores.insert(nome.into(), Dynamic::from_float(valor as f64));
        if agora {
            apertadas.push(definida.nome.clone());
        }
    }
    let entradas = comandos.entradas;
    let controle = if !entradas.conectado {
        CONTROLE_DESCONECTADO.clone()
    } else {
        let numero = |v: f32| Dynamic::from_float(v as f64);
        let mut controle = Map::new();
        controle.insert("conectado".into(), true.into());
        controle.insert("tipo".into(), entradas.marca.codigo().into());
        controle.insert("nome".into(), entradas.nome.clone().into());
        for (chave, valor) in [
            ("lx", entradas.esquerdo.x),
            ("ly", entradas.esquerdo.y),
            ("rx", entradas.direito.x),
            ("ry", entradas.direito.y),
            ("lt", entradas.valor("controle_lt")),
            ("rt", entradas.valor("controle_rt")),
        ] {
            controle.insert(chave.into(), numero(valor));
        }
        let (mut segurado, mut agora, mut depois, mut nomes) =
            (Map::new(), Map::new(), Map::new(), Map::new());
        for &(nome, ..) in CONTROLE {
            // `controle_a` é `a`; as direções dos analógicos ficam inteiras.
            let chave = nome.strip_prefix("controle_").unwrap_or(nome);
            segurado.insert(chave.into(), entradas.segurada(nome).into());
            agora.insert(chave.into(), entradas.apertou(nome).into());
            depois.insert(chave.into(), entradas.soltou(nome).into());
            nomes.insert(chave.into(), entradas.marca.rotulo(nome).into());
            // Os gatilhos ficam com o quanto foram apertados.
            if !matches!(chave, "lt" | "rt") && nome.starts_with("controle_") {
                controle.insert(chave.into(), entradas.segurada(nome).into());
            }
        }
        controle.insert("segurado".into(), Dynamic::from(MapaLeitura::de(segurado)));
        controle.insert("apertou".into(), Dynamic::from(MapaLeitura::de(agora)));
        controle.insert("soltou".into(), Dynamic::from(MapaLeitura::de(depois)));
        controle.insert("nomes".into(), Dynamic::from(MapaLeitura::de(nomes)));
        MapaLeitura::de(controle)
    };
    let mut mapa = Map::new();
    mapa.insert("acao".into(), Dynamic::from(MapaLeitura::de(acao)));
    mapa.insert(
        "apertou_acao".into(),
        Dynamic::from(MapaLeitura::de(apertou)),
    );
    mapa.insert("soltou_acao".into(), Dynamic::from(MapaLeitura::de(soltou)));
    mapa.insert("valor".into(), Dynamic::from(MapaLeitura::de(valores)));
    mapa.insert("controle".into(), Dynamic::from(controle));
    (mapa, apertadas)
}

/// O argumento `jogo` de um quadro: tempo real, comandos e posições por nome.
#[derive(Default, Clone)]
pub struct Entrada {
    mapa: Arc<Map>,
    /// Ações que acabaram de ser acionadas, para os eventos `ao_apertar`.
    pub apertadas: Arc<Vec<String>>,
    /// O que troca no `jogo` de um objeto preso a um jogador, e o que ele apertou.
    jogadores: Arc<Vec<(Map, Vec<String>)>>,
}

impl Entrada {
    #[cfg(test)]
    pub fn nova(
        dt_real: f32,
        escala: f32,
        teclado: Option<&ButtonInput<KeyCode>>,
        objetos: &[(String, Vec3)],
    ) -> Self {
        let mut entradas = Entradas::default();
        entradas.juntar(teclado, None, [], 0.0);
        let comandos = Comandos {
            entradas: &entradas,
            teclado: true,
            botoes: true,
            mouse: default(),
            toques: &[],
            acoes: &[],
        };
        Self::com_comandos(dt_real, escala, &comandos, objetos)
    }

    pub fn com_comandos(
        dt_real: f32,
        escala: f32,
        comandos: &Comandos,
        objetos: &[(String, Vec3)],
    ) -> Self {
        let teclas = if !comandos.teclado || !comandos.entradas.tem_segurada() {
            TECLAS_SOLTAS.clone()
        } else {
            let mut m = Map::new();
            for &(nome, _) in TECLAS {
                m.insert(nome.into(), comandos.entradas.segurada(nome).into());
            }
            MapaLeitura::de(m)
        };
        let apertadas_agora = if !comandos.teclado || !comandos.entradas.tem_apertada() {
            TECLAS_SOLTAS.clone()
        } else {
            let mut m = Map::new();
            for &(nome, _) in TECLAS {
                m.insert(nome.into(), comandos.entradas.apertou(nome).into());
            }
            MapaLeitura::de(m)
        };
        let numero = |v: f32| Dynamic::from_float(v as f64);
        let (posicao, movimento, rolagem) = comandos.mouse;
        let mut mouse = Map::new();
        for (chave, valor) in [
            ("x", posicao.x),
            ("y", posicao.y),
            ("dx", movimento.x),
            ("dy", movimento.y),
            ("rolagem", rolagem),
        ] {
            mouse.insert(chave.into(), numero(valor));
        }
        for &(nome, _) in BOTOES {
            let chave = nome.trim_start_matches("mouse_");
            mouse.insert(chave.into(), comandos.estado(nome).0.into());
        }
        let (dos_comandos, apertadas) = acoes_e_controle(comandos);
        let jogadores: Vec<(Map, Vec<String>)> = (0..JOGADORES)
            .filter_map(|i| comandos.entradas.jogador(i))
            .map(|entradas| {
                acoes_e_controle(&Comandos {
                    entradas,
                    ..*comandos
                })
            })
            .collect();
        let controles: Array = jogadores
            .iter()
            .map(|(mapa, _)| {
                // `jogo.controles[1].acao.pular` e `jogo.controles[1].lx`.
                let mut um = mapa
                    .get("controle")
                    .and_then(|c| c.read_lock::<MapaLeitura>().map(|m| (*m.0).clone()))
                    .unwrap_or_default();
                for chave in ["acao", "apertou_acao", "soltou_acao", "valor"] {
                    if let Some(v) = mapa.get(chave) {
                        um.insert(chave.into(), v.clone());
                    }
                }
                Dynamic::from(MapaLeitura::de(um))
            })
            .collect();
        let mut posicoes = Map::new();
        for (nome, p) in objetos {
            let mut ponto = Map::new();
            for (eixo, valor) in [("x", p.x), ("y", p.y), ("z", p.z)] {
                ponto.insert(eixo.into(), numero(valor));
            }
            posicoes.insert(nome.as_str().into(), Dynamic::from(MapaLeitura::de(ponto)));
        }
        let toques: Array = comandos
            .toques
            .iter()
            .map(|t| {
                let mut m = Map::new();
                m.insert("id".into(), (t.id as i64).into());
                m.insert("x".into(), numero(t.posicao.x));
                m.insert("y".into(), numero(t.posicao.y));
                m.insert("nx".into(), numero(t.normalizado.x));
                m.insert("ny".into(), numero(t.normalizado.y));
                m.insert("dx".into(), numero(t.delta.x));
                m.insert("dy".into(), numero(t.delta.y));
                m.insert("comecou".into(), t.comecou.into());
                m.insert("terminou".into(), t.terminou.into());
                Dynamic::from(MapaLeitura::de(m))
            })
            .collect();
        let mut jogo = dos_comandos;
        jogo.insert("dt_real".into(), numero(dt_real));
        jogo.insert("tecla".into(), Dynamic::from(teclas));
        jogo.insert("apertou".into(), Dynamic::from(apertadas_agora));
        jogo.insert("mouse".into(), Dynamic::from(MapaLeitura::de(mouse)));
        jogo.insert("toques".into(), toques.into());
        jogo.insert("controles".into(), controles.into());
        jogo.insert("escala".into(), numero(escala));
        jogo.insert("objetos".into(), Dynamic::from(MapaLeitura::de(posicoes)));
        Self {
            mapa: Arc::new(jogo),
            apertadas: Arc::new(apertadas),
            jogadores: Arc::new(jogadores),
        }
    }

    /// Junta as variáveis de um objeto ao `jogo.objetos["Nome"]`.
    /// O que este jogador apertou agora (0 é qualquer um).
    pub fn apertadas_de(&self, jogador: u8) -> &[String] {
        match usize::from(jogador)
            .checked_sub(1)
            .and_then(|i| self.jogadores.get(i))
        {
            Some((_, apertadas)) => apertadas,
            None => &self.apertadas,
        }
    }

    /// Quanto a ação está acionada, de 0 a 1, para este jogador (0 é qualquer).
    pub fn valor_da_acao(&self, jogador: u8, acao: &str) -> f32 {
        let dele = usize::from(jogador)
            .checked_sub(1)
            .and_then(|i| self.jogadores.get(i))
            .map(|d| &d.0);
        dele.unwrap_or(&self.mapa)
            .get("valor")
            .and_then(|v| {
                v.read_lock::<MapaLeitura>()
                    .and_then(|m| m.0.get(acao).cloned())
            })
            .and_then(|v| v.as_float().ok())
            .map_or(0.0, |v| v as f32)
    }

    /// `jogo.pausado`, `jogo.espaco`, `jogo.opcoes`, `jogo.idioma` e `jogo.idiomas`.
    pub fn com_estado(&mut self, pausado: bool, espaco: u32, opcoes: Map) {
        let mapa = Arc::make_mut(&mut self.mapa);
        mapa.insert("pausado".into(), pausado.into());
        mapa.insert("espaco".into(), i64::from(espaco).into());
        mapa.insert("opcoes".into(), Dynamic::from(MapaLeitura::de(opcoes)));
    }

    pub fn com_idiomas(&mut self, atual: &str, disponiveis: &[String]) {
        let mapa = Arc::make_mut(&mut self.mapa);
        mapa.insert("idioma".into(), atual.to_string().into());
        let lista: Array = disponiveis.iter().cloned().map(Dynamic::from).collect();
        mapa.insert("idiomas".into(), lista.into());
    }

    pub fn com_fps(&mut self, fps: f32) {
        let mapa = Arc::make_mut(&mut self.mapa);
        mapa.insert("fps".into(), Dynamic::from_float(f64::from(fps)));
    }

    pub fn com_variaveis(&mut self, nome: &str, variaveis: &Map) {
        if variaveis.is_empty() {
            return;
        }
        let mapa = Arc::make_mut(&mut self.mapa);
        let Some(mut objetos) = mapa
            .get_mut("objetos")
            .and_then(|o| o.write_lock::<MapaLeitura>())
        else {
            return;
        };
        if let Some(mut ponto) = Arc::make_mut(&mut objetos.0)
            .get_mut(nome)
            .and_then(|o| o.write_lock::<MapaLeitura>())
        {
            let ponto = Arc::make_mut(&mut ponto.0);
            for (chave, valor) in variaveis {
                ponto.entry(chave.clone()).or_insert_with(|| valor.clone());
            }
        }
    }
}

/// O que os scripts leem e pedem à física sobre um objeto.
#[derive(Default, Clone)]
pub struct DoObjeto {
    pub velocidade: Vec3,
    pub no_chao: bool,
    pub pedido: PedidoAFisica,
    /// `obj.tocar_som` (verdadeiro) ou `obj.parar_som`, até o som atender.
    pub som: Option<bool>,
    /// Os segundos da entrada ou saída desse pedido; sem eles, os do componente.
    pub transicao_do_som: Option<f32>,
    /// `volume_do_som()` e `tom_do_som()`: multiplicam os do componente.
    pub volume_do_som: Rampa,
    pub tom_do_som: Rampa,
    /// Variáveis dos scripts, que duram até o fim do Play.
    pub variaveis: Map,
    /// Scripts que já passaram pelo `ao_iniciar`.
    pub iniciados: Vec<String>,
    /// `obj.destruir = true`.
    pub destruir: bool,
    /// A animação que está tocando e o quadro dela, para o script ler.
    pub animacao: String,
    pub quadro_da_animacao: i64,
    /// As ligações de eventos do objeto já entraram no Play.
    pub registrado: bool,
    /// O destino do agente pedido por script ou evento.
    pub destino: Option<Destino>,
}

/// Vale só para o quadro em que foi feito.
#[derive(Default, Clone, Copy)]
pub struct PedidoAFisica {
    pub velocidade_mudou: bool,
    pub forca: Vec3,
    pub impulso: Vec3,
    pub torque: Vec3,
    pub teleportar: bool,
}

/// Um colisor que o `raio()` pode acertar.
pub struct Alvo {
    pub nome: String,
    pub forma: Collider,
    pub posicao: Vec3,
    pub rotacao: Quat,
}

/// `raio(x, y, z, dx, dy, dz, alcance)`: o mais perto, ou `()`. Ignora o que
/// contém a origem, para o objeto não acertar a si mesmo.
fn lancar_raio(alvos: &[Alvo], origem: Vec3, direcao: Vec3, alcance: f32) -> Dynamic {
    let Some(direcao) = direcao.try_normalize() else {
        return Dynamic::UNIT;
    };
    let mais_perto = alvos
        .iter()
        .filter_map(|alvo| {
            alvo.forma
                .cast_ray(alvo.posicao, alvo.rotacao, origem, direcao, alcance, true)
                .filter(|(distancia, _)| *distancia > 1e-4)
                .map(|(distancia, normal)| (distancia, normal, &alvo.nome))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((distancia, normal, nome)) = mais_perto else {
        return Dynamic::UNIT;
    };
    let ponto = origem + direcao * distancia;
    let mut toque = Map::new();
    toque.insert("nome".into(), nome.clone().into());
    let numeros = [
        ("distancia", distancia),
        ("x", ponto.x),
        ("y", ponto.y),
        ("z", ponto.z),
        ("nx", normal.x),
        ("ny", normal.y),
        ("nz", normal.z),
    ];
    for (chave, valor) in numeros {
        toque.insert(chave.into(), Dynamic::from_float(valor as f64));
    }
    toque.into()
}

/// O que um script pediu e a engine atende no fim do quadro.
pub enum Pedido {
    /// Um evento de `origem`; quem estiver ligado recebe `outro` e os `args`.
    Emitir {
        origem: String,
        evento: String,
        outro: String,
        args: Vec<Dynamic>,
    },
    Criar {
        arquivo: String,
        posicao: Vec3,
        nome: String,
    },
    Destruir(String),
    /// Um evento ou o fim de uma animação do objeto.
    Animacao(Entity, Aviso),
    /// `rajada()` e `rajada_ate()` do objeto.
    Particulas(Entity, Rajada),
    /// `trocar_cena()`: vale no fim do quadro.
    TrocarCena(String),
    /// `vibrar()`: o controle de um jogador, ou de todos.
    Vibrar(Vibracao),
    PararVibracao,
    /// `ir_ate()`, `ir_para()`, `patrulhar()` e `parar_de_andar()`.
    Agente(Entity, Destino),
    /// O agente chegou ao destino (ou a um ponto da patrulha).
    Chegou(Entity),
    /// Uma ligação cujo atraso acabou.
    Disparar(Box<Disparo>),
    /// O som da Fonte de áudio do objeto chegou ao fim.
    SomTerminou(Entity),
    /// `volume_do_som()` e `tom_do_som()` do objeto.
    Som(Entity, AjusteDoSom),
    /// `tocar_som_em()` e `parar_som_em()`: (objeto, tocar, segundos).
    TocarSom(Entity, bool, f32),
    /// `volume_do_grupo()`: (grupo, volume, segundos).
    Mixer(Grupo, f32, f32),
    /// `neblina()`, `exposicao()` e os outros ajustes de aparência.
    Visual(crate::visual::Ajuste),
    /// Força um Trecho a entrar ou sair.
    Trecho(String, bool),
    /// Muda um bloco num Mapa de blocos durante o Play (temporário, volta no Parar).
    MudarBloco {
        mapa: String,
        x: f32,
        y: f32,
        valor: u16,
    },
    Ligar(String, Ligacao),
    Desligar(String, Ligacao),
    /// Chama `funcao` em todos do grupo.
    Avisar {
        grupo: String,
        funcao: String,
        origem: String,
    },
    /// Um controle da interface foi usado.
    Interface(Entity, Interacao),
    /// Pausa, continua ou alterna a pausa do jogo.
    Pausar(Option<bool>),
    Sair,
    SalvarJogo(u32),
    CarregarJogo(u32),
    ApagarSalvamento(u32),
    /// Uma opção do jogador mudada por script ou ação.
    Ajuste(Ajuste),
}

#[derive(Debug, Clone)]
pub enum Interacao {
    Clique,
    /// Com o valor novo da barra, da caixa de marcar ou da lista.
    Mudou(Dynamic),
}

/// Uma função marcada para depois.
pub struct Espera {
    pub objeto: Entity,
    pub arquivo: String,
    pub funcao: String,
    pub falta: f32,
    pub intervalo: Option<f32>,
}

/// Os scripts globais não têm objeto: os timers deles ficam neste.
pub const GLOBAL: Entity = Entity::PLACEHOLDER;

/// Os valores dos scripts globais: o `obj` deles e o `jogo.global` de todos.
#[derive(Clone, Default)]
pub struct Globais(Arc<RwLock<Map>>);

impl Globais {
    pub fn ler(&self) -> Map {
        self.0.read().map_or_else(|_| Map::new(), |m| m.clone())
    }

    /// Os valores de um jogo carregado.
    pub fn repor(&self, novos: Map) {
        if let Ok(mut mapa) = self.0.write() {
            *mapa = novos;
        }
    }

    fn definir(&self, chave: &str, valor: Dynamic) {
        if let Ok(mut mapa) = self.0.write() {
            mapa.insert(chave.into(), valor);
        }
    }
}

fn registrar_globais(motor: &mut Engine) {
    motor.register_type_with_name::<Globais>("Globais");
    motor.register_indexer_get(|g: &mut Globais, chave: &str| {
        g.0.read()
            .ok()
            .and_then(|m| m.get(chave).cloned())
            .unwrap_or(Dynamic::UNIT)
    });
    motor.register_indexer_set(|g: &mut Globais, chave: &str, valor: Dynamic| {
        g.definir(chave, valor)
    });
}

/// O que as funções registradas enxergam enquanto um script roda.
#[derive(Default)]
struct Anfitriao {
    nome: String,
    objeto: Option<Entity>,
    arquivo: String,
    pedidos: Vec<Pedido>,
    esperas: Vec<Espera>,
    grupos: HashMap<String, Vec<String>>,
    nomes: BTreeSet<String>,
    mensagens: Vec<String>,
    /// O cenário onde o `caminho()` procura, durante o Play.
    mapa: Option<Arc<Mapa>>,
    /// Mapas de blocos 2D (nome -> (Transform, dados)), para `bloco_em()`.
    mapas_2d: HashMap<String, (Transform, crate::mapa::MapaDeBlocos)>,
    /// Traduções efetivas do idioma atual (com fallback para o padrão).
    traducoes: std::collections::BTreeMap<String, String>,
    /// O último caminho que cada objeto pediu, para o editor desenhar.
    caminhos: HashMap<Entity, Vec<Vec3>>,
    /// `animar()` e companhia, de quem chamou.
    animacoes: Vec<(Entity, Comando)>,
    /// Ligações esperando o atraso: (segundos que faltam, o quê).
    adiadas: Vec<(f32, Disparo)>,
    /// O jogador de cada objeto que está preso a um.
    jogadores: HashMap<Entity, u8>,
    /// Falhas de `salvar_valor` e companhia.
    progresso: ProgressoPartilhado,
}

/// Uma linha executada, com o que as variáveis valiam antes dela.
#[derive(Debug, Clone, PartialEq)]
pub struct Instrucao {
    pub linha: usize,
    pub nivel: usize,
    pub variaveis: Vec<(String, String)>,
}

/// O que rodou a partir de um ponto de parada.
#[derive(Debug, Clone)]
pub struct Parada {
    pub arquivo: String,
    pub objeto: String,
    pub passos: Vec<Instrucao>,
}

#[derive(Default)]
struct Depuracao {
    /// Linhas com ponto de parada, por arquivo.
    pontos: HashMap<String, BTreeSet<usize>>,
    gravando: Vec<Instrucao>,
    parada: Option<Parada>,
}

/// AST compilado e índice de funções `(nome, aridade)` compartilhados por `Arc`.
#[derive(Clone)]
struct Programa {
    ast: Arc<AST>,
    funcoes: Arc<HashSet<(String, usize)>>,
}

impl Programa {
    fn novo(ast: AST) -> Self {
        let funcoes = ast
            .iter_functions()
            .map(|f| (f.name.to_string(), f.params.len()))
            .collect();
        Self {
            ast: Arc::new(ast),
            funcoes: Arc::new(funcoes),
        }
    }

    fn tem(&self, nome: &str, params: usize) -> bool {
        self.funcoes.iter().any(|(n, p)| *p == params && n == nome)
    }
}

#[derive(Resource)]
pub struct Scripts {
    alvos: Arc<RwLock<Vec<Alvo>>>,
    escala_pedida: Arc<RwLock<Option<f32>>>,
    trava_pedida: Arc<RwLock<Option<bool>>>,
    anfitriao: Arc<RwLock<Anfitriao>>,
    depuracao: Arc<RwLock<Depuracao>>,
    /// Verdadeiro só quando há ao menos um ponto de parada ativo no editor.
    tem_pontos: Arc<AtomicBool>,
    /// Motor rápido (otimizado e sem gancho de depuração), usado no jogo e sem breakpoints.
    motor: Engine,
    /// Motor com depurador e sem otimização, usado apenas quando há pontos de parada.
    motor_depurador: Engine,
    /// `None` marca um script com erro, para avisar uma vez só.
    prontos: HashMap<String, Option<Programa>>,
    prontos_depuracao: HashMap<String, Option<Programa>>,
    /// O `jogo` do quadro atual.
    pub entrada: Entrada,
    /// Ligações de eventos valendo neste Play: (nome de quem emite, ligação).
    pub ligacoes: Vec<(String, Ligacao)>,
    /// Próximo número `NaCena` de um objeto criado no Play.
    pub proximo_numero: u32,
    /// O último conteúdo bom de cada prefab criado.
    pub prefabs_bons: crate::cena::PrefabsBons,
    /// Valores dos scripts globais, que sobrevivem à troca de cena.
    pub globais: Globais,
    /// Scripts globais que já passaram pelo `ao_iniciar` neste Play.
    pub globais_iniciados: Vec<String>,
    /// O salvamento, também lido pelas funções dos scripts.
    pub progresso: ProgressoPartilhado,
}

/// Longe dos números da cena, para o Parar nunca confundir um com o outro.
const PRIMEIRO_CRIADO: u32 = 1_000_000;

fn montar_motor(
    alvos: &Arc<RwLock<Vec<Alvo>>>,
    escala_pedida: &Arc<RwLock<Option<f32>>>,
    trava_pedida: &Arc<RwLock<Option<bool>>>,
    anfitriao: &Arc<RwLock<Anfitriao>>,
    progresso: &ProgressoPartilhado,
) -> Engine {
    let mut motor = Engine::new();
    // Um laço infinito no script não pode travar o editor.
    motor.set_max_operations(100_000);
    motor.set_max_expr_depths(128, 128);
    let lidos = alvos.clone();
    motor.register_fn(
        "raio",
        move |x: f64, y: f64, z: f64, dx: f64, dy: f64, dz: f64, alcance: f64| {
            let origem = Vec3::new(x as f32, y as f32, z as f32);
            let direcao = Vec3::new(dx as f32, dy as f32, dz as f32);
            lidos.read().map_or(Dynamic::UNIT, |alvos| {
                lancar_raio(&alvos, origem, direcao, alcance as f32)
            })
        },
    );
    let lidos_2d = alvos.clone();
    motor.register_fn(
        "raio_2d",
        move |x: Dynamic, y: Dynamic, dx: Dynamic, dy: Dynamic, alcance: Dynamic| {
            let origem = Vec3::new(real(&x) as f32, real(&y) as f32, 0.0);
            let direcao = Vec3::new(real(&dx) as f32, real(&dy) as f32, 0.0);
            lidos_2d.read().map_or(Dynamic::UNIT, |alvos| {
                lancar_raio(&alvos, origem, direcao, real(&alcance) as f32)
            })
        },
    );
    let pedida = escala_pedida.clone();
    motor.register_fn("escala_do_tempo", move |escala: f64| {
        // Nunca zero: parar o jogo é papel da pausa.
        if let Ok(mut pedida) = pedida.write()
            && escala.is_finite()
        {
            *pedida = Some((escala as f32).clamp(0.05, 5.0));
        }
    });
    let pedida = trava_pedida.clone();
    motor.register_fn("travar_mouse", move |travar: bool| {
        if let Ok(mut pedida) = pedida.write() {
            *pedida = Some(travar);
        }
    });
    registrar_objetos(&mut motor, anfitriao);
    registrar_jogo(&mut motor, anfitriao, progresso);
    registrar_declaracoes(&mut motor);
    registrar_globais(&mut motor);
    registrar_mapa_leitura(&mut motor);
    motor
}

impl Default for Scripts {
    fn default() -> Self {
        let alvos = Arc::new(RwLock::new(Vec::<Alvo>::new()));
        let escala_pedida = Arc::new(RwLock::new(None));
        let trava_pedida = Arc::new(RwLock::new(None));
        let progresso = ProgressoPartilhado::default();
        let anfitriao = Arc::new(RwLock::new(Anfitriao {
            progresso: progresso.clone(),
            ..Anfitriao::default()
        }));
        let depuracao = Arc::new(RwLock::new(Depuracao::default()));
        let mut motor = montar_motor(
            &alvos,
            &escala_pedida,
            &trava_pedida,
            &anfitriao,
            &progresso,
        );
        motor.set_optimization_level(rhai::OptimizationLevel::Simple);
        let mut motor_depurador = montar_motor(
            &alvos,
            &escala_pedida,
            &trava_pedida,
            &anfitriao,
            &progresso,
        );
        registrar_depurador(&mut motor_depurador, &depuracao);
        Self {
            escala_pedida,
            trava_pedida,
            alvos,
            anfitriao,
            depuracao,
            tem_pontos: Arc::new(AtomicBool::new(false)),
            motor,
            motor_depurador,
            prontos: HashMap::new(),
            prontos_depuracao: HashMap::new(),
            entrada: Entrada::default(),
            ligacoes: Vec::new(),
            proximo_numero: PRIMEIRO_CRIADO,
            prefabs_bons: Default::default(),
            globais: Globais::default(),
            globais_iniciados: Vec::new(),
            progresso,
        }
    }
}

/// Aceita `2` onde se espera `2.0`.
fn real(valor: &Dynamic) -> f64 {
    valor
        .as_float()
        .or_else(|_| valor.as_int().map(|n| n as f64))
        .unwrap_or(0.0)
}

fn criar_prefab(h: &mut Anfitriao, arquivo: &str, posicao: Vec3) -> String {
    let base = Path::new(arquivo)
        .file_stem()
        .map_or_else(|| "Objeto".into(), |n| n.to_string_lossy().into_owned());
    // O nome já é conhecido na hora, para o script guardar.
    let mut nome = base.clone();
    let mut n = 1;
    while !h.nomes.insert(nome.clone()) {
        n += 1;
        nome = format!("{base} {n}");
    }
    h.pedidos.push(Pedido::Criar {
        arquivo: arquivo.to_string(),
        posicao,
        nome: nome.clone(),
    });
    nome
}

/// Eventos, grupos, timers, criar e destruir.
fn registrar_objetos(motor: &mut Engine, anfitriao: &Arc<RwLock<Anfitriao>>) {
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
    fn emitir(h: &mut Anfitriao, evento: &str, args: Vec<Dynamic>) {
        let origem = h.nome.clone();
        h.pedidos.push(Pedido::Emitir {
            outro: origem.clone(),
            origem,
            evento: evento.to_string(),
            args,
        });
    }
    registrar!("emitir", |h, evento: &str| emitir(
        &mut h,
        evento,
        Vec::new()
    ));
    registrar!("emitir", |h, evento: &str, valor: Dynamic| emitir(
        &mut h,
        evento,
        vec![valor]
    ));
    let ligacao = |evento: &str, alvo: &str, funcao: &str| Ligacao {
        evento: evento.to_string(),
        alvo: alvo.to_string(),
        funcao: funcao.to_string(),
        args: Vec::new(),
        ..Default::default()
    };
    registrar!("ligar", |h,
                         de: &str,
                         evento: &str,
                         alvo: &str,
                         funcao: &str| {
        h.pedidos
            .push(Pedido::Ligar(de.to_string(), ligacao(evento, alvo, funcao)))
    });
    registrar!("desligar", |h,
                            de: &str,
                            evento: &str,
                            alvo: &str,
                            funcao: &str| {
        h.pedidos.push(Pedido::Desligar(
            de.to_string(),
            ligacao(evento, alvo, funcao),
        ))
    });
    registrar!("grupo", |h, nome: &str| h
        .grupos
        .get(nome)
        .into_iter()
        .flatten()
        .map(|n| Dynamic::from(n.clone()))
        .collect::<Array>());
    registrar!("avisar_grupo", |h, grupo: &str, funcao: &str| {
        let pedido = Pedido::Avisar {
            grupo: grupo.to_string(),
            funcao: funcao.to_string(),
            origem: h.nome.clone(),
        };
        h.pedidos.push(pedido)
    });
    fn esperar(h: &mut Anfitriao, segundos: f64, funcao: &str, repetir: bool) {
        let Some(objeto) = h.objeto else {
            return;
        };
        let arquivo = h.arquivo.clone();
        // Pedir de novo recomeça a contagem, em vez de juntar várias.
        h.esperas
            .retain(|e| e.objeto != objeto || e.funcao != funcao || e.arquivo != arquivo);
        let segundos = (segundos as f32).max(0.001);
        h.esperas.push(Espera {
            objeto,
            arquivo,
            funcao: funcao.to_string(),
            falta: segundos,
            intervalo: repetir.then_some(segundos),
        });
    }
    registrar!("depois", |h, segundos: Dynamic, funcao: &str| esperar(
        &mut h,
        real(&segundos),
        funcao,
        false
    ));
    registrar!("a_cada", |h, segundos: Dynamic, funcao: &str| esperar(
        &mut h,
        real(&segundos),
        funcao,
        true
    ));
    registrar!("cancelar", |h, funcao: &str| {
        let objeto = h.objeto;
        h.esperas
            .retain(|e| Some(e.objeto) != objeto || e.funcao != funcao)
    });
    fn criar(h: &mut Anfitriao, arquivo: &str, posicao: [Dynamic; 3]) -> String {
        let [x, y, z] = posicao.map(|v| real(&v) as f32);
        criar_prefab(h, arquivo, Vec3::new(x, y, z))
    }
    registrar!("criar", |h,
                         arquivo: &str,
                         x: Dynamic,
                         y: Dynamic,
                         z: Dynamic| criar(
        &mut h,
        arquivo,
        [x, y, z]
    ));
    registrar!("destruir", |h, nome: &str| h
        .pedidos
        .push(Pedido::Destruir(nome.to_string())));
    fn rajada(h: &mut Anfitriao, quantas: Option<i64>, ate: Option<Vec3>) {
        rajada_no(h, None, quantas, ate);
    }
    fn rajada_no(h: &mut Anfitriao, nome: Option<&str>, quantas: Option<i64>, ate: Option<Vec3>) {
        if let Some(objeto) = h.objeto {
            let quantas = quantas.map(|n| n.clamp(0, u32::MAX as i64) as u32);
            let emissor = nome.map(crate::particulas::chave_do_nome);
            let pedida = Rajada {
                quantas,
                ate,
                emissor,
            };
            h.pedidos.push(Pedido::Particulas(objeto, pedida));
        }
    }
    let ponto = |v: [Dynamic; 3]| {
        let [x, y, z] = v.map(|v| real(&v) as f32);
        Some(Vec3::new(x, y, z)).filter(|p| p.is_finite())
    };
    fn andar(h: &mut Anfitriao, destino: Destino) {
        if let Some(objeto) = h.objeto {
            h.pedidos.push(Pedido::Agente(objeto, destino));
        }
    }
    registrar!("ir_ate", |h, nome: &str| andar(
        &mut h,
        Destino::Objeto(nome.to_string())
    ));
    registrar!("ir_para", |h, x: Dynamic, y: Dynamic, z: Dynamic| {
        if let Some(p) = ponto([x, y, z]) {
            andar(&mut h, Destino::Ponto(p.into()))
        }
    });
    registrar!("patrulhar", |h| andar(&mut h, Destino::Patrulha));
    registrar!("parar_de_andar", |h| andar(&mut h, Destino::Parado));
    registrar!("rajada", |h| rajada(&mut h, None, None));
    registrar!("rajada", |h, quantas: i64| rajada(
        &mut h,
        Some(quantas),
        None
    ));
    registrar!("rajada_de", |h, nome: &str| rajada_no(
        &mut h,
        Some(nome),
        None,
        None
    ));
    registrar!("rajada_de", |h, nome: &str, quantas: i64| rajada_no(
        &mut h,
        Some(nome),
        Some(quantas),
        None
    ));
    registrar!("rajada_ate", |h, x: Dynamic, y: Dynamic, z: Dynamic| {
        if let Some(alvo) = ponto([x, y, z]) {
            rajada(&mut h, None, Some(alvo))
        }
    });
    registrar!("rajada_ate", |h,
                              x: Dynamic,
                              y: Dynamic,
                              z: Dynamic,
                              quantas: i64| {
        if let Some(alvo) = ponto([x, y, z]) {
            rajada(&mut h, Some(quantas), Some(alvo))
        }
    });
    fn caminho(h: &mut Anfitriao, pontos: [Dynamic; 6]) -> Dynamic {
        let [x, y, z, tx, ty, tz] = pontos.map(|v| real(&v) as f32);
        let (de, ate) = (Vec3::new(x, y, z), Vec3::new(tx, ty, tz));
        let achado = h
            .mapa
            .as_ref()
            .filter(|_| de.is_finite() && ate.is_finite())
            .and_then(|m| m.caminho(de, ate));
        if let Some(objeto) = h.objeto {
            h.caminhos.remove(&objeto);
            if let Some(pontos) = &achado {
                let desenho = std::iter::once(de).chain(pontos.iter().copied());
                h.caminhos.insert(objeto, desenho.collect());
            }
        }
        let Some(pontos) = achado else {
            return Dynamic::UNIT;
        };
        let mut distancia = 0.0;
        let mut anterior = de;
        let lista: Vec<Dynamic> = pontos
            .into_iter()
            .map(|p| {
                distancia += anterior.distance(p);
                anterior = p;
                let mut ponto = Map::new();
                for (chave, valor) in [("x", p.x), ("y", p.y), ("z", p.z)] {
                    ponto.insert(chave.into(), Dynamic::from_float(valor as f64));
                }
                ponto.into()
            })
            .collect();
        let mut saida = Map::new();
        saida.insert("pontos".into(), lista.into());
        saida.insert("distancia".into(), Dynamic::from_float(distancia as f64));
        saida.into()
    }
    registrar!("caminho", |h,
                           x: Dynamic,
                           y: Dynamic,
                           z: Dynamic,
                           tx: Dynamic,
                           ty: Dynamic,
                           tz: Dynamic| caminho(
        &mut h,
        [x, y, z, tx, ty, tz]
    ));
    registrar!("trocar_cena", |h, arquivo: &str| h
        .pedidos
        .push(Pedido::TrocarCena(arquivo.to_string())));
    fn animar(h: &mut Anfitriao, nome: &str, reiniciar: bool, opcoes: &Map) {
        let Some(objeto) = h.objeto else {
            return;
        };
        let numero = |chave: &str| opcoes.get(chave).map(|v| real(v) as f32);
        let comando = Comando::Animar {
            nome: nome.to_string(),
            reiniciar,
            transicao: numero("transicao"),
            velocidade: numero("velocidade"),
            repetir: opcoes.get("repetir").and_then(|v| v.as_bool().ok()),
        };
        h.animacoes.push((objeto, comando));
    }
    registrar!("animar", |h, nome: &str| animar(
        &mut h,
        nome,
        false,
        &Map::new()
    ));
    registrar!("animar", |h, nome: &str, opcoes: Map| animar(
        &mut h, nome, false, &opcoes
    ));
    registrar!("reiniciar_animacao", |h, nome: &str| animar(
        &mut h,
        nome,
        true,
        &Map::new()
    ));
    registrar!("reiniciar_animacao", |h, nome: &str, opcoes: Map| animar(
        &mut h, nome, true, &opcoes
    ));
    registrar!("parar_animacao", |h| if let Some(objeto) = h.objeto {
        h.animacoes.push((objeto, Comando::Parar))
    });
    fn na_camada(h: &mut Anfitriao, camada: &str, comando: Comando) {
        if let Some(objeto) = h.objeto {
            let comando = Comando::Camada(camada.to_string(), Box::new(comando));
            h.animacoes.push((objeto, comando));
        }
    }
    registrar!("animar_camada", |h, camada: &str, nome: &str| na_camada(
        &mut h,
        camada,
        Comando::Animar {
            nome: nome.to_string(),
            reiniciar: true,
            transicao: None,
            velocidade: None,
            repetir: None,
        }
    ));
    registrar!("parar_camada", |h, camada: &str| na_camada(
        &mut h,
        camada,
        Comando::Parar
    ));
    fn vibrar(h: &mut Anfitriao, jogador: Option<i64>, forca: &Dynamic, segundos: &Dynamic) {
        // Sem dizer qual, vale o jogador do objeto, ou todos.
        let dele = h.objeto.and_then(|o| h.jogadores.get(&o).copied());
        let jogador = jogador.map_or(dele.unwrap_or(0), |j| j.clamp(0, 4) as u8);
        h.pedidos.push(Pedido::Vibrar(Vibracao {
            jogador,
            forca: real(forca) as f32,
            segundos: real(segundos) as f32,
        }));
    }
    registrar!("vibrar", |h, forca: Dynamic, segundos: Dynamic| vibrar(
        &mut h, None, &forca, &segundos
    ));
    registrar!(
        "vibrar_jogador",
        |h, jogador: i64, forca: Dynamic, segundos: Dynamic| vibrar(
            &mut h,
            Some(jogador),
            &forca,
            &segundos
        )
    );
    registrar!("parar_vibracao", |h| h.pedidos.push(Pedido::PararVibracao));
    fn no_som(h: &mut Anfitriao, ajuste: AjusteDoSom) {
        if let Some(objeto) = h.objeto {
            h.pedidos.push(Pedido::Som(objeto, ajuste));
        }
    }
    registrar!("volume_do_som", |h, v: Dynamic| no_som(
        &mut h,
        AjusteDoSom::Volume(real(&v) as f32, 0.0)
    ));
    registrar!("volume_do_som", |h, v: Dynamic, s: Dynamic| no_som(
        &mut h,
        AjusteDoSom::Volume(real(&v) as f32, real(&s) as f32)
    ));
    registrar!("tom_do_som", |h, v: Dynamic| no_som(
        &mut h,
        AjusteDoSom::Tom(real(&v) as f32, 0.0)
    ));
    registrar!("tom_do_som", |h, v: Dynamic, s: Dynamic| no_som(
        &mut h,
        AjusteDoSom::Tom(real(&v) as f32, real(&s) as f32)
    ));
    fn tocar_em(h: &mut Anfitriao, tocar: bool, segundos: &Dynamic) {
        if let Some(objeto) = h.objeto {
            let segundos = real(segundos) as f32;
            h.pedidos.push(Pedido::TocarSom(objeto, tocar, segundos));
        }
    }
    registrar!("tocar_som_em", |h, s: Dynamic| tocar_em(&mut h, true, &s));
    registrar!("parar_som_em", |h, s: Dynamic| tocar_em(&mut h, false, &s));
    fn no_mixer(h: &mut Anfitriao, grupo: &str, volume: &Dynamic, segundos: f32) {
        match Grupo::da_chave(grupo) {
            Some(grupo) => h
                .pedidos
                .push(Pedido::Mixer(grupo, real(volume) as f32, segundos)),
            None => h.mensagens.push(grupo_desconhecido(grupo)),
        }
    }
    registrar!("volume_do_grupo", |h, g: &str, v: Dynamic| no_mixer(
        &mut h, g, &v, 0.0
    ));
    registrar!("volume_do_grupo", |h, g: &str, v: Dynamic, s: Dynamic| {
        no_mixer(&mut h, g, &v, real(&s) as f32)
    });
    fn no_visual(h: &mut Anfitriao, ajuste: Visual) {
        h.pedidos.push(Pedido::Visual(ajuste));
    }
    let n = |v: &Dynamic| real(v) as f32;
    registrar!("neblina", |h, i: Dynamic, f: Dynamic| no_visual(
        &mut h,
        Visual::Neblina(n(&i), n(&f))
    ));
    registrar!("densidade_da_neblina", |h, d: Dynamic| no_visual(
        &mut h,
        Visual::Densidade(n(&d))
    ));
    registrar!("cor_da_neblina", |h, r: i64, g: i64, b: i64| {
        let c = |v: i64| v.clamp(0, 255) as u8;
        no_visual(&mut h, Visual::CorDaNeblina(c(r), c(g), c(b)))
    });
    registrar!("sem_neblina", |h| no_visual(&mut h, Visual::SemNeblina));
    registrar!("exposicao", |h, v: Dynamic| no_visual(
        &mut h,
        Visual::Exposicao(n(&v))
    ));
    registrar!("saturacao", |h, v: Dynamic| no_visual(
        &mut h,
        Visual::Saturacao(n(&v))
    ));
    registrar!("brilho_do_ceu", |h, v: Dynamic| no_visual(
        &mut h,
        Visual::BrilhoDoCeu(n(&v))
    ));
    registrar!("giro_do_ceu", |h, v: Dynamic| no_visual(
        &mut h,
        Visual::GiroDoCeu(n(&v))
    ));
    registrar!("camera_2d", |h, altura: Dynamic| no_visual(
        &mut h,
        Visual::Ortografica(n(&altura))
    ));
    registrar!("bloco_em", |h, nome: &str, x: Dynamic, y: Dynamic| {
        let Some((transform, mapa)) = h.mapas_2d.get(nome) else {
            return 0i64;
        };
        let local = transform
            .compute_affine()
            .inverse()
            .transform_point3(Vec3::new(n(&x), n(&y), transform.translation.z));
        mapa.celula_em(Vec2::new(local.x, local.y))
            .map_or(0i64, |(cx, cy)| i64::from(mapa.obter(cx, cy)))
    });
    registrar!("mudar_bloco", |h,
                               nome: &str,
                               x: Dynamic,
                               y: Dynamic,
                               valor: i64| {
        let (px, py) = (n(&x), n(&y));
        let val = valor.clamp(0, i64::from(u16::MAX)) as u16;
        if let Some((transform, mapa)) = h.mapas_2d.get_mut(nome) {
            let local = transform
                .compute_affine()
                .inverse()
                .transform_point3(Vec3::new(px, py, transform.translation.z));
            if let Some((cx, cy)) = mapa.celula_em(Vec2::new(local.x, local.y)) {
                mapa.definir(cx, cy, val);
            }
        }
        h.pedidos.push(Pedido::MudarBloco {
            mapa: nome.into(),
            x: px,
            y: py,
            valor: val,
        });
    });
    let mensagens = anfitriao.clone();
    motor.on_print(move |texto| {
        if let Ok(mut h) = mensagens.write() {
            let nome = h.nome.clone();
            h.mensagens.push(format!("{nome}: {texto}"));
        }
    });
}

fn grupo_desconhecido(grupo: &str) -> String {
    format!("Erro: não há o grupo de som \"{grupo}\" (musica, efeitos ou voz)")
}

/// Pausa, saída, salvamento e opções do jogador.
fn registrar_jogo(
    motor: &mut Engine,
    anfitriao: &Arc<RwLock<Anfitriao>>,
    progresso: &ProgressoPartilhado,
) {
    fn pedir(anfitriao: &Arc<RwLock<Anfitriao>>, pedido: Pedido) {
        if let Ok(mut h) = anfitriao.write() {
            h.pedidos.push(pedido);
        }
    }
    macro_rules! pedido {
        ($nome:literal, || $pedido:expr) => {{
            let anfitriao = anfitriao.clone();
            motor.register_fn($nome, move || pedir(&anfitriao, $pedido));
        }};
        ($nome:literal, |$($arg:ident: $tipo:ty),*| $pedido:expr) => {{
            let anfitriao = anfitriao.clone();
            motor.register_fn($nome, move |$($arg: $tipo),*| pedir(&anfitriao, $pedido));
        }};
    }
    let espaco = |n: i64| n.clamp(0, i64::from(u32::MAX)) as u32;
    pedido!("pausar_jogo", || Pedido::Pausar(Some(true)));
    pedido!("continuar_jogo", || Pedido::Pausar(Some(false)));
    pedido!("alternar_pausa", || Pedido::Pausar(None));
    pedido!("carregar_trecho", |nome: &str| Pedido::Trecho(
        nome.into(),
        true
    ));
    pedido!("descarregar_trecho", |nome: &str| Pedido::Trecho(
        nome.into(),
        false
    ));
    pedido!("sair_do_jogo", || Pedido::Sair);
    pedido!("salvar_jogo", || Pedido::SalvarJogo(0));
    pedido!("salvar_jogo", |n: i64| Pedido::SalvarJogo(espaco(n)));
    pedido!("carregar_jogo", || Pedido::CarregarJogo(0));
    pedido!("carregar_jogo", |n: i64| Pedido::CarregarJogo(espaco(n)));
    pedido!("apagar_salvamento", || Pedido::ApagarSalvamento(0));
    pedido!("apagar_salvamento", |n: i64| Pedido::ApagarSalvamento(
        espaco(n)
    ));
    pedido!("volume", |v: Dynamic| Pedido::Ajuste(Ajuste::Volume(
        real(&v) as f32
    )));
    let falhas = anfitriao.clone();
    motor.register_fn("volume", move |grupo: &str, v: Dynamic| {
        let Ok(mut h) = falhas.write() else {
            return;
        };
        match Grupo::da_chave(grupo) {
            Some(grupo) => {
                let ajuste = Ajuste::VolumeDoGrupo(grupo, real(&v) as f32);
                h.pedidos.push(Pedido::Ajuste(ajuste));
            }
            None => h.mensagens.push(grupo_desconhecido(grupo)),
        }
    });
    pedido!("tela_cheia", |v: bool| Pedido::Ajuste(Ajuste::TelaCheia(v)));
    pedido!("sincronizacao_vertical", |v: bool| Pedido::Ajuste(
        Ajuste::Sincronizacao(v)
    ));
    pedido!("resolucao", |l: i64, a: i64| Pedido::Ajuste(
        Ajuste::Resolucao(espaco(l), espaco(a))
    ));
    pedido!("idioma", |codigo: &str| Pedido::Ajuste(Ajuste::Idioma(
        codigo.to_string()
    )));
    pedido!("restaurar_opcoes", || Pedido::Ajuste(Ajuste::Restaurar));

    let trad = anfitriao.clone();
    motor.register_fn("traduzir", move |chave: &str| -> String {
        trad.read()
            .ok()
            .and_then(|h| h.traducoes.get(chave).cloned())
            .unwrap_or_else(|| chave.to_string())
    });
    let trad = anfitriao.clone();
    motor.register_fn("traduzir_com", move |chave: &str, args: Array| -> String {
        let base = trad
            .read()
            .ok()
            .and_then(|h| h.traducoes.get(chave).cloned())
            .unwrap_or_else(|| chave.to_string());
        let valores: Vec<String> = args.iter().map(|v| v.to_string()).collect();
        crate::idioma::interpolar(&base, &valores)
    });

    let com = progresso.clone();
    motor.register_fn("salvar_valor", move |chave: &str, valor: Dynamic| {
        if let Ok(mut p) = com.write() {
            p.salvar_valor(chave, &valor);
        }
    });
    let com = progresso.clone();
    motor.register_fn("ler_valor", move |chave: &str| {
        let valor = com.read().ok().and_then(|p| p.ler_valor(chave));
        valor.unwrap_or(Dynamic::UNIT)
    });
    let com = progresso.clone();
    motor.register_fn("ler_valor", move |chave: &str, padrao: Dynamic| {
        let valor = com.read().ok().and_then(|p| p.ler_valor(chave));
        valor.unwrap_or(padrao)
    });
    let com = progresso.clone();
    motor.register_fn("apagar_valor", move |chave: &str| {
        if let Ok(mut p) = com.write() {
            p.apagar_valor(chave);
        }
    });
    let com = progresso.clone();
    let falhas = anfitriao.clone();
    motor.register_fn("usar_espaco", move |n: i64| {
        let erro = com.write().ok().and_then(|mut p| p.usar(espaco(n)).err());
        if let (Some(erro), Ok(mut h)) = (erro, falhas.write()) {
            h.mensagens.push(format!("Erro no salvamento: {erro}"));
        }
    });
    let com = progresso.clone();
    motor.register_fn("existe_salvamento", move |n: i64| {
        com.read().is_ok_and(|p| {
            p.pasta
                .as_ref()
                .is_some_and(|pasta| crate::salvar::existe(pasta, p.do_espaco(espaco(n))))
        })
    });
}

/// `jogo.opcoes`, para os scripts lerem.
pub fn mapa_das_opcoes(o: &Opcoes) -> Map {
    let mut mapa = Map::new();
    mapa.insert("volume".into(), Dynamic::from_float(f64::from(o.volume)));
    for grupo in Grupo::TODOS {
        let volume = f64::from(o.grupos.de(grupo));
        mapa.insert(grupo.chave().into(), Dynamic::from_float(volume));
    }
    mapa.insert("tela_cheia".into(), o.tela_cheia.into());
    mapa.insert("sincronizacao".into(), o.sincronizacao.into());
    mapa.insert("largura".into(), i64::from(o.largura).into());
    mapa.insert("altura".into(), i64::from(o.altura).into());
    mapa.insert("idioma".into(), o.idioma.clone().into());
    mapa
}

/// As funções usadas dentro de `variaveis()` para pedir um campo especial.
fn registrar_declaracoes(motor: &mut Engine) {
    fn marcado(tipo: &str, campos: &[(&str, Dynamic)]) -> Map {
        let mut mapa = Map::new();
        mapa.insert("__tipo".into(), tipo.to_string().into());
        for (chave, valor) in campos {
            mapa.insert((*chave).into(), valor.clone());
        }
        mapa
    }
    motor.register_fn("faixa", |v: Dynamic, minimo: Dynamic, maximo: Dynamic| {
        marcado("faixa", &[("valor", v), ("min", minimo), ("max", maximo)])
    });
    motor.register_fn("opcoes", |v: &str, lista: Array| {
        marcado(
            "opcoes",
            &[("valor", v.to_string().into()), ("lista", lista.into())],
        )
    });
    motor.register_fn("cor", |r: i64, g: i64, b: i64| {
        marcado("cor", &[("r", r.into()), ("g", g.into()), ("b", b.into())])
    });
    motor.register_fn("objeto", |nome: &str| {
        marcado("objeto", &[("valor", nome.to_string().into())])
    });
    motor.register_fn("arquivo", |nome: &str| {
        marcado("arquivo", &[("valor", nome.to_string().into())])
    });
}

/// Como o Inspetor edita uma variável.
#[derive(Debug, Clone, PartialEq)]
pub enum Campo {
    Simples,
    Faixa(f64, f64),
    Opcoes(Vec<String>),
    Objeto,
    Arquivo,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Declaracao {
    pub nome: String,
    pub padrao: Valor,
    pub campo: Campo,
}

fn declaracao(nome: &str, valor: &Dynamic) -> Option<Declaracao> {
    let mut campo = Campo::Simples;
    let padrao = if let Some(mapa) = valor.read_lock::<Map>() {
        let texto = |chave: &str| mapa.get(chave).map(|v| v.to_string()).unwrap_or_default();
        let inteiro = |chave: &str| mapa.get(chave).map_or(0.0, real).clamp(0.0, 255.0) as u8;
        match texto("__tipo").as_str() {
            "faixa" => {
                let (min, max) = (mapa.get("min")?, mapa.get("max")?);
                campo = Campo::Faixa(real(min), real(max));
                simples(mapa.get("valor")?)?
            }
            "opcoes" => {
                let lista = mapa.get("lista")?.read_lock::<Array>()?;
                campo = Campo::Opcoes(lista.iter().map(|v| v.to_string()).collect());
                Valor::Texto(texto("valor"))
            }
            "cor" => Valor::Cor(inteiro("r"), inteiro("g"), inteiro("b")),
            "objeto" => {
                campo = Campo::Objeto;
                Valor::Texto(texto("valor"))
            }
            "arquivo" => {
                campo = Campo::Arquivo;
                Valor::Texto(texto("valor"))
            }
            _ => return None,
        }
    } else {
        simples(valor)?
    };
    Some(Declaracao {
        nome: nome.to_string(),
        padrao,
        campo,
    })
}

fn simples(valor: &Dynamic) -> Option<Valor> {
    if let Ok(b) = valor.as_bool() {
        Some(Valor::Logico(b))
    } else if let Ok(n) = valor.as_int() {
        Some(Valor::Inteiro(n))
    } else if let Ok(n) = valor.as_float() {
        Some(Valor::Numero(n))
    } else {
        valor.clone().into_string().ok().map(Valor::Texto)
    }
}

/// O valor como o script o recebe. A cor vira `[r, g, b]`.
pub fn para_dynamic(valor: &Valor) -> Dynamic {
    match valor {
        Valor::Numero(n) => Dynamic::from_float(*n),
        Valor::Inteiro(n) => (*n).into(),
        Valor::Logico(b) => (*b).into(),
        Valor::Texto(t) => t.clone().into(),
        Valor::Cor(r, g, b) => [r, g, b]
            .iter()
            .map(|&&c| Dynamic::from(i64::from(c)))
            .collect::<Array>()
            .into(),
    }
}

fn declaracoes_de(motor: &Engine, programa: &AST) -> Result<Vec<Declaracao>, String> {
    let existe = programa
        .iter_functions()
        .any(|f| f.name == "variaveis" && f.params.is_empty());
    if !existe {
        return Ok(Vec::new());
    }
    let mapa: Map = motor
        .call_fn(&mut Scope::new(), programa, "variaveis", ())
        .map_err(|e| e.to_string())?;
    Ok(mapa
        .iter()
        .filter_map(|(nome, valor)| declaracao(nome, valor))
        .collect())
}

/// As variáveis que um script declara, para o Inspetor.
pub fn declaracoes(codigo: &str) -> Vec<Declaracao> {
    let mut motor = Engine::new();
    motor.set_max_operations(10_000);
    registrar_declaracoes(&mut motor);
    motor
        .compile(codigo)
        .ok()
        .and_then(|p| declaracoes_de(&motor, &p).ok())
        .unwrap_or_default()
}

fn texto_curto(valor: &Dynamic) -> String {
    let texto = format!("{valor:?}");
    match texto.char_indices().nth(80) {
        Some((fim, _)) => format!("{}…", &texto[..fim]),
        None => texto,
    }
}

/// O depurador grava o que roda a partir do ponto de parada, sem travar o
/// editor: os passos são percorridos depois, com o jogo pausado.
fn registrar_depurador(motor: &mut Engine, depuracao: &Arc<RwLock<Depuracao>>) {
    let depuracao = depuracao.clone();
    // Sem otimizar, nenhuma linha some do que é executado.
    motor.set_optimization_level(rhai::OptimizationLevel::None);
    #[allow(deprecated)]
    motor.register_debugger(
        |_, depurador| depurador,
        move |contexto, _evento, no, arquivo, posicao| {
            let Ok(mut d) = depuracao.write() else {
                return Ok(DebuggerCommand::Continue);
            };
            if d.pontos.is_empty() || d.parada.is_some() {
                return Ok(DebuggerCommand::Continue);
            }
            let Some(linha) = posicao.line() else {
                return Ok(DebuggerCommand::StepInto);
            };
            let nivel = contexto.call_level();
            let conta = match no {
                // As chaves viram comandos vazios, que não são um passo. O tipo
                // do comando não é público no Rhai, só a descrição.
                ASTNode::Stmt(comando) => !format!("{comando:?}").starts_with("Noop"),
                // A última expressão de uma função (o `obj`) não é um comando:
                // vale a primeira de cada linha.
                _ => d
                    .gravando
                    .last()
                    .is_none_or(|p| (p.linha, p.nivel) != (linha, nivel)),
            };
            if !conta {
                return Ok(DebuggerCommand::StepInto);
            }
            let marcada = arquivo
                .and_then(|a| d.pontos.get(a))
                .is_some_and(|linhas| linhas.contains(&linha));
            if (marcada || !d.gravando.is_empty()) && d.gravando.len() < MAXIMO_DE_PASSOS {
                let mut variaveis = Vec::new();
                for (nome, _, valor) in contexto.scope().iter_raw() {
                    if let Some(globais) = valor.read_lock::<Globais>() {
                        variaveis.extend(
                            globais
                                .ler()
                                .iter()
                                .map(|(c, v)| (format!("{nome}.{c}"), texto_curto(v))),
                        );
                        continue;
                    }
                    match valor.read_lock::<Map>() {
                        // O `obj` aparece aberto; o `jogo` é grande demais.
                        Some(_) if nome == "jogo" => {}
                        Some(mapa) => variaveis.extend(
                            mapa.iter()
                                .map(|(c, v)| (format!("{nome}.{c}"), texto_curto(v))),
                        ),
                        None => variaveis.push((nome.to_string(), texto_curto(valor))),
                    }
                }
                d.gravando.push(Instrucao {
                    linha,
                    nivel,
                    variaveis,
                });
            }
            Ok(DebuggerCommand::StepInto)
        },
    );
}

/// Quem está rodando: o que `emitir`, `depois` e o depurador precisam saber.
pub struct Dono<'a> {
    pub objeto: Entity,
    pub nome: &'a str,
}

/// Uma função a chamar. Os `extras` vêm depois do `obj`, e o `jogo` por último,
/// se a função o declarar.
pub struct Chamada<'a> {
    pub funcao: &'a str,
    pub extras: Vec<Dynamic>,
}

impl Scripts {
    /// Relê os arquivos na próxima execução.
    pub fn limpar(&mut self) {
        self.prontos.clear();
        self.prontos_depuracao.clear();
    }

    /// Relê um arquivo mudado por fora. Com erro, fica a versão que já rodava.
    pub fn reler(&mut self, raiz: &Path, arquivo: &str) -> Result<(), String> {
        let caminho = raiz.join(arquivo);
        if !crate::arquivos::existe_arquivo(&caminho) {
            self.prontos.remove(arquivo);
            self.prontos_depuracao.remove(arquivo);
            return Ok(());
        }
        let texto = crate::arquivos::ler_texto(&caminho).map_err(|e| e.to_string())?;
        let mut programa = self.motor.compile(&texto).map_err(|e| e.to_string())?;
        programa.set_source(arquivo);
        let pronto_novo = Programa::novo(programa);
        if let Some(pronto) = self.prontos.get_mut(arquivo) {
            *pronto = Some(pronto_novo);
        }
        if let Some(pronto) = self.prontos_depuracao.get_mut(arquivo) {
            let mut dep = self
                .motor_depurador
                .compile(&texto)
                .map_err(|e| e.to_string())?;
            dep.set_source(arquivo);
            *pronto = Some(Programa::novo(dep));
        }
        Ok(())
    }

    /// Esquece o que era do Play anterior.
    pub fn reiniciar(&mut self) {
        self.limpar();
        self.ligacoes.clear();
        self.proximo_numero = PRIMEIRO_CRIADO;
        self.globais = Globais::default();
        self.globais_iniciados.clear();
        self.pedido_de_trava();
        if let Ok(mut h) = self.anfitriao.write() {
            // O mapa é do cenário, não do que os scripts fizeram. As traduções
            // são do projeto, e só são reenviadas quando mudam.
            let mapa = h.mapa.take();
            let progresso = h.progresso.clone();
            let traducoes = std::mem::take(&mut h.traducoes);
            *h = Anfitriao {
                mapa,
                progresso,
                traducoes,
                ..Anfitriao::default()
            };
        }
        if let Ok(mut d) = self.depuracao.write() {
            d.gravando.clear();
            d.parada = None;
        }
    }

    /// Esquece o que era dos objetos da cena que saiu. Os globais ficam.
    pub fn trocar_de_cena(&mut self) {
        self.ligacoes.clear();
        self.definir_alvos(Vec::new());
        if let Ok(mut h) = self.anfitriao.write() {
            h.pedidos.clear();
            h.adiadas.clear();
            h.animacoes.clear();
            h.esperas.retain(|e| e.objeto == GLOBAL);
        }
    }

    /// Chama a função de um script global, cujo `obj` são os valores globais.
    pub fn chamar_global(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        funcao: &str,
        extras: &[Dynamic],
    ) -> Result<bool, String> {
        let depurando = self.tem_pontos.load(Ordering::Relaxed);
        let Some(programa) = self.programa(raiz, arquivo, depurando)? else {
            return Ok(false);
        };
        let com_jogo = programa.tem(funcao, extras.len() + 2);
        if !com_jogo && !programa.tem(funcao, extras.len() + 1) {
            return Ok(false);
        }
        let nome = Path::new(arquivo)
            .file_stem()
            .map_or_else(String::new, |n| format!("[{}]", n.to_string_lossy()));
        self.entrar(&nome, GLOBAL, arquivo);
        let mut argumentos = Vec::with_capacity(extras.len() + 2);
        argumentos.push(Dynamic::from(self.globais.clone()));
        argumentos.extend_from_slice(extras);
        if com_jogo {
            argumentos.push(jogo_com_globais(&self.entrada, &self.globais, 0));
        }
        let motor = if depurando {
            &self.motor_depurador
        } else {
            &self.motor
        };
        let resultado = motor
            .call_fn::<Dynamic>(&mut Scope::new(), &programa.ast, funcao, argumentos)
            .map(|_| true)
            .map_err(|e| e.to_string());
        self.sair(arquivo, &nome, depurando, resultado)
    }

    /// O valor global como texto.
    #[cfg(test)]
    pub fn global(&self, nome: &str) -> String {
        self.globais
            .ler()
            .get(nome)
            .map_or_else(String::new, |v| v.to_string())
    }

    /// Cria os valores que o `variaveis()` de um script global declara.
    pub fn declarar_global(&mut self, raiz: &Path, arquivo: &str) -> Result<(), String> {
        let mut estado = DoObjeto::default();
        estado.variaveis = self.globais.ler();
        self.declarar(raiz, arquivo, &BTreeMap::new(), &mut estado)?;
        for (chave, valor) in estado.variaveis {
            self.globais.definir(&chave, valor);
        }
        Ok(())
    }

    /// Diz às funções registradas quem vai rodar.
    fn entrar(&self, nome: &str, objeto: Entity, arquivo: &str) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.nome = nome.to_string();
            h.objeto = Some(objeto);
            h.arquivo = arquivo.to_string();
        }
    }

    /// Fecha o que o depurador gravou e marca o script que deu erro.
    fn sair(
        &mut self,
        arquivo: &str,
        objeto: &str,
        depurando: bool,
        resultado: Result<bool, String>,
    ) -> Result<bool, String> {
        if depurando
            && let Ok(mut d) = self.depuracao.write()
            && !d.gravando.is_empty()
        {
            let passos = std::mem::take(&mut d.gravando);
            d.parada = Some(Parada {
                arquivo: arquivo.to_string(),
                objeto: objeto.to_string(),
                passos,
            });
        }
        resultado.map_err(|erro| {
            self.prontos.insert(arquivo.to_string(), None);
            self.prontos_depuracao.insert(arquivo.to_string(), None);
            format!("{arquivo}: {erro}")
        })
    }

    /// O último `escala_do_tempo()` chamado pelos scripts, se houve algum.
    pub fn pedido_de_escala(&self) -> Option<f32> {
        self.escala_pedida.write().ok()?.take()
    }

    /// O último `travar_mouse()` chamado pelos scripts, se houve algum.
    pub fn pedido_de_trava(&self) -> Option<bool> {
        self.trava_pedida.write().ok()?.take()
    }

    pub fn definir_mapa(&mut self, mapa: Arc<Mapa>) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.mapa = Some(mapa);
            h.caminhos.clear();
        }
    }

    /// Os pontos do último `caminho()` do objeto.
    pub fn caminho_de(&self, objeto: Entity) -> Option<Vec<Vec3>> {
        self.anfitriao.read().ok()?.caminhos.get(&objeto).cloned()
    }

    /// Onde o trecho de `de` a `ate` bate num colisor: (ponto, normal).
    pub fn primeiro_toque(&self, de: Vec3, ate: Vec3) -> Option<(Vec3, Vec3)> {
        let alvos = self.alvos.read().ok()?;
        let distancia = de.distance(ate);
        let direcao = Dir3::new(ate - de).ok()?;
        alvos
            .iter()
            .filter_map(|alvo| {
                alvo.forma
                    .cast_ray(alvo.posicao, alvo.rotacao, de, *direcao, distancia, true)
                    .filter(|(d, _)| *d > 1e-4)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(d, normal)| (de + *direcao * d, normal))
    }

    pub fn definir_alvos(&self, novos: Vec<Alvo>) {
        if let Ok(mut alvos) = self.alvos.write() {
            *alvos = novos;
        }
    }

    pub fn definir_mapas(&self, novos: HashMap<String, (Transform, crate::mapa::MapaDeBlocos)>) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.mapas_2d = novos;
        }
    }

    pub fn definir_traducoes(&self, mapa: std::collections::BTreeMap<String, String>) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.traducoes = mapa;
        }
    }

    /// Os nomes e grupos dos objetos que existem agora.
    /// Os objetos presos a um jogador (1 a 4).
    pub fn definir_jogadores(&self, jogadores: HashMap<Entity, u8>) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.jogadores = jogadores;
        }
    }

    /// `criar()` pedido pela engine (uma ação de evento).
    pub fn criar(&self, arquivo: &str, posicao: Vec3) {
        if let Ok(mut h) = self.anfitriao.write() {
            criar_prefab(&mut h, arquivo, posicao);
        }
    }

    pub fn animar(&self, objeto: Entity, comando: Comando) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.animacoes.push((objeto, comando));
        }
    }

    /// Guarda uma ligação para depois do atraso dela.
    pub fn adiar(&self, disparo: Disparo) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.adiadas.push((disparo.ligacao.atraso, disparo));
        }
    }

    /// Passa o tempo dos atrasos; os que acabam viram pedidos.
    pub fn vencer_adiadas(&self, dt: impl Fn(&str) -> f32) {
        let Ok(mut h) = self.anfitriao.write() else {
            return;
        };
        let mut prontas = Vec::new();
        h.adiadas.retain_mut(|(falta, disparo)| {
            *falta -= dt(&disparo.origem);
            let espera = *falta > 1e-4;
            if !espera {
                prontas.push(Pedido::Disparar(Box::new(disparo.clone())));
            }
            espera
        });
        h.pedidos.extend(prontas);
    }

    pub fn jogador_de(&self, objeto: Entity) -> u8 {
        self.anfitriao
            .read()
            .map_or(0, |h| h.jogadores.get(&objeto).copied().unwrap_or(0))
    }

    pub fn definir_objetos(&self, nomes: BTreeSet<String>, grupos: HashMap<String, Vec<String>>) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.nomes = nomes;
            h.grupos = grupos;
        }
    }

    pub fn do_grupo(&self, grupo: &str) -> Vec<String> {
        self.anfitriao
            .read()
            .ok()
            .and_then(|h| h.grupos.get(grupo).cloned())
            .unwrap_or_default()
    }

    pub fn tirar_pedidos(&self) -> Vec<Pedido> {
        self.anfitriao
            .write()
            .map_or_else(|_| Vec::new(), |mut h| std::mem::take(&mut h.pedidos))
    }

    pub fn tirar_animacoes(&self) -> Vec<(Entity, Comando)> {
        self.anfitriao
            .write()
            .map_or_else(|_| Vec::new(), |mut h| std::mem::take(&mut h.animacoes))
    }

    pub fn pedir(&self, pedido: Pedido) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.pedidos.push(pedido);
        }
    }

    pub fn tirar_mensagens(&self) -> Vec<String> {
        self.anfitriao
            .write()
            .map_or_else(|_| Vec::new(), |mut h| std::mem::take(&mut h.mensagens))
    }

    /// Passa o tempo e devolve o que venceu: (objeto, arquivo, função).
    pub fn vencidas(&self, dt: impl Fn(Entity) -> f32) -> Vec<(Entity, String, String)> {
        let Ok(mut h) = self.anfitriao.write() else {
            return Vec::new();
        };
        let mut vencidas = Vec::new();
        h.esperas.retain_mut(|e| {
            e.falta -= dt(e.objeto);
            if e.falta > 1e-4 {
                return true;
            }
            vencidas.push((e.objeto, e.arquivo.clone(), e.funcao.clone()));
            match e.intervalo {
                Some(intervalo) => {
                    e.falta += intervalo;
                    true
                }
                None => false,
            }
        });
        vencidas
    }

    pub fn esquecer(&self, objeto: Entity) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.esperas.retain(|e| e.objeto != objeto);
        }
    }

    pub fn definir_pontos(&self, pontos: HashMap<String, BTreeSet<usize>>) {
        if let Ok(mut d) = self.depuracao.write() {
            d.pontos = pontos;
            d.pontos.retain(|_, linhas| !linhas.is_empty());
            self.tem_pontos
                .store(!d.pontos.is_empty(), Ordering::Relaxed);
        }
    }

    pub fn parada(&self) -> Option<Parada> {
        self.depuracao.read().ok()?.parada.clone()
    }

    pub fn parou(&self) -> bool {
        self.depuracao.read().is_ok_and(|d| d.parada.is_some())
    }

    pub fn continuar(&self) {
        if let Ok(mut d) = self.depuracao.write() {
            d.parada = None;
        }
    }

    #[cfg(test)]
    /// Chama `atualizar(obj, dt)` ou `atualizar(obj, dt, jogo)`. Devolve o erro na primeira vez que ele acontece.
    pub fn executar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        transform: &mut Transform,
        fisica: &mut DoObjeto,
        dt: f32,
        entrada: &Entrada,
    ) -> Result<(), String> {
        let chamada = Chamada {
            funcao: "atualizar",
            extras: vec![Dynamic::from_float(dt as f64)],
        };
        let dono = Dono {
            objeto: Entity::PLACEHOLDER,
            nome: "",
        };
        self.chamar(raiz, arquivo, &dono, chamada, transform, fisica, entrada)
            .map(|_| ())
    }

    fn programa(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        depurando: bool,
    ) -> Result<Option<Programa>, String> {
        let (motor, cache) = if depurando {
            (&self.motor_depurador, &mut self.prontos_depuracao)
        } else {
            (&self.motor, &mut self.prontos)
        };
        if let Some(pronto) = cache.get(arquivo) {
            return Ok(pronto.clone());
        }
        let mut falha = None;
        let pronto = cache.entry(arquivo.to_string()).or_insert_with(|| {
            crate::arquivos::ler_texto(&raiz.join(arquivo))
                .map_err(|e| e.to_string())
                .and_then(|texto| motor.compile(texto).map_err(|e| e.to_string()))
                .map(|mut programa| {
                    programa.set_source(arquivo);
                    Programa::novo(programa)
                })
                .map_err(|e| falha = Some(e))
                .ok()
        });
        match falha {
            Some(erro) => Err(format!("{arquivo}: {erro}")),
            None => Ok(pronto.clone()),
        }
    }

    /// Dá às variáveis declaradas o valor do Inspetor, ou o padrão.
    pub fn declarar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        do_inspetor: &BTreeMap<String, Valor>,
        estado: &mut DoObjeto,
    ) -> Result<(), String> {
        let Some(programa) = self.programa(raiz, arquivo, false)? else {
            return Ok(());
        };
        let declaradas =
            declaracoes_de(&self.motor, &programa.ast).map_err(|e| format!("{arquivo}: {e}"))?;
        for declarada in declaradas {
            let valor = do_inspetor
                .get(&declarada.nome)
                .unwrap_or(&declarada.padrao);
            estado
                .variaveis
                .entry(declarada.nome.as_str().into())
                .or_insert_with(|| para_dynamic(valor));
        }
        Ok(())
    }

    /// Chama a função, se o script a tiver. Devolve se tinha.
    #[allow(clippy::too_many_arguments)]
    pub fn chamar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        dono: &Dono,
        chamada: Chamada,
        transform: &mut Transform,
        fisica: &mut DoObjeto,
        entrada: &Entrada,
    ) -> Result<bool, String> {
        let depurando = self.tem_pontos.load(Ordering::Relaxed);
        let Some(programa) = self.programa(raiz, arquivo, depurando)? else {
            return Ok(false);
        };
        let com_jogo = programa.tem(chamada.funcao, chamada.extras.len() + 2);
        if !com_jogo && !programa.tem(chamada.funcao, chamada.extras.len() + 1) {
            return Ok(false);
        }
        self.entrar(dono.nome, dono.objeto, arquivo);
        let jogo = com_jogo.then(|| {
            let jogador = self.jogador_de(dono.objeto);
            jogo_com_globais(entrada, &self.globais, jogador)
        });
        let motor = if depurando {
            &self.motor_depurador
        } else {
            &self.motor
        };
        let resultado = rodar(motor, &programa.ast, dono, chamada, transform, fisica, jogo);
        self.sair(arquivo, dono.nome, depurando, resultado)
    }
}

fn jogo_com_globais(entrada: &Entrada, globais: &Globais, jogador: u8) -> Dynamic {
    let mut mapa = (*entrada.mapa).clone();
    let dele = usize::from(jogador)
        .checked_sub(1)
        .and_then(|i| entrada.jogadores.get(i));
    for (chave, valor) in dele.iter().flat_map(|d| &d.0) {
        mapa.insert(chave.clone(), valor.clone());
    }
    mapa.insert("global".into(), Dynamic::from(globais.clone()));
    mapa.into()
}

fn rodar(
    motor: &Engine,
    programa: &AST,
    dono: &Dono,
    chamada: Chamada,
    transform: &mut Transform,
    fisica: &mut DoObjeto,
    jogo: Option<Dynamic>,
) -> Result<bool, String> {
    let funcao = chamada.funcao;

    let (giro_y, giro_x, giro_z) = transform.rotation.to_euler(EulerRot::YXZ);
    let v = fisica.velocidade;
    let antes = [
        ("x", transform.translation.x),
        ("y", transform.translation.y),
        ("z", transform.translation.z),
        ("rot_x", giro_x.to_degrees()),
        ("rot_y", giro_y.to_degrees()),
        ("rot_z", giro_z.to_degrees()),
        ("vx", v.x),
        ("vy", v.y),
        ("vz", v.z),
        ("forca_x", 0.0),
        ("forca_y", 0.0),
        ("forca_z", 0.0),
        ("impulso_x", 0.0),
        ("impulso_y", 0.0),
        ("impulso_z", 0.0),
        ("torque_x", 0.0),
        ("torque_y", 0.0),
        ("torque_z", 0.0),
    ];
    let mut obj = fisica.variaveis.clone();
    for (chave, valor) in antes {
        obj.insert(chave.into(), Dynamic::from_float(valor as f64));
    }
    obj.insert("nome".into(), dono.nome.to_string().into());
    obj.insert("no_chao".into(), fisica.no_chao.into());
    obj.insert("animacao".into(), fisica.animacao.clone().into());
    obj.insert(
        "quadro_da_animacao".into(),
        fisica.quadro_da_animacao.into(),
    );
    for pedido in ["teleportar", "tocar_som", "parar_som", "destruir"] {
        obj.insert(pedido.into(), false.into());
    }

    let mut argumentos: Vec<Dynamic> = Vec::with_capacity(chamada.extras.len() + 2);
    argumentos.push(obj.into());
    argumentos.extend(chamada.extras);
    if let Some(jogo) = jogo {
        argumentos.push(jogo);
    }
    let depois: Dynamic = motor
        .call_fn(&mut Scope::new(), programa, funcao, argumentos)
        .map_err(|e| e.to_string())?;
    let mut depois = depois
        .try_cast::<Map>()
        .ok_or_else(|| format!("`{funcao}` precisa devolver o obj"))?;

    let mut valores = [0.0f32; 18];
    for (i, (chave, _)) in antes.iter().enumerate() {
        let valor = depois.get(*chave).ok_or(format!("faltou `{chave}`"))?;
        valores[i] = valor
            .as_float()
            .or_else(|_| valor.as_int().map(|n| n as f64))
            .map_err(|_| format!("`{chave}` não é número"))? as f32;
        if !valores[i].is_finite() {
            return Err(format!("`{chave}` virou um valor inválido"));
        }
    }
    let trio = |i: usize| Vec3::new(valores[i], valores[i + 1], valores[i + 2]);
    // Comparado em f32, para quem não mexeu não sujar o `Transform`.
    transform.translation = trio(0);
    // Só recalcula o giro se o script mexeu nele, para não acumular arredondamento.
    if trio(3) != Vec3::new(antes[3].1, antes[4].1, antes[5].1) {
        let [rx, ry, rz] = trio(3).to_array().map(f32::to_radians);
        transform.rotation = Quat::from_euler(EulerRot::YXZ, ry, rx, rz);
    }
    if trio(6) != v {
        fisica.velocidade = trio(6);
        fisica.pedido.velocidade_mudou = true;
    }
    fisica.pedido.forca += trio(9);
    fisica.pedido.impulso += trio(12);
    fisica.pedido.torque += trio(15);
    let marcado = |chave: &str| depois.get(chave).and_then(|v| v.as_bool().ok()) == Some(true);
    fisica.pedido.teleportar |= marcado("teleportar");
    fisica.destruir |= marcado("destruir");
    if marcado("parar_som") {
        fisica.som = Some(false);
    }
    if marcado("tocar_som") {
        fisica.som = Some(true);
    }
    for chave in DA_ENGINE {
        depois.remove(chave);
    }
    fisica.variaveis = depois;
    Ok(true)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn executar(codigo: &str, quadros: u32) -> (Transform, Vec<String>) {
        let pasta = std::env::temp_dir();
        let nome = format!(
            "chronos-script-{}-{}.rhai",
            std::process::id(),
            codigo.len()
        );
        std::fs::write(pasta.join(&nome), codigo).unwrap();
        let mut scripts = Scripts::default();
        let mut transform = Transform::default();
        let entrada = Entrada::nova(1.0 / 60.0, 1.0, None, &[]);
        let erros = (0..quadros)
            .filter_map(|_| {
                scripts
                    .executar(
                        &pasta,
                        &nome,
                        &mut transform,
                        &mut DoObjeto::default(),
                        1.0 / 60.0,
                        &entrada,
                    )
                    .err()
            })
            .collect();
        std::fs::remove_file(pasta.join(nome)).unwrap();
        (transform, erros)
    }

    #[test]
    fn o_script_de_exemplo_gira_90_graus_por_segundo() {
        let (transform, erros) = executar(include_str!("../assets/scripts/girar.rhai"), 60);
        assert!(erros.is_empty(), "{erros:?}");
        let esperado = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        assert!(transform.rotation.angle_between(esperado) < 0.01);
    }

    /// Roda um script de exemplo por `quadros`, com o mundo na `escala` de tempo.
    fn exemplo(
        arquivo: &str,
        inicio: Vec3,
        quadros: u32,
        escala: f32,
        teclas: &[KeyCode],
        objetos: &[(String, Vec3)],
    ) -> Vec3 {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut teclado = ButtonInput::default();
        teclas.iter().for_each(|t| teclado.press(*t));
        let dt_real = 1.0 / 60.0;
        let entrada = Entrada::nova(dt_real, escala, Some(&teclado), objetos);
        let mut scripts = Scripts::default();
        let mut transform = Transform::from_translation(inicio);
        for _ in 0..quadros {
            scripts
                .executar(
                    &raiz,
                    arquivo,
                    &mut transform,
                    &mut DoObjeto::default(),
                    dt_real * escala,
                    &entrada,
                )
                .unwrap();
        }
        transform.translation
    }

    #[test]
    fn jogador_anda_a_5_por_segundo_mesmo_em_camera_lenta() {
        let w = [KeyCode::KeyW];
        let fim = exemplo("scripts/jogador.rhai", Vec3::ZERO, 60, 0.3, &w, &[]);
        assert!(fim.distance(Vec3::new(0.0, 0.0, -5.0)) < 0.01, "{fim}");
    }

    #[test]
    fn inimigo_persegue_desacelera_e_para_perto() {
        let alvo = [("Jogador".to_string(), Vec3::ZERO)];
        let inicio = Vec3::new(10.0, 0.0, 0.0);
        let script = "scripts/inimigo.rhai";
        let normal = exemplo(script, inicio, 60, 1.0, &[], &alvo);
        let lento = exemplo(script, inicio, 60, 0.3, &[], &alvo);
        assert!((normal.x - 7.5).abs() < 0.01, "{normal}");
        assert!((lento.x - 9.25).abs() < 0.01, "{lento}");
        let perto = Vec3::new(1.5, 0.0, 0.0);
        let parado = exemplo(script, perto, 60, 1.0, &[], &alvo);
        assert!((parado.x - 1.5).abs() < 0.2, "{parado}");
    }

    #[test]
    fn laco_infinito_vira_um_erro_so() {
        let (_, erros) = executar("fn atualizar(obj, dt) { loop {} }", 5);
        assert_eq!(erros.len(), 1);
    }

    #[test]
    fn o_script_pede_para_tocar_e_parar_o_som() {
        let pasta = std::env::temp_dir();
        let pedido = |codigo: &str, nome: &str| {
            let nome = format!("chronos-som-{}-{nome}.rhai", std::process::id());
            std::fs::write(pasta.join(&nome), codigo).unwrap();
            let mut objeto = DoObjeto::default();
            Scripts::default()
                .executar(
                    &pasta,
                    &nome,
                    &mut Transform::default(),
                    &mut objeto,
                    0.1,
                    &Entrada::nova(0.1, 1.0, None, &[]),
                )
                .unwrap();
            std::fs::remove_file(pasta.join(nome)).unwrap();
            objeto.som
        };
        let tocar = "fn atualizar(obj, dt) { obj.tocar_som = true; obj }";
        assert_eq!(pedido(tocar, "tocar"), Some(true));
        let parar = "fn atualizar(obj, dt) { obj.parar_som = true; obj }";
        assert_eq!(pedido(parar, "parar"), Some(false));
        assert_eq!(pedido("fn atualizar(obj, dt) { obj }", "nada"), None);
    }

    #[test]
    fn um_script_pela_metade_nao_troca_o_que_ja_rodava() {
        let pasta = std::env::temp_dir();
        let nome = format!("chronos-reler-{}.rhai", std::process::id());
        let caminho = pasta.join(&nome);
        std::fs::write(&caminho, "fn atualizar(obj, dt) { obj.x = 1.0; obj }").unwrap();
        let mut scripts = Scripts::default();
        let x = |scripts: &mut Scripts| {
            let mut transform = Transform::default();
            scripts
                .executar(
                    &pasta,
                    &nome,
                    &mut transform,
                    &mut DoObjeto::default(),
                    0.1,
                    &Entrada::nova(0.1, 1.0, None, &[]),
                )
                .unwrap();
            transform.translation.x
        };
        assert_eq!(x(&mut scripts), 1.0);
        std::fs::write(&caminho, "fn atualizar(obj, dt) { obj.x =").unwrap();
        assert!(scripts.reler(&pasta, &nome).is_err());
        assert_eq!(x(&mut scripts), 1.0);
        std::fs::write(&caminho, "fn atualizar(obj, dt) { obj.x = 2.0; obj }").unwrap();
        scripts.reler(&pasta, &nome).unwrap();
        assert_eq!(x(&mut scripts), 2.0);
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn travar_mouse_vira_um_pedido() {
        let pasta = std::env::temp_dir();
        let nome = format!("chronos-trava-{}.rhai", std::process::id());
        std::fs::write(
            pasta.join(&nome),
            "fn atualizar(obj, dt) { travar_mouse(true); obj }",
        )
        .unwrap();
        let mut scripts = Scripts::default();
        scripts
            .executar(
                &pasta,
                &nome,
                &mut Transform::default(),
                &mut DoObjeto::default(),
                0.1,
                &Entrada::nova(0.1, 1.0, None, &[]),
            )
            .unwrap();
        assert_eq!(scripts.pedido_de_trava(), Some(true));
        assert_eq!(scripts.pedido_de_trava(), None);
        std::fs::remove_file(pasta.join(nome)).unwrap();
    }

    #[test]
    fn mapa_de_leitura_expoe_consulta_e_alterna_para_depurador() {
        let pasta = std::env::temp_dir();
        let nome = format!("chronos-leitura-{}.rhai", std::process::id());
        std::fs::write(
            pasta.join(&nome),
            "fn atualizar(obj, dt, jogo) {\n\
                let tem = jogo.objetos.contains(\"Alvo\");\n\
                let qtd = jogo.objetos.len();\n\
                if tem && qtd == 1 && !jogo.controle.conectado {\n\
                    obj.x = jogo.objetos[\"Alvo\"].x + 1.0;\n\
                }\n\
                jogo.global.visto = true;\n\
                obj\n\
            }",
        )
        .unwrap();
        let mut scripts = Scripts::default();
        let mut transform = Transform::default();
        let entrada = Entrada::nova(
            1.0 / 60.0,
            1.0,
            None,
            &[("Alvo".to_string(), Vec3::new(3.0, 0.0, 0.0))],
        );
        // Sem pontos de parada: usa o motor otimizado.
        scripts
            .executar(
                &pasta,
                &nome,
                &mut transform,
                &mut DoObjeto::default(),
                1.0 / 60.0,
                &entrada,
            )
            .unwrap();
        assert_eq!(transform.translation.x, 4.0);
        assert_eq!(scripts.global("visto"), "true");
        assert!(!scripts.parou());

        // Com ponto de parada: alterna para o motor depurador e grava a parada.
        let mut pontos = HashMap::new();
        pontos.insert(nome.clone(), BTreeSet::from([2]));
        scripts.definir_pontos(pontos);
        scripts
            .executar(
                &pasta,
                &nome,
                &mut transform,
                &mut DoObjeto::default(),
                1.0 / 60.0,
                &entrada,
            )
            .unwrap();
        assert!(scripts.parou());
        assert_eq!(scripts.parada().unwrap().passos[0].linha, 2);

        // Limpar pontos volta ao motor rápido.
        scripts.continuar();
        scripts.definir_pontos(HashMap::new());
        scripts
            .executar(
                &pasta,
                &nome,
                &mut transform,
                &mut DoObjeto::default(),
                1.0 / 60.0,
                &entrada,
            )
            .unwrap();
        assert!(!scripts.parou());
        std::fs::remove_file(pasta.join(nome)).unwrap();
    }

    #[test]
    fn as_traducoes_continuam_num_play_novo() {
        let mut scripts = Scripts::default();
        scripts.definir_traducoes(BTreeMap::from([("oi".into(), "Olá".into())]));
        scripts.reiniciar();
        let texto = scripts
            .anfitriao
            .read()
            .unwrap()
            .traducoes
            .get("oi")
            .cloned();
        assert_eq!(texto.as_deref(), Some("Olá"));
    }
}
