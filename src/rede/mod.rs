//! Multiplayer no jogo: a sessão (hospedando ou seguindo), o que os scripts
//! pedem e a numeração dos objetos sincronizados. O transporte, as salas e o
//! protocolo ficam em `chronos_rede`.

pub mod anfitriao;
pub mod comp;
pub mod pontas;
pub mod seguidor;
#[cfg(test)]
mod testes;

use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
};

use bevy::{ecs::system::SystemParam, prelude::*};
use chronos_rede::{
    Canal,
    cliente::Cliente,
    protocolo::{DoCliente, DoServidor, EntradaDoPasso},
    sala::{ConfigDaSala, Sala},
    transporte::Controle,
};

use crate::{
    cena::{ArquivoDaCena, NaCena},
    config::ConfigDoProjeto,
    console::Console,
    fisica::Mundo,
    jogo::{FimDoPasso, Jogo, Passo, PassoDoJogo},
    projeto::Projeto,
    scripts::{
        DeFora, Entrada, Pedido, Scripts, mira_da_rede,
        rede::{Hospedagem, Para, PedidoDeRede, VistaDaRede, para_dinamico},
    },
};
use anfitriao::Anfitriao;
use comp::{IdDeRede, MundoDaRede, NaRede, Partida};
use seguidor::Seguidor;

/// O que os scripts pediram à rede e os comandos deste passo.
#[derive(Resource, Default)]
pub struct FilaDaRede {
    pub pedidos: Vec<PedidoDeRede>,
    pub local: EntradaDoPasso,
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PassoDaRede;

enum Sessao {
    Nenhuma,
    Anfitriao(Box<Anfitriao>),
    Seguidor(Box<Seguidor>),
}

type Achadas = Arc<Mutex<Option<Vec<(String, String, u8, u8, bool)>>>>;

#[derive(Resource)]
pub struct Rede {
    sessao: Sessao,
    /// Atraso e perda simulados, e o tráfego.
    pub controle: Controle,
    meu_nome: String,
    procura: Option<Achadas>,
    partida_feita: bool,
}

impl Default for Rede {
    fn default() -> Self {
        Self {
            sessao: Sessao::Nenhuma,
            controle: Controle::default(),
            meu_nome: "Jogador".into(),
            procura: None,
            partida_feita: false,
        }
    }
}

impl Rede {
    /// Porta e impressão do certificado, para montar o convite.
    pub fn convite(&self) -> Option<(u16, String)> {
        match &self.sessao {
            Sessao::Anfitriao(a) => Some((a.porta, chronos_rede::hex(&a.impressao))),
            _ => None,
        }
    }

    pub fn encerrar(&mut self, motivo: &str) {
        match std::mem::replace(&mut self.sessao, Sessao::Nenhuma) {
            Sessao::Anfitriao(mut a) => a.sala.encerrar(motivo),
            Sessao::Seguidor(mut s) => s.cliente.sair(),
            Sessao::Nenhuma => {}
        }
    }

    /// Para os testes, que ligam as duas pontas em memória.
    #[cfg(test)]
    pub fn hospedar_em(
        &mut self,
        ponta: Box<dyn chronos_rede::Ponta>,
        config: ConfigDaSala,
        local: bool,
    ) {
        let mut sala = Sala::nova(ponta, config);
        let eu = if local {
            sala.entrar_local("Anfitrião").unwrap_or(0)
        } else {
            0
        };
        self.sessao = Sessao::Anfitriao(Box::new(Anfitriao::novo(sala, eu, 0, [0; 32], None, 0)));
    }

    #[cfg(test)]
    pub fn seguir(&mut self, cliente: Cliente) {
        self.sessao = Sessao::Seguidor(Box::new(Seguidor::novo(cliente)));
    }
}

type Objetos<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static NaCena,
        &'static Name,
        &'static mut Transform,
        Option<&'static IdDeRede>,
        Option<&'static mut NaRede>,
    ),
>;

