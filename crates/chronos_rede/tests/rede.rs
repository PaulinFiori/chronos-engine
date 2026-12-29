//! Sala e clientes no mesmo processo: entrada, senha, versão, limites, atraso,
//! perda, pacote inválido, queda e volta; e os transportes de verdade no
//! localhost.

use chronos_rede::{
    Canal, Evento, Ponta, Valor,
    cliente::{Cliente, EventoDoCliente, Fabrica, Fase},
    encontro::{AnfitriaoPeloEncontro, ConvidadoPeloEncontro, Encontro},
    memoria::Memoria,
    protocolo::{DoCliente, DoServidor, escrever},
    quic,
    sala::{ConfigDaSala, EventoDaSala, Sala},
    transporte::{Condicao, Controle, Simulada},
    ws,
};

fn fabrica(memoria: &Memoria, controle: &Controle) -> Fabrica {
    let (memoria, controle) = (memoria.clone(), controle.clone());
    Box::new(move || {
        Ok(Box::new(Simulada::nova(
            Box::new(memoria.conectar()),
            controle.clone(),
        )))
    })
}

struct Mesa {
    sala: Sala,
    clientes: Vec<Cliente>,
    agora: f64,
    da_sala: Vec<EventoDaSala>,
    dos_clientes: Vec<Vec<EventoDoCliente>>,
}

impl Mesa {
    fn nova(ponta: Box<dyn Ponta>, config: ConfigDaSala) -> Self {
        Self {
            sala: Sala::nova(ponta, config),
            clientes: Vec::new(),
            agora: 0.0,
            da_sala: Vec::new(),
            dos_clientes: Vec::new(),
        }
    }

    fn entrar(&mut self, fabrica: Fabrica, senha: &str, nome: &str) -> usize {
        self.clientes
            .push(Cliente::novo(fabrica, [0; 32], nome, senha));
        self.dos_clientes.push(Vec::new());
        self.clientes.len() - 1
    }

    fn passar(&mut self, segundos: f64) {
        let fim = self.agora + segundos;
        while self.agora < fim {
            self.agora += 1.0 / 60.0;
            self.da_sala.extend(self.sala.atualizar(self.agora));
            for (i, c) in self.clientes.iter_mut().enumerate() {
                let novos = c.atualizar(self.agora);
                self.dos_clientes[i].extend(novos);
            }
        }
    }

