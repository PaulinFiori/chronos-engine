//! As mensagens entre cliente e servidor. Binário (postcard), com tamanho
//! máximo conferido antes de ler.

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::valor::Valor;

/// Muda quando uma mensagem muda: versões diferentes não conversam.
pub const PROTOCOLO: u16 = 2;

/// O maior pacote que um cliente pode mandar.
pub const MAXIMO_DO_CLIENTE: usize = 16 * 1024;
/// O maior que o servidor manda (o mundo inteiro, para quem chega).
pub const MAXIMO_DO_SERVIDOR: usize = 1024 * 1024;

pub const NOME_MAXIMO: usize = 32;

/// As entradas de um jogador num passo de 60 Hz. As ações vão pela posição no
/// mapa de entrada do projeto, que a conferência de versão garante ser igual.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct EntradaDoPasso {
    pub seq: u32,
    /// Um bit por ação: segurada, apertada agora e solta agora.
    pub seguradas: u64,
    pub apertadas: u64,
    pub soltas: u64,
    /// Valor de 0 a 255 das ações seguradas, em ordem das ações.
    pub valores: Vec<u8>,
    /// Movimento do mouse no passo.
    pub mouse: (f32, f32),
    /// O raio do mouse pela câmera de quem joga (origem e direção), para quem
    /// manda mirar onde o jogador aponta. `None` sem o cursor na vista.
    pub mira: Option<[f32; 6]>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum DoCliente {
    /// Primeira mensagem. `jogo` identifica a versão do jogo.
    Ola {
        protocolo: u16,
        jogo: [u8; 32],
        nome: String,
        /// Recebida ao entrar, para voltar à mesma vaga depois de uma queda.
        ficha: Option<[u8; 16]>,
    },
    /// Resposta ao desafio: `sha256(desafio, senha)`.
    Prova([u8; 32]),
    Pronto(bool),
    Nome(String),
    Mensagem {
        nome: String,
        valor: Valor,
    },
    /// Os últimos passos, repetidos para sobreviver a perdas.
    Entradas(Vec<EntradaDoPasso>),
    Ping {
        n: u32,
        ping_ms: u16,
    },
    Sair,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recusa {
    Protocolo,
    VersaoDoJogo,
    Senha,
    SalaCheia,
    PartidaIniciada,
    Invalido,
}

impl std::fmt::Display for Recusa {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Self::Protocolo => "a versão da rede é diferente",
            Self::VersaoDoJogo => "a versão do jogo é diferente",
            Self::Senha => "senha errada",
            Self::SalaCheia => "a sala está cheia",
            Self::PartidaIniciada => "a partida já começou",
            Self::Invalido => "pedido inválido",
        })
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct InfoDoJogador {
    /// De 1 em diante: a vaga.
    pub id: u8,
    pub nome: String,
    pub pronto: bool,
    pub bot: bool,
    pub conectado: bool,
    pub ping_ms: u16,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct InfoDaSala {
    pub nome: String,
    pub maximo: u8,
    pub com_senha: bool,
    pub iniciada: bool,
    pub jogadores: Vec<InfoDoJogador>,
}

/// Onde um objeto sincronizado está.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Pose {
    pub id: u32,
    pub posicao: [f32; 3],
    pub rotacao: [f32; 4],
    /// Nome e quadro da animação, se o objeto a sincroniza.
    pub animacao: Option<(String, u32)>,
}

/// O estado do personagem de quem recebe, para reconciliar a predição.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Proprio {
    pub id: u32,
    pub posicao: [f32; 3],
    pub velocidade: [f32; 3],
    pub no_chao: bool,
}

/// Um acontecimento do mundo, sempre pelo canal confiável e em ordem.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Mudanca {
    Criar {
        id: u32,
        arquivo: String,
        nome: String,
        posicao: [f32; 3],
    },
    Destruir(u32),
    Dono {
        id: u32,
        dono: u8,
    },
    /// Variáveis de um objeto sincronizado.
    Variaveis {
        id: u32,
        valores: Vec<(String, Valor)>,
    },
    /// Estado compartilhado; `Nada` apaga a chave.
    Estado {
        chave: String,
        valor: Valor,
    },
    /// Só o dono da informação recebe.
    Privado {
        chave: String,
        valor: Valor,
    },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum DoServidor {
    Desafio([u8; 16]),
    BemVindo {
        id: u8,
        ficha: [u8; 16],
        voltou: bool,
        sala: InfoDaSala,
    },
    Recusado(Recusa),
    Sala(InfoDaSala),
    /// Carregar esta cena. Os objetos dela recebem `base + posição no arquivo`.
    /// O que houver de mudanças vem logo depois.
    Cena {
        arquivo: String,
        base: u32,
    },
    Mudancas(Vec<Mudanca>),
    Retrato {
        passo: u32,
        /// A última entrada de quem recebe que o servidor já usou.
        visto: u32,
        escala: f32,
        poses: Vec<Pose>,
        proprios: Vec<Proprio>,
    },
    Mensagem {
        de: u8,
        nome: String,
        valor: Valor,
    },
    PartidaIniciada,
    Pong(u32),
    Expulso(String),
    Encerrado(String),
}

pub fn escrever<T: Serialize>(mensagem: &T) -> Vec<u8> {
    postcard::to_stdvec(mensagem).expect("as mensagens sempre se escrevem")
}

/// Recusa o que passa do limite, o que não se lê e o que sobra.
pub fn ler<T: DeserializeOwned>(bytes: &[u8], maximo: usize) -> Option<T> {
    if bytes.len() > maximo {
        return None;
    }
    let (mensagem, resto) = postcard::take_from_bytes(bytes).ok()?;
    resto.is_empty().then_some(mensagem)
}

/// Um nome de jogador ou de sala sem controles e de tamanho limitado.
pub fn limpar_nome(nome: &str) -> String {
    nome.chars()
        .filter(|c| !c.is_control())
        .take(NOME_MAXIMO)
        .collect::<String>()
        .trim()
        .to_string()
}
