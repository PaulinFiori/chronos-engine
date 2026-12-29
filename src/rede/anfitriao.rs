//! O lado de quem manda: recebe os comandos dos jogadores e conta a todos o que
//! mudou.

use std::collections::{BTreeMap, HashMap};

use bevy::prelude::*;
use chronos_rede::{
    Canal, Valor,
    protocolo::{DoServidor, EntradaDoPasso, Mudanca, Pose, Proprio},
    sala::{EventoDaSala, Sala},
};

use super::{
    Ambiente,
    comp::{NaRede, VARIAVEIS_DE_APARENCIA},
    pontas::Codigo,
};
use crate::scripts::{Pedido, rede::para_dinamico, rede::para_valor};

/// Entradas guardadas por jogador antes de descartar as velhas.
const FILA_MAXIMA: usize = 6;
/// Poses por pacote, para caber num datagrama.
const POSES_POR_PACOTE: usize = 18;

#[derive(Default)]
struct Fila {
    passos: BTreeMap<u32, EntradaDoPasso>,
    atual: EntradaDoPasso,
}

impl Fila {
    fn receber(&mut self, passos: Vec<EntradaDoPasso>) {
        for p in passos {
            // Repetidas e atrasadas ficam de fora; um salto absurdo também.
            let adiante = p.seq.wrapping_sub(self.atual.seq);
            if (1..600).contains(&adiante) || self.atual.seq == 0 {
                self.passos.insert(p.seq, p);
            }
        }
    }

    /// A entrada deste passo. Sem nenhuma nova, repete sem os apertos.
    fn avancar(&mut self) {
        let mut herdados = (0, 0);
        while self.passos.len() > FILA_MAXIMA {
            if let Some((_, velho)) = self.passos.pop_first() {
                herdados = (herdados.0 | velho.apertadas, herdados.1 | velho.soltas);
            }
        }
        match self.passos.pop_first() {
            Some((_, mut p)) => {
                p.apertadas |= herdados.0;
                p.soltas |= herdados.1;
                self.atual = p;
            }
            None => {
                self.atual.apertadas = 0;
                self.atual.soltas = 0;
                self.atual.mouse = (0.0, 0.0);
            }
        }
    }
}

pub struct Anfitriao {
    pub sala: Sala,
    pub eu: u8,
    pub servidor: bool,
    pub porta: u16,
    pub impressao: [u8; 32],
    codigo: Option<Codigo>,
    #[cfg(not(target_arch = "wasm32"))]
    pub anunciante: Option<chronos_rede::descoberta::Anunciante>,
    filas: HashMap<u8, Fila>,
    /// Quem acabou de entrar e precisa do mundo inteiro.
    novos: Vec<u8>,
    /// As variáveis como foram mandadas.
    variaveis: HashMap<u32, BTreeMap<String, Valor>>,
    donos: HashMap<u32, u8>,
    anunciados: Vec<u32>,
    cenas: u32,
    passo: u32,
    /// A resposta do encontro já foi escrita no Console.
    codigo_avisado: bool,
}

impl Anfitriao {
    pub fn novo(
        sala: Sala,
        eu: u8,
        porta: u16,
        impressao: [u8; 32],
        codigo: Option<Codigo>,
        cenas: u32,
    ) -> Self {
        Self {
            sala,
            eu,
            servidor: eu == 0,
            porta,
            impressao,
            codigo,
            codigo_avisado: false,
            #[cfg(not(target_arch = "wasm32"))]
            anunciante: None,
            filas: HashMap::new(),
            novos: Vec::new(),
            variaveis: HashMap::new(),
            donos: HashMap::new(),
            anunciados: Vec::new(),
            cenas,
            passo: 0,
        }
    }