    /// Com sockets de verdade o relógio precisa andar junto.
    fn passar_de_verdade(&mut self, ate: impl Fn(&Self) -> bool) {
        for _ in 0..600 {
            self.passar(1.0 / 60.0);
            if ate(self) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("não aconteceu a tempo: {:?}", self.dos_clientes);
    }

    fn acabou(&self, i: usize) -> Option<&str> {
        self.dos_clientes[i].iter().find_map(|e| match e {
            EventoDoCliente::Acabou(m) => Some(m.as_str()),
            _ => None,
        })
    }

    fn mensagens(&self) -> Vec<(u8, String)> {
        self.da_sala
            .iter()
            .filter_map(|e| match e {
                EventoDaSala::Mensagem { de, nome, .. } => Some((*de, nome.clone())),
                _ => None,
            })
            .collect()
    }
}

fn config(senha: &str, maximo: u8) -> ConfigDaSala {
    ConfigDaSala {
        senha: senha.into(),
        maximo,
        ..Default::default()
    }
}

fn mensagem(nome: &str) -> DoCliente {
    DoCliente::Mensagem {
        nome: nome.into(),
        valor: Valor::Inteiro(1),
    }
}

#[test]
fn entra_conversa_e_a_sala_enche() {
    let memoria = Memoria::default();
    let limpo = Controle::default();
    let mut mesa = Mesa::nova(Box::new(memoria.servidor()), config("abc", 2));
    let a = mesa.entrar(fabrica(&memoria, &limpo), "abc", "Ana");
    mesa.passar(0.2);
    assert_eq!(mesa.clientes[a].fase, Fase::Dentro);
    assert_eq!(mesa.clientes[a].id, 1);
    let errado = mesa.entrar(fabrica(&memoria, &limpo), "x", "Eva");
    mesa.passar(0.2);
    assert_eq!(mesa.acabou(errado), Some("senha errada"));
    let b = mesa.entrar(fabrica(&memoria, &limpo), "abc", "Beto");
    mesa.passar(0.2);
    assert_eq!(mesa.clientes[b].id, 2);
    let cheio = mesa.entrar(fabrica(&memoria, &limpo), "abc", "Caio");
    mesa.passar(0.2);
    assert_eq!(mesa.acabou(cheio), Some("a sala está cheia"));
    mesa.clientes[a].enviar(&mensagem("oi"), Canal::Confiavel);
    mesa.passar(0.1);
    assert_eq!(mesa.mensagens(), [(1, "oi".to_string())]);
    assert!(mesa.sala.expulsar(2, "teste"));
    mesa.passar(0.2);
    assert_eq!(mesa.acabou(b), Some("expulso: teste"));
    mesa.sala.encerrar("o anfitrião saiu");
    mesa.passar(0.2);
    assert_eq!(mesa.acabou(a), Some("o anfitrião saiu"));
}

#[test]
fn outra_versao_do_jogo_nao_entra() {
    let memoria = Memoria::default();
    let mut c = config("", 4);
    c.jogo = [7; 32];
    let mut mesa = Mesa::nova(Box::new(memoria.servidor()), c);
    let a = mesa.entrar(fabrica(&memoria, &Controle::default()), "", "Ana");
    mesa.passar(0.2);
    assert_eq!(mesa.acabou(a), Some("a versão do jogo é diferente"));
}

#[test]
fn com_atraso_e_perda_o_confiavel_chega_em_ordem() {
    let memoria = Memoria::default();
    let ruim = Controle::default();
    ruim.mudar(Condicao {
        atraso_ms: 80.0,
        variacao_ms: 40.0,
        perda: 0.3,
    });
    let mut mesa = Mesa::nova(Box::new(memoria.servidor()), config("", 4));
    let a = mesa.entrar(fabrica(&memoria, &ruim), "", "Ana");
    mesa.passar(6.0);
    assert_eq!(mesa.clientes[a].fase, Fase::Dentro);
    assert!(
        mesa.clientes[a].ping_ms >= 150,
        "{}",
        mesa.clientes[a].ping_ms
    );
    for i in 0..30 {
        mesa.clientes[a].enviar(&mensagem(&i.to_string()), Canal::Confiavel);
        mesa.passar(0.02);
    }
    mesa.passar(3.0);
    let nomes: Vec<_> = mesa.mensagens().into_iter().map(|m| m.1).collect();
    assert_eq!(nomes, (0..30).map(|i| i.to_string()).collect::<Vec<_>>());
}

#[test]
fn caiu_e_voltou_para_a_mesma_vaga() {
    let memoria = Memoria::default();
    let limpo = Controle::default();
    let mut mesa = Mesa::nova(Box::new(memoria.servidor()), config("", 4));
    let a = mesa.entrar(fabrica(&memoria, &limpo), "", "Ana");
    let _b = mesa.entrar(fabrica(&memoria, &limpo), "", "Beto");
    mesa.passar(0.3);
    let vaga = mesa.clientes[a].id;
    memoria.derrubar(0);
    mesa.passar(0.1);
    assert!(mesa.da_sala.contains(&EventoDaSala::Caiu(vaga)));
    assert_eq!(mesa.clientes[a].fase, Fase::Voltando);
    mesa.passar(4.0);
    assert!(mesa.da_sala.contains(&EventoDaSala::Voltou(vaga)));
    assert_eq!(mesa.clientes[a].id, vaga);
    assert_eq!(mesa.sala.info().jogadores.len(), 2);
}

#[test]
fn a_vaga_de_quem_nao_volta_fica_livre_e_o_bot_cede_o_lugar() {
    let memoria = Memoria::default();
    let limpo = Controle::default();
    let mut c = config("", 2);
    c.reconexao = 1.0;
    let mut mesa = Mesa::nova(Box::new(memoria.servidor()), c);
    assert_eq!(mesa.sala.entrar_local("Dono"), Some(1));
    assert_eq!(mesa.sala.adicionar_bot(), Some(2));
    let a = mesa.entrar(fabrica(&memoria, &limpo), "", "Ana");
    mesa.passar(0.3);
    assert_eq!(mesa.clientes[a].id, 2);
    assert!(!mesa.sala.info().jogadores[1].bot);
    mesa.clientes[a].fase = Fase::Fora;
    memoria.derrubar(0);
    mesa.passar(2.0);
    assert!(mesa.da_sala.contains(&EventoDaSala::Saiu(2)));
    assert_eq!(mesa.sala.info().jogadores.len(), 1);
}

#[test]
fn pacote_invalido_e_enxurrada() {
    let memoria = Memoria::default();
    let mut mesa = Mesa::nova(Box::new(memoria.servidor()), config("", 4));
    // Lixo antes de se apresentar: desligado.
    let mut cru = memoria.conectar();
    cru.enviar(0, Canal::Confiavel, vec![255; 50]);
    mesa.passar(0.1);
    assert!(
        cru.eventos(0.0)
            .iter()
            .any(|e| matches!(e, Evento::Caiu(..)))
    );
    let a = mesa.entrar(fabrica(&memoria, &Controle::default()), "", "Ana");
    mesa.passar(0.3);
    // Uma enxurrada: o excesso é descartado e, insistindo, sai.
    for _ in 0..1000 {
        mesa.clientes[a].enviar(&mensagem("x"), Canal::Confiavel);
    }
    mesa.passar(0.2);
    assert!(mesa.mensagens().len() <= 160, "{}", mesa.mensagens().len());
    assert!(mesa.acabou(a).is_some_and(|m| m.starts_with("expulso")));
    // Pacote grande demais nem é lido.
    let grande = DoCliente::Nome("a".repeat(100_000));
    assert!(escrever(&grande).len() > chronos_rede::protocolo::MAXIMO_DO_CLIENTE);
}

fn local() -> std::net::SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}

