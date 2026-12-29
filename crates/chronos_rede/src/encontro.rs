//! Código de sala: um servidor de encontro, que os dois lados alcançam, repassa
//! os pacotes entre o anfitrião e quem entra. Não há furo de NAT: tudo passa por
//! ele, e ele é de confiança (vê o conteúdo).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{
    aleatorios,
    endereco::{ALFABETO, TAMANHO_DO_CODIGO},
    protocolo::{MAXIMO_DO_CLIENTE, MAXIMO_DO_SERVIDOR, escrever, ler},
    transporte::{Canal, Con, Evento, Ponta},
};

const SALAS_MAXIMAS: usize = 200;
const CONVIDADOS_MAXIMOS: usize = 32;
/// Por convidado, com folga sobre o que a sala aceita.
const BYTES_POR_SEGUNDO: f64 = 64.0 * 1024.0;
/// Quem não criar nem entrar neste tempo é desligado.
const PRAZO: f64 = 5.0;
const CONEXOES_MAXIMAS: usize = 2000;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
enum Pedido {
    Criar,
    Entrar(String),
    /// Do anfitrião, para um convidado.
    Para {
        con: u32,
        solto: bool,
        dados: Vec<u8>,
    },
    /// De um convidado, para o anfitrião.
    Dados {
        solto: bool,
        dados: Vec<u8>,
    },
    Fechar(u32),
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
enum Resposta {
    Criada(String),
    /// Para o convidado: está ligado ao anfitrião.
    Ligado,
    Recusado(String),
    Chegou(u32),
    Saiu(u32),
    De {
        con: u32,
        solto: bool,
        dados: Vec<u8>,
    },
    Dados {
        solto: bool,
        dados: Vec<u8>,
    },
}

/// O envelope em volta do maior pacote.
const MAXIMO: usize = MAXIMO_DO_SERVIDOR + 64;

fn canal(solto: bool) -> Canal {
    if solto {
        Canal::Solto
    } else {
        Canal::Confiavel
    }
}

#[derive(Default)]
struct SalaRemota {
    anfitriao: Con,
    convidados: HashMap<u32, Con>,
    proximo: u32,
}

enum Papel {
    Novo(f64),
    Anfitriao(String),
    Convidado {
        codigo: String,
        numero: u32,
        credito: f64,
        quando: f64,
    },
}

/// O programa `chronos_encontro`.
pub struct Encontro {
    ponta: Box<dyn Ponta>,
    salas: HashMap<String, SalaRemota>,
    papeis: HashMap<Con, Papel>,
}

impl Encontro {
    pub fn novo(ponta: Box<dyn Ponta>) -> Self {
        Self {
            ponta,
            salas: HashMap::new(),
            papeis: HashMap::new(),
        }
    }

    pub fn salas(&self) -> usize {
        self.salas.len()
    }

    fn responder(&mut self, con: Con, resposta: &Resposta, canal: Canal) {
        self.ponta.enviar(con, canal, escrever(resposta));
    }

    fn desligar(&mut self, con: Con) {
        self.ponta.fechar(con);
        self.sair(con);
    }

    fn sair(&mut self, con: Con) {
        match self.papeis.remove(&con) {
            Some(Papel::Anfitriao(codigo)) => {
                if let Some(sala) = self.salas.remove(&codigo) {
                    for convidado in sala.convidados.into_values() {
                        self.papeis.remove(&convidado);
                        self.ponta.fechar(convidado);
                    }
                }
            }
            Some(Papel::Convidado { codigo, numero, .. }) => {
                if let Some(sala) = self.salas.get_mut(&codigo)
                    && sala.convidados.remove(&numero).is_some()
                {
                    let anfitriao = sala.anfitriao;
                    self.responder(anfitriao, &Resposta::Saiu(numero), Canal::Confiavel);
                }
            }
            _ => {}
        }
    }

    fn codigo_novo(&self) -> String {
        loop {
            let codigo: String = aleatorios::<TAMANHO_DO_CODIGO>()
                .iter()
                .map(|b| char::from(ALFABETO[usize::from(*b) % ALFABETO.len()]))
                .collect();
            if !self.salas.contains_key(&codigo) {
                return codigo;
            }
        }
    }

