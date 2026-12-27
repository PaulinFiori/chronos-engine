//! Leitura de arquivos de `assets/` unificada entre desktop e Web (`wasm32`).
//!
//! No desktop lê direto do disco (`std::fs`). Na Web lê de um pacote `assets.pak`
//! carregado em memória antes de o jogo abrir, com um formato binário simples:
//! `CPAK` + versão `u32` (LE) + quantidade `u32` (LE) + entradas
//! `(tam_caminho u32, caminho UTF-8 com '/', tam_dados u32, dados)`.

use std::{
    collections::BTreeMap,
    io::{self, Cursor},
    path::{Path, PathBuf},
};

const MAGICA: &[u8; 4] = b"CPAK";
const VERSAO_PACOTE: u32 = 1;
#[cfg(any(target_arch = "wasm32", target_os = "android", test))]
const MAX_ENTRADAS: usize = 65_536;

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
static PACOTE: std::sync::OnceLock<BTreeMap<String, Vec<u8>>> = std::sync::OnceLock::new();

/// Carrega o `assets.pak` em memória (chamado na Web e no Android antes de `App::run`).
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub fn instalar_pacote(bytes: &[u8]) -> Result<(), String> {
    let mapa = desempacotar(bytes)?;
    let _ = PACOTE.set(mapa);
    Ok(())
}

/// Empacota todos os arquivos regulares dentro de `assets/` no formato `CPAK`.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn empacotar_pasta(assets: &Path) -> Result<Vec<u8>, String> {
    let mut entradas = BTreeMap::new();
    coletar_recursivo(assets, assets, &mut entradas).map_err(|e| e.to_string())?;
    Ok(empacotar_mapa(&entradas))
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn coletar_recursivo(
    raiz: &Path,
    atual: &Path,
    saida: &mut BTreeMap<String, Vec<u8>>,
) -> io::Result<()> {
    if !atual.is_dir() {
        return Ok(());
    }
    for item in std::fs::read_dir(atual)? {
        let item = item?;
        let caminho = item.path();
        let nome = item.file_name();
        if nome.to_string_lossy().starts_with('.') {
            continue;
        }
        if caminho.is_dir() {
            coletar_recursivo(raiz, &caminho, saida)?;
        } else if caminho.is_file() {
            let relativo = caminho.strip_prefix(raiz).map_err(io::Error::other)?;
            let chave = chave_relativa(relativo);
            let bytes = std::fs::read(&caminho)?;
            saida.insert(chave, bytes);
        }
    }
    Ok(())
}

pub fn empacotar_mapa(entradas: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let mut saida = Vec::new();
    saida.extend_from_slice(MAGICA);
    saida.extend_from_slice(&VERSAO_PACOTE.to_le_bytes());
    saida.extend_from_slice(&(entradas.len() as u32).to_le_bytes());
    for (chave, bytes) in entradas {
        let k = chave.as_bytes();
        saida.extend_from_slice(&(k.len() as u32).to_le_bytes());
        saida.extend_from_slice(k);
        saida.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        saida.extend_from_slice(bytes);
    }
    saida
}

#[cfg(any(target_arch = "wasm32", target_os = "android", test))]
pub fn desempacotar(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    if bytes.len() < 12 || &bytes[..4] != MAGICA {
        return Err("pacote assets.pak inválido".into());
    }
    let versao = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if versao != VERSAO_PACOTE {
        return Err(format!("versão de assets.pak não suportada: {versao}"));
    }
    let qtd = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if qtd > MAX_ENTRADAS {
        return Err("assets.pak grande demais".into());
    }
    let mut pos = 12usize;
    let mut mapa = BTreeMap::new();
    for _ in 0..qtd {
        if pos + 4 > bytes.len() {
            return Err("assets.pak truncado".into());
        }
        let tam_k = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        if pos + tam_k + 4 > bytes.len() {
            return Err("assets.pak truncado no caminho".into());
        }
        let chave = std::str::from_utf8(&bytes[pos..pos + tam_k])
            .map_err(|_| "caminho inválido no assets.pak".to_string())?
            .to_string();
        pos += tam_k;
        if chave.is_empty()
            || chave.starts_with('/')
            || chave.contains('\\')
            || chave.split('/').any(|p| p == "..")
        {
            return Err(format!("caminho proibido no assets.pak: {chave}"));
        }
        let tam_d = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        if pos + tam_d > bytes.len() {
            return Err("assets.pak truncado nos dados".into());
        }
        let dados = bytes[pos..pos + tam_d].to_vec();
        pos += tam_d;
        mapa.insert(chave, dados);
    }
    Ok(mapa)
}

