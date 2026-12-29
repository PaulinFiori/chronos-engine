//! Roda as operações em outra thread, uma por vez, e guarda o último retrato do
//! repositório para a interface desenhar sem esperar.

use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

use super::{
    ArquivoAlterado, CommitResumo, EstadoDoRepositorio, Ramo, ResultadoOperacao, TipoDeProvedor,
    TravaDeArquivo, detectar, git::Git, plastic::Plastic, provedor,
};

const COMMITS_NO_HISTORICO: usize = 50;

#[derive(Debug, Clone)]
pub enum Operacao {
    /// Só os arquivos e o ramo.
    Status,
    /// Também histórico, ramos, remoto e travas.
    Atualizar,
    IniciarGit {
        remoto: String,
    },
    IniciarPlastic {
        repositorio: String,
        criar: bool,
    },
    Diff(ArquivoAlterado),
    Commit {
        mensagem: String,
        arquivos: Vec<String>,
    },
    Reverter(ArquivoAlterado),
    CriarRamo(String),
    TrocarRamo(String),
    Baixar,
    Enviar,
    Buscar,
    DefinirRemoto(String),
    Travar(String),
    Destravar(String),
}

impl Operacao {
    /// Muda arquivos do projeto: o editor espera e depois relê.
    pub fn mexe_no_disco(&self) -> bool {
        matches!(
            self,
            Self::Reverter(_) | Self::CriarRamo(_) | Self::TrocarRamo(_) | Self::Baixar
        )
    }

    pub fn descricao(&self) -> &'static str {
        match self {
            Self::Status | Self::Atualizar => "Atualizando",
            Self::IniciarGit { .. } | Self::IniciarPlastic { .. } => "Iniciando",
            Self::Diff(_) => "Lendo as diferenças",
            Self::Commit { .. } => "Gravando o commit",
            Self::Reverter(_) => "Revertendo",
            Self::CriarRamo(_) => "Criando o ramo",
            Self::TrocarRamo(_) => "Trocando de ramo",
            Self::Baixar => "Baixando do servidor",
            Self::Enviar => "Enviando",
            Self::Buscar => "Buscando no servidor",
            Self::DefinirRemoto(_) => "Configurando o remoto",
            Self::Travar(_) => "Travando",
            Self::Destravar(_) => "Destravando",
        }
    }
}

/// Como o repositório estava na última consulta.
#[derive(Debug, Clone, Default)]
pub struct Retrato {
    pub tipo: Option<TipoDeProvedor>,
    pub estado: Option<EstadoDoRepositorio>,
    pub historico: Vec<CommitResumo>,
    pub ramos: Vec<Ramo>,
    pub travas: Vec<TravaDeArquivo>,
    pub remoto: Option<String>,
    /// Por que não deu para ler (CLI ausente, por exemplo).
    pub erro: Option<String>,
}

pub struct Concluida {
    pub operacao: Operacao,
    pub resultado: ResultadoOperacao,
    /// Arquivo e texto, na operação de diff.
    pub diff: Option<(String, String)>,
}

struct Resposta {
    retrato: Retrato,
    /// Só o estado foi lido: o resto do retrato anterior continua valendo.
    parcial: bool,
    concluida: Option<Concluida>,
}

#[derive(Default)]
pub struct Gerente {
    pasta: PathBuf,
    canal: Option<Mutex<Receiver<Resposta>>>,
    em_andamento: Option<Operacao>,
    /// Uma atualização pedida enquanto outra operação rodava.
    pendente: Option<Operacao>,
    pub retrato: Retrato,
}

impl Gerente {
    pub fn pasta(&self) -> &Path {
        &self.pasta
    }

    /// Troca de projeto: o retrato antigo não vale.
    pub fn abrir(&mut self, pasta: &Path) {
        if self.pasta != pasta {
            *self = Self {
                pasta: pasta.into(),
                ..Self::default()
            };
            self.pedir(Operacao::Atualizar);
        }
    }

    pub fn ocupado(&self) -> Option<&Operacao> {
        self.em_andamento.as_ref()
    }

    pub fn mexendo_no_disco(&self) -> bool {
        self.ocupado().is_some_and(Operacao::mexe_no_disco)
    }

    /// Começa uma operação. Ocupado, só as atualizações ficam para depois;
    /// o resto é recusado.
    pub fn pedir(&mut self, operacao: Operacao) -> bool {
        if self.pasta.as_os_str().is_empty() {
            return false;
        }
        if self.em_andamento.is_some() {
            let atualiza = matches!(operacao, Operacao::Status | Operacao::Atualizar);
            // A completa vale mais que a parcial.
            if atualiza && !matches!(self.pendente, Some(Operacao::Atualizar)) {
                self.pendente = Some(operacao);
            }
            return atualiza;
        }
        let (envio, recebimento) = mpsc::channel();
        let pasta = self.pasta.clone();
        self.em_andamento = Some(operacao.clone());
        self.canal = Some(Mutex::new(recebimento));
        thread::spawn(move || {
            let _ = envio.send(executar(&pasta, operacao));
        });
        true
    }