    pub fn atualizar(&mut self, agora: f64) {
        for evento in self.ponta.eventos(agora) {
            match evento {
                Evento::Conectou(con) => {
                    if self.papeis.len() >= CONEXOES_MAXIMAS {
                        self.ponta.fechar(con);
                    } else {
                        self.papeis.insert(con, Papel::Novo(agora));
                    }
                }
                Evento::Caiu(con, _) => self.sair(con),
                Evento::Dados(con, _, dados) => self.receber(con, &dados, agora),
            }
        }
        let vencidos: Vec<Con> = self
            .papeis
            .iter()
            .filter(|(_, p)| matches!(p, Papel::Novo(d) if agora - d > PRAZO))
            .map(|(c, _)| *c)
            .collect();
        for con in vencidos {
            self.desligar(con);
        }
    }

    fn receber(&mut self, con: Con, dados: &[u8], agora: f64) {
        let Some(papel) = self.papeis.get_mut(&con) else {
            return;
        };
        let maximo = match papel {
            Papel::Anfitriao(_) => MAXIMO,
            _ => MAXIMO_DO_CLIENTE + 64,
        };
        let Some(pedido) = ler::<Pedido>(dados, maximo) else {
            return self.desligar(con);
        };
        match (papel, pedido) {
            (Papel::Novo(_), Pedido::Criar) => {
                if self.salas.len() >= SALAS_MAXIMAS {
                    let r = Resposta::Recusado("o servidor está cheio".into());
                    self.responder(con, &r, Canal::Confiavel);
                    return self.desligar(con);
                }
                let codigo = self.codigo_novo();
                let sala = SalaRemota {
                    anfitriao: con,
                    ..Default::default()
                };
                self.salas.insert(codigo.clone(), sala);
                self.papeis.insert(con, Papel::Anfitriao(codigo.clone()));
                self.responder(con, &Resposta::Criada(codigo), Canal::Confiavel);
            }
            (Papel::Novo(_), Pedido::Entrar(codigo)) => {
                let sala = self.salas.get_mut(&codigo);
                let Some(sala) = sala.filter(|s| s.convidados.len() < CONVIDADOS_MAXIMOS) else {
                    let r = Resposta::Recusado("não há sala com esse código".into());
                    self.responder(con, &r, Canal::Confiavel);
                    return self.desligar(con);
                };
                sala.proximo += 1;
                let numero = sala.proximo;
                sala.convidados.insert(numero, con);
                let anfitriao = sala.anfitriao;
                self.papeis.insert(
                    con,
                    Papel::Convidado {
                        codigo,
                        numero,
                        credito: BYTES_POR_SEGUNDO,
                        quando: agora,
                    },
                );
                self.responder(anfitriao, &Resposta::Chegou(numero), Canal::Confiavel);
                self.responder(con, &Resposta::Ligado, Canal::Confiavel);
            }
            (
                Papel::Anfitriao(codigo),
                Pedido::Para {
                    con: numero,
                    solto,
                    dados,
                },
            ) => {
                let destino = self
                    .salas
                    .get(codigo)
                    .and_then(|s| s.convidados.get(&numero))
                    .copied();
                if let Some(destino) = destino {
                    self.responder(destino, &Resposta::Dados { solto, dados }, canal(solto));
                }
            }
            (Papel::Anfitriao(codigo), Pedido::Fechar(numero)) => {
                let convidado = self
                    .salas
                    .get_mut(codigo)
                    .and_then(|s| s.convidados.remove(&numero));
                if let Some(convidado) = convidado {
                    self.papeis.remove(&convidado);
                    self.ponta.fechar(convidado);
                }
            }
            (
                Papel::Convidado {
                    codigo,
                    numero,
                    credito,
                    quando,
                },
                Pedido::Dados { solto, dados },
            ) => {
                *credito = (*credito + (agora - *quando).max(0.0) * BYTES_POR_SEGUNDO)
                    .min(BYTES_POR_SEGUNDO);
                *quando = agora;
                if *credito < dados.len() as f64 {
                    return;
                }
                *credito -= dados.len() as f64;
                let numero = *numero;
                if let Some(anfitriao) = self.salas.get(codigo).map(|s| s.anfitriao) {
                    let r = Resposta::De {
                        con: numero,
                        solto,
                        dados,
                    };
                    self.responder(anfitriao, &r, canal(solto));
                }
            }
            _ => self.desligar(con),
        }
    }
}

/// A ponta de quem hospeda através do encontro: cada convidado é uma conexão.
pub struct AnfitriaoPeloEncontro {
    ponta: Box<dyn Ponta>,
    /// Preenchido quando o encontro responde.
    pub codigo: std::sync::Arc<std::sync::Mutex<Option<Result<String, String>>>>,
}

impl AnfitriaoPeloEncontro {
    pub fn novo(ponta: Box<dyn Ponta>) -> Self {
        Self {
            ponta,
            codigo: Default::default(),
        }
    }

