//! O lado de quem segue um anfitrião: aplica o que chega, interpola os objetos
//! dos outros e manda os próprios comandos.

use std::collections::{HashMap, VecDeque};

use bevy::prelude::*;
use chronos_rede::{
    Canal,
    cliente::{Cliente, EventoDoCliente, Fase},
    protocolo::{DoCliente, DoServidor, EntradaDoPasso, Mudanca, Pose},
};

use super::{Ambiente, comp::IdDeRede, comp::NaRede};
use crate::{
    animacao::Comando,
    cena,
    scripts::{Pedido, rede::para_dinamico},
};

/// Entradas repetidas em cada pacote, para sobreviver a perdas.
const REPETIDAS: usize = 4;
/// Passos esperando a cena antes de desistir.
const PRAZO_DA_CENA: u32 = 900;

pub struct Seguidor {
    pub cliente: Cliente,
    fila: VecDeque<DoServidor>,
    mudancas: VecDeque<Mudanca>,
    /// `cenas_trocadas` de quando a cena foi pedida, e há quantos passos.
    carregando: Option<(u32, u32)>,
    tem_cena: bool,
    /// Criado há pouco: (primeiro `NaCena`, total, id).
    a_marcar: Vec<(u32, u32, u32)>,
    poses: HashMap<u32, VecDeque<(f64, Pose)>>,
    /// O tempo do anfitrião que está na tela.
    relogio: f64,
    ultimo: f64,
    seq: u32,
    enviadas: VecDeque<EntradaDoPasso>,
}

impl Seguidor {
    pub fn novo(cliente: Cliente) -> Self {
        Self {
            cliente,
            fila: VecDeque::new(),
            mudancas: VecDeque::new(),
            carregando: None,
            tem_cena: false,
            a_marcar: Vec::new(),
            poses: HashMap::new(),
            relogio: 0.0,
            ultimo: 0.0,
            seq: 0,
            enviadas: VecDeque::new(),
        }
    }

    /// Devolve o motivo se a sessão acabou.
    pub fn receber(&mut self, agora: f64, a: &mut Ambiente) -> Option<String> {
        let avisar = |a: &mut Ambiente, funcao, args| {
            a.scripts.pedir(Pedido::DaRede { funcao, args });
        };
        for evento in self.cliente.atualizar(agora) {
            match evento {
                EventoDoCliente::Entrou { voltou } => {
                    a.console.escrever(if voltou {
                        "Rede: de volta à partida."
                    } else {
                        "Rede: conectado."
                    });
                    a.scripts.rede(|r| r.erro.clear());
                    avisar(a, "ao_conectar", Vec::new());
                }
                EventoDoCliente::Caiu(motivo) => {
                    a.console
                        .escrever(format!("Rede: {motivo}; tentando voltar."));
                    self.fila.clear();
                    self.mudancas.clear();
                    a.scripts.rede(|r| r.erro = motivo);
                }
                EventoDoCliente::Acabou(motivo) => return Some(motivo),
                EventoDoCliente::Recebido(m) => self.guardar(m, a),
            }
        }
        let marcar = std::mem::take(&mut self.a_marcar);
        for &(primeiro, total, id) in &marcar {
            for (entidade, ordem, ..) in a.objetos.iter() {
                if ordem.0.wrapping_sub(primeiro) < total {
                    a.commands
                        .entity(entidade)
                        .insert(IdDeRede(id + (ordem.0 - primeiro)));
                }
            }
        }
        // Os objetos só ganham o número depois deste passo.
        if !marcar.is_empty() {
            return self.depois(a);
        }
        if let Some((cenas, passos)) = &mut self.carregando {
            if a.jogo.cenas_trocadas == *cenas {
                *passos += 1;
                return (*passos > PRAZO_DA_CENA)
                    .then(|| "a cena do anfitrião não carregou".to_string());
            }
            self.carregando = None;
        }
        self.aplicar_mudancas(a);
        while self.mudancas.is_empty() && self.a_marcar.is_empty() && self.carregando.is_none() {
            let Some(mensagem) = self.fila.pop_front() else {
                break;
            };
            match mensagem {
                DoServidor::Cena { arquivo, base } => {
                    self.tem_cena = true;
                    self.poses.clear();
                    self.relogio = 0.0;
                    self.ultimo = 0.0;
                    self.carregando = Some((a.jogo.cenas_trocadas, 0));
                    a.mundo_da_rede.cliente = true;
                    a.scripts.rede(|r| {
                        r.estado.clear();
                        r.privados.clear();
                    });
                    a.scripts.pedir(Pedido::CenaDaRede { arquivo, base });
                }
                DoServidor::Mudancas(m) => {
                    self.mudancas.extend(m);
                    self.aplicar_mudancas(a);
                }
                DoServidor::Mensagem { de, nome, valor } => {
                    let args = vec![nome.into(), para_dinamico(&valor), i64::from(de).into()];
                    avisar(a, "ao_receber", args);
                }
                DoServidor::PartidaIniciada => avisar(a, "ao_iniciar_partida", Vec::new()),
                _ => {}
            }
        }
        self.depois(a)
    }