    /// Recolhe o que terminou. Chamado a cada quadro.
    pub fn receber(&mut self) -> Option<Concluida> {
        let recebido = self.canal.as_ref()?.lock().ok()?.try_recv();
        let resposta = match recebido {
            Ok(resposta) => Some(resposta),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => None,
        };
        self.canal = None;
        let operacao = self.em_andamento.take();
        let concluida = match resposta {
            Some(resposta) => {
                let mut novo = resposta.retrato;
                if resposta.parcial && novo.tipo == self.retrato.tipo {
                    let antigo = std::mem::take(&mut self.retrato);
                    novo.historico = antigo.historico;
                    novo.ramos = antigo.ramos;
                    novo.travas = antigo.travas;
                    novo.remoto = antigo.remoto;
                }
                self.retrato = novo;
                resposta.concluida
            }
            None => operacao.map(|operacao| Concluida {
                operacao,
                resultado: ResultadoOperacao::de(Err("a operação parou no meio".into()), true),
                diff: None,
            }),
        };
        if let Some(pendente) = self.pendente.take() {
            self.pedir(pendente);
        }
        concluida
    }
}

fn executar(pasta: &Path, operacao: Operacao) -> Resposta {
    let parcial = matches!(operacao, Operacao::Status | Operacao::Diff(_));
    let concluida = match &operacao {
        Operacao::Status | Operacao::Atualizar => None,
        _ => {
            let mut diff = None;
            let resultado = rodar(pasta, &operacao, &mut diff);
            let mexe = operacao.mexe_no_disco();
            Some(Concluida {
                resultado: ResultadoOperacao::de(resultado, mexe),
                operacao,
                diff,
            })
        }
    };
    Resposta {
        retrato: retratar(pasta, parcial),
        parcial,
        concluida,
    }
}

fn rodar(
    pasta: &Path,
    operacao: &Operacao,
    diff: &mut Option<(String, String)>,
) -> Result<String, String> {
    match operacao {
        Operacao::IniciarGit { remoto } => {
            let git = Git::new(pasta);
            let mensagem = git.iniciar()?;
            if !remoto.trim().is_empty() {
                super::Provedor::definir_remoto(&git, remoto)?;
            }
            return Ok(mensagem);
        }
        Operacao::IniciarPlastic { repositorio, criar } => {
            return Plastic::new(pasta).iniciar(repositorio, *criar);
        }
        _ => {}
    }
    let tipo = detectar(pasta).ok_or("o projeto não tem versionamento")?;
    let provedor = provedor(tipo, pasta);
    match operacao {
        Operacao::Diff(arquivo) => {
            *diff = Some((arquivo.caminho.clone(), provedor.diff(arquivo)?));
            Ok(String::new())
        }
        Operacao::Commit { mensagem, arquivos } => provedor.commit(mensagem, arquivos),
        Operacao::Reverter(arquivo) => provedor.reverter(arquivo),
        Operacao::CriarRamo(nome) => provedor.criar_ramo(nome),
        Operacao::TrocarRamo(nome) => provedor.trocar_ramo(nome),
        Operacao::Baixar => provedor.baixar(),
        Operacao::Enviar => provedor.enviar(),
        Operacao::Buscar => provedor.buscar(),
        Operacao::DefinirRemoto(url) => provedor.definir_remoto(url),
        Operacao::Travar(caminho) => provedor.travar(caminho),
        Operacao::Destravar(caminho) => provedor.destravar(caminho),
        Operacao::Status
        | Operacao::Atualizar
        | Operacao::IniciarGit { .. }
        | Operacao::IniciarPlastic { .. } => Ok(String::new()),
    }
}

fn retratar(pasta: &Path, so_estado: bool) -> Retrato {
    let Some(tipo) = detectar(pasta) else {
        return Retrato::default();
    };
    let mut retrato = Retrato {
        tipo: Some(tipo),
        ..Retrato::default()
    };
    let provedor = provedor(tipo, pasta);
    match provedor.estado() {
        Ok(estado) => retrato.estado = Some(estado),
        Err(erro) => {
            retrato.erro = Some(erro);
            return retrato;
        }
    }
    if so_estado {
        return retrato;
    }
    let mut anotar = |erro: String| retrato.erro = Some(erro);
    match provedor.historico(COMMITS_NO_HISTORICO) {
        Ok(historico) => retrato.historico = historico,
        Err(erro) => anotar(erro),
    }
    match provedor.ramos() {
        Ok(ramos) => retrato.ramos = ramos,
        Err(erro) => retrato.erro = Some(erro),
    }
    match provedor.remoto() {
        Ok(remoto) => retrato.remoto = remoto,
        Err(erro) => retrato.erro = Some(erro),
    }
    match provedor.travas() {
        Ok(travas) => retrato.travas = travas,
        Err(erro) => retrato.erro = Some(erro),
    }
    retrato
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::versionamento::pasta_de_teste;
    use std::time::{Duration, Instant};

    fn esperar(gerente: &mut Gerente) -> Option<Concluida> {
        let inicio = Instant::now();
        loop {
            let concluida = gerente.receber();
            if concluida.is_some() || gerente.ocupado().is_none() {
                return concluida;
            }
            assert!(inicio.elapsed() < Duration::from_secs(60));
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn as_operacoes_rodam_a_parte_uma_por_vez() {
        let pasta = pasta_de_teste("gerente");
        let mut gerente = Gerente::default();
        gerente.abrir(&pasta);
        assert!(esperar(&mut gerente).is_none());
        assert_eq!(gerente.retrato.tipo, None);
        assert!(gerente.pedir(Operacao::IniciarGit {
            remoto: String::new()
        }));
        assert!(!gerente.pedir(Operacao::Baixar));
        let concluida = esperar(&mut gerente).unwrap();
        assert!(
            concluida.resultado.sucesso,
            "{}",
            concluida.resultado.mensagem
        );
        assert!(!concluida.resultado.mudou_o_disco);
        assert_eq!(gerente.retrato.tipo, Some(TipoDeProvedor::Git));
        assert!(gerente.retrato.estado.is_some());
        std::fs::remove_dir_all(pasta).unwrap();
    }
}
