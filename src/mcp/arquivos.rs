//! Leitura e escrita dos arquivos do projeto. Nada fora de `assets/`: nem por
//! `..`, nem por caminho absoluto, nem por link simbólico.

use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};

/// Arquivos maiores não são lidos.
pub const MAIOR_ARQUIVO: u64 = 2 * 1024 * 1024;

/// O caminho relativo com `/`, se só tiver nomes normais e visíveis.
pub fn normalizar(relativo: &str) -> Result<String, String> {
    let fora = || format!("caminho não permitido: \"{relativo}\" (use um relativo a assets/)");
    let mut partes = Vec::new();
    for parte in Path::new(relativo).components() {
        match parte {
            Component::CurDir => {}
            Component::Normal(nome) => {
                let nome = nome.to_str().ok_or_else(fora)?;
                // Ocultos ficam de fora; `:` abriria fluxos alternativos no Windows.
                if nome.starts_with('.') || nome.contains(':') {
                    return Err(fora());
                }
                partes.push(nome);
            }
            _ => return Err(fora()),
        }
    }
    Ok(partes.join("/"))
}

/// O caminho real de algo que existe dentro de `raiz`.
pub fn resolver(raiz: &Path, relativo: &str) -> Result<PathBuf, String> {
    let relativo = normalizar(relativo)?;
    let raiz = dunce::canonicalize(raiz).map_err(|e| e.to_string())?;
    let real = dunce::canonicalize(raiz.join(&relativo))
        .map_err(|_| format!("não encontrado: {relativo}"))?;
    if !real.starts_with(&raiz) {
        return Err(format!("o caminho leva para fora do projeto: {relativo}"));
    }
    Ok(real)
}

pub fn ler_texto(raiz: &Path, relativo: &str) -> Result<String, String> {
    let caminho = resolver(raiz, relativo)?;
    let dados = fs::metadata(&caminho).map_err(|e| e.to_string())?;
    if !dados.is_file() {
        return Err(format!("não é um arquivo: {relativo}"));
    }
    if dados.len() > MAIOR_ARQUIVO {
        return Err(format!("arquivo grande demais: {relativo}"));
    }
    let bytes = fs::read(caminho).map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|_| format!("não é um arquivo de texto: {relativo}"))
}

/// Onde escrever: só `.ron`, `.rhai` e `.wgsl`, dentro de `raiz`, existindo ou não.
/// O arquivo em si não pode ser um link.
pub fn destino(raiz: &Path, relativo: &str) -> Result<PathBuf, String> {
    let relativo = normalizar(relativo)?;
    if !e_de_texto(&relativo) {
        return Err(format!(
            "só dá para escrever .ron, .rhai e .wgsl: \"{relativo}\""
        ));
    }
    let caminho = lugar(raiz, &relativo)?;
    if caminho.is_dir() {
        return Err(format!("não é um arquivo comum: {relativo}"));
    }
    Ok(caminho)
}

/// Os que a IA escreve como texto.
pub fn e_de_texto(relativo: &str) -> bool {
    let extensao = Path::new(relativo).extension().and_then(|e| e.to_str());
    matches!(extensao, Some("ron" | "rhai" | "wgsl"))
}

/// Onde fica um arquivo ou pasta dentro de `raiz`, existindo ou não. Nem ele
/// nem as pastas do caminho podem levar para fora, e ele não pode ser um link.
pub fn lugar(raiz: &Path, relativo: &str) -> Result<PathBuf, String> {
    let relativo = normalizar(relativo)?;
    if relativo.is_empty() {
        return Err("passe um caminho dentro de assets/".into());
    }
    let real = dunce::canonicalize(raiz).map_err(|e| e.to_string())?;
    let fora = || format!("o caminho leva para fora do projeto: {relativo}");
    let mut atual = raiz.to_path_buf();
    let mut partes = relativo.split('/').peekable();
    while let Some(parte) = partes.next() {
        atual.push(parte);
        // Daqui para a frente nada existe, então não há link a seguir.
        let Ok(dados) = fs::symlink_metadata(&atual) else {
            continue;
        };
        let e_o_item = partes.peek().is_none();
        if e_o_item && !dados.is_file() && !dados.is_dir() {
            return Err(format!("não é um arquivo comum: {relativo}"));
        }
        if !dunce::canonicalize(&atual).is_ok_and(|c| c.starts_with(&real)) {
            return Err(fora());
        }
    }
    Ok(atual)
}

