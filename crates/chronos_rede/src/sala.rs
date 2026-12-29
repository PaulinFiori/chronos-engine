//! O lado de quem manda: a sala, as vagas, a senha, a conferência de versão, a
//! reconexão, os bots e os limites do que chega.

use std::collections::HashMap;

use crate::{
    aleatorios,
    protocolo::{
        DoCliente, DoServidor, EntradaDoPasso, InfoDaSala, InfoDoJogador, MAXIMO_DO_CLIENTE,
        PROTOCOLO, Recusa, escrever, ler, limpar_nome,
    },
    sha256,
    transporte::{Canal, Con, Evento, Ponta},
    valor::Valor,
};

/// Quem não se apresentar neste tempo é desligado.
const PRAZO_DE_ENTRADA: f64 = 5.0;
/// Conexões ainda sem vaga ao mesmo tempo.
const PENDENTES_MAXIMOS: usize = 16;
/// Silêncio que vale como queda.
const SILENCIO_MAXIMO: f64 = 10.0;
/// Por jogador: 60 entradas, pings e mensagens cabem com folga.
const MENSAGENS_POR_SEGUNDO: f64 = 150.0;
const BYTES_POR_SEGUNDO: f64 = 32.0 * 1024.0;
/// Pacotes descartados por excesso ou inválidos até expulsar.
const FALTAS_MAXIMAS: u32 = 200;

#[derive(Debug, Clone)]
pub struct ConfigDaSala {
    pub nome: String,
    pub senha: String,
    pub maximo: u8,
    pub entrar_no_meio: bool,
    /// Segundos que a vaga de quem caiu fica guardada.
    pub reconexao: f64,
    pub jogo: [u8; 32],
}