    fn anotar(&self, resultado: Result<String, String>) {
        if let Ok(mut c) = self.codigo.lock() {
            *c = Some(resultado);
        }
    }
}

impl Ponta for AnfitriaoPeloEncontro {
    fn eventos(&mut self, agora: f64) -> Vec<Evento> {
        let mut saida = Vec::new();
        for evento in self.ponta.eventos(agora) {
            match evento {
                Evento::Conectou(_) => {
                    self.ponta
                        .enviar(0, Canal::Confiavel, escrever(&Pedido::Criar))
                }
                Evento::Caiu(_, motivo) => {
                    self.anotar(Err(format!("sem o servidor de encontro: {motivo}")))
                }
                Evento::Dados(_, _, dados) => match ler::<Resposta>(&dados, MAXIMO) {
                    Some(Resposta::Criada(codigo)) => self.anotar(Ok(codigo)),
                    Some(Resposta::Recusado(motivo)) => self.anotar(Err(motivo)),
                    Some(Resposta::Chegou(n)) => saida.push(Evento::Conectou(n.into())),
                    Some(Resposta::Saiu(n)) => {
                        saida.push(Evento::Caiu(n.into(), "saiu do encontro".into()))
                    }
                    Some(Resposta::De { con, solto, dados }) => {
                        saida.push(Evento::Dados(con.into(), canal(solto), dados))
                    }
                    _ => {}
                },
            }
        }
        saida
    }

    fn enviar(&mut self, con: Con, qual: Canal, dados: Vec<u8>) {
        let pedido = Pedido::Para {
            con: con as u32,
            solto: qual == Canal::Solto,
            dados,
        };
        self.ponta.enviar(0, qual, escrever(&pedido));
    }

    fn fechar(&mut self, con: Con) {
        let pedido = Pedido::Fechar(con as u32);
        self.ponta.enviar(0, Canal::Confiavel, escrever(&pedido));
    }
}

/// A ponta de quem entra com o código.
pub struct ConvidadoPeloEncontro {
    ponta: Box<dyn Ponta>,
    codigo: String,
}

impl ConvidadoPeloEncontro {
    pub fn novo(ponta: Box<dyn Ponta>, codigo: &str) -> Self {
        Self {
            ponta,
            codigo: codigo.to_string(),
        }
    }
}

impl Ponta for ConvidadoPeloEncontro {
    fn eventos(&mut self, agora: f64) -> Vec<Evento> {
        let mut saida = Vec::new();
        for evento in self.ponta.eventos(agora) {
            match evento {
                Evento::Conectou(_) => {
                    let pedido = Pedido::Entrar(self.codigo.clone());
                    self.ponta.enviar(0, Canal::Confiavel, escrever(&pedido));
                }
                Evento::Caiu(c, motivo) => saida.push(Evento::Caiu(c, motivo)),
                Evento::Dados(_, _, dados) => match ler::<Resposta>(&dados, MAXIMO) {
                    Some(Resposta::Ligado) => saida.push(Evento::Conectou(0)),
                    Some(Resposta::Recusado(motivo)) => saida.push(Evento::Caiu(0, motivo)),
                    Some(Resposta::Dados { solto, dados }) => {
                        saida.push(Evento::Dados(0, canal(solto), dados))
                    }
                    _ => {}
                },
            }
        }
        saida
    }

    fn enviar(&mut self, _: Con, qual: Canal, dados: Vec<u8>) {
        let pedido = Pedido::Dados {
            solto: qual == Canal::Solto,
            dados,
        };
        self.ponta.enviar(0, qual, escrever(&pedido));
    }

    fn fechar(&mut self, con: Con) {
        self.ponta.fechar(con);
    }
}