    /// O que vale em todo passo: os comandos, a vista e a interpolação.
    fn depois(&mut self, a: &mut Ambiente) -> Option<String> {
        let atraso = a.config.as_ref().map_or(100, |c| c.rede.atraso_ms);
        let dt = a.passo.0.map_or(0.0, f64::from);
        self.interpolar(dt, f64::from(atraso) / 1000.0, a);
        let conectado = self.cliente.fase == Fase::Dentro;
        let (eu, ping) = (self.cliente.id, self.cliente.ping_ms);
        a.scripts.rede(|r| {
            r.ativa = true;
            r.modo = "cliente";
            r.conectado = conectado;
            r.eu = eu;
            r.ping = ping;
        });
        None
    }

    fn guardar(&mut self, mensagem: DoServidor, a: &mut Ambiente) {
        match mensagem {
            DoServidor::Sala(sala) => a.scripts.rede(|r| {
                r.iniciada = sala.iniciada;
                r.nome_da_sala = sala.nome;
                r.jogadores = sala.jogadores;
            }),
            DoServidor::Retrato {
                passo,
                visto,
                escala,
                poses,
                proprios,
            } => {
                if !self.tem_cena || self.carregando.is_some() {
                    return;
                }
                let tempo = f64::from(passo) / 60.0;
                self.ultimo = self.ultimo.max(tempo);
                if escala.is_finite() {
                    a.jogo.escala_do_tempo = escala.clamp(0.05, 5.0);
                }
                for pose in poses {
                    if pose
                        .posicao
                        .iter()
                        .chain(&pose.rotacao)
                        .all(|v| v.is_finite())
                    {
                        let fila = self.poses.entry(pose.id).or_default();
                        if fila.back().is_none_or(|(t, _)| *t < tempo) {
                            fila.push_back((tempo, pose));
                        }
                        if fila.len() > 64 {
                            fila.pop_front();
                        }
                    }
                }
                for proprio in proprios {
                    let entidade = a
                        .objetos
                        .iter()
                        .find(|o| o.4.is_some_and(|i| i.0 == proprio.id))
                        .map(|o| o.0);
                    if let Some(entidade) = entidade {
                        a.mundo.correcoes.push((entidade, proprio, visto));
                    }
                }
            }
            outra => self.fila.push_back(outra),
        }
    }

    fn aplicar_mudancas(&mut self, a: &mut Ambiente) {
        while let Some(mudanca) = self.mudancas.pop_front() {
            let achar = |a: &Ambiente, id: u32| {
                a.objetos
                    .iter()
                    .find(|o| o.4.is_some_and(|i| i.0 == id))
                    .map(|o| (o.0, o.2.to_string()))
            };
            match mudanca {
                Mudanca::Criar {
                    id,
                    arquivo,
                    nome,
                    posicao,
                } => {
                    // Só prefabs do próprio projeto.
                    let seguro = arquivo.starts_with("prefabs/") && !arquivo.contains("..");
                    let posicao = Vec3::from(posicao);
                    if !seguro || !posicao.is_finite() || achar(a, id).is_some() {
                        continue;
                    }
                    let primeiro = a.scripts.proximo_numero;
                    let mut ocupados = a.objetos.iter().map(|o| o.2.to_string()).collect();
                    let caminho = a.projeto.raiz.join(&arquivo);
                    match cena::instanciar(
                        &mut a.commands,
                        &caminho,
                        &nome,
                        posicao,
                        primeiro,
                        &mut ocupados,
                        &mut a.scripts.prefabs_bons,
                    ) {
                        Ok(total) => {
                            a.scripts.proximo_numero += total;
                            self.a_marcar.push((primeiro, total, id));
                            // O resto espera os objetos existirem.
                            break;
                        }
                        Err(erro) => a
                            .console
                            .escrever(format!("Rede: erro ao criar {arquivo}: {erro}")),
                    }
                }
                Mudanca::Destruir(id) => {
                    self.poses.remove(&id);
                    if let Some((_, nome)) = achar(a, id) {
                        a.scripts.pedir(Pedido::Destruir(nome));
                    }
                }
                Mudanca::Dono { id, dono } => {
                    if let Some((entidade, _)) = achar(a, id)
                        && let Ok((.., Some(mut rede))) = a.objetos.get_mut(entidade)
                    {
                        rede.dono = dono;
                    }
                }
                Mudanca::Variaveis { id, valores } => {
                    if let Some((entidade, _)) = achar(a, id) {
                        let estado = a.mundo.estados.entry(entidade).or_default();
                        for (nome, valor) in valores {
                            estado.variaveis.insert(nome.into(), para_dinamico(&valor));
                        }
                    }
                }
                Mudanca::Estado { chave, valor } => {
                    let args = vec![chave.clone().into(), para_dinamico(&valor)];
                    a.scripts.rede(|r| {
                        if valor == chronos_rede::Valor::Nada {
                            r.estado.remove(&chave);
                        } else {
                            r.estado.insert(chave, valor);
                        }
                    });
                    a.scripts.pedir(Pedido::DaRede {
                        funcao: "ao_mudar_estado",
                        args,
                    });
                }
                Mudanca::Privado { chave, valor } => {
                    let args = vec![chave.clone().into(), para_dinamico(&valor)];
                    let eu = self.cliente.id;
                    a.scripts.rede(|r| {
                        let meus = r.privados.entry(eu).or_default();
                        if valor == chronos_rede::Valor::Nada {
                            meus.remove(&chave);
                        } else {
                            meus.insert(chave, valor);
                        }
                    });
                    a.scripts.pedir(Pedido::DaRede {
                        funcao: "ao_mudar_privado",
                        args,
                    });
                }
            }
        }
    }

