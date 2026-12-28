//! Baixar editores: ler o índice de versões, baixar o pacote, conferir o
//! SHA-256 e só então instalar na pasta da versão. Sem interface.

use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};

use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::dados::{self, Editor};

/// Onde os pacotes são baixados e abertos, dentro da pasta dos editores.
const TEMPORARIA: &str = ".baixando";
const TAMANHO_DO_INDICE: u64 = 1024 * 1024;

/// Uma versão oferecida pelo índice.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct Versao {
    pub versao: String,
    /// `linux-x86_64`, `windows-x86_64`...
    pub plataforma: String,
    /// Endereço do `.tar.gz`, completo ou relativo ao do índice.
    pub url: String,
    /// Em bytes.
    pub tamanho: u64,
    pub sha256: String,
}

#[derive(Deserialize)]
struct Indice {
    versoes: Vec<Versao>,
}

#[derive(Default)]
pub struct Progresso {
    pub baixado: AtomicU64,
    pub cancelar: AtomicBool,
}

pub fn plataforma() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

fn da_rede(endereco: &str) -> bool {
    endereco.starts_with("https://") || endereco.starts_with("http://")
}

/// Abre um endereço `http(s)://`, `file://` ou um caminho do disco.
fn abrir(endereco: &str) -> Result<Box<dyn Read>, String> {
    if da_rede(endereco) {
        let agente = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_recv_body(Some(Duration::from_secs(30 * 60)))
            .build()
            .new_agent();
        let resposta = agente
            .get(endereco)
            .call()
            .map_err(|e| format!("não foi possível baixar {endereco}: {e}"))?;
        return Ok(Box::new(resposta.into_body().into_reader()));
    }
    let caminho = dados::expandir(endereco.strip_prefix("file://").unwrap_or(endereco));
    let arquivo =
        File::open(&caminho).map_err(|e| format!("não foi possível ler {caminho:?}: {e}"))?;
    Ok(Box::new(arquivo))
}

/// O endereço de um pacote, visto de onde o índice está.
fn resolver(indice: &str, url: &str) -> String {
    if da_rede(url) || url.starts_with("file://") || Path::new(url).is_absolute() {
        return url.into();
    }
    match indice.rfind(['/', '\\']) {
        Some(fim) => format!("{}{url}", &indice[..=fim]),
        None => url.into(),
    }
}

/// A versão vira nome de pasta: nada de barras nem de `..`.
fn versao_valida(versao: &str) -> bool {
    versao.starts_with(|c: char| c.is_ascii_digit())
        && !versao.contains("..")
        && versao
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".+-".contains(c))
}

/// Lê todas as entradas válidas do índice, com URLs resolvidas.
pub fn ler_todas_do_indice(endereco: &str) -> Result<Vec<Versao>, String> {
    let endereco = endereco.trim();
    if endereco.is_empty() {
        return Err("diga o endereço do índice de versões".into());
    }
    let mut texto = String::new();
    abrir(endereco)?
        .take(TAMANHO_DO_INDICE)
        .read_to_string(&mut texto)
        .map_err(|e| format!("não foi possível ler o índice: {e}"))?;
    let indice: Indice = ron::from_str(&texto).map_err(|e| format!("índice inválido: {e}"))?;
    Ok(indice
        .versoes
        .into_iter()
        .filter(|v| versao_valida(&v.versao))
        .map(|mut v| {
            v.url = resolver(endereco, &v.url);
            v
        })
        .collect())
}

/// Pasta raiz onde o editor procura modelos de exportação:
/// `~/.config/chronos-engine/modelos` (ou `CHRONOS_MODELOS`).
pub fn pasta_modelos() -> Option<PathBuf> {
    if let Some(pasta) = std::env::var_os("CHRONOS_MODELOS") {
        return Some(PathBuf::from(pasta));
    }
    Some(dados::Lista::caminho()?.parent()?.join("modelos"))
}

