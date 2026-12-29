//! Servidor MCP: deixa uma IA ver e, com permissão, alterar o projeto pelo
//! editor aberto. Começa desligado e só de leitura, escuta só em `127.0.0.1` e
//! não existe no build do jogo.
//!
//! As requisições chegam em threads próprias (`servidor.rs`). O que depende do
//! mundo do Bevy vai por um canal e é atendido no fim do quadro (`atender`),
//! sem o editor nunca esperar.

pub(crate) mod arquivos;
mod escrita;
mod ferramentas;
mod formatos;
mod importacao;
mod mundo;
mod play;
mod protocolo;
mod servidor;
#[cfg(test)]
mod testes;

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    cena::CenaNoFimDoQuadro, config::Preferencias, console::Console, editor::prefab::Copias,
    projeto::Projeto,
};
use servidor::Servidor;

pub const PORTA_PADRAO: u16 = 41737;

/// Scripts com mudanças não salvas: caminho relativo a `assets/` e o texto.
/// O painel Script publica; as threads do servidor leem.
pub type NaoSalvos = Arc<RwLock<BTreeMap<String, String>>>;

/// O que se mantém entre sessões, para o comando do Claude Code continuar
/// valendo. Fica em `mcp.ron`, ao lado das preferências.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct Acesso {
    pub porta: u16,
    pub token: String,
}

impl Default for Acesso {
    fn default() -> Self {
        Self {
            porta: PORTA_PADRAO,
            token: String::new(),
        }
    }
}

fn arquivo_do_acesso() -> Option<PathBuf> {
    Some(Preferencias::caminho()?.with_file_name("mcp.ron"))
}

impl Acesso {
    fn ler(caminho: &Path) -> Self {
        std::fs::read_to_string(caminho)
            .ok()
            .and_then(|texto| ron::from_str(&texto).ok())
            .unwrap_or_default()
    }

    /// No Linux, só o usuário lê o arquivo.
    fn gravar(&self, caminho: &Path) -> Result<(), String> {
        use std::io::Write;
        let erro = |e: std::io::Error| e.to_string();
        if let Some(pasta) = caminho.parent() {
            std::fs::create_dir_all(pasta).map_err(erro)?;
        }
        let texto = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| e.to_string())?;
        let mut opcoes = std::fs::OpenOptions::new();
        opcoes.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opcoes, 0o600);
        let mut arquivo = opcoes.open(caminho).map_err(erro)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            arquivo
                .set_permissions(std::fs::Permissions::from_mode(0o600))
                .map_err(erro)?;
        }
        writeln!(arquivo, "{texto}").map_err(erro)
    }
}