    /// Os objetos dos outros andam um pouco atrás, entre dois retratos.
    fn interpolar(&mut self, dt: f64, atraso: f64, a: &mut Ambiente) {
        if self.ultimo == 0.0 {
            return;
        }
        let alvo = self.ultimo - atraso;
        self.relogio += dt;
        if (alvo - self.relogio).abs() > 0.25 {
            self.relogio = alvo;
        } else {
            self.relogio += (alvo - self.relogio) * 0.05;
        }
        let agora = self.relogio;
        let eu = self.cliente.id;
        for (entidade, _, _, mut transform, id, rede) in a.objetos.iter_mut() {
            let (Some(id), Some(rede)) = (id, rede) else {
                continue;
            };
            if rede.dono == eu && rede.prever {
                continue;
            }
            let Some(fila) = self.poses.get_mut(&id.0) else {
                continue;
            };
            while fila.len() > 2 && fila[1].0 <= agora {
                fila.pop_front();
            }
            let Some((t0, de)) = fila.front() else {
                continue;
            };
            let (t1, para) = fila.get(1).map_or((*t0, de), |(t, p)| (*t, p));
            let parte = if t1 > *t0 {
                ((agora - t0) / (t1 - t0)).clamp(0.0, 1.0) as f32
            } else {
                1.0
            };
            let (p0, p1) = (Vec3::from(de.posicao), Vec3::from(para.posicao));
            // Um salto grande é teleporte, não caminhada.
            let posicao = if p0.distance(p1) > 5.0 {
                p1
            } else {
                p0.lerp(p1, parte)
            };
            let (r0, r1) = (
                Quat::from_array(de.rotacao).normalize(),
                Quat::from_array(para.rotacao).normalize(),
            );
            transform.translation = posicao;
            transform.rotation = r0.slerp(r1, parte);
            if let Some((nome, _)) = &para.animacao
                && a.mundo
                    .estados
                    .get(&entidade)
                    .is_none_or(|e| e.animacao != *nome)
            {
                a.scripts.animar(
                    entidade,
                    Comando::Animar {
                        nome: nome.clone(),
                        reiniciar: false,
                        transicao: None,
                        velocidade: None,
                        repetir: None,
                    },
                );
            }
        }
    }

    pub fn enviar(&mut self, local: &EntradaDoPasso) {
        if self.cliente.fase != Fase::Dentro || !self.tem_cena {
            return;
        }
        let mut passo = local.clone();
        passo.seq = self.seq;
        self.enviadas.push_back(passo);
        if self.enviadas.len() > REPETIDAS {
            self.enviadas.pop_front();
        }
        let pacote = DoCliente::Entradas(self.enviadas.iter().cloned().collect());
        self.cliente.enviar(&pacote, Canal::Solto);
    }

    /// O número da entrada que o passo que começa vai usar.
    pub fn proximo_seq(&mut self) -> u32 {
        self.seq = self.seq.wrapping_add(1).max(1);
        self.seq
    }

    /// Quais objetos esta máquina move na hora.
    pub fn prevejo(&self, rede: &NaRede) -> bool {
        rede.prever && rede.dono == self.cliente.id
    }
}
