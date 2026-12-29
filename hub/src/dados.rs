//! As listas do Hub (projetos e editores), gravadas em
//! `~/.config/chronos-engine/hub.ron`, e o que se faz com elas sem interface.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::tema::Tema;

/// A pasta do usuário: `HOME`, ou `USERPROFILE` no Windows.
pub fn casa() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// O mesmo nome que o editor usa ao se instalar.
const ARQUIVO_DO_EDITOR: &str = "editor.ron";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct Projeto {
    /// A pasta que tem `assets/`.
    pub pasta: PathBuf,
    /// Versão escolhida no Hub; sem ela vale a do `projeto.ron`.
    pub versao: Option<String>,
    /// Segundos desde 1970; 0 é nunca.
    pub aberto: u64,
    /// Projetos fixados aparecem sempre no topo da lista.
    pub favorito: bool,
}

impl Default for Projeto {
    fn default() -> Self {
        Self {
            pasta: PathBuf::new(),
            versao: None,
            aberto: 0,
            favorito: false,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Editor {
    pub versao: String,
    pub executavel: PathBuf,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum AoAbrir {
    #[default]
    Minimizar,
    Fechar,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Lista {
    pub projetos: Vec<Projeto>,
    pub editores: Vec<Editor>,
    /// Versão dos projetos novos.
    pub padrao: String,
    pub ao_abrir: AoAbrir,
    pub tema: Tema,
    /// Endereço do índice de versões para baixar.
    pub indice: String,
    /// Onde instalar o que se baixa; vazio é `~/Chronos`.
    pub pasta_dos_editores: String,
}

/// O que o Hub lê do `projeto.ron`; o resto do arquivo é do editor.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Config {
    nome: String,
    versao_do_editor: String,
    modo_2d: bool,
}

/// Um projeto como aparece na tela.
pub struct Resumo {
    pub nome: String,
    /// Vazia se nem o projeto nem o Hub dizem.
    pub versao: String,
    pub sumiu: bool,
    pub modo_2d: bool,
    /// `Git · main`, quando há versionamento.
    pub versionamento: Option<String>,
}

/// O que o projeto novo ganha de controle de versão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Versionamento {
    #[default]
    Nenhum,
    Git,
    Plastic,
}

/// Provedor e ramo lidos direto dos arquivos, sem rodar `git` nem `cm`: a lista
/// não trava.
pub fn ler_versionamento(pasta: &Path) -> Option<String> {
    let git = pasta.join(".git");
    if git.exists() {
        // Numa árvore de trabalho extra, `.git` é um arquivo que aponta a pasta.
        let pasta_do_git = if git.is_dir() {
            git
        } else {
            let texto = fs::read_to_string(&git).ok()?;
            pasta.join(texto.trim().strip_prefix("gitdir: ")?)
        };
        let head = fs::read_to_string(pasta_do_git.join("HEAD")).unwrap_or_default();
        let ramo = head.trim().strip_prefix("ref: refs/heads/");
        return Some(match ramo {
            Some(ramo) => format!("Git · {ramo}"),
            None => "Git".into(),
        });
    }
    let plastic = pasta.join(".plastic");
    if !plastic.is_dir() {
        return None;
    }
    let seletor = fs::read_to_string(plastic.join("plastic.selector")).unwrap_or_default();
    // `br "/main"` ou `smartbranch "/main"`.
    let ramo = seletor.lines().find_map(|linha| {
        let mut partes = linha.trim().splitn(2, ' ');
        matches!(partes.next()?, "br" | "branch" | "smartbranch" | "sbr")
            .then(|| partes.next())?
            .map(|r| r.trim().trim_matches('"'))
    });
    Some(match ramo {
        Some(ramo) => format!("Plastic · {ramo}"),
        None => "Plastic".into(),
    })
}

impl Lista {
    /// `CHRONOS_HUB` troca o arquivo, para testes e capturas.
    pub fn caminho() -> Option<PathBuf> {
        if let Some(caminho) = std::env::var_os("CHRONOS_HUB") {
            return Some(caminho.into());
        }
        Some(casa()?.join(".config/chronos-engine/hub.ron"))
    }

    /// Um arquivo quebrado é guardado de lado, para não ser gravado por cima.
    pub fn carregar(caminho: &Path) -> (Self, Option<String>) {
        let Ok(texto) = fs::read_to_string(caminho) else {
            return (Self::default(), None);
        };
        match ron::from_str(&texto) {
            Ok(lista) => (lista, None),
            Err(erro) => {
                let copia = caminho.with_extension("ron.quebrado");
                let aviso = match fs::rename(caminho, &copia) {
                    Ok(()) => format!("A lista não pôde ser lida ({erro}). Cópia em {copia:?}."),
                    Err(e) => format!("A lista não pôde ser lida ({erro}) nem copiada ({e})."),
                };
                (Self::default(), Some(aviso))
            }
        }
    }

    pub fn gravar(&self, caminho: &Path) -> Result<(), String> {
        let erro = |e: std::io::Error| e.to_string();
        if let Some(pasta) = caminho.parent() {
            fs::create_dir_all(pasta).map_err(erro)?;
        }
        let formato = ron::ser::PrettyConfig::default();
        let texto = ron::ser::to_string_pretty(self, formato).map_err(|e| e.to_string())?;
        let temporario = caminho.with_extension("tmp");
        fs::write(&temporario, texto + "\n").map_err(erro)?;
        fs::rename(temporario, caminho).map_err(erro)
    }

    pub fn resumo(&self, projeto: &Projeto) -> Resumo {
        let assets = projeto.pasta.join("assets");
        let config: Config = fs::read_to_string(assets.join("projeto.ron"))
            .ok()
            .and_then(|t| ron::from_str(&t).ok())
            .unwrap_or_default();
        let nome = if config.nome.is_empty() {
            let pasta = projeto.pasta.file_name().unwrap_or_default();
            pasta.to_string_lossy().into_owned()
        } else {
            config.nome
        };
        Resumo {
            nome,
            versao: projeto.versao.clone().unwrap_or(config.versao_do_editor),
            sumiu: !assets.is_dir(),
            modo_2d: config.modo_2d,
            versionamento: ler_versionamento(&projeto.pasta),
        }
    }

    /// O editor de uma versão; projeto sem versão usa o padrão.
    pub fn editor(&self, versao: &str) -> Option<&Editor> {
        let versao = if versao.is_empty() {
            &self.padrao
        } else {
            versao
        };
        self.editores.iter().find(|e| e.versao == *versao)
    }

    /// Põe na lista um projeto que já está no disco. Aceita a pasta dele ou o
    /// `assets/` de dentro.
    pub fn adicionar_projeto(&mut self, pasta: &Path) -> Result<PathBuf, String> {
        let nao_e = || format!("não há um projeto em {}", pasta.display());
        let mut pasta = dunce::canonicalize(pasta).map_err(|_| nao_e())?;
        if !pasta.join("assets").is_dir() {
            let e_assets = pasta.file_name().is_some_and(|n| n == "assets");
            pasta = pasta
                .parent()
                .filter(|_| e_assets)
                .ok_or_else(nao_e)?
                .into();
        }
        if self.projetos.iter().any(|p| p.pasta == pasta) {
            return Err("esse projeto já está na lista".into());
        }
        self.projetos.push(Projeto {
            pasta: pasta.clone(),
            ..Default::default()
        });
        Ok(pasta)
    }

    /// Cada versão tem um editor só: o último adicionado.
    pub fn adicionar_editor(&mut self, editor: Editor) {
        if self.editor(&self.padrao).is_none() || self.padrao.is_empty() {
            self.padrao = editor.versao.clone();
        }
        self.editores.retain(|e| e.versao != editor.versao);
        self.editores.push(editor);
        self.editores.sort_by(|a, b| a.versao.cmp(&b.versao));
    }

    pub fn remover_editor(&mut self, versao: &str) {
        self.editores.retain(|e| e.versao != versao);
        if self.padrao == versao {
            let ultimo = self.editores.last();
            self.padrao = ultimo.map(|e| e.versao.clone()).unwrap_or_default();
        }
    }
}

/// Uma pasta instalada (com `editor.ron`) ou um executável do editor.
pub fn ler_editor(caminho: &Path) -> Result<Editor, String> {
    let caminho =
        dunce::canonicalize(caminho).map_err(|_| format!("não existe: {}", caminho.display()))?;
    if caminho.is_dir() {
        let texto = fs::read_to_string(caminho.join(ARQUIVO_DO_EDITOR))
            .map_err(|_| format!("a pasta não tem um {ARQUIVO_DO_EDITOR}"))?;
        let mut editor: Editor = ron::from_str(&texto).map_err(|e| e.to_string())?;
        editor.executavel = caminho.join(editor.executavel);
        if !editor.executavel.is_file() {
            return Err("o executável do editor não está na pasta".into());
        }
        return Ok(editor);
    }
    let versao = rodar(&caminho, &["--versao".as_ref()], Duration::from_secs(5))?;
    let versao = versao.trim();
    if versao.is_empty() || !versao.starts_with(|c: char| c.is_ascii_digit()) {
        return Err("isso não parece um editor da Chronos".into());
    }
    Ok(Editor {
        versao: versao.into(),
        executavel: caminho,
    })
}

/// Um projeto-modelo que o editor sabe criar.
#[derive(Debug, Clone, PartialEq)]
pub struct Modelo {
    pub chave: String,
    pub titulo: String,
    pub descricao: String,
    pub modo_2d: bool,
}

/// Os modelos do editor; vazio num editor anterior a eles.
pub fn modelos(editor: &Editor) -> Vec<Modelo> {
    let argumentos = ["--projetos-modelo".as_ref()];
    let saida = rodar(&editor.executavel, &argumentos, Duration::from_secs(5));
    ler_modelos(&saida.unwrap_or_default())
}

fn ler_modelos(texto: &str) -> Vec<Modelo> {
    texto
        .lines()
        .filter_map(|linha| {
            let mut partes = linha.split('\t');
            let chave = partes.next()?;
            let modo_2d = partes.next()? == "2d";
            Some(Modelo {
                chave: chave.into(),
                modo_2d,
                titulo: partes.next()?.into(),
                descricao: partes.next()?.into(),
            })
        })
        .collect()
}

/// Cria o projeto com o próprio editor, que sabe o formato da versão dele.
pub fn criar_projeto(
    editor: &Editor,
    onde: &Path,
    nome: &str,
    modo_2d: bool,
    versionamento: Versionamento,
    modelo: Option<&str>,
) -> Result<PathBuf, String> {
    let nome = nome.trim();
    if nome.is_empty() || nome.starts_with('.') || nome.contains(['/', '\\']) {
        return Err("nome inválido".into());
    }
    if !onde.is_absolute() {
        return Err("escreva o caminho completo da pasta".into());
    }
    let pasta = onde.join(nome);
    let mut argumentos: Vec<&std::ffi::OsStr> = vec![
        "--novo-projeto".as_ref(),
        pasta.as_os_str(),
        "--nome".as_ref(),
        nome.as_ref(),
    ];
    if let Some(chave) = modelo {
        argumentos.push("--projeto-modelo".as_ref());
        argumentos.push(chave.as_ref());
    } else if modo_2d {
        argumentos.push("--2d".as_ref());
    }
    // Só vai quando escolhido: um editor antigo não conhece o argumento.
    let escolhido = match versionamento {
        Versionamento::Nenhum => None,
        Versionamento::Git => Some("git"),
        Versionamento::Plastic => Some("plastic"),
    };
    if let Some(escolhido) = escolhido {
        argumentos.push("--versionamento".as_ref());
        argumentos.push(escolhido.as_ref());
    }
    rodar(&editor.executavel, &argumentos, Duration::from_secs(30)).map_err(|erro| {
        if erro.contains("argumento desconhecido: --versionamento") {
            format!(
                "o editor {} não cria versionamento; escolha Nenhum ou um editor mais novo",
                editor.versao
            )
        } else {
            erro
        }
    })?;
    Ok(pasta)
}

/// Roda um comando curto do editor. Um que não responde (um editor antigo, que
/// abre a janela) é encerrado.
fn rodar(
    executavel: &Path,
    argumentos: &[&std::ffi::OsStr],
    limite: Duration,
) -> Result<String, String> {
    let mut filho = Command::new(executavel)
        .args(argumentos)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("não foi possível rodar o editor: {e}"))?;
    let inicio = Instant::now();
    let status = loop {
        if let Some(status) = filho.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if inicio.elapsed() > limite {
            let _ = filho.kill();
            let _ = filho.wait();
            return Err("o editor não respondeu".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let (mut saida, mut erros) = (String::new(), String::new());
    if let Some(mut s) = filho.stdout.take() {
        let _ = s.read_to_string(&mut saida);
    }
    if let Some(mut s) = filho.stderr.take() {
        let _ = s.read_to_string(&mut erros);
    }
    if status.success() {
        Ok(saida)
    } else {
        let erros = erros.trim();
        // Quem mostra já diz que é um erro.
        Err(erros.strip_prefix("Erro: ").unwrap_or(erros).to_string())
    }
}

pub fn agora() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn ha_quanto_tempo(quando: u64, agora: u64) -> String {
    let passou = agora.saturating_sub(quando);
    match passou {
        _ if quando == 0 => "nunca".into(),
        0..60 => "agora".into(),
        60..3600 => format!("há {} min", passou / 60),
        3600..86400 => format!("há {} h", passou / 3600),
        86400..172800 => "há 1 dia".into(),
        _ => format!("há {} dias", passou / 86400),
    }
}

/// `~` vale como a pasta do usuário.
pub fn expandir(caminho: &str) -> PathBuf {
    let caminho = caminho.trim();
    match (casa(), caminho.strip_prefix("~/")) {
        (Some(casa), Some(resto)) => casa.join(resto),
        (Some(casa), None) if caminho == "~" => casa,
        _ => PathBuf::from(caminho),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta(nome: &str) -> PathBuf {
        let pasta = std::env::temp_dir().join(format!("chronos-hub-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&pasta);
        fs::create_dir_all(&pasta).unwrap();
        dunce::canonicalize(pasta).unwrap()
    }

    fn editor(versao: &str) -> Editor {
        Editor {
            versao: versao.into(),
            executavel: "x".into(),
        }
    }

    #[test]
    fn projetos_entram_uma_vez_e_o_nome_vem_do_arquivo() {
        let base = pasta("projetos");
        let jogo = base.join("jogo");
        fs::create_dir_all(jogo.join("assets")).unwrap();
        let mut lista = Lista::default();
        assert!(lista.adicionar_projeto(&base).is_err());
        assert_eq!(
            lista.adicionar_projeto(&jogo.join("assets")),
            Ok(jogo.clone())
        );
        assert!(lista.adicionar_projeto(&jogo).is_err());
        assert_eq!(lista.resumo(&lista.projetos[0]).nome, "jogo");
        // Campos que o Hub não conhece são ignorados.
        fs::write(
            jogo.join("assets/projeto.ron"),
            "(nome: \"Jogo\", gravidade: 3.0, acoes: [(nome: \"a\", entradas: [])], versao_do_editor: \"0.2.0\")",
        )
        .unwrap();
        let resumo = lista.resumo(&lista.projetos[0]);
        assert_eq!(
            (resumo.nome.as_str(), resumo.versao.as_str()),
            ("Jogo", "0.2.0")
        );
        assert!(!resumo.sumiu);
        fs::remove_dir_all(&jogo).unwrap();
        assert!(lista.resumo(&lista.projetos[0]).sumiu);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn o_padrao_acompanha_os_editores_e_a_lista_volta_do_disco() {
        let mut lista = Lista::default();
        lista.adicionar_editor(editor("0.1.0"));
        lista.adicionar_editor(editor("0.2.0"));
        lista.adicionar_editor(editor("0.1.0"));
        assert_eq!((lista.editores.len(), lista.padrao.as_str()), (2, "0.1.0"));
        assert_eq!(lista.editor("").unwrap().versao, "0.1.0");
        assert!(lista.editor("9.0.0").is_none());
        lista.remover_editor("0.1.0");
        assert_eq!(lista.padrao, "0.2.0");

        let base = pasta("lista");
        let arquivo = base.join("hub.ron");
        lista.gravar(&arquivo).unwrap();
        assert_eq!(Lista::carregar(&arquivo), (lista, None));
        fs::write(&arquivo, "(quebrado").unwrap();
        assert!(Lista::carregar(&arquivo).1.is_some());
        assert!(base.join("hub.ron.quebrado").is_file());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_pasta_instalada_diz_a_versao() {
        let base = pasta("editor");
        assert!(ler_editor(&base).is_err());
        fs::write(base.join("chronos_engine"), "x").unwrap();
        fs::write(
            base.join(ARQUIVO_DO_EDITOR),
            "(versao: \"0.3.0\", executavel: \"chronos_engine\")",
        )
        .unwrap();
        let lido = ler_editor(&base).unwrap();
        assert_eq!(lido.versao, "0.3.0");
        assert_eq!(lido.executavel, base.join("chronos_engine"));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn o_versionamento_sai_dos_arquivos() {
        let base = pasta("versionamento");
        assert_eq!(ler_versionamento(&base), None);
        fs::create_dir(base.join(".plastic")).unwrap();
        fs::write(
            base.join(".plastic/plastic.selector"),
            "repository \"jogo@org@cloud\"\n  path \"/\"\n    br \"/main/fase\"\n",
        )
        .unwrap();
        assert_eq!(
            ler_versionamento(&base).as_deref(),
            Some("Plastic · /main/fase")
        );
        fs::create_dir(base.join(".git")).unwrap();
        fs::write(base.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(ler_versionamento(&base).as_deref(), Some("Git · main"));
        fs::write(base.join(".git/HEAD"), "0123abc\n").unwrap();
        assert_eq!(ler_versionamento(&base).as_deref(), Some("Git"));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn os_modelos_sao_lidos_e_o_resto_e_ignorado() {
        let lidos = ler_modelos("vazio-3d\t3d\tVazio 3D\tChão.\nruído\n");
        assert_eq!(lidos.len(), 1);
        assert_eq!(
            (lidos[0].titulo.as_str(), lidos[0].modo_2d),
            ("Vazio 3D", false)
        );
    }

    #[test]
    fn o_tempo_se_le() {
        assert_eq!(ha_quanto_tempo(0, 100), "nunca");
        assert_eq!(ha_quanto_tempo(100, 130), "agora");
        assert_eq!(ha_quanto_tempo(100, 100 + 7200), "há 2 h");
        assert_eq!(ha_quanto_tempo(100, 100 + 3 * 86400), "há 3 dias");
    }
}