    pub fn receber(&mut self, agora: f64, a: &mut Ambiente) {
        let avisar = |a: &mut Ambiente, funcao, args| {
            a.scripts.pedir(Pedido::DaRede { funcao, args });
        };
        for evento in self.sala.atualizar(agora) {
            let j = |id: u8| vec![i64::from(id).into()];
            match evento {
                EventoDaSala::Entrou(id) => {
                    self.novos.push(id);
                    self.filas.remove(&id);
                    a.console.escrever(format!("Rede: jogador {id} entrou."));
                    avisar(a, "ao_jogador_entrar", j(id));
                }
                EventoDaSala::Voltou(id) => {
                    self.novos.push(id);
                    self.filas.remove(&id);
                    a.console.escrever(format!("Rede: jogador {id} voltou."));
                    avisar(a, "ao_jogador_voltar", j(id));
                }
                EventoDaSala::Caiu(id) => {
                    self.filas.remove(&id);
                    a.console.escrever(format!("Rede: jogador {id} caiu."));
                    avisar(a, "ao_jogador_cair", j(id));
                }
                EventoDaSala::Saiu(id) => {
                    self.filas.remove(&id);
                    a.scripts.rede(|r| r.privados.remove(&id));
                    a.console.escrever(format!("Rede: jogador {id} saiu."));
                    avisar(a, "ao_jogador_sair", j(id));
                }
                EventoDaSala::Mensagem { de, nome, valor } => {
                    let args = vec![nome.into(), para_dinamico(&valor), i64::from(de).into()];
                    avisar(a, "ao_receber", args);
                }
                EventoDaSala::Entradas(id, passos) => {
                    self.filas.entry(id).or_default().receber(passos);
                }
                EventoDaSala::Mudou => {}
            }
        }
        if a.passo.0.is_some() {
            for fila in self.filas.values_mut() {
                fila.avancar();
            }
        }
        let info = self.sala.info();
        if self.servidor
            && !info.iniciada
            && a.config
                .as_ref()
                .is_some_and(|c| c.rede.iniciar_quando_prontos)
            && info.jogadores.iter().any(|j| !j.bot)
            && info.jogadores.iter().all(|j| j.pronto && j.conectado)
        {
            self.iniciar(a);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(anunciante) = &self.anunciante {
            anunciante.mudar(info.jogadores.len() as u8);
        }
        let codigo = self
            .codigo
            .as_ref()
            .and_then(|c| c.lock().ok().and_then(|c| c.clone()));
        if !self.codigo_avisado
            && let Some(resposta) = &codigo
        {
            self.codigo_avisado = true;
            a.console.escrever(match resposta {
                Ok(codigo) => format!("Rede: código da sala: {codigo}"),
                Err(erro) => format!("Rede: {erro}"),
            });
        }
        a.scripts.rede(|r| {
            r.ativa = true;
            r.modo = if self.servidor {
                "servidor"
            } else {
                "anfitriao"
            };
            r.conectado = true;
            r.eu = self.eu;
            r.iniciada = info.iniciada;
            r.nome_da_sala = info.nome;
            r.jogadores = info.jogadores;
            match codigo {
                Some(Ok(codigo)) => r.codigo = codigo,
                Some(Err(erro)) => r.erro = erro,
                None => {}
            }
        });
    }

    pub fn iniciar(&mut self, a: &mut Ambiente) {
        if self.sala.iniciar() {
            a.scripts.pedir(Pedido::DaRede {
                funcao: "ao_iniciar_partida",
                args: Vec::new(),
            });
        }
    }

    /// Os comandos de cada jogador viram o `jogo` dos objetos dele.
    pub fn entrada_de(&self, jogador: u8) -> Option<EntradaDoPasso> {
        if jogador == 0 || jogador == self.eu {
            return None;
        }
        // Vaga vazia ou de bot: nada apertado.
        Some(
            self.filas
                .get(&jogador)
                .map_or_else(EntradaDoPasso::default, |f| f.atual.clone()),
        )
    }

    fn visto(&self, jogador: u8) -> u32 {
        self.filas.get(&jogador).map_or(0, |f| f.atual.seq)
    }

    /// Depois do quadro: o que mudou vai para quem já está, e o mundo inteiro
    /// para quem chegou.
    pub fn enviar(&mut self, a: &mut Ambiente) {
        let cena = a.cena_atual();
        if a.jogo.cenas_trocadas != self.cenas {
            self.cenas = a.jogo.cenas_trocadas;
            self.variaveis.clear();
            self.donos.clear();
            self.anunciados.clear();
            self.novos = self.sala.remotos();
        }
        let mut mudancas = Vec::new();
        for (&id, criado) in &a.mundo_da_rede.criados {
            if !self.anunciados.contains(&id) && a.mundo_da_rede.vivos.contains(&id) {
                self.anunciados.push(id);
                mudancas.push(Mudanca::Criar {
                    id,
                    arquivo: criado.arquivo.clone(),
                    nome: criado.nome.clone(),
                    posicao: criado.posicao.into(),
                });
            }
        }
        let antigos: Vec<u32> = self
            .donos
            .keys()
            .filter(|id| !a.mundo_da_rede.vivos.contains(id))
            .copied()
            .collect();
        for id in antigos {
            self.donos.remove(&id);
            self.variaveis.remove(&id);
            self.anunciados.retain(|a| *a != id);
            mudancas.push(Mudanca::Destruir(id));
        }
        let mut poses = Vec::new();
        let mut proprios: BTreeMap<u8, Vec<Proprio>> = BTreeMap::new();
        for (entidade, _, _, transform, id, rede) in a.objetos.iter() {
            let (Some(id), Some(rede)) = (id, rede) else {
                continue;
            };
            let id = id.0;
            if self.donos.insert(id, rede.dono) != Some(rede.dono) {
                mudancas.push(Mudanca::Dono {
                    id,
                    dono: rede.dono,
                });
            }
            let estado = a.mundo.estados.get(&entidade);
            if let Some(estado) = estado {
                let enviadas = self.variaveis.entry(id).or_default();
                let mut novas = Vec::new();
                for nome in nomes_sincronizados(rede) {
                    let valor = estado.variaveis.get(nome).map_or(Valor::Nada, para_valor);
                    if valor != Valor::Nada && enviadas.get(nome) != Some(&valor) {
                        enviadas.insert(nome.to_string(), valor.clone());
                        novas.push((nome.to_string(), valor));
                    }
                }
                if !novas.is_empty() {
                    mudancas.push(Mudanca::Variaveis { id, valores: novas });
                }
            }
            if rede.posicao {
                poses.push(Pose {
                    id,
                    posicao: transform.translation.into(),
                    rotacao: transform.rotation.into(),
                    animacao: estado
                        .filter(|e| rede.animacao && !e.animacao.is_empty())
                        .map(|e| (e.animacao.clone(), e.quadro_da_animacao.max(0) as u32)),
                });
            }
            if rede.prever && rede.dono != 0 && rede.dono != self.eu {
                proprios.entry(rede.dono).or_default().push(Proprio {
                    id,
                    posicao: transform.translation.into(),
                    velocidade: estado.map_or(Vec3::ZERO, |e| e.velocidade).into(),
                    no_chao: estado.is_some_and(|e| e.no_chao),
                });
            }
        }
        // Estado compartilhado e privado escritos neste quadro.
        let eu = self.eu;
        let (estado, privados) = a.scripts.rede(|r| {
            let estado: Vec<_> = std::mem::take(&mut r.mudados)
                .into_iter()
                .map(|c| {
                    let v = r.estado.get(&c).cloned().unwrap_or_default();
                    (c, v)
                })
                .collect();
            let privados: Vec<_> = std::mem::take(&mut r.privados_mudados)
                .into_iter()
                .map(|(j, c)| {
                    let v = r
                        .privados
                        .get(&j)
                        .and_then(|m| m.get(&c))
                        .cloned()
                        .unwrap_or_default();
                    (j, c, v)
                })
                .collect();
            (estado, privados)
        });
        for (chave, valor) in &estado {
            a.scripts.pedir(Pedido::DaRede {
                funcao: "ao_mudar_estado",
                args: vec![chave.clone().into(), para_dinamico(valor)],
            });
        }
        mudancas.extend(
            estado
                .into_iter()
                .map(|(chave, valor)| Mudanca::Estado { chave, valor }),
        );

        let prontos: Vec<u8> = self
            .sala
            .remotos()
            .into_iter()
            .filter(|j| !self.novos.contains(j))
            .collect();
        if !mudancas.is_empty() {
            let mensagem = DoServidor::Mudancas(mudancas);
            for &j in &prontos {
                self.sala.enviar(j, &mensagem, Canal::Confiavel);
            }
        }
        for (j, chave, valor) in privados {
            if j == eu {
                a.scripts.pedir(Pedido::DaRede {
                    funcao: "ao_mudar_privado",
                    args: vec![chave.into(), para_dinamico(&valor)],
                });
            } else if prontos.contains(&j) {
                let m = DoServidor::Mudancas(vec![Mudanca::Privado { chave, valor }]);
                self.sala.enviar(j, &m, Canal::Confiavel);
            }
        }
        for j in std::mem::take(&mut self.novos) {
            self.mundo_inteiro(j, &cena, a);
        }

        let taxa = a.config.as_ref().map_or(20, |c| c.rede.taxa).clamp(1, 60);
        if a.passo.0.is_none() {
            return;
        }
        self.passo += 1;
        if !self.passo.is_multiple_of(u32::from(60 / taxa)) {
            return;
        }
        for j in prontos {
            let mut meus = proprios.remove(&j).unwrap_or_default();
            let visto = self.visto(j);
            let pacotes = poses.len().div_ceil(POSES_POR_PACOTE).max(1);
            for i in 0..pacotes {
                let fim = poses.len().min((i + 1) * POSES_POR_PACOTE);
                let retrato = DoServidor::Retrato {
                    passo: self.passo,
                    visto,
                    escala: a.jogo.escala_do_tempo,
                    poses: poses[i * POSES_POR_PACOTE..fim].to_vec(),
                    proprios: std::mem::take(&mut meus),
                };
                self.sala.enviar(j, &retrato, Canal::Solto);
            }
        }
    }

    fn mundo_inteiro(&mut self, jogador: u8, cena: &str, a: &mut Ambiente) {
        let base = a.mundo_da_rede.base;
        self.sala.enviar(
            jogador,
            &DoServidor::Cena {
                arquivo: cena.to_string(),
                base,
            },
            Canal::Confiavel,
        );
        let mut mudancas = Vec::new();
        for (&id, c) in &a.mundo_da_rede.criados {
            if self.anunciados.contains(&id) {
                mudancas.push(Mudanca::Criar {
                    id,
                    arquivo: c.arquivo.clone(),
                    nome: c.nome.clone(),
                    posicao: c.posicao.into(),
                });
            }
        }
        mudancas.extend(
            a.mundo_da_rede
                .destruidos
                .iter()
                .map(|id| Mudanca::Destruir(*id)),
        );
        mudancas.extend(
            self.donos
                .iter()
                .map(|(&id, &dono)| Mudanca::Dono { id, dono }),
        );
        mudancas.extend(self.variaveis.iter().map(|(&id, v)| Mudanca::Variaveis {
            id,
            valores: v.iter().map(|(n, v)| (n.clone(), v.clone())).collect(),
        }));
        a.scripts.rede(|r| {
            mudancas.extend(r.estado.iter().map(|(c, v)| Mudanca::Estado {
                chave: c.clone(),
                valor: v.clone(),
            }));
            mudancas.extend(
                r.privados
                    .get(&jogador)
                    .into_iter()
                    .flatten()
                    .map(|(c, v)| Mudanca::Privado {
                        chave: c.clone(),
                        valor: v.clone(),
                    }),
            );
        });
        self.sala
            .enviar(jogador, &DoServidor::Mudancas(mudancas), Canal::Confiavel);
        if self.sala.iniciada {
            self.sala
                .enviar(jogador, &DoServidor::PartidaIniciada, Canal::Confiavel);
        }
    }
}

fn nomes_sincronizados(rede: &NaRede) -> impl Iterator<Item = &str> {
    VARIAVEIS_DE_APARENCIA
        .into_iter()
        .chain(rede.variaveis.iter().map(String::as_str))
}
