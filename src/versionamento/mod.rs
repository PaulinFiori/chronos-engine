//! Controle de versão do projeto (Git e Plastic SCM) sem nada de interface.
//!
//! O projeto é a pasta que tem `assets/`; o provedor é descoberto pelo que há
//! nela (`.git` ou `.plastic`). Os comandos demoram: a interface os pede ao
//! [`tarefas::Gerente`], que os roda em outra thread.

mod comando;
pub mod git;
pub mod plastic;
pub mod tarefas;

use std::{
    fs,
    path::{Component, Path, PathBuf},
    sync::Mutex,
};

/// O que o projeto ignora: a saída do build e a lixeira do editor.
pub const IGNORADOS: [&str; 2] = ["/build", "/.lixeira"];
/// Binário maior que isto é avisado antes do commit.
pub const BINARIO_GRANDE: u64 = 10 * 1024 * 1024;
/// Um diff maior que isto é cortado na tela.
const LINHAS_DO_DIFF: usize = 3000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoDeProvedor {
    Git,
    Plastic,
}

impl TipoDeProvedor {
    pub fn nome(self) -> &'static str {
        match self {
            Self::Git => "Git",
            Self::Plastic => "Plastic SCM",
        }
    }

    /// O que a linha de comando (`--versionamento`) aceita.
    pub fn de_argumento(texto: &str) -> Result<Option<Self>, String> {
        match texto {
            "nenhum" => Ok(None),
            "git" => Ok(Some(Self::Git)),
            "plastic" => Ok(Some(Self::Plastic)),
            outro => Err(format!(
                "versionamento desconhecido: {outro} (use nenhum, git ou plastic)"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusArquivo {
    Novo,
    Modificado,
    Excluido,
    Renomeado,
    Conflito,
}

impl StatusArquivo {
    pub fn letra(self) -> &'static str {
        match self {
            Self::Novo => "N",
            Self::Modificado => "M",
            Self::Excluido => "E",
            Self::Renomeado => "R",
            Self::Conflito => "!",
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            Self::Novo => "Novo",
            Self::Modificado => "Modificado",
            Self::Excluido => "Excluído",
            Self::Renomeado => "Renomeado",
            Self::Conflito => "Em conflito",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArquivoAlterado {
    /// A partir da pasta do projeto, sempre com `/`.
    pub caminho: String,
    /// O nome de antes, num renomeado.
    pub antigo: Option<String>,
    pub status: StatusArquivo,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EstadoDoRepositorio {
    pub ramo: String,
    /// Commits à frente e atrás do remoto; `None` sem um ramo remoto ligado.
    pub a_frente: Option<u32>,
    pub atras: Option<u32>,
    pub arquivos: Vec<ArquivoAlterado>,
    /// Changeset carregado (só no Plastic).
    pub changeset: Option<u64>,
}

impl EstadoDoRepositorio {
    pub fn conflitos(&self) -> impl Iterator<Item = &ArquivoAlterado> {
        self.arquivos
            .iter()
            .filter(|a| a.status == StatusArquivo::Conflito)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitResumo {
    /// Hash curto no Git, número do changeset no Plastic.
    pub id: String,
    pub autor: String,
    pub data: String,
    pub mensagem: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ramo {
    pub nome: String,
    pub atual: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TravaDeArquivo {
    /// A partir da pasta do projeto.
    pub caminho: String,
    pub dono: String,
    pub workspace: String,
}

#[derive(Debug, Clone, Default)]
pub struct ResultadoOperacao {
    pub sucesso: bool,
    pub mensagem: String,
    /// Arquivos do projeto podem ter mudado, mesmo que a operação tenha falhado
    /// no meio (um `pull` com conflito).
    pub mudou_o_disco: bool,
}

impl ResultadoOperacao {
    pub fn de(resultado: Result<String, String>, mudou_o_disco: bool) -> Self {
        let sucesso = resultado.is_ok();
        let mensagem = resultado.unwrap_or_else(|e| e);
        Self {
            sucesso,
            mensagem,
            mudou_o_disco,
        }
    }
}

/// O que um sistema de versionamento sabe fazer. Tudo demora: chame fora da
/// thread da interface.
pub trait Provedor: Send {
    fn estado(&self) -> Result<EstadoDoRepositorio, String>;
    /// Linhas começadas em `+`, `-`, espaço ou `@@`.
    fn diff(&self, arquivo: &ArquivoAlterado) -> Result<String, String>;
    fn commit(&self, mensagem: &str, arquivos: &[String]) -> Result<String, String>;
    /// Volta um arquivo ao último commit. O que seria perdido vai para a
    /// `.lixeira`.
    fn reverter(&self, arquivo: &ArquivoAlterado) -> Result<String, String>;
    fn historico(&self, limite: usize) -> Result<Vec<CommitResumo>, String>;
    fn ramos(&self) -> Result<Vec<Ramo>, String>;
    fn criar_ramo(&self, nome: &str) -> Result<String, String>;
    fn trocar_ramo(&self, nome: &str) -> Result<String, String>;
    /// `pull` no Git, `update` no Plastic.
    fn baixar(&self) -> Result<String, String>;

    fn enviar(&self) -> Result<String, String> {
        Err("este provedor não tem envio separado: o check-in já envia".into())
    }

    fn buscar(&self) -> Result<String, String> {
        Err("este provedor não tem busca separada".into())
    }

    fn remoto(&self) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn definir_remoto(&self, _url: &str) -> Result<String, String> {
        Err("este provedor não tem remoto configurável".into())
    }

    fn travas(&self) -> Result<Vec<TravaDeArquivo>, String> {
        Ok(Vec::new())
    }

    fn travar(&self, _caminho: &str) -> Result<String, String> {
        Err("travas só existem no Plastic SCM".into())
    }

    fn destravar(&self, _caminho: &str) -> Result<String, String> {
        Err("travas só existem no Plastic SCM".into())
    }
}

/// O versionamento da pasta do projeto (a que tem `assets/`).
pub fn detectar(pasta: &Path) -> Option<TipoDeProvedor> {
    if tem_git(pasta) {
        Some(TipoDeProvedor::Git)
    } else if pasta.join(".plastic").is_dir() {
        Some(TipoDeProvedor::Plastic)
    } else {
        None
    }
}

pub fn provedor(tipo: TipoDeProvedor, pasta: &Path) -> Box<dyn Provedor> {
    match tipo {
        TipoDeProvedor::Git => Box::new(git::Git::new(pasta)),
        TipoDeProvedor::Plastic => Box::new(plastic::Plastic::new(pasta)),
    }
}

/// Um `.git` vazio (sobra de outra ferramenta) não é repositório.
pub(crate) fn tem_git(pasta: &Path) -> bool {
    let git = pasta.join(".git");
    // `.git` é um arquivo numa árvore de trabalho extra.
    git.is_file() || git.join("HEAD").exists()
}

/// Por que não se pode mexer nos arquivos do projeto agora (trocar de ramo,
/// baixar ou reverter).
pub fn bloqueio(
    jogando: bool,
    cena_alterada: bool,
    scripts_alterados: bool,
) -> Option<&'static str> {
    if jogando {
        Some("Pare o Play antes: a operação muda os arquivos do projeto.")
    } else if cena_alterada {
        Some("Salve a cena antes (Ctrl+S): a operação muda os arquivos do projeto.")
    } else if scripts_alterados {
        Some("Salve os scripts abertos antes (Ctrl+S): a operação muda os arquivos do projeto.")
    } else {
        None
    }
}

/// Os selecionados que são binários grandes e não vão pelo Git LFS.
pub fn binarios_grandes(pasta: &Path, arquivos: &[String]) -> Vec<(String, u64)> {
    let atributos = fs::read_to_string(pasta.join(".gitattributes")).unwrap_or_default();
    let pelo_lfs: Vec<String> = atributos
        .lines()
        .filter(|l| l.contains("filter=lfs"))
        .filter_map(|l| l.split_whitespace().next()?.strip_prefix("*."))
        .map(str::to_ascii_lowercase)
        .collect();
    arquivos
        .iter()
        .filter_map(|caminho| {
            let extensao = Path::new(caminho)
                .extension()?
                .to_str()?
                .to_ascii_lowercase();
            let binario = matches!(
                extensao.as_str(),
                "glb"
                    | "bin"
                    | "ogg"
                    | "oga"
                    | "wav"
                    | "mp3"
                    | "flac"
                    | "png"
                    | "jpg"
                    | "jpeg"
                    | "webp"
                    | "bmp"
                    | "tga"
                    | "hdr"
            );
            if !binario || pelo_lfs.contains(&extensao) {
                return None;
            }
            let tamanho = fs::metadata(pasta.join(caminho)).ok()?.len();
            (tamanho > BINARIO_GRANDE).then(|| (caminho.clone(), tamanho))
        })
        .collect()
}

/// Cria ou completa o arquivo de ignorados, sem apagar o que já havia.
pub fn garantir_ignorados(arquivo: &Path) -> Result<(), String> {
    let mut texto = match fs::read_to_string(arquivo) {
        Ok(texto) => texto,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let faltam: Vec<&str> = IGNORADOS
        .into_iter()
        .filter(|item| !texto.lines().any(|l| l.trim() == *item))
        .collect();
    if faltam.is_empty() {
        return Ok(());
    }
    if !texto.is_empty() && !texto.ends_with('\n') {
        texto.push('\n');
    }
    for item in faltam {
        texto.push_str(item);
        texto.push('\n');
    }
    fs::write(arquivo, texto).map_err(|e| e.to_string())
}

/// Mensagens de tarefas soltas, para o Console do editor.
static AVISOS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn avisar(mensagem: String) {
    if let Ok(mut avisos) = AVISOS.lock() {
        avisos.push(mensagem);
    }
}

pub fn avisos() -> Vec<String> {
    AVISOS
        .lock()
        .map(|mut a| std::mem::take(&mut *a))
        .unwrap_or_default()
}

/// O caminho de um arquivo do projeto, recusando o que sairia da pasta.
fn dentro(pasta: &Path, relativo: &str) -> Result<PathBuf, String> {
    let caminho = Path::new(relativo);
    let seguro = !relativo.is_empty()
        && caminho
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
    if !seguro {
        return Err(format!("caminho recusado: {relativo}"));
    }
    Ok(pasta.join(caminho))
}

/// Copia (ou move) um arquivo para a `.lixeira` antes de ele ser desfeito.
fn guardar_na_lixeira(pasta: &Path, relativo: &str, mover: bool) -> Result<(), String> {
    let origem = dentro(pasta, relativo)?;
    if !origem.is_file() {
        return Ok(());
    }
    let lixeira = pasta.join(".lixeira");
    fs::create_dir_all(&lixeira).map_err(|e| e.to_string())?;
    let nome = origem.file_name().ok_or("sem nome")?.to_string_lossy();
    let destino = (1..)
        .map(|n| lixeira.join(format!("{n}-{nome}")))
        .find(|p| !p.exists())
        .ok_or("lixeira cheia")?;
    if mover {
        fs::rename(&origem, &destino).map_err(|e| e.to_string())
    } else {
        fs::copy(&origem, &destino)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Um arquivo novo aparece inteiro como acrescentado.
fn diff_de_arquivo_novo(caminho: &Path) -> Result<String, String> {
    let bytes = fs::read(caminho).map_err(|e| e.to_string())?;
    if bytes.contains(&0) {
        return Ok("Arquivo binário novo.".into());
    }
    Ok(limitar(
        String::from_utf8_lossy(&bytes)
            .lines()
            .map(|l| format!("+{l}"))
            .collect::<Vec<_>>()
            .join("\n"),
    ))
}

fn limitar(diff: String) -> String {
    let total = diff.lines().count();
    if total <= LINHAS_DO_DIFF {
        return diff;
    }
    let mut curto: String = diff
        .lines()
        .take(LINHAS_DO_DIFF)
        .collect::<Vec<_>>()
        .join("\n");
    curto.push_str(&format!(
        "\n@@ cortado: faltam {} linhas @@",
        total - LINHAS_DO_DIFF
    ));
    curto
}

/// Pasta temporária vazia para um teste.
#[cfg(test)]
pub(crate) fn pasta_de_teste(nome: &str) -> PathBuf {
    let pasta = std::env::temp_dir().join(format!("chronos-vcs-{nome}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&pasta);
    fs::create_dir_all(&pasta).unwrap();
    pasta
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn detecta_pelo_que_ha_na_pasta() {
        let pasta = pasta_de_teste("detectar");
        assert_eq!(detectar(&pasta), None);
        fs::create_dir(pasta.join(".git")).unwrap();
        assert_eq!(detectar(&pasta), None);
        fs::create_dir(pasta.join(".plastic")).unwrap();
        assert_eq!(detectar(&pasta), Some(TipoDeProvedor::Plastic));
        fs::remove_dir(pasta.join(".git")).unwrap();
        fs::write(pasta.join(".git"), "gitdir: x").unwrap();
        assert_eq!(detectar(&pasta), Some(TipoDeProvedor::Git));
        fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn os_ignorados_entram_uma_vez_sem_apagar_o_resto() {
        let pasta = pasta_de_teste("ignorados");
        let arquivo = pasta.join("ignore.conf");
        fs::write(&arquivo, "*.tmp\n/build").unwrap();
        garantir_ignorados(&arquivo).unwrap();
        garantir_ignorados(&arquivo).unwrap();
        assert_eq!(
            fs::read_to_string(&arquivo).unwrap(),
            "*.tmp\n/build\n/.lixeira\n"
        );
        fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn play_e_alteracoes_nao_salvas_bloqueiam() {
        assert_eq!(bloqueio(false, false, false), None);
        assert!(bloqueio(true, false, false).unwrap().contains("Play"));
        assert!(bloqueio(false, true, false).unwrap().contains("cena"));
        assert!(bloqueio(false, false, true).unwrap().contains("scripts"));
    }

    #[test]
    fn so_binario_grande_fora_do_lfs_e_avisado() {
        let pasta = pasta_de_teste("grandes");
        let grande = |nome: &str| {
            let arquivo = fs::File::create(pasta.join(nome)).unwrap();
            arquivo.set_len(BINARIO_GRANDE + 1).unwrap();
        };
        grande("casa.glb");
        grande("musica.ogg");
        grande("texto.ron");
        fs::write(pasta.join("pequena.png"), "x").unwrap();
        let nomes = ["casa.glb", "musica.ogg", "texto.ron", "pequena.png"].map(String::from);
        let avisados = binarios_grandes(&pasta, &nomes);
        assert_eq!(avisados.len(), 2);
        assert_eq!(avisados[0].0, "casa.glb");
        fs::write(pasta.join(".gitattributes"), "*.glb filter=lfs -text\n").unwrap();
        assert_eq!(binarios_grandes(&pasta, &nomes)[0].0, "musica.ogg");
        fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn caminho_de_fora_e_recusado() {
        let pasta = Path::new("/projeto");
        assert!(dentro(pasta, "assets/a.ron").is_ok());
        assert!(dentro(pasta, "../a").is_err());
        assert!(dentro(pasta, "/etc/passwd").is_err());
        assert!(dentro(pasta, "").is_err());
    }
}
