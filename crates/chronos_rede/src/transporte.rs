//! O que um transporte faz, as várias pontas juntas e a simulação de rede ruim.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

/// Uma conexão dentro de uma ponta. No cliente, a do servidor é a 0.
pub type Con = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Canal {
    /// Chega, e em ordem.
    Confiavel,
    /// Pode se perder; o próximo vale mais que este.
    Solto,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Evento {
    Conectou(Con),
    Dados(Con, Canal, Vec<u8>),
    Caiu(Con, String),
}

pub trait Ponta: Send + Sync {
    /// O que chegou desde a última vez. `agora` é em segundos e só cresce.
    fn eventos(&mut self, agora: f64) -> Vec<Evento>;
    fn enviar(&mut self, con: Con, canal: Canal, dados: Vec<u8>);
    fn fechar(&mut self, con: Con);
}

/// Várias pontas como uma só (QUIC e WebSocket no mesmo servidor).
pub struct Juntas(pub Vec<Box<dyn Ponta>>);

const BITS: u32 = 56;

impl Ponta for Juntas {
    fn eventos(&mut self, agora: f64) -> Vec<Evento> {
        let mut todos = Vec::new();
        for (i, ponta) in self.0.iter_mut().enumerate() {
            let marca = (i as u64) << BITS;
            todos.extend(ponta.eventos(agora).into_iter().map(|e| match e {
                Evento::Conectou(c) => Evento::Conectou(c | marca),
                Evento::Dados(c, canal, d) => Evento::Dados(c | marca, canal, d),
                Evento::Caiu(c, m) => Evento::Caiu(c | marca, m),
            }));
        }
        todos
    }

    fn enviar(&mut self, con: Con, canal: Canal, dados: Vec<u8>) {
        if let Some(ponta) = self.0.get_mut((con >> BITS) as usize) {
            ponta.enviar(con & ((1 << BITS) - 1), canal, dados);
        }
    }

    fn fechar(&mut self, con: Con) {
        if let Some(ponta) = self.0.get_mut((con >> BITS) as usize) {
            ponta.fechar(con & ((1 << BITS) - 1));
        }
    }
}

/// Atraso e perda pedidos pelo painel de rede ou pelos testes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Condicao {
    /// Só de ida, em milissegundos, para cada sentido.
    pub atraso_ms: f32,
    /// Variação do atraso, para mais.
    pub variacao_ms: f32,
    /// De 0 a 1. No canal confiável a perda vira reenvio, ou seja, mais atraso.
    pub perda: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Trafego {
    pub enviados: u64,
    pub recebidos: u64,
    pub pacotes_enviados: u64,
    pub pacotes_recebidos: u64,
}

/// Comandos vistos de fora enquanto a ponta está em uso.
#[derive(Clone, Default)]
pub struct Controle(pub Arc<Mutex<(Condicao, Trafego)>>);

impl Controle {
    pub fn mudar(&self, condicao: Condicao) {
        if let Ok(mut c) = self.0.lock() {
            c.0 = condicao;
        }
    }

    pub fn ler(&self) -> (Condicao, Trafego) {
        self.0.lock().map_or_else(|e| *e.into_inner(), |c| *c)
    }
}

struct Guardado {
    quando: f64,
    ordem: u64,
    saida: bool,
    evento: Evento,
}

/// Envolve uma ponta: conta o tráfego e aplica atraso e perda.
pub struct Simulada {
    dentro: Box<dyn Ponta>,
    controle: Controle,
    fila: Vec<Guardado>,
    /// O canal confiável não passa à frente de si mesmo.
    ultimo: HashMap<(Con, bool), f64>,
    ordem: u64,
    agora: f64,
    semente: u64,
}

impl Simulada {
    pub fn nova(dentro: Box<dyn Ponta>, controle: Controle) -> Self {
        Self {
            dentro,
            controle,
            fila: Vec::new(),
            ultimo: HashMap::new(),
            ordem: 0,
            agora: 0.0,
            semente: 0x2545_f491_4f6c_dd1d,
        }
    }

    /// De 0 a 1, repetível nos testes.
    fn sorteio(&mut self) -> f32 {
        self.semente ^= self.semente << 13;
        self.semente ^= self.semente >> 7;
        self.semente ^= self.semente << 17;
        (self.semente % 10_000) as f32 / 10_000.0
    }

    fn guardar(&mut self, saida: bool, evento: Evento) {
        let condicao = self.controle.ler().0;
        let (con, confiavel) = match &evento {
            Evento::Dados(c, canal, _) => (*c, *canal == Canal::Confiavel),
            Evento::Conectou(c) | Evento::Caiu(c, _) => (*c, true),
        };
        let mut atraso = condicao.atraso_ms + condicao.variacao_ms * self.sorteio();
        if self.sorteio() < condicao.perda {
            if !confiavel {
                return;
            }
            atraso += 2.0 * condicao.atraso_ms + 100.0;
        }
        let mut quando = self.agora + f64::from(atraso) / 1000.0;
        if confiavel {
            let ultimo = self.ultimo.entry((con, saida)).or_default();
            quando = quando.max(*ultimo);
            *ultimo = quando;
        }
        self.ordem += 1;
        self.fila.push(Guardado {
            quando,
            ordem: self.ordem,
            saida,
            evento,
        });
    }

    fn vencidos(&mut self) -> Vec<Evento> {
        self.fila
            .sort_by(|a, b| a.quando.total_cmp(&b.quando).then(a.ordem.cmp(&b.ordem)));
        let quantos = self.fila.partition_point(|g| g.quando <= self.agora);
        let mut recebidos = Vec::new();
        for guardado in self.fila.drain(..quantos) {
            if let Evento::Dados(con, canal, dados) = guardado.evento {
                if guardado.saida {
                    self.dentro.enviar(con, canal, dados);
                } else {
                    recebidos.push(Evento::Dados(con, canal, dados));
                }
            } else {
                recebidos.push(guardado.evento);
            }
        }
        recebidos
    }
}

impl Ponta for Simulada {
    fn eventos(&mut self, agora: f64) -> Vec<Evento> {
        self.agora = agora;
        for evento in self.dentro.eventos(agora) {
            if let Evento::Dados(_, _, d) = &evento
                && let Ok(mut c) = self.controle.0.lock()
            {
                c.1.recebidos += d.len() as u64;
                c.1.pacotes_recebidos += 1;
            }
            self.guardar(false, evento);
        }
        self.vencidos()
    }

    fn enviar(&mut self, con: Con, canal: Canal, dados: Vec<u8>) {
        if let Ok(mut c) = self.controle.0.lock() {
            c.1.enviados += dados.len() as u64;
            c.1.pacotes_enviados += 1;
        }
        let condicao = self.controle.ler().0;
        if condicao == Condicao::default() && self.fila.iter().all(|g| !g.saida) {
            self.dentro.enviar(con, canal, dados);
        } else {
            self.guardar(true, Evento::Dados(con, canal, dados));
        }
    }

    fn fechar(&mut self, con: Con) {
        // O que ainda ia sair vai antes (a despedida com o motivo).
        for guardado in std::mem::take(&mut self.fila) {
            match guardado.evento {
                Evento::Dados(c, canal, d) if c == con && guardado.saida => {
                    self.dentro.enviar(c, canal, d)
                }
                evento => self.fila.push(Guardado { evento, ..guardado }),
            }
        }
        self.dentro.fechar(con);
    }
}