/// Verdadeiro se o modelo `<versao>/<plataforma>` já está instalado e íntegro.
pub fn modelo_instalado(base_modelos: &Path, versao: &str, plataforma: &str) -> bool {
    let pasta = base_modelos.join(versao).join(plataforma);
    let Ok(editor) = dados::ler_editor(&pasta) else {
        return false;
    };
    if editor.versao != versao || !editor.executavel.is_file() {
        return false;
    }
    if plataforma == "web" {
        pasta.join("chronos_jogo_bg.wasm").is_file()
    } else {
        true
    }
}

/// Baixa, valida e instala um modelo de exportação em `<base_modelos>/<versao>/<plataforma>/`.
pub fn instalar_modelo(
    modelo: &Versao,
    base_modelos: &Path,
    progresso: &Progresso,
) -> Result<PathBuf, String> {
    if !versao_valida(&modelo.versao) {
        return Err("versão inválida".into());
    }
    if modelo.plataforma.is_empty()
        || modelo.plataforma.contains(['/', '\\'])
        || modelo.plataforma.contains("..")
    {
        return Err("plataforma inválida".into());
    }
    if !base_modelos.is_absolute() {
        return Err("caminho inválido para a pasta de modelos".into());
    }
    let erro = |e: std::io::Error| format!("não foi possível instalar o modelo: {e}");
    let destino = base_modelos.join(&modelo.versao).join(&modelo.plataforma);
    let temporaria = base_modelos
        .join(TEMPORARIA)
        .join(format!("{}-{}", modelo.versao, modelo.plataforma));
    let _ = fs::remove_dir_all(&temporaria);
    fs::create_dir_all(&temporaria).map_err(erro)?;
    let _descartar = Descartar(temporaria.clone());

    let pacote = temporaria.join("pacote.tar.gz");
    baixar(modelo, &pacote, progresso)?;
    let conteudo = temporaria.join("conteudo");
    let arquivo = File::open(&pacote).map_err(erro)?;
    tar::Archive::new(GzDecoder::new(arquivo))
        .unpack(&conteudo)
        .map_err(|e| format!("não foi possível abrir o pacote: {e}"))?;

    let raiz = fs::read_dir(&conteudo)
        .ok()
        .and_then(|itens| {
            let itens: Vec<PathBuf> = itens.flatten().map(|i| i.path()).collect();
            match itens.as_slice() {
                [unica] if unica.is_dir() => Some(unica.clone()),
                _ => None,
            }
        })
        .unwrap_or(conteudo);
    let editor = dados::ler_editor(&raiz).map_err(|e| format!("o modelo não serve: {e}"))?;
    if editor.versao != modelo.versao {
        return Err(format!(
            "o modelo é da versão {}, e não da {}",
            editor.versao, modelo.versao
        ));
    }
    let raiz = dunce::canonicalize(raiz).map_err(erro)?;
    if !editor.executavel.starts_with(&raiz) {
        return Err("o modelo não serve: o executável fica fora dele".into());
    }
    if modelo.plataforma == "web" && !raiz.join("chronos_jogo_bg.wasm").is_file() {
        return Err("o modelo Web está incompleto (falta chronos_jogo_bg.wasm)".into());
    }

    if let Some(pai) = destino.parent() {
        fs::create_dir_all(pai).map_err(erro)?;
    }
    if destino.exists() {
        let antiga = temporaria.join("antiga");
        fs::rename(&destino, &antiga).map_err(erro)?;
        if let Err(e) = fs::rename(&raiz, &destino) {
            let _ = fs::rename(&antiga, &destino);
            return Err(erro(e));
        }
    } else {
        fs::rename(&raiz, &destino).map_err(erro)?;
    }
    Ok(destino)
}

/// As versões do índice feitas para este sistema, a mais nova primeiro.
#[cfg(test)]
pub fn ler_indice(endereco: &str) -> Result<Vec<Versao>, String> {
    let aqui = plataforma();
    let mut versoes: Vec<Versao> = ler_todas_do_indice(endereco)?
        .into_iter()
        .filter(|v| v.plataforma == aqui)
        .collect();
    // 0.10.0 vem depois de 0.9.0.
    versoes.sort_by_cached_key(|v| {
        let numeros = v.versao.split(['.', '-', '+']);
        let numeros: Vec<u64> = numeros.map(|n| n.parse().unwrap_or(0)).collect();
        std::cmp::Reverse(numeros)
    });
    Ok(versoes)
}