#[derive(SystemParam)]
pub struct Ambiente<'w, 's> {
    pub jogo: ResMut<'w, Jogo>,
    pub passo: Res<'w, Passo>,
    tempo: Res<'w, Time<Real>>,
    pub scripts: ResMut<'w, Scripts>,
    pub console: ResMut<'w, Console>,
    pub mundo: ResMut<'w, Mundo>,
    pub mundo_da_rede: ResMut<'w, MundoDaRede>,
    fila: ResMut<'w, FilaDaRede>,
    pub config: Option<Res<'w, ConfigDoProjeto>>,
    pub projeto: Res<'w, Projeto>,
    arquivo: Option<Res<'w, ArquivoDaCena>>,
    partida: Option<Res<'w, Partida>>,
    pub commands: Commands<'w, 's>,
    pub objetos: Objetos<'w, 's>,
}

impl Ambiente<'_, '_> {
    /// A cena que está no Play, relativa a `assets/`.
    pub fn cena_atual(&self) -> String {
        self.jogo
            .cena_do_play
            .clone()
            .or_else(|| {
                let arquivo = self.arquivo.as_ref()?;
                Some(self.projeto.relativo(&arquivo.caminho))
            })
            .unwrap_or_default()
    }
}

/// O que identifica a versão do jogo: cenas, prefabs, scripts, ações e a versão
/// da engine. Quem difere não entra.
pub fn versao_do_jogo(projeto: &Projeto, config: &ConfigDoProjeto) -> [u8; 32] {
    let mut arquivos = Vec::new();
    for pasta in ["cenas", "prefabs", "scripts"] {
        for caminho in crate::arquivos::listar_arquivos_em(&projeto.raiz.join(pasta)) {
            let nome = projeto.relativo(&caminho).replace('\\', "/");
            if nome.ends_with(".ron") || nome.ends_with(".rhai") {
                let texto = crate::arquivos::ler_texto(&caminho).unwrap_or_default();
                // O Git no Windows pode trocar o fim de linha.
                arquivos.push((nome, texto.replace("\r\n", "\n")));
            }
        }
    }
    arquivos.sort();
    let acoes: Vec<&str> = config.acoes.iter().map(|a| a.nome.as_str()).collect();
    let acoes = acoes.join("\n");
    let mut partes: Vec<&[u8]> = vec![
        env!("CARGO_PKG_VERSION").as_bytes(),
        config.nome.as_bytes(),
        acoes.as_bytes(),
    ];
    for (nome, texto) in &arquivos {
        partes.push(nome.as_bytes());
        partes.push(texto.as_bytes());
    }
    chronos_rede::sha256(&partes)
}

fn falhar(a: &mut Ambiente, erro: String) {
    a.console.escrever(format!("Rede: {erro}"));
    a.scripts.rede(|r| r.erro = erro.clone());
    a.scripts.pedir(Pedido::DaRede {
        funcao: "ao_desconectar",
        args: vec![erro.into()],
    });
}

/// Volta a vista ao estado sem sessão, sem perder o estado que os scripts
/// guardaram.
fn limpar_vista(scripts: &Scripts, erro: String) {
    scripts.rede(|r| {
        *r = VistaDaRede {
            estado: std::mem::take(&mut r.estado),
            privados: std::mem::take(&mut r.privados),
            salas: std::mem::take(&mut r.salas),
            erro,
            ..Default::default()
        }
    });
}

fn soltar(a: &mut Ambiente, motivo: String) {
    a.mundo_da_rede.cliente = false;
    a.mundo.remotos.clear();
    a.mundo.previstos.clear();
    a.scripts.restritos.clear();
    a.scripts.de_fora.clear();
    limpar_vista(&a.scripts, motivo);
}