/// Grava por um temporário novo e renomeia: nunca fica pela metade nem segue
/// um link deixado no lugar.
pub fn gravar(caminho: &Path, dados: &[u8]) -> Result<(), String> {
    let erro = |e: std::io::Error| e.to_string();
    let pasta = caminho.parent().ok_or("caminho sem pasta")?;
    let nome = caminho.file_name().ok_or("caminho sem nome")?;
    fs::create_dir_all(pasta).map_err(erro)?;
    let temporario = pasta.join(format!(".{}.mcp-tmp", nome.to_string_lossy()));
    let _ = fs::remove_file(&temporario);
    let mut arquivo = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporario)
        .map_err(erro)?;
    arquivo.write_all(dados).map_err(erro)?;
    drop(arquivo);
    fs::rename(&temporario, caminho).map_err(erro)?;
    crate::vigia::anotar(caminho);
    Ok(())
}

/// Identifica o conteúdo de um arquivo (FNV-1a), para não substituir o que
/// mudou desde que foi lido.
pub fn versao(dados: &[u8]) -> String {
    let soma = dados.iter().fold(0xcbf2_9ce4_8422_2325_u64, |soma, &b| {
        (soma ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    format!("{soma:016x}-{}", dados.len())
}

pub struct Arquivo {
    /// Relativo a `assets/`, com `/`.
    pub caminho: String,
    pub real: PathBuf,
    pub bytes: u64,
}

/// Os arquivos da pasta e das subpastas, em ordem. Não entra em pastas que são
/// links, para não sair do projeto nem andar em círculo.
pub fn listar(raiz: &Path, pasta: &str) -> Result<Vec<Arquivo>, String> {
    let pasta = normalizar(pasta)?;
    if !resolver(raiz, &pasta)?.is_dir() {
        return Err(format!("não é uma pasta: {pasta}"));
    }
    let mut achados = Vec::new();
    let mut pastas = vec![pasta];
    while let Some(pasta) = pastas.pop() {
        let Ok(itens) = fs::read_dir(raiz.join(&pasta)) else {
            continue;
        };
        for item in itens.flatten() {
            let Ok(nome) = item.file_name().into_string() else {
                continue;
            };
            let relativo = if pasta.is_empty() {
                nome
            } else {
                format!("{pasta}/{nome}")
            };
            // Recusa ocultos e links que saem do projeto.
            let Ok(real) = resolver(raiz, &relativo) else {
                continue;
            };
            if item.file_type().is_ok_and(|t| t.is_dir()) {
                pastas.push(relativo);
            } else if let Ok(dados) = fs::metadata(&real)
                && dados.is_file()
                && !relativo.ends_with(".tmp")
            {
                achados.push(Arquivo {
                    caminho: relativo,
                    real,
                    bytes: dados.len(),
                });
            }
        }
    }
    achados.sort_by(|a, b| a.caminho.cmp(&b.caminho));
    Ok(achados)
}

/// Identifica um arquivo ou uma pasta inteira sem ler o conteúdo: nomes,
/// tamanhos e datas, que mudar de lugar não altera.
pub fn soma_do_item(caminho: &Path) -> Result<String, String> {
    fn juntar(caminho: &Path, nome: &str, linhas: &mut Vec<String>) -> std::io::Result<()> {
        let dados = fs::symlink_metadata(caminho)?;
        if dados.is_dir() {
            linhas.push(format!("{nome}/"));
            for item in fs::read_dir(caminho)? {
                let item = item?;
                let dentro = format!("{nome}/{}", item.file_name().to_string_lossy());
                juntar(&item.path(), &dentro, linhas)?;
            }
        } else {
            linhas.push(format!("{nome}|{}|{:?}", dados.len(), dados.modified()?));
        }
        Ok(())
    }
    let mut linhas = Vec::new();
    juntar(caminho, "", &mut linhas).map_err(|e| e.to_string())?;
    linhas.sort();
    Ok(versao(linhas.join("\n").as_bytes()))
}