/// Apaga a pasta ao sair, com ou sem erro.
struct Descartar(PathBuf);

impl Drop for Descartar {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Grava o pacote em `destino`, conferindo o tamanho e o SHA-256.
fn baixar(versao: &Versao, destino: &Path, progresso: &Progresso) -> Result<(), String> {
    let mut origem = abrir(&versao.url)?;
    let mut arquivo = File::create(destino).map_err(|e| e.to_string())?;
    let mut soma = Sha256::new();
    let mut pedaco = vec![0; 64 * 1024];
    let mut total = 0;
    loop {
        if progresso.cancelar.load(Ordering::Relaxed) {
            return Err("cancelado".into());
        }
        let lidos = origem
            .read(&mut pedaco)
            .map_err(|e| format!("o download foi interrompido: {e}"))?;
        if lidos == 0 {
            break;
        }
        total += lidos as u64;
        if total > versao.tamanho {
            return Err("o pacote é maior do que o índice diz".into());
        }
        soma.update(&pedaco[..lidos]);
        arquivo
            .write_all(&pedaco[..lidos])
            .map_err(|e| format!("não foi possível gravar o pacote: {e}"))?;
        progresso.baixado.store(total, Ordering::Relaxed);
    }
    if total != versao.tamanho {
        return Err(format!(
            "download incompleto: {total} de {} bytes",
            versao.tamanho
        ));
    }
    let soma: String = soma.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !soma.eq_ignore_ascii_case(versao.sha256.trim()) {
        return Err("o SHA-256 não confere; o pacote foi descartado".into());
    }
    Ok(())
}

/// Baixa e instala em `pasta/<versão>/`. A pasta da versão só aparece depois de
/// o pacote ser conferido e aberto por inteiro.
pub fn instalar(versao: &Versao, pasta: &Path, progresso: &Progresso) -> Result<Editor, String> {
    if !versao_valida(&versao.versao) {
        return Err("versão inválida".into());
    }
    if !pasta.is_absolute() {
        return Err("escreva o caminho completo da pasta dos editores".into());
    }
    let destino = pasta.join(&versao.versao);
    let ocupada = fs::read_dir(&destino).is_ok_and(|mut itens| itens.next().is_some());
    if ocupada && dados::ler_editor(&destino).is_err() {
        return Err(format!("a pasta não está vazia: {}", destino.display()));
    }
    let erro = |e: std::io::Error| format!("não foi possível instalar: {e}");
    let temporaria = pasta.join(TEMPORARIA).join(&versao.versao);
    // Sobras de uma tentativa que foi interrompida.
    let _ = fs::remove_dir_all(&temporaria);
    fs::create_dir_all(&temporaria).map_err(erro)?;
    let _descartar = Descartar(temporaria.clone());

    let pacote = temporaria.join("pacote.tar.gz");
    baixar(versao, &pacote, progresso)?;
    let conteudo = temporaria.join("conteudo");
    let arquivo = File::open(&pacote).map_err(erro)?;
    // O `tar` recusa caminhos que saiam da pasta.
    tar::Archive::new(GzDecoder::new(arquivo))
        .unpack(&conteudo)
        .map_err(|e| format!("não foi possível abrir o pacote: {e}"))?;

    // O editor pode estar na raiz do pacote ou dentro de uma única pasta.
    let raiz = fs::read_dir(&conteudo)
        .ok()
        .and_then(|itens| {
            let itens: Vec<PathBuf> = itens.flatten().map(|i| i.path()).collect();
            match itens.as_slice() {
                [unica] if unica.is_dir() => Some(unica.clone()),
                _ => None,
            }
        })
        .unwrap_or(conteudo);
    let editor = dados::ler_editor(&raiz).map_err(|e| format!("o pacote não serve: {e}"))?;
    if editor.versao != versao.versao {
        return Err(format!(
            "o pacote é da versão {}, e não da {}",
            editor.versao, versao.versao
        ));
    }
    let raiz = dunce::canonicalize(raiz).map_err(erro)?;
    if !editor.executavel.starts_with(&raiz) {
        return Err("o pacote não serve: o executável fica fora dele".into());
    }

    if ocupada {
        let antiga = temporaria.join("antiga");
        fs::rename(&destino, &antiga).map_err(erro)?;
        if let Err(e) = fs::rename(&raiz, &destino) {
            let _ = fs::rename(&antiga, &destino);
            return Err(erro(e));
        }
    } else {
        let _ = fs::remove_dir(&destino);
        fs::rename(&raiz, &destino).map_err(erro)?;
    }
    dados::ler_editor(&destino)
}

#[cfg(test)]
mod testes {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use std::net::TcpListener;