#[test]
fn quic_no_localhost_confere_a_impressao() {
    let identidade = quic::Identidade::nova().unwrap();
    let servidor = quic::servidor(local(), &identidade).unwrap();
    let porta = servidor.endereco.unwrap().port();
    let impressao = identidade.impressao();
    let mut mesa = Mesa::nova(Box::new(servidor), config("s", 4));
    let com =
        |v| -> Fabrica { Box::new(move || Ok(Box::new(quic::cliente("127.0.0.1", porta, v)?))) };
    let a = mesa.entrar(com(quic::Verificacao::Impressao(impressao)), "s", "Ana");
    mesa.passar_de_verdade(|m| m.clientes[a].fase == Fase::Dentro);
    mesa.clientes[a].enviar(&mensagem("solta"), Canal::Solto);
    mesa.clientes[a].enviar(&mensagem("certa"), Canal::Confiavel);
    mesa.passar_de_verdade(|m| m.mensagens().len() == 2);
    mesa.sala
        .enviar(1, &DoServidor::PartidaIniciada, Canal::Confiavel);
    mesa.passar_de_verdade(|m| {
        m.dos_clientes[a].contains(&EventoDoCliente::Recebido(DoServidor::PartidaIniciada))
    });
    let falso = mesa.entrar(com(quic::Verificacao::Impressao([1; 32])), "s", "Eva");
    mesa.passar_de_verdade(|m| m.acabou(falso).is_some());
}

#[test]
fn websocket_no_localhost() {
    let servidor = ws::servidor(local(), None).unwrap();
    let url = format!("ws://{}", servidor.endereco.unwrap());
    let mut mesa = Mesa::nova(Box::new(servidor), config("", 4));
    let a = mesa.entrar(
        Box::new(move || Ok(Box::new(ws::cliente(&url)?))),
        "",
        "Ana",
    );
    mesa.passar_de_verdade(|m| m.clientes[a].fase == Fase::Dentro);
    mesa.clientes[a].enviar(&mensagem("oi"), Canal::Solto);
    mesa.passar_de_verdade(|m| m.mensagens().len() == 1);
    mesa.clientes[a].sair();
    mesa.passar_de_verdade(|m| m.sala.info().jogadores.is_empty());
}

#[test]
fn ws_sem_criptografia_fora_da_rede_local_e_recusado() {
    let mut ponta = ws::cliente("ws://8.8.8.8:41800").unwrap();
    for _ in 0..200 {
        if let Some(Evento::Caiu(_, motivo)) = ponta.eventos(0.0).first() {
            assert!(motivo.contains("wss://"), "{motivo}");
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("não recusou");
}

#[test]
fn pelo_encontro_com_codigo() {
    let para_o_encontro = Memoria::default();
    let mut encontro = Encontro::novo(Box::new(para_o_encontro.servidor()));
    let anfitriao = AnfitriaoPeloEncontro::novo(Box::new(para_o_encontro.conectar()));
    let codigo = anfitriao.codigo.clone();
    let mut mesa = Mesa::nova(Box::new(anfitriao), config("", 4));
    for _ in 0..5 {
        mesa.passar(0.05);
        encontro.atualizar(mesa.agora);
    }
    let codigo = codigo.lock().unwrap().clone().unwrap().unwrap();
    assert_eq!(codigo.len(), 6);
    let memoria = para_o_encontro.clone();
    let a = mesa.entrar(
        Box::new(move || {
            Ok(Box::new(ConvidadoPeloEncontro::novo(
                Box::new(memoria.conectar()),
                &codigo,
            )))
        }),
        "",
        "Ana",
    );
    for _ in 0..40 {
        mesa.passar(1.0 / 60.0);
        encontro.atualizar(mesa.agora);
    }
    assert_eq!(mesa.clientes[a].fase, Fase::Dentro);
    assert_eq!(encontro.salas(), 1);
}
