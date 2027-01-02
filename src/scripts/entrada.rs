//! Dados de entrada, estado do objeto, pedidos para a engine e globais dos scripts.

use std::sync::{Arc, LazyLock, RwLock};

use avian3d::prelude::Collider;
use bevy::prelude::*;
use rhai::{Array, Dynamic, Engine, Map};

use crate::{
    acoes::Disparo,
    animacao::Aviso,
    audio::{AjusteDoSom, Grupo, Rampa, SomAvulso},
    entrada::{Acao, BOTOES, CONTROLE, Entradas, JOGADORES, TECLAS},
    logica::Ligacao,
    navegacao::Destino,
    opcoes::{Ajuste, Opcoes},
    particulas::Rajada,
    vibracao::Vibracao,
};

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

pub(super) fn registrar_mapa_leitura(motor: &mut Engine) {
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
    pub(super) mapa: Arc<Map>,
    /// Ações que acabaram de ser acionadas, para os eventos `ao_apertar`.
    pub apertadas: Arc<Vec<String>>,
    /// O que troca no `jogo` de um objeto preso a um jogador, e o que ele apertou.
    pub(super) jogadores: Arc<Vec<(Map, Vec<String>)>>,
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
        let (mut apertou_botao, mut soltou_botao) = (Map::new(), Map::new());
        for &(nome, _) in BOTOES {
            let chave = nome.trim_start_matches("mouse_");
            let (segurado, apertou, soltou, _) = comandos.estado(nome);
            mouse.insert(chave.into(), segurado.into());
            apertou_botao.insert(chave.into(), apertou.into());
            soltou_botao.insert(chave.into(), soltou.into());
        }
        mouse.insert(
            "apertou".into(),
            Dynamic::from(MapaLeitura::de(apertou_botao)),
        );
        mouse.insert(
            "soltou".into(),
            Dynamic::from(MapaLeitura::de(soltou_botao)),
        );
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
        let digitado = if comandos.teclado {
            comandos.entradas.digitado.clone()
        } else {
            String::new()
        };
        jogo.insert("digitado".into(), digitado.into());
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

    /// O que as ações valem agora, na ordem do mapa de entrada, para a rede.
    pub fn resumo_das_acoes(&self, nomes: &[String]) -> chronos_rede::protocolo::EntradaDoPasso {
        let ler = |mapa: &str, nome: &str| {
            self.mapa.get(mapa).and_then(|m| {
                m.read_lock::<MapaLeitura>()
                    .and_then(|m| m.0.get(nome).cloned())
            })
        };
        let logico =
            |mapa: &str, nome: &str| ler(mapa, nome).and_then(|v| v.as_bool().ok()) == Some(true);
        let mut passo = chronos_rede::protocolo::EntradaDoPasso::default();
        for (i, nome) in nomes.iter().enumerate().take(64) {
            let bit = 1u64 << i;
            if logico("acao", nome) {
                passo.seguradas |= bit;
                let v = ler("valor", nome)
                    .and_then(|v| v.as_float().ok())
                    .unwrap_or(1.0);
                passo.valores.push((v.clamp(0.0, 1.0) * 255.0) as u8);
            }
            if logico("apertou_acao", nome) {
                passo.apertadas |= bit;
            }
            if logico("soltou_acao", nome) {
                passo.soltas |= bit;
            }
        }
        let mouse = |eixo: &str| ler("mouse", eixo).and_then(|v| v.as_float().ok());
        passo.mouse = (
            mouse("dx").unwrap_or(0.0) as f32,
            mouse("dy").unwrap_or(0.0) as f32,
        );
        passo
    }

    /// As partes do `jogo` de quem é controlado por outra máquina.
    pub fn mapa_remoto(nomes: &[String], passo: &chronos_rede::protocolo::EntradaDoPasso) -> Map {
        let (mut acao, mut apertou, mut soltou, mut valor) =
            (Map::new(), Map::new(), Map::new(), Map::new());
        let mut seguradas = passo.valores.iter();
        for (i, nome) in nomes.iter().enumerate().take(64) {
            let bit = 1u64 << i;
            let segurada = passo.seguradas & bit != 0;
            let v = if segurada {
                f64::from(seguradas.next().copied().unwrap_or(255)) / 255.0
            } else {
                0.0
            };
            let chave: rhai::Identifier = nome.as_str().into();
            acao.insert(chave.clone(), segurada.into());
            apertou.insert(chave.clone(), (passo.apertadas & bit != 0).into());
            soltou.insert(chave.clone(), (passo.soltas & bit != 0).into());
            valor.insert(chave, Dynamic::from_float(v));
        }
        let mut mouse = Map::new();
        for (chave, v) in [
            ("x", 0.0),
            ("y", 0.0),
            ("dx", passo.mouse.0),
            ("dy", passo.mouse.1),
            ("rolagem", 0.0),
        ] {
            mouse.insert(chave.into(), Dynamic::from_float(f64::from(v)));
        }
        let mut soltos = Map::new();
        for &(nome, _) in BOTOES {
            mouse.insert(nome.trim_start_matches("mouse_").into(), false.into());
            soltos.insert(nome.trim_start_matches("mouse_").into(), false.into());
        }
        for chave in ["apertou", "soltou"] {
            mouse.insert(chave.into(), Dynamic::from(MapaLeitura::de(soltos.clone())));
        }
        // A vista de quem joga não é conhecida aqui.
        let mut vista = Map::new();
        for chave in ["largura", "altura"] {
            vista.insert(chave.into(), Dynamic::from_float(0.0));
        }
        let mut mapa = Map::new();
        for (chave, m) in [
            ("vista", vista),
            ("acao", acao),
            ("apertou_acao", apertou),
            ("soltou_acao", soltou),
            ("valor", valor),
            ("mouse", mouse),
        ] {
            mapa.insert(chave.into(), Dynamic::from(MapaLeitura::de(m)));
        }
        mapa.insert("tecla".into(), Dynamic::from(TECLAS_SOLTAS.clone()));
        mapa.insert("apertou".into(), Dynamic::from(TECLAS_SOLTAS.clone()));
        mapa.insert(
            "controle".into(),
            Dynamic::from(CONTROLE_DESCONECTADO.clone()),
        );
        mapa.insert("toques".into(), Array::new().into());
        mapa.insert(
            "ponteiro".into(),
            Dynamic::from(MapaLeitura::de(
                crate::ui::ponteiro::Ponteiro::default().mapa(),
            )),
        );
        mapa.insert("digitado".into(), "".into());
        mapa
    }

    /// `jogo.ponteiro`.
    pub fn com_ponteiro(&mut self, ponteiro: Map) {
        let mapa = Arc::make_mut(&mut self.mapa);
        mapa.insert("ponteiro".into(), Dynamic::from(MapaLeitura::de(ponteiro)));
    }

    /// `jogo.rede`.
    pub fn com_rede(&mut self, rede: Map) {
        let mapa = Arc::make_mut(&mut self.mapa);
        mapa.insert("rede".into(), Dynamic::from(MapaLeitura::de(rede)));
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

    /// `jogo.vento`, `jogo.hora` e `jogo.clima` (G22).
    pub fn com_ambiente(
        &mut self,
        vento: &crate::visual::VentoAtivo,
        clima: &crate::visual::EstadoClima,
    ) {
        let mapa = Arc::make_mut(&mut self.mapa);
        let mut mv = Map::new();
        mv.insert("x".into(), Dynamic::from_float(f64::from(vento.direcao.x)));
        mv.insert("z".into(), Dynamic::from_float(f64::from(vento.direcao.y)));
        mv.insert(
            "forca".into(),
            Dynamic::from_float(f64::from(vento.forca_efetiva)),
        );
        mv.insert(
            "rajadas".into(),
            Dynamic::from_float(f64::from(vento.rajadas)),
        );
        mv.insert(
            "turbulencia".into(),
            Dynamic::from_float(f64::from(vento.turbulencia)),
        );
        mapa.insert("vento".into(), Dynamic::from(MapaLeitura::de(mv)));
        mapa.insert("hora".into(), Dynamic::from_float(f64::from(clima.hora)));
        mapa.insert("clima".into(), clima.preset.chave().to_string().into());
    }

    /// `jogo.vista`: largura e altura lógicas da vista do jogo em pixels.
    pub fn com_vista(&mut self, tamanho: Vec2) {
        let mapa = Arc::make_mut(&mut self.mapa);
        let mut vista = Map::new();
        vista.insert("largura".into(), Dynamic::from_float(f64::from(tamanho.x)));
        vista.insert("altura".into(), Dynamic::from_float(f64::from(tamanho.y)));
        mapa.insert("vista".into(), Dynamic::from(MapaLeitura::de(vista)));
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

/// Índice de colisores com AABBs contíguas (`Vec3A`) para rejeição rápida antes
/// do `cast_ray` exato no `Collider`.
#[derive(Default)]
pub struct AlvosDoRaio {
    caixas: Vec<(bevy::math::Vec3A, bevy::math::Vec3A)>,
    itens: Vec<Alvo>,
}

impl AlvosDoRaio {
    pub fn de(alvos: Vec<Alvo>) -> Self {
        use avian3d::prelude::SimpleCollider;
        let caixas = alvos
            .iter()
            .map(|a| {
                let aabb = a.forma.aabb(a.posicao, a.rotacao, 1e-4);
                (
                    bevy::math::Vec3A::from(aabb.min),
                    bevy::math::Vec3A::from(aabb.max),
                )
            })
            .collect();
        Self {
            caixas,
            itens: alvos,
        }
    }

    /// Primeiro colisor atingido pelo raio `(origem, direcao)` até `alcance` (> 1e-4).
    pub fn primeiro_toque(
        &self,
        origem: Vec3,
        direcao: Vec3,
        alcance: f32,
    ) -> Option<(f32, Vec3, &str)> {
        if alcance <= 1e-4 || self.itens.is_empty() {
            return None;
        }
        let direcao = direcao.try_normalize()?;
        let o = bevy::math::Vec3A::from(origem);
        let inv = bevy::math::Vec3A::new(1.0 / direcao.x, 1.0 / direcao.y, 1.0 / direcao.z);
        let mut melhor_t = alcance;
        let mut achado: Option<(f32, Vec3, &str)> = None;
        for (i, &(min, max)) in self.caixas.iter().enumerate() {
            if !acerta_aabb(o, inv, min, max, melhor_t) {
                continue;
            }
            let alvo = &self.itens[i];
            if let Some((distancia, normal)) =
                alvo.forma
                    .cast_ray(alvo.posicao, alvo.rotacao, origem, direcao, melhor_t, true)
                && distancia > 1e-4
                && (achado.is_none() || distancia < melhor_t)
            {
                melhor_t = distancia;
                achado = Some((distancia, normal, alvo.nome.as_str()));
            }
        }
        achado
    }
}

/// Teste rápido de raio contra AABB (método das placas). Aceita `t` em `[0, limite]`.
#[inline]
fn acerta_aabb(
    origem: bevy::math::Vec3A,
    inv_dir: bevy::math::Vec3A,
    min: bevy::math::Vec3A,
    max: bevy::math::Vec3A,
    limite: f32,
) -> bool {
    let t1 = (min - origem) * inv_dir;
    let t2 = (max - origem) * inv_dir;
    // Em IEEE-754, `min`/`max` do glam ignoram `NaN` quando um eixo é 0 * inf,
    // preservando o intervalo dos demais eixos (e se o raio está fora naquele eixo,
    // o sinal de `(min - origem)` e `(max - origem)` é igual e gera +inf ou -inf).
    let tmin = t1.min(t2).max_element().max(0.0);
    let tmax = t1.max(t2).min_element().min(limite);
    tmax >= tmin
}

/// Retrato da câmera da cena neste quadro, para projetar pontos da tela e do mouse no mundo.
#[derive(Clone)]
pub struct CameraDaVista {
    pub camera: Camera,
    pub transform: GlobalTransform,
    /// Canto superior esquerdo da viewport em coordenadas lógicas da janela.
    pub canto: Vec2,
    /// Posição do cursor na vista do jogo (em pixels); `None` quando está fora da vista.
    pub mouse: Option<Vec2>,
    /// Quando a resolução interna está ativa, converte pixels da vista nativa para o buffer interno.
    pub layout_resolucao: Option<crate::visual::resolucao::RetanguloDeApresentacao>,
}

impl CameraDaVista {
    /// Raio saindo da câmera passando por `pos_na_vista` (pixels a partir do canto da vista).
    pub fn raio_em(&self, pos_na_vista: Vec2) -> Option<Ray3d> {
        if !pos_na_vista.is_finite() {
            return None;
        }
        let ponto = if let Some(layout) = self.layout_resolucao {
            crate::visual::resolucao::converter_ponto_para_interno(pos_na_vista, &layout)?
        } else {
            self.canto + pos_na_vista
        };
        self.camera.viewport_to_world(&self.transform, ponto).ok()
    }

    /// Raio saindo da câmera passando pelo cursor do mouse.
    pub fn raio_do_mouse(&self) -> Option<Ray3d> {
        self.mouse.and_then(|pos| self.raio_em(pos))
    }
}

/// Ponto onde o raio cruza o plano de normal `eixo` à distância `altura` da origem:
/// `Vec3::Y` é o chão e `Vec3::Z`, o plano frontal dos jogos 2D.
pub fn no_plano(raio: Ray3d, eixo: Vec3, altura: f32) -> Option<Vec3> {
    if !altura.is_finite() {
        return None;
    }
    let t = raio.intersect_plane(eixo * altura, InfinitePlane3d::new(eixo))?;
    let ponto = raio.get_point(t);
    ponto.is_finite().then_some(ponto)
}

/// O raio do mouse como vai pela rede.
pub fn mira_para_rede(raio: Ray3d) -> [f32; 6] {
    let (o, d) = (raio.origin, *raio.direction);
    [o.x, o.y, o.z, d.x, d.y, d.z]
}

/// O que chegou de outra máquina; números que não formam um raio são recusados.
pub fn mira_da_rede([ox, oy, oz, dx, dy, dz]: [f32; 6]) -> Option<Ray3d> {
    let origin = Vec3::new(ox, oy, oz);
    let direction = Dir3::new(Vec3::new(dx, dy, dz)).ok()?;
    origin.is_finite().then_some(Ray3d { origin, direction })
}

/// `raio(x, y, z, dx, dy, dz, alcance)`: o mais perto, ou `()`. Ignora o que
/// contém a origem, para o objeto não acertar a si mesmo.
pub(super) fn lancar_raio(
    alvos: &AlvosDoRaio,
    origem: Vec3,
    direcao: Vec3,
    alcance: f32,
) -> Dynamic {
    let Some((distancia, normal, nome)) = alvos.primeiro_toque(origem, direcao, alcance) else {
        return Dynamic::UNIT;
    };
    let Some(direcao) = direcao.try_normalize() else {
        return Dynamic::UNIT;
    };
    let ponto = origem + direcao * distancia;
    let mut toque = Map::new();
    toque.insert("nome".into(), nome.to_string().into());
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
    /// `criar_decal()`: cria um decal 3D em tempo de execução (G19).
    CriarDecal {
        nome: String,
        textura: String,
        posicao: Vec3,
        rotacao_graus: Vec3,
        escala: Vec3,
        tempo_de_vida: f32,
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
    /// `focar()`: o controle da interface que recebe o foco.
    Focar(String),
    /// `tocar_audio()`: um som sem objeto.
    SomAvulso(SomAvulso),
    /// `volume_do_grupo()`: (grupo, volume, segundos).
    Mixer(Grupo, f32, f32),
    /// `neblina()`, `exposicao()` e os outros ajustes de aparência.
    Visual(crate::visual::Ajuste),
    /// Força um Trecho a entrar ou sair.
    Trecho(String, bool),
    /// O que um script pediu à rede.
    Rede(super::rede::PedidoDeRede),
    /// Um acontecimento da rede: chama a função em todos que a têm e emite o
    /// evento de mesmo nome.
    DaRede {
        funcao: &'static str,
        args: Vec<Dynamic>,
    },
    /// O anfitrião mandou carregar esta cena, numerada a partir de `base`.
    CenaDaRede {
        arquivo: String,
        base: u32,
    },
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
    /// O ponteiro apertou, arrastou, soltou ou desistiu neste elemento.
    Ponteiro(crate::ui::ponteiro::Fase, Map),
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

    pub(super) fn definir(&self, chave: &str, valor: Dynamic) {
        if let Ok(mut mapa) = self.0.write() {
            mapa.insert(chave.into(), valor);
        }
    }
}

pub(super) fn registrar_globais(motor: &mut Engine) {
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
