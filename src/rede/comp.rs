//! O que da rede fica na cena, no projeto e no mundo, sem transporte nenhum.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

fn sim() -> bool {
    true
}

fn e_sim(v: &bool) -> bool {
    *v
}

fn e_zero(v: &u8) -> bool {
    *v == 0
}

/// Componente "Rede": o objeto é sincronizado. Quem manda nele é o anfitrião;
/// `dono` diz de qual jogador vêm os comandos.
#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct NaRede {
    /// Vaga de quem controla; 0 é o anfitrião.
    #[serde(skip_serializing_if = "e_zero")]
    pub dono: u8,
    /// Sincroniza posição e rotação.
    #[serde(default = "sim", skip_serializing_if = "e_sim")]
    pub posicao: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub animacao: bool,
    /// O dono move o objeto na hora (função `mover`) e o anfitrião corrige.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub prever: bool,
    /// Vaga vazia: o objeto fica escondido e sem colisão.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub so_com_jogador: bool,
    /// Variáveis do `obj` enviadas a todos, além das de aparência.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub variaveis: Vec<String>,
}

impl Default for NaRede {
    fn default() -> Self {
        Self {
            dono: 0,
            posicao: true,
            animacao: false,
            prever: false,
            so_com_jogador: false,
            variaveis: Vec::new(),
        }
    }
}

/// As variáveis de aparência, sempre sincronizadas.
pub const VARIAVEIS_DE_APARENCIA: [&str; 13] = [
    "visivel",
    "cor",
    "colisor_ligado",
    "texto",
    "preenchimento",
    "tipografia",
    "quadro",
    "espelhar_x",
    "espelhar_y",
    "opacidade",
    "emitindo",
    "parametro_1",
    "parametro_2",
];

/// As configurações do multiplayer, no `projeto.ron`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigDaRede {
    /// UDP (QUIC) e TCP (WebSocket).
    pub porta: u16,
    pub max_jogadores: u8,
    /// Retratos por segundo enviados pelo anfitrião.
    pub taxa: u8,
    /// Quanto os objetos dos outros ficam atrás, para andarem lisos.
    pub atraso_ms: u16,
    /// Servidor de encontro (código de sala): `host:porta[#impressão]` ou
    /// `wss://...`. Vazio desliga.
    pub encontro: String,
    pub entrar_no_meio: bool,
    /// Segundos que a vaga de quem caiu fica guardada.
    pub reconexao: u16,
    /// Só no servidor dedicado: começa quando todos estiverem prontos.
    pub iniciar_quando_prontos: bool,
}

impl Default for ConfigDaRede {
    fn default() -> Self {
        Self {
            porta: chronos_rede::PORTA_PADRAO,
            max_jogadores: 4,
            taxa: 20,
            atraso_ms: 100,
            encontro: String::new(),
            entrar_no_meio: true,
            reconexao: 30,
            iniciar_quando_prontos: true,
        }
    }
}

pub const JOGADORES_MAXIMOS: u8 = 32;

/// O número do objeto na rede, igual em todas as máquinas: a posição dele no
/// arquivo da cena, ou um dado pelo anfitrião a quem nasce no Play.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdDeRede(pub u32);

/// Os objetos criados no Play começam longe dos da cena.
pub const PRIMEIRO_ID_CRIADO: u32 = 1_000_000;

/// Um prefab sincronizado criado no Play, para quem entra depois.
#[derive(Debug, Clone)]
pub struct Criado {
    pub arquivo: String,
    pub nome: String,
    pub posicao: Vec3,
    /// Número `NaCena` da raiz e quantos objetos vieram.
    pub primeiro: u32,
    pub total: u32,
}

/// O que o jogo anota para a rede, haja sessão ou não.
#[derive(Resource)]
pub struct MundoDaRede {
    /// `NaCena` do primeiro objeto do arquivo da cena carregada.
    pub base: u32,
    /// Os objetos sincronizados que existem, para notar os destruídos.
    pub vivos: BTreeSet<u32>,
    /// Os sincronizados da cena que já foram destruídos.
    pub destruidos: BTreeSet<u32>,
    pub criados: BTreeMap<u32, Criado>,
    pub proximo_id: u32,
    /// Esta máquina segue um anfitrião: não salva, não decide.
    pub cliente: bool,
}

impl Default for MundoDaRede {
    fn default() -> Self {
        Self {
            base: 0,
            vivos: BTreeSet::new(),
            destruidos: BTreeSet::new(),
            criados: BTreeMap::new(),
            proximo_id: PRIMEIRO_ID_CRIADO,
            cliente: false,
        }
    }
}

impl MundoDaRede {
    /// Uma cena nova: os objetos recebem `base + posição`.
    pub fn nova_cena(&mut self, base: u32) {
        self.base = base;
        self.vivos.clear();
        self.destruidos.clear();
        self.criados.clear();
    }

    pub fn criou(&mut self, arquivo: &str, nome: &str, posicao: Vec3, primeiro: u32, total: u32) {
        let id = self.proximo_id;
        self.proximo_id += total;
        let criado = Criado {
            arquivo: arquivo.to_string(),
            nome: nome.to_string(),
            posicao,
            primeiro,
            total,
        };
        self.criados.insert(id, criado);
    }
}

/// Os argumentos de rede da linha de comando.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct Partida {
    pub servidor: bool,
    pub hospedar: bool,
    pub entrar: Option<String>,
    pub apelido: Option<String>,
    pub senha: String,
    pub porta: Option<u16>,
    pub bots: u8,
}

impl Partida {
    /// Atende um argumento de rede; `Ok(false)` se não for um.
    pub fn argumento(
        &mut self,
        nome: &str,
        valor: &mut dyn FnMut() -> Result<String, String>,
    ) -> Result<bool, String> {
        match nome {
            "--servidor" => self.servidor = true,
            "--hospedar" => self.hospedar = true,
            "--entrar" => self.entrar = Some(valor()?),
            "--apelido" => self.apelido = Some(valor()?),
            "--senha" => self.senha = valor()?,
            "--porta" => {
                let porta = valor()?;
                self.porta = Some(
                    porta
                        .parse()
                        .map_err(|_| format!("porta inválida: {porta}"))?,
                );
            }
            "--bots" => {
                let bots = valor()?;
                self.bots = bots
                    .parse()
                    .map_err(|_| format!("número de bots inválido: {bots}"))?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Lê os argumentos de um jogo exportado, ignorando o que não conhece.
    pub fn dos_argumentos(argumentos: impl IntoIterator<Item = String>) -> Self {
        let mut partida = Self::default();
        let mut argumentos = argumentos.into_iter();
        while let Some(a) = argumentos.next() {
            let mut valor = || argumentos.next().ok_or_else(String::new);
            let _ = partida.argumento(&a, &mut valor);
        }
        partida
    }
}