fn hospedar(rede: &mut Rede, h: Hospedagem, servidor: bool, a: &mut Ambiente) {
    if !matches!(rede.sessao, Sessao::Nenhuma) {
        return;
    }
    let config = a.config.as_deref().cloned().unwrap_or_default();
    let porta = h.porta.unwrap_or(config.rede.porta);
    let encontro = h.encontro.then_some(config.rede.encontro.as_str());
    let (ponta, abertura) = match pontas::para_hospedar(porta, encontro, rede.controle.clone()) {
        Ok(p) => p,
        Err(erro) => return falhar(a, erro),
    };
    let nome = if h.nome.is_empty() {
        config.nome.clone()
    } else {
        h.nome
    };
    let jogo = versao_do_jogo(&a.projeto, &config);
    let com_senha = !h.senha.is_empty();
    let maximo = h
        .maximo
        .unwrap_or(config.rede.max_jogadores)
        .clamp(1, comp::JOGADORES_MAXIMOS);
    let mut sala = Sala::nova(
        ponta,
        ConfigDaSala {
            nome: chronos_rede::protocolo::limpar_nome(&nome),
            senha: h.senha,
            maximo,
            entrar_no_meio: config.rede.entrar_no_meio,
            reconexao: f64::from(config.rede.reconexao),
            jogo,
        },
    );
    let eu = if servidor {
        0
    } else {
        sala.entrar_local(&rede.meu_nome).unwrap_or(0)
    };
    #[allow(unused_mut)]
    let mut anfitriao = Anfitriao::novo(
        sala,
        eu,
        abertura.porta,
        abertura.impressao,
        abertura.codigo,
        a.jogo.cenas_trocadas,
    );
    #[cfg(not(target_arch = "wasm32"))]
    if h.anunciar && abertura.porta != 0 {
        use chronos_rede::descoberta::{Anunciante, Anuncio};
        let anuncio = Anuncio {
            jogo,
            nome: anfitriao.sala.config.nome.clone(),
            jogadores: u8::from(!servidor),
            maximo,
            com_senha,
            porta: abertura.porta,
            impressao: abertura.impressao,
        };
        match Anunciante::abrir(anuncio) {
            Ok(x) => anfitriao.anunciante = Some(x),
            Err(erro) => a.console.escrever(format!("Rede: {erro}")),
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = com_senha;
    a.console.escrever(format!(
        "Rede: sala aberta na porta {}. Convite: <seu endereço>:{}#{}",
        abertura.porta,
        abertura.porta,
        chronos_rede::hex(&abertura.impressao)
    ));
    a.scripts.rede(|r| {
        r.ativa = true;
        r.erro.clear();
    });
    rede.sessao = Sessao::Anfitriao(Box::new(anfitriao));
    a.scripts.pedir(Pedido::DaRede {
        funcao: "ao_conectar",
        args: Vec::new(),
    });
}

fn entrar(rede: &mut Rede, endereco: &str, senha: &str, a: &mut Ambiente) {
    if !matches!(rede.sessao, Sessao::Nenhuma) {
        return;
    }
    let config = a.config.as_deref().cloned().unwrap_or_default();
    let fabrica = match pontas::para_entrar(endereco, &config.rede.encontro, rede.controle.clone())
    {
        Ok(f) => f,
        Err(erro) => return falhar(a, erro),
    };
    let jogo = versao_do_jogo(&a.projeto, &config);
    let cliente = Cliente::novo(fabrica, jogo, &rede.meu_nome, senha);
    a.console
        .escrever(format!("Rede: entrando em {endereco}..."));
    a.scripts.rede(|r| {
        r.ativa = true;
        r.modo = "cliente";
        r.erro.clear();
        r.estado.clear();
        r.privados.clear();
    });
    a.mundo_da_rede.cliente = true;
    rede.sessao = Sessao::Seguidor(Box::new(Seguidor::novo(cliente)));
}

fn enviar_mensagem(
    rede: &mut Rede,
    para: Para,
    nome: String,
    valor: chronos_rede::Valor,
    a: &mut Ambiente,
) {
    let local = |a: &mut Ambiente, de: u8, nome: &str, valor: &chronos_rede::Valor| {
        a.scripts.pedir(Pedido::DaRede {
            funcao: "ao_receber",
            args: vec![
                nome.to_string().into(),
                para_dinamico(valor),
                i64::from(de).into(),
            ],
        });
    };
    match &mut rede.sessao {
        // Sozinho, o anfitrião é esta máquina e o jogador é o 1.
        Sessao::Nenhuma => {
            if matches!(para, Para::Anfitriao | Para::Todos | Para::Jogador(1)) {
                local(a, 1, &nome, &valor);
            }
        }
        Sessao::Anfitriao(h) => {
            let mensagem = DoServidor::Mensagem {
                de: h.eu,
                nome: nome.clone(),
                valor: valor.clone(),
            };
            match para {
                Para::Anfitriao => local(a, h.eu, &nome, &valor),
                Para::Todos => {
                    h.sala.enviar_a_todos(&mensagem, Canal::Confiavel);
                    local(a, h.eu, &nome, &valor);
                }
                Para::Jogador(j) if j == h.eu => local(a, h.eu, &nome, &valor),
                Para::Jogador(j) => h.sala.enviar(j, &mensagem, Canal::Confiavel),
            }
        }
        Sessao::Seguidor(s) => s
            .cliente
            .enviar(&DoCliente::Mensagem { nome, valor }, Canal::Confiavel),
    }
}

fn atender(rede: &mut Rede, pedido: PedidoDeRede, a: &mut Ambiente) {
    match pedido {
        PedidoDeRede::Hospedar(h) => hospedar(rede, h, false, a),
        PedidoDeRede::Entrar { endereco, senha } => entrar(rede, &endereco, &senha, a),
        PedidoDeRede::Sair => {
            if !matches!(rede.sessao, Sessao::Nenhuma) {
                rede.encerrar("o anfitrião saiu");
                soltar(a, String::new());
                a.console.escrever("Rede: saiu.");
            }
        }
        PedidoDeRede::Procurar => procurar(rede, a),
        PedidoDeRede::Pronto(pronto) => match &mut rede.sessao {
            Sessao::Anfitriao(h) => h.sala.definir_pronto(h.eu, pronto),
            Sessao::Seguidor(s) => s
                .cliente
                .enviar(&DoCliente::Pronto(pronto), Canal::Confiavel),
            Sessao::Nenhuma => {}
        },
        PedidoDeRede::MeuNome(nome) => {
            let nome = chronos_rede::protocolo::limpar_nome(&nome);
            if nome.is_empty() {
                return;
            }
            match &mut rede.sessao {
                Sessao::Anfitriao(h) => h.sala.definir_nome(h.eu, &nome),
                Sessao::Seguidor(s) => s
                    .cliente
                    .enviar(&DoCliente::Nome(nome.clone()), Canal::Confiavel),
                Sessao::Nenhuma => {}
            }
            rede.meu_nome = nome;
        }
        PedidoDeRede::Iniciar => match &mut rede.sessao {
            Sessao::Anfitriao(h) => h.iniciar(a),
            Sessao::Nenhuma => a.scripts.pedir(Pedido::DaRede {
                funcao: "ao_iniciar_partida",
                args: Vec::new(),
            }),
            Sessao::Seguidor(_) => {}
        },
        PedidoDeRede::Expulsar(j) => {
            if let Sessao::Anfitriao(h) = &mut rede.sessao
                && j != h.eu
                && h.sala.expulsar(j, "pelo anfitrião")
            {
                a.scripts.pedir(Pedido::DaRede {
                    funcao: "ao_jogador_sair",
                    args: vec![i64::from(j).into()],
                });
            }
        }
        PedidoDeRede::AdicionarBot => {
            if let Sessao::Anfitriao(h) = &mut rede.sessao
                && let Some(j) = h.sala.adicionar_bot()
            {
                a.scripts.pedir(Pedido::DaRede {
                    funcao: "ao_jogador_entrar",
                    args: vec![i64::from(j).into()],
                });
            }
        }
        PedidoDeRede::Dono { objeto, jogador } => {
            let achado = a
                .objetos
                .iter()
                .find(|o| o.2.as_str() == objeto)
                .map(|o| o.0);
            if let Some(entidade) = achado
                && let Ok((.., Some(mut no))) = a.objetos.get_mut(entidade)
            {
                no.dono = jogador;
            }
        }
        PedidoDeRede::Enviar { para, nome, valor } => enviar_mensagem(rede, para, nome, valor, a),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn procurar(rede: &mut Rede, a: &mut Ambiente) {
    if rede.procura.is_some() {
        return;
    }
    let config = a.config.as_deref().cloned().unwrap_or_default();
    let jogo = versao_do_jogo(&a.projeto, &config);
    let achadas: Achadas = Default::default();
    let resultado = achadas.clone();
    std::thread::spawn(move || {
        let salas = chronos_rede::descoberta::procurar(jogo, std::time::Duration::from_secs(1))
            .into_iter()
            .map(|s| {
                let a = &s.anuncio;
                (
                    s.endereco(),
                    a.nome.clone(),
                    a.jogadores,
                    a.maximo,
                    a.com_senha,
                )
            })
            .collect();
        if let Ok(mut r) = resultado.lock() {
            *r = Some(salas);
        }
    });
    rede.procura = Some(achadas);
}

#[cfg(target_arch = "wasm32")]
fn procurar(_: &mut Rede, a: &mut Ambiente) {
    a.console
        .escrever("Rede: o navegador não procura salas na rede local.");
}

/// Antes dos scripts: o que chegou e o que foi pedido.
fn receber(mut rede: ResMut<Rede>, mut a: Ambiente) {
    let rede = &mut *rede;
    if !a.jogo.rodando() {
        if !matches!(rede.sessao, Sessao::Nenhuma) {
            rede.encerrar("o anfitrião parou o jogo");
            a.mundo.remotos.clear();
            a.mundo.previstos.clear();
        }
        rede.partida_feita = false;
        return;
    }
    // No primeiro passo os scripts ainda vão esquecer o Play anterior.
    if a.jogo.comecando() {
        return;
    }
    if !std::mem::replace(&mut rede.partida_feita, true)
        && let Some(partida) = a.partida.as_deref().cloned()
    {
        if let Some(nome) = &partida.apelido {
            rede.meu_nome = nome.clone();
        }
        if let Some(endereco) = &partida.entrar {
            entrar(rede, endereco, &partida.senha, &mut a);
        } else if partida.servidor || partida.hospedar {
            let h = Hospedagem {
                senha: partida.senha.clone(),
                porta: partida.porta,
                encontro: a
                    .config
                    .as_ref()
                    .is_some_and(|c| !c.rede.encontro.is_empty()),
                ..Default::default()
            };
            hospedar(rede, h, partida.servidor, &mut a);
            for _ in 0..partida.bots {
                atender(rede, PedidoDeRede::AdicionarBot, &mut a);
            }
        }
    }
    for pedido in std::mem::take(&mut a.fila.pedidos) {
        atender(rede, pedido, &mut a);
    }
    if let Some(procura) = &rede.procura
        && let Some(salas) = procura.lock().ok().and_then(|mut p| p.take())
    {
        a.scripts.rede(|r| r.salas = salas);
        rede.procura = None;
    }
    let agora = a.tempo.elapsed_secs_f64();
    let acabou = match &mut rede.sessao {
        Sessao::Nenhuma => None,
        Sessao::Anfitriao(h) => {
            h.receber(agora, &mut a);
            None
        }
        Sessao::Seguidor(s) => {
            let fim = s.receber(agora, &mut a);
            if fim.is_none() && a.passo.0.is_some() {
                a.mundo.seq = s.proximo_seq();
            }
            fim
        }
    };
    if let Some(motivo) = acabou {
        rede.sessao = Sessao::Nenhuma;
        soltar(&mut a, motivo.clone());
        falhar(&mut a, motivo);
    }
    preparar_objetos(rede, &mut a);
}

/// Quem manda em cada objeto neste passo.
fn preparar_objetos(rede: &Rede, a: &mut Ambiente) {
    let acoes: Vec<String> = a.config.as_ref().map_or_else(Vec::new, |c| {
        c.acoes.iter().map(|x| x.nome.clone()).collect()
    });
    let ocupadas: BTreeSet<u8> = match &rede.sessao {
        Sessao::Anfitriao(h) => h.sala.info().jogadores.iter().map(|j| j.id).collect(),
        _ => BTreeSet::new(),
    };
    a.scripts.restritos.clear();
    a.scripts.de_fora.clear();
    a.mundo.remotos.clear();
    a.mundo.previstos.clear();
    let mut donos = std::collections::HashMap::new();
    for (entidade, _, nome, _, _, no) in a.objetos.iter() {
        let Some(no) = no else {
            continue;
        };
        donos.insert(nome.to_string(), no.dono);
        match &rede.sessao {
            Sessao::Nenhuma => {}
            Sessao::Anfitriao(h) => {
                if let Some(entrada) = h.entrada_de(no.dono) {
                    a.scripts.de_fora.insert(
                        entidade,
                        DeFora {
                            jogo: Entrada::mapa_remoto(&acoes, &entrada),
                            mira: entrada.mira.and_then(mira_da_rede),
                        },
                    );
                }
                if no.so_com_jogador {
                    let presente = ocupadas.contains(&no.dono);
                    let estado = a.mundo.estados.entry(entidade).or_default();
                    for chave in ["visivel", "colisor_ligado"] {
                        estado.variaveis.insert(chave.into(), presente.into());
                    }
                }
            }
            Sessao::Seguidor(s) => {
                // Antes da cena do anfitrião, vale o jogo local.
                if !a.mundo_da_rede.cliente {
                    continue;
                }
                let previsto = s.prevejo(no);
                a.scripts.restritos.insert(entidade, previsto);
                if previsto {
                    a.mundo.previstos.insert(entidade);
                } else {
                    a.mundo.remotos.insert(entidade);
                }
            }
        }
    }
    a.scripts.rede(|r| r.donos = donos);
}

/// Depois do quadro: numera o que nasceu, nota o que sumiu e envia.
fn enviar(mut rede: ResMut<Rede>, mut a: Ambiente) {
    if !a.jogo.rodando() || a.jogo.comecando() {
        return;
    }
    let mut vivos = BTreeSet::new();
    let mut novos = Vec::new();
    for (entidade, ordem, _, _, id, no) in a.objetos.iter() {
        let id = id.map(|i| i.0).or_else(|| {
            let (&id, c) = a
                .mundo_da_rede
                .criados
                .iter()
                .find(|(_, c)| ordem.0.wrapping_sub(c.primeiro) < c.total)?;
            let id = id + (ordem.0 - c.primeiro);
            novos.push((entidade, id));
            Some(id)
        });
        if let Some(id) = id
            && no.is_some()
        {
            vivos.insert(id);
        }
    }
    for (entidade, id) in novos {
        a.commands.entity(entidade).insert(IdDeRede(id));
    }
    let sumiram: Vec<u32> = a.mundo_da_rede.vivos.difference(&vivos).copied().collect();
    for id in sumiram {
        if a.mundo_da_rede.criados.remove(&id).is_none() && id < comp::PRIMEIRO_ID_CRIADO {
            a.mundo_da_rede.destruidos.insert(id);
        }
    }
    a.mundo_da_rede.vivos = vivos;
    match &mut rede.sessao {
        Sessao::Anfitriao(h) => h.enviar(&mut a),
        Sessao::Seguidor(s) => {
            if a.passo.0.is_some() {
                let local = a.fila.local.clone();
                s.enviar(&local);
            }
        }
        // Sozinho, o estado escrito só avisa os próprios scripts.
        Sessao::Nenhuma => {
            let mudados: Vec<(String, chronos_rede::Valor, &str)> = a.scripts.rede(|r| {
                let mut lista: Vec<_> = std::mem::take(&mut r.mudados)
                    .into_iter()
                    .map(|c| {
                        let v = r.estado.get(&c).cloned().unwrap_or_default();
                        (c, v, "ao_mudar_estado")
                    })
                    .collect();
                for (j, c) in std::mem::take(&mut r.privados_mudados) {
                    if j == 1 {
                        let v = r.privados.get(&j).and_then(|m| m.get(&c)).cloned();
                        lista.push((c, v.unwrap_or_default(), "ao_mudar_privado"));
                    }
                }
                lista
            });
            for (chave, valor, funcao) in mudados {
                a.scripts.pedir(Pedido::DaRede {
                    funcao,
                    args: vec![chave.into(), para_dinamico(&valor)],
                });
            }
        }
    }
}

pub struct RedePlugin;

impl Plugin for RedePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Rede>()
            .init_resource::<FilaDaRede>()
            .init_resource::<MundoDaRede>()
            .add_systems(
                FixedUpdate,
                (
                    receber.in_set(PassoDaRede).before(PassoDoJogo),
                    enviar.after(FimDoPasso),
                ),
            );
    }
}