    fn pasta(nome: &str) -> PathBuf {
        let pasta =
            std::env::temp_dir().join(format!("chronos-baixar-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&pasta);
        fs::create_dir_all(&pasta).unwrap();
        dunce::canonicalize(pasta).unwrap()
    }

    /// Um pacote como o que se publica, e a entrada dele no índice.
    fn pacote(base: &Path, versao: &str, dentro: &str) -> Versao {
        let caminho = base.join(format!("{versao}.tar.gz"));
        let gz = GzEncoder::new(File::create(&caminho).unwrap(), Compression::fast());
        let mut tar = tar::Builder::new(gz);
        let descricao = format!("(versao: \"{dentro}\", executavel: \"chronos_engine\")");
        for (nome, texto) in [("editor.ron", descricao.as_str()), ("chronos_engine", "x")] {
            let mut cabecalho = tar::Header::new_gnu();
            cabecalho.set_size(texto.len() as u64);
            cabecalho.set_mode(0o755);
            tar.append_data(&mut cabecalho, format!("{versao}/{nome}"), texto.as_bytes())
                .unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
        let bytes = fs::read(&caminho).unwrap();
        Versao {
            versao: versao.into(),
            plataforma: plataforma(),
            url: caminho.display().to_string(),
            tamanho: bytes.len() as u64,
            sha256: Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        }
    }

    #[test]
    fn o_indice_local_so_mostra_o_que_serve_aqui() {
        let base = pasta("indice");
        let entrada = |versao: &str, plataforma: &str| {
            format!(
                "(versao: \"{versao}\", plataforma: \"{plataforma}\", url: \"a.tar.gz\", tamanho: 1, sha256: \"\"),"
            )
        };
        let aqui = plataforma();
        let texto = format!(
            "(versoes: [{}{}{}{}])",
            entrada("0.9.0", &aqui),
            entrada("0.10.0", &aqui),
            entrada("1.0.0", "outro-sistema"),
            entrada("../fora", &aqui),
        );
        let indice = base.join("versoes.ron");
        fs::write(&indice, texto).unwrap();
        let endereco = format!("file://{}", indice.display());
        let versoes = ler_indice(&endereco).unwrap();
        let nomes: Vec<&str> = versoes.iter().map(|v| v.versao.as_str()).collect();
        assert_eq!(nomes, ["0.10.0", "0.9.0"]);
        let barra = std::path::MAIN_SEPARATOR;
        assert_eq!(
            versoes[0].url,
            format!("file://{}{barra}a.tar.gz", base.display())
        );
        assert!(ler_indice("").is_err());
        assert!(ler_indice("/nao/existe.ron").is_err());
        fs::write(&indice, "<html>").unwrap();
        assert!(ler_indice(&endereco).unwrap_err().contains("inválido"));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn so_o_pacote_inteiro_e_certo_vira_editor() {
        let base = pasta("instalar");
        let editores = base.join("editores");
        let certo = pacote(&base, "0.2.0", "0.2.0");
        let progresso = Progresso::default();
        let destino = editores.join("0.2.0");

        let mut ruim = certo.clone();
        ruim.sha256 = "0".repeat(64);
        assert!(
            instalar(&ruim, &editores, &progresso)
                .unwrap_err()
                .contains("SHA-256")
        );
        let mut curto = certo.clone();
        curto.tamanho += 10;
        assert!(
            instalar(&curto, &editores, &progresso)
                .unwrap_err()
                .contains("incompleto")
        );
        let trocado = pacote(&base, "0.3.0", "9.9.9");
        assert!(
            instalar(&trocado, &editores, &progresso)
                .unwrap_err()
                .contains("9.9.9")
        );
        let parado = Progresso::default();
        parado.cancelar.store(true, Ordering::Relaxed);
        assert_eq!(
            instalar(&certo, &editores, &parado),
            Err("cancelado".into())
        );
        // Nada disso deixou um editor, nem sobras.
        assert!(!destino.exists() && !editores.join("0.3.0").exists());
        assert_eq!(fs::read_dir(editores.join(TEMPORARIA)).unwrap().count(), 0);

        let editor = instalar(&certo, &editores, &progresso).unwrap();
        assert_eq!(editor.executavel, destino.join("chronos_engine"));
        assert_eq!(progresso.baixado.load(Ordering::Relaxed), certo.tamanho);
        // De novo, por cima; uma falha não estraga o que já está instalado.
        instalar(&certo, &editores, &progresso).unwrap();
        assert!(instalar(&ruim, &editores, &progresso).is_err());
        assert!(dados::ler_editor(&destino).is_ok());

        // Uma pasta que não é de um editor não é apagada.
        fs::remove_file(destino.join("editor.ron")).unwrap();
        assert!(instalar(&certo, &editores, &progresso).is_err());
        assert!(destino.join("chronos_engine").is_file());
        fs::remove_dir_all(base).unwrap();
    }

    /// Um servidor de uma resposta, que promete `prometido` bytes.
    fn servir(corpo: Vec<u8>, prometido: usize) -> String {
        let porta = TcpListener::bind("127.0.0.1:0").unwrap();
        let endereco = format!("http://{}/p.tar.gz", porta.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut cliente, _) = porta.accept().unwrap();
            let _ = cliente.read(&mut [0; 4096]);
            let cabecalho = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {prometido}\r\nConnection: close\r\n\r\n"
            );
            cliente.write_all(cabecalho.as_bytes()).unwrap();
            cliente.write_all(&corpo).unwrap();
        });
        endereco
    }

    #[test]
    fn baixa_pela_rede_e_recusa_o_que_parou_no_meio() {
        let base = pasta("rede");
        let editores = base.join("editores");
        let mut versao = pacote(&base, "0.4.0", "0.4.0");
        let bytes = fs::read(&versao.url).unwrap();
        let progresso = Progresso::default();

        versao.url = servir(bytes[..bytes.len() / 2].to_vec(), bytes.len());
        assert!(instalar(&versao, &editores, &progresso).is_err());
        assert!(!editores.join("0.4.0").exists());

        versao.url = servir(bytes.clone(), bytes.len());
        assert_eq!(
            instalar(&versao, &editores, &progresso).unwrap().versao,
            "0.4.0"
        );
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn instala_e_reconhece_modelo_de_exportacao() {
        let base = pasta("modelo");
        let modelos = base.join("modelos");
        let caminho_tar = base.join("web.tar.gz");
        let gz = GzEncoder::new(File::create(&caminho_tar).unwrap(), Compression::fast());
        let mut tar = tar::Builder::new(gz);
        let desc = "(versao: \"0.8.4\", executavel: \"chronos_jogo.js\")";
        for (nome, dados) in [
            ("editor.ron", desc.as_bytes()),
            ("chronos_jogo.js", b"export default function() {}"),
            ("chronos_jogo_bg.wasm", b"\0asm\x01\x00\x00\x00"),
        ] {
            let mut cab = tar::Header::new_gnu();
            cab.set_size(dados.len() as u64);
            cab.set_mode(0o644);
            tar.append_data(&mut cab, nome, dados).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
        let bytes = fs::read(&caminho_tar).unwrap();
        let modelo = Versao {
            versao: "0.8.4".into(),
            plataforma: "web".into(),
            url: caminho_tar.display().to_string(),
            tamanho: bytes.len() as u64,
            sha256: Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        };
        assert!(!modelo_instalado(&modelos, "0.8.4", "web"));
        let progresso = Progresso::default();
        let instalado = instalar_modelo(&modelo, &modelos, &progresso).unwrap();
        assert_eq!(instalado, modelos.join("0.8.4").join("web"));
        assert!(modelo_instalado(&modelos, "0.8.4", "web"));
        fs::remove_dir_all(base).unwrap();
    }
}