fn chave_relativa(caminho: &Path) -> String {
    let mut partes = Vec::new();
    for comp in caminho.components() {
        if let std::path::Component::Normal(s) = comp {
            partes.push(s.to_string_lossy().into_owned());
        }
    }
    partes.join("/")
}

/// Converte um caminho como `assets/cenas/principal.ron` em `cenas/principal.ron`.
#[cfg(any(target_arch = "wasm32", target_os = "android", test))]
fn chave_no_pacote(caminho: &Path) -> String {
    let normal = chave_relativa(caminho);
    normal
        .strip_prefix("assets/")
        .unwrap_or(&normal)
        .to_string()
}

/// Lê os bytes de um arquivo de `assets/` (disco no desktop, pacote na Web e Android).
pub fn ler_bytes(caminho: &Path) -> io::Result<Vec<u8>> {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    {
        let chave = chave_no_pacote(caminho);
        if let Some(dados) = PACOTE.get().and_then(|m| m.get(&chave)) {
            return Ok(dados.clone());
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("não encontrado no assets.pak: {chave}"),
        ))
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        std::fs::read(caminho)
    }
}

/// Lê o texto UTF-8 de um arquivo de `assets/`.
pub fn ler_texto(caminho: &Path) -> io::Result<String> {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    {
        let bytes = ler_bytes(caminho)?;
        String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        std::fs::read_to_string(caminho)
    }
}

/// Verdadeiro se o arquivo existe (no disco ou no pacote Web/Android).
pub fn existe_arquivo(caminho: &Path) -> bool {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    {
        let chave = chave_no_pacote(caminho);
        PACOTE.get().is_some_and(|m| m.contains_key(&chave))
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        caminho.is_file()
    }
}

/// Lista os arquivos diretos dentro de uma pasta de `assets/`.
pub fn listar_arquivos_em(pasta: &Path) -> Vec<PathBuf> {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    {
        let prefixo = chave_no_pacote(pasta);
        let prefixo = if prefixo.is_empty() || prefixo == "assets" {
            String::new()
        } else {
            format!("{prefixo}/")
        };
        let Some(mapa) = PACOTE.get() else {
            return Vec::new();
        };
        mapa.keys()
            .filter_map(|chave| {
                let resto = chave.strip_prefix(&prefixo)?;
                (!resto.contains('/')).then(|| pasta.join(resto))
            })
            .collect()
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        let Ok(itens) = std::fs::read_dir(pasta) else {
            return Vec::new();
        };
        itens
            .flatten()
            .map(|i| i.path())
            .filter(|p| p.is_file())
            .collect()
    }
}

/// Carrega e decodifica uma imagem de `assets/` (funciona no disco e na Web).
pub fn ler_imagem(caminho: &Path) -> Result<image::DynamicImage, String> {
    let bytes = ler_bytes(caminho).map_err(|e| e.to_string())?;
    let mut leitor = image::ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    if leitor.format().is_none()
        && let Ok(formato) = image::ImageFormat::from_path(caminho)
    {
        leitor.set_format(formato);
    }
    leitor.decode().map_err(|e| e.to_string())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn pacote_empacota_e_desempacota_sem_perda_e_recusa_caminhos_ruins() {
        let mut mapa = BTreeMap::new();
        mapa.insert("projeto.ron".into(), b"(nome: \"Web\")".to_vec());
        mapa.insert("cenas/principal.ron".into(), b"(objetos: [])".to_vec());
        let bytes = empacotar_mapa(&mapa);
        let lido = desempacotar(&bytes).unwrap();
        assert_eq!(lido, mapa);

        // Chave relativa remove o prefixo assets/
        assert_eq!(
            chave_no_pacote(Path::new("assets/cenas/principal.ron")),
            "cenas/principal.ron"
        );

        // Caminho com `..` é recusado.
        let mut ruim = BTreeMap::new();
        ruim.insert("../fora.txt".into(), b"x".to_vec());
        assert!(desempacotar(&empacotar_mapa(&ruim)).is_err());

        // Mágica errada ou truncado é recusado.
        assert!(desempacotar(b"NOPE12345678").is_err());
        assert!(desempacotar(&bytes[..bytes.len() - 1]).is_err());
    }
}