impl Default for ConfigDaSala {
    fn default() -> Self {
        Self {
            nome: "Sala".into(),
            senha: String::new(),
            maximo: 4,
            entrar_no_meio: true,
            reconexao: 30.0,
            jogo: [0; 32],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum EventoDaSala {
    Entrou(u8),
    /// Voltou à mesma vaga.
    Voltou(u8),
    /// Caiu; a vaga ainda é dele.
    Caiu(u8),
    /// Saiu de vez, ou o prazo de volta acabou.
    Saiu(u8),
    Mensagem {
        de: u8,
        nome: String,
        valor: Valor,
    },
    Entradas(u8, Vec<EntradaDoPasso>),
    Mudou,
}

struct Balde {
    mensagens: f64,
    bytes: f64,
    quando: f64,
}

impl Balde {
    fn novo(agora: f64) -> Self {
        Self {
            mensagens: MENSAGENS_POR_SEGUNDO,
            bytes: BYTES_POR_SEGUNDO,
            quando: agora,
        }
    }

    fn aceitar(&mut self, agora: f64, bytes: usize) -> bool {
        let passou = (agora - self.quando).max(0.0);
        self.quando = agora;
        self.mensagens =
            (self.mensagens + passou * MENSAGENS_POR_SEGUNDO).min(MENSAGENS_POR_SEGUNDO);
        self.bytes = (self.bytes + passou * BYTES_POR_SEGUNDO).min(BYTES_POR_SEGUNDO);
        if self.mensagens < 1.0 || self.bytes < bytes as f64 {
            return false;
        }
        self.mensagens -= 1.0;
        self.bytes -= bytes as f64;
        true
    }
}

struct Vaga {
    info: InfoDoJogador,
    ficha: [u8; 16],
    con: Option<Con>,
    caiu_em: f64,
    visto_em: f64,
    balde: Balde,
    faltas: u32,
}

enum Pendente {
    Calado(f64),
    Desafiado {
        desde: f64,
        desafio: [u8; 16],
        nome: String,
        ficha: Option<[u8; 16]>,
    },
}

impl Pendente {
    fn desde(&self) -> f64 {
        match self {
            Self::Calado(d) | Self::Desafiado { desde: d, .. } => *d,
        }
    }
}

pub struct Sala {
    pub config: ConfigDaSala,
    ponta: Box<dyn Ponta>,
    vagas: Vec<Vaga>,
    pendentes: HashMap<Con, Pendente>,
    pub iniciada: bool,
    mudou: bool,
}

impl Sala {
    pub fn nova(ponta: Box<dyn Ponta>, config: ConfigDaSala) -> Self {
        Self {
            config,
            ponta,
            vagas: Vec::new(),
            pendentes: HashMap::new(),
            iniciada: false,
            mudou: true,
        }
    }

    pub fn info(&self) -> InfoDaSala {
        let mut jogadores: Vec<_> = self.vagas.iter().map(|v| v.info.clone()).collect();
        jogadores.sort_by_key(|j| j.id);
        InfoDaSala {
            nome: self.config.nome.clone(),
            maximo: self.config.maximo,
            com_senha: !self.config.senha.is_empty(),
            iniciada: self.iniciada,
            jogadores,
        }
    }

    /// Os que estão conectados e não são o anfitrião local nem bots.
    pub fn remotos(&self) -> Vec<u8> {
        self.vagas
            .iter()
            .filter(|v| v.con.is_some())
            .map(|v| v.info.id)
            .collect()
    }

    fn vaga_livre(&self) -> Option<u8> {
        (1..=self.config.maximo).find(|id| self.vagas.iter().all(|v| v.info.id != *id))
    }

    fn ocupar(&mut self, id: u8, nome: &str, bot: bool, con: Option<Con>, agora: f64) {
        let nome = match limpar_nome(nome) {
            n if n.is_empty() => format!("Jogador {id}"),
            n => n,
        };
        self.vagas.push(Vaga {
            info: InfoDoJogador {
                id,
                nome,
                pronto: bot,
                bot,
                conectado: true,
                ping_ms: 0,
            },
            ficha: aleatorios(),
            con,
            caiu_em: 0.0,
            visto_em: agora,
            balde: Balde::novo(agora),
            faltas: 0,
        });
        self.mudou = true;
    }

    /// O jogador de quem hospeda, sem conexão.
    pub fn entrar_local(&mut self, nome: &str) -> Option<u8> {
        let id = self.vaga_livre()?;
        self.ocupar(id, nome, false, None, 0.0);
        Some(id)
    }

    pub fn adicionar_bot(&mut self) -> Option<u8> {
        let id = self.vaga_livre()?;
        self.ocupar(id, &format!("Bot {id}"), true, None, 0.0);
        Some(id)
    }

    pub fn definir_pronto(&mut self, id: u8, pronto: bool) {
        if let Some(v) = self.vagas.iter_mut().find(|v| v.info.id == id) {
            v.info.pronto = pronto;
            self.mudou = true;
        }
    }

    pub fn definir_nome(&mut self, id: u8, nome: &str) {
        let nome = limpar_nome(nome);
        if !nome.is_empty()
            && let Some(v) = self.vagas.iter_mut().find(|v| v.info.id == id)
        {
            v.info.nome = nome;
            self.mudou = true;
        }
    }

    pub fn iniciar(&mut self) -> bool {
        if self.iniciada {
            return false;
        }
        self.iniciada = true;
        self.mudou = true;
        self.enviar_a_todos(&DoServidor::PartidaIniciada, Canal::Confiavel);
        true
    }

    /// Tira um jogador ou um bot; a vaga fica livre.
    pub fn expulsar(&mut self, id: u8, motivo: &str) -> bool {
        let Some(i) = self.vagas.iter().position(|v| v.info.id == id) else {
            return false;
        };
        let vaga = self.vagas.remove(i);
        if let Some(con) = vaga.con {
            let aviso = DoServidor::Expulso(motivo.to_string());
            self.ponta.enviar(con, Canal::Confiavel, escrever(&aviso));
            self.ponta.fechar(con);
        }
        self.mudou = true;
        true
    }

    pub fn enviar(&mut self, id: u8, mensagem: &DoServidor, canal: Canal) {
        if let Some(con) = self
            .vagas
            .iter()
            .find(|v| v.info.id == id)
            .and_then(|v| v.con)
        {
            self.ponta.enviar(con, canal, escrever(mensagem));
        }
    }

    pub fn enviar_a_todos(&mut self, mensagem: &DoServidor, canal: Canal) {
        let bytes = escrever(mensagem);
        for vaga in &self.vagas {
            if let Some(con) = vaga.con {
                self.ponta.enviar(con, canal, bytes.clone());
            }
        }
    }

    pub fn encerrar(&mut self, motivo: &str) {
        self.enviar_a_todos(&DoServidor::Encerrado(motivo.to_string()), Canal::Confiavel);
        // A ponta continua viva até ser solta, para a despedida sair.
        self.vagas.clear();
    }

    pub fn atualizar(&mut self, agora: f64) -> Vec<EventoDaSala> {
        let mut eventos = Vec::new();
        for evento in self.ponta.eventos(agora) {
            match evento {
                Evento::Conectou(con) => {
                    if self.pendentes.len() >= PENDENTES_MAXIMOS {
                        self.ponta.fechar(con);
                    } else {
                        self.pendentes.insert(con, Pendente::Calado(agora));
                    }
                }
                Evento::Dados(con, _, dados) => self.receber(con, &dados, agora, &mut eventos),
                Evento::Caiu(con, _) => {
                    self.pendentes.remove(&con);
                    self.cair(con, agora, &mut eventos);
                }
            }
        }
        let vencidos: Vec<Con> = self
            .pendentes
            .iter()
            .filter(|(_, p)| agora - p.desde() > PRAZO_DE_ENTRADA)
            .map(|(c, _)| *c)
            .collect();
        for con in vencidos {
            self.pendentes.remove(&con);
            self.ponta.fechar(con);
        }
        let calados: Vec<Con> = self
            .vagas
            .iter()
            .filter(|v| agora - v.visto_em > SILENCIO_MAXIMO)
            .filter_map(|v| v.con)
            .collect();
        for con in calados {
            self.ponta.fechar(con);
            self.cair(con, agora, &mut eventos);
        }
        let reconexao = self.config.reconexao;
        let desistiram: Vec<u8> = self
            .vagas
            .iter()
            .filter(|v| !v.info.conectado && agora - v.caiu_em > reconexao)
            .map(|v| v.info.id)
            .collect();
        for id in desistiram {
            self.vagas.retain(|v| v.info.id != id);
            self.mudou = true;
            eventos.push(EventoDaSala::Saiu(id));
        }
        if std::mem::take(&mut self.mudou) {
            let sala = DoServidor::Sala(self.info());
            self.enviar_a_todos(&sala, Canal::Confiavel);
            eventos.push(EventoDaSala::Mudou);
        }
        eventos
    }

    fn cair(&mut self, con: Con, agora: f64, eventos: &mut Vec<EventoDaSala>) {
        let Some(vaga) = self.vagas.iter_mut().find(|v| v.con == Some(con)) else {
            return;
        };
        vaga.con = None;
        vaga.info.conectado = false;
        vaga.info.pronto = false;
        vaga.caiu_em = agora;
        // Fora do alcance do silêncio, que já o derrubou.
        vaga.visto_em = f64::MAX;
        self.mudou = true;
        eventos.push(EventoDaSala::Caiu(vaga.info.id));
    }

    fn recusar(&mut self, con: Con, motivo: Recusa) {
        self.pendentes.remove(&con);
        let aviso = DoServidor::Recusado(motivo);
        self.ponta.enviar(con, Canal::Confiavel, escrever(&aviso));
        self.ponta.fechar(con);
    }

    fn receber(&mut self, con: Con, dados: &[u8], agora: f64, eventos: &mut Vec<EventoDaSala>) {
        let mensagem: Option<DoCliente> = ler(dados, MAXIMO_DO_CLIENTE);
        if self.pendentes.contains_key(&con) {
            self.apresentar(con, mensagem, agora, eventos);
            return;
        }
        let Some(vaga) = self.vagas.iter_mut().find(|v| v.con == Some(con)) else {
            return;
        };
        let id = vaga.info.id;
        vaga.visto_em = agora;
        let aceita = vaga.balde.aceitar(agora, dados.len());
        let Some(mensagem) = mensagem.filter(|_| aceita) else {
            vaga.faltas += 1;
            if vaga.faltas > FALTAS_MAXIMAS {
                self.expulsar(id, "pacotes inválidos ou em excesso");
                eventos.push(EventoDaSala::Saiu(id));
            }
            return;
        };
        match mensagem {
            DoCliente::Ola { .. } | DoCliente::Prova(_) => vaga.faltas += 1,
            DoCliente::Pronto(pronto) => {
                vaga.info.pronto = pronto;
                self.mudou = true;
            }
            DoCliente::Nome(nome) => self.definir_nome(id, &nome),
            DoCliente::Mensagem { nome, valor } => {
                if nome.len() <= 64 {
                    eventos.push(EventoDaSala::Mensagem {
                        de: id,
                        nome,
                        valor,
                    });
                }
            }
            DoCliente::Entradas(mut passos) => {
                passos.truncate(8);
                for p in &mut passos {
                    p.valores.truncate(64);
                    let finito = |v: f32| {
                        if v.is_finite() {
                            v.clamp(-4000.0, 4000.0)
                        } else {
                            0.0
                        }
                    };
                    p.mouse = (finito(p.mouse.0), finito(p.mouse.1));
                }
                eventos.push(EventoDaSala::Entradas(id, passos));
            }
            DoCliente::Ping { n, ping_ms } => {
                if vaga.info.ping_ms.abs_diff(ping_ms) > 10 {
                    self.mudou = true;
                }
                vaga.info.ping_ms = ping_ms;
                self.ponta
                    .enviar(con, Canal::Solto, escrever(&DoServidor::Pong(n)));
            }
            DoCliente::Sair => {
                self.vagas.retain(|v| v.info.id != id);
                self.ponta.fechar(con);
                self.mudou = true;
                eventos.push(EventoDaSala::Saiu(id));
            }
        }
    }

    fn apresentar(
        &mut self,
        con: Con,
        mensagem: Option<DoCliente>,
        agora: f64,
        eventos: &mut Vec<EventoDaSala>,
    ) {
        match (self.pendentes.remove(&con), mensagem) {
            (
                Some(Pendente::Calado(desde)),
                Some(DoCliente::Ola {
                    protocolo,
                    jogo,
                    nome,
                    ficha,
                }),
            ) => {
                if protocolo != PROTOCOLO {
                    return self.recusar(con, Recusa::Protocolo);
                }
                if jogo != self.config.jogo {
                    return self.recusar(con, Recusa::VersaoDoJogo);
                }
                let desafio = aleatorios();
                let aviso = DoServidor::Desafio(desafio);
                self.ponta.enviar(con, Canal::Confiavel, escrever(&aviso));
                self.pendentes.insert(
                    con,
                    Pendente::Desafiado {
                        desde,
                        desafio,
                        nome,
                        ficha,
                    },
                );
            }
            (
                Some(Pendente::Desafiado {
                    desafio,
                    nome,
                    ficha,
                    ..
                }),
                Some(DoCliente::Prova(prova)),
            ) => {
                if !self.config.senha.is_empty()
                    && prova != sha256(&[&desafio, self.config.senha.as_bytes()])
                {
                    return self.recusar(con, Recusa::Senha);
                }
                self.admitir(con, &nome, ficha, agora, eventos);
            }
            _ => self.recusar(con, Recusa::Invalido),
        }
    }

    fn admitir(
        &mut self,
        con: Con,
        nome: &str,
        ficha: Option<[u8; 16]>,
        agora: f64,
        eventos: &mut Vec<EventoDaSala>,
    ) {
        let antiga =
            ficha.and_then(|f| self.vagas.iter().position(|v| v.ficha == f && !v.info.bot));
        let (indice, voltou) = match antiga {
            Some(i) => {
                if let Some(velha) = self.vagas[i].con {
                    // Voltou antes de a queda ser notada.
                    self.ponta.fechar(velha);
                }
                (i, true)
            }
            None => {
                if self.iniciada && !self.config.entrar_no_meio {
                    return self.recusar(con, Recusa::PartidaIniciada);
                }
                // Um bot dá lugar a gente.
                let id = self.vaga_livre().or_else(|| {
                    let bot = self.vagas.iter().position(|v| v.info.bot)?;
                    Some(self.vagas.remove(bot).info.id)
                });
                let Some(id) = id else {
                    return self.recusar(con, Recusa::SalaCheia);
                };
                self.ocupar(id, nome, false, None, agora);
                (self.vagas.len() - 1, false)
            }
        };
        let vaga = &mut self.vagas[indice];
        vaga.con = Some(con);
        vaga.info.conectado = true;
        vaga.visto_em = agora;
        vaga.balde = Balde::novo(agora);
        vaga.faltas = 0;
        let (id, ficha) = (vaga.info.id, vaga.ficha);
        self.mudou = true;
        let bemvindo = DoServidor::BemVindo {
            id,
            ficha,
            voltou,
            sala: self.info(),
        };
        self.ponta
            .enviar(con, Canal::Confiavel, escrever(&bemvindo));
        eventos.push(if voltou {
            EventoDaSala::Voltou(id)
        } else {
            EventoDaSala::Entrou(id)
        });
    }
}