/// 256 bits em hexadecimal.
fn novo_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("sem números aleatórios: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// O que uma ferramenta deixou para o editor fazer no quadro seguinte.
#[derive(Default)]
pub struct ParaOEditor {
    pub salvar_scripts: bool,
    /// Cópias de prefab a perguntar, depois de salvar.
    pub perguntas: Option<Vec<(u32, String)>>,
    /// Outra cena foi aberta: a seleção não vale mais.
    pub cena_trocada: bool,
    /// Uma ferramenta deu Play (`true`) ou parou (`false`): a vista acompanha.
    pub play: Option<bool>,
}

#[derive(Resource)]
pub struct Mcp {
    pub acesso: Acesso,
    /// "Permitir alterações": nunca é gravado.
    pub permitir_alteracoes: bool,
    /// Pastas de fora do projeto de onde a pessoa deixou importar. Nunca são
    /// gravadas.
    pub pastas_liberadas: Vec<PathBuf>,
    /// Por que não dá para alterar agora; o editor diz a cada quadro.
    pub ocupado: Option<&'static str>,
    pub para_o_editor: ParaOEditor,
    /// Cópias de prefab que uma ferramenta já atualizou.
    pub propagadas: Copias,
    /// Por que não ligou, da última vez.
    pub erro: Option<String>,
    /// Comandos de Play que ainda não responderam.
    esperas: Vec<play::Espera>,
    /// A captura que espera a vista pedida.
    captura: Option<mundo::Captura>,
    /// Até onde as respostas do Play já levaram o Console.
    console_lido: u64,
    arquivo: Option<PathBuf>,
    nao_salvos: NaoSalvos,
    servidor: Option<Servidor>,
}

impl Mcp {
    fn novo(arquivo: Option<PathBuf>) -> Self {
        Self {
            acesso: arquivo.as_deref().map_or_else(Acesso::default, Acesso::ler),
            permitir_alteracoes: false,
            pastas_liberadas: Vec::new(),
            ocupado: None,
            para_o_editor: ParaOEditor::default(),
            propagadas: Copias::new(),
            erro: None,
            esperas: Vec::new(),
            captura: None,
            console_lido: 0,
            arquivo,
            nao_salvos: NaoSalvos::default(),
            servidor: None,
        }
    }

    pub fn ativo(&self) -> bool {
        self.servidor.is_some()
    }

    pub fn ligar(&mut self, projeto: &Projeto) {
        self.erro = self.tentar_ligar(projeto).err();
    }

    fn tentar_ligar(&mut self, projeto: &Projeto) -> Result<(), String> {
        if self.ativo() {
            return Ok(());
        }
        if self.acesso.token.len() < 32 {
            self.acesso.token = novo_token()?;
        }
        let servidor = Servidor::iniciar(
            self.acesso.porta,
            self.acesso.token.clone(),
            projeto.raiz.clone(),
            self.nao_salvos.clone(),
        )?;
        if let Some(arquivo) = &self.arquivo {
            self.acesso.gravar(arquivo)?;
        }
        self.servidor = Some(servidor);
        Ok(())
    }

    pub fn desligar(&mut self) {
        self.servidor = None;
        self.permitir_alteracoes = false;
        self.pastas_liberadas.clear();
        self.esperas.clear();
        self.erro = None;
    }

    /// Deixa a IA importar imagens, sons e modelos desta pasta.
    pub fn liberar_pasta(&mut self, pasta: &Path) -> Result<(), String> {
        let real = dunce::canonicalize(pasta)
            .ok()
            .filter(|p| p.is_dir())
            .ok_or_else(|| format!("não é uma pasta: {}", pasta.display()))?;
        if real.parent().is_none() {
            return Err("escolha uma pasta, não o disco inteiro".into());
        }
        if !self.pastas_liberadas.contains(&real) {
            self.pastas_liberadas.push(real);
        }
        Ok(())
    }

    /// Quantos arquivos a IA pode copiar da pasta, e se passam disso.
    pub fn importaveis(pasta: &Path) -> (usize, bool) {
        let (achados, cortada) = importacao::listar(&[pasta.to_path_buf()]);
        (achados.len(), cortada)
    }

    /// Troca o token; o comando antigo deixa de valer.
    pub fn trocar_token(&mut self) {
        let resultado = novo_token().and_then(|token| {
            self.acesso.token = token;
            match &self.arquivo {
                Some(arquivo) => self.acesso.gravar(arquivo),
                None => Ok(()),
            }
        });
        self.erro = resultado.err();
    }

    pub fn endereco(&self) -> String {
        format!("http://127.0.0.1:{}/mcp", self.acesso.porta)
    }

    /// O comando que liga o Claude Code a este editor.
    pub fn comando(&self) -> String {
        format!(
            "claude mcp add --transport http chronos {} --header \"Authorization: Bearer {}\"",
            self.endereco(),
            self.acesso.token
        )
    }

    /// O mesmo, no formato de um `.mcp.json`.
    pub fn configuracao_json(&self) -> String {
        let configuracao = serde_json::json!({
            "mcpServers": { "chronos": {
                "type": "http",
                "url": self.endereco(),
                "headers": { "Authorization": format!("Bearer {}", self.acesso.token) },
            }}
        });
        format!("{configuracao:#}")
    }

    /// Chamado pelo editor a cada quadro com o que ainda não foi salvo.
    pub fn publicar_nao_salvos(&self, textos: BTreeMap<String, String>) {
        let mudou = self.nao_salvos.read().is_ok_and(|atual| *atual != textos);
        if mudou && let Ok(mut atual) = self.nao_salvos.write() {
            *atual = textos;
        }
    }
}

pub struct McpPlugin;

impl Plugin for McpPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Mcp::novo(arquivo_do_acesso()))
            .add_systems(Startup, ligar_pelo_ambiente)
            .add_systems(Last, atender.after(CenaNoFimDoQuadro));
    }
}

/// `CHRONOS_MCP=41737` já abre o editor com o servidor ligado (para testes).
fn ligar_pelo_ambiente(mut mcp: ResMut<Mcp>, projeto: Res<Projeto>, mut console: ResMut<Console>) {
    let Ok(porta) = std::env::var("CHRONOS_MCP") else {
        return;
    };
    if let Ok(porta) = porta.parse() {
        mcp.acesso.porta = porta;
    }
    mcp.ligar(&projeto);
    match &mcp.erro {
        None => console.escrever(format!("MCP ativo em {}", mcp.endereco())),
        Some(erro) => console.escrever(format!("Erro no MCP: {erro}")),
    }
}

/// Atende o que as threads do servidor pediram desde o último quadro.
fn atender(world: &mut World) {
    let pedidos = match &world.resource::<Mcp>().servidor {
        Some(servidor) => servidor.pedidos(),
        None => {
            // Desligado no meio de uma captura, a vista ainda volta.
            mundo::continuar_captura(world);
            return;
        }
    };
    // Antes dos pedidos novos: os antigos já viram os quadros deste update.
    play::responder_esperas(world);
    mundo::continuar_captura(world);
    for pedido in pedidos {
        mundo::atender(world, pedido);
    }
}
