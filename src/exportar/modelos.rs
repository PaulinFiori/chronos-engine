//! Download e instalação automática dos modelos de exportação (Web, Android e Windows)
//! publicados no índice `versoes.ron` dos Releases.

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

use super::{
    PACOTE_ANDROID, PACOTE_WEB, PACOTE_WINDOWS, Plataforma, conferir_modelo_android,
    conferir_modelo_web, conferir_modelo_windows, pasta_modelo,
};
use crate::inicio::VERSAO;

/// Índice oficial publicado nos Releases do repositório.
pub const INDICE_PADRAO: &str =
    "https://github.com/PaulinFiori/chronos-engine/releases/latest/download/versoes.ron";

const TEMPORARIA: &str = ".baixando";
const TAMANHO_DO_INDICE: u64 = 1024 * 1024;

#[derive(Deserialize, Debug, Clone, PartialEq)]
struct EntradaIndice {
    versao: String,
    plataforma: String,
    url: String,
    tamanho: u64,
    sha256: String,
}

#[derive(Deserialize)]
struct Indice {
    versoes: Vec<EntradaIndice>,
}

/// Progresso e sinal de cancelamento do download de um modelo.
#[derive(Default)]
pub struct ProgressoModelo {
    pub baixado: AtomicU64,
    pub total: AtomicU64,
    pub cancelar: AtomicBool,
}

/// URL do índice: respeita `CHRONOS_INDICE` quando definida e não vazia.
pub fn indice_url() -> String {
    std::env::var("CHRONOS_INDICE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| INDICE_PADRAO.to_string())
}

/// Nome do pacote no `versoes.ron` para uma plataforma de exportação.
pub fn nome_pacote(plataforma: Plataforma) -> Option<&'static str> {
    match plataforma {
        Plataforma::Web => Some(PACOTE_WEB),
        Plataforma::Android => Some(PACOTE_ANDROID),
        Plataforma::Windows => Some(PACOTE_WINDOWS),
        Plataforma::EsteSistema => None,
    }
}

fn da_rede(endereco: &str) -> bool {
    endereco.starts_with("https://") || endereco.starts_with("http://")
}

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
    let caminho = expandir(endereco.strip_prefix("file://").unwrap_or(endereco));
    let arquivo =
        File::open(&caminho).map_err(|e| format!("não foi possível ler {caminho:?}: {e}"))?;
    Ok(Box::new(arquivo))
}

fn expandir(caminho: &str) -> PathBuf {
    match (caminho.strip_prefix("~/"), crate::config::casa()) {
        (Some(resto), Some(casa)) => casa.join(resto),
        _ => PathBuf::from(caminho),
    }
}

fn resolver(indice: &str, url: &str) -> String {
    if da_rede(url) || url.starts_with("file://") || Path::new(url).is_absolute() {
        return url.into();
    }
    match indice.rfind(['/', '\\']) {
        Some(fim) => format!("{}{url}", &indice[..=fim]),
        None => url.into(),
    }
}

/// Remove a pasta temporária automaticamente ao sair do escopo.
struct Descartar(PathBuf);

impl Drop for Descartar {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn ler_entrada(indice: &str, versao: &str, pacote: &str) -> Result<EntradaIndice, String> {
    let indice = indice.trim();
    if indice.is_empty() {
        return Err("endereço do índice de versões vazio".into());
    }
    let mut texto = String::new();
    abrir(indice)?
        .take(TAMANHO_DO_INDICE)
        .read_to_string(&mut texto)
        .map_err(|e| format!("não foi possível ler o índice: {e}"))?;
    let lido: Indice = ron::from_str(&texto).map_err(|e| format!("índice inválido: {e}"))?;
    lido.versoes
        .into_iter()
        .find(|e| e.versao == versao && e.plataforma == pacote)
        .map(|mut e| {
            e.url = resolver(indice, &e.url);
            e
        })
        .ok_or_else(|| {
            format!(
                "o modelo {pacote} da versão {versao} ainda não está publicado no índice ({indice})"
            )
        })
}

fn baixar(
    entrada: &EntradaIndice,
    destino: &Path,
    progresso: &ProgressoModelo,
) -> Result<(), String> {
    progresso.total.store(entrada.tamanho, Ordering::Relaxed);
    progresso.baixado.store(0, Ordering::Relaxed);
    let mut origem = abrir(&entrada.url)?;
    let mut arquivo = File::create(destino).map_err(|e| e.to_string())?;
    let mut soma = Sha256::new();
    let mut pedaco = vec![0; 64 * 1024];
    let mut total = 0u64;
    loop {
        if progresso.cancelar.load(Ordering::Relaxed) {
            return Err("download cancelado".into());
        }
        let lidos = origem
            .read(&mut pedaco)
            .map_err(|e| format!("o download foi interrompido: {e}"))?;
        if lidos == 0 {
            break;
        }
        total += lidos as u64;
        if total > entrada.tamanho {
            return Err("o pacote é maior do que o índice informa".into());
        }
        soma.update(&pedaco[..lidos]);
        arquivo
            .write_all(&pedaco[..lidos])
            .map_err(|e| format!("não foi possível gravar o pacote: {e}"))?;
        progresso.baixado.store(total, Ordering::Relaxed);
    }
    if total != entrada.tamanho {
        return Err(format!(
            "download incompleto: {total} de {} bytes",
            entrada.tamanho
        ));
    }
    let calculado: String = soma.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !calculado.eq_ignore_ascii_case(entrada.sha256.trim()) {
        return Err("o SHA-256 não confere; o pacote foi descartado".into());
    }
    Ok(())
}

pub(super) fn validar_modelo(plataforma: Plataforma, raiz: &Path) -> Result<(), String> {
    match plataforma {
        Plataforma::Web => conferir_modelo_web(raiz).map(|_| ()),
        Plataforma::Android => conferir_modelo_android(raiz).map(|_| ()),
        Plataforma::Windows => conferir_modelo_windows(raiz).map(|_| ()),
        Plataforma::EsteSistema => Err("esta plataforma não usa modelo de exportação".into()),
    }
}

/// Baixa, valida (tamanho, SHA-256 e formato) e instala o modelo desta versão
/// em `~/.config/chronos-engine/modelos/<VERSAO>/<pacote>/`.
pub fn baixar_e_instalar_modelo(
    plataforma: Plataforma,
    indice: &str,
    modelos_raiz: Option<&Path>,
    progresso: &ProgressoModelo,
) -> Result<PathBuf, String> {
    let pacote = nome_pacote(plataforma)
        .ok_or_else(|| "esta plataforma não usa modelo de exportação".to_string())?;
    let destino = pasta_modelo(modelos_raiz, pacote)
        .ok_or_else(|| "não foi possível determinar a pasta de modelos".to_string())?;
    let base = destino
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "caminho inválido para a pasta de modelos".to_string())?;
    let entrada = ler_entrada(indice, VERSAO, pacote)?;

    let erro = |e: std::io::Error| format!("não foi possível instalar o modelo: {e}");
    let temporaria = base.join(TEMPORARIA).join(format!("{VERSAO}-{pacote}"));
    let _ = fs::remove_dir_all(&temporaria);
    fs::create_dir_all(&temporaria).map_err(erro)?;
    let _descartar = Descartar(temporaria.clone());

    let arquivo_tar = temporaria.join("pacote.tar.gz");
    baixar(&entrada, &arquivo_tar, progresso)?;
    let conteudo = temporaria.join("conteudo");
    let leitor = File::open(&arquivo_tar).map_err(erro)?;
    tar::Archive::new(GzDecoder::new(leitor))
        .unpack(&conteudo)
        .map_err(|e| format!("não foi possível extrair o pacote: {e}"))?;

    // Os arquivos podem estar na raiz do .tar.gz ou dentro de uma subpasta única.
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
    validar_modelo(plataforma, &raiz)?;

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

#[cfg(test)]
mod testes {
    use super::*;
    use crate::inicio::ARQUIVO_DO_EDITOR;
    use flate2::{Compression, write::GzEncoder};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;

    fn pasta_temp(nome: &str) -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let pasta = std::env::temp_dir().join(format!(
            "chronos-modelo-dl-{nome}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&pasta);
        fs::create_dir_all(&pasta).unwrap();
        pasta
    }

    fn empacotar_modelo(
        base: &Path,
        nome_tar: &str,
        arquivos: &[(&str, &[u8])],
        subpasta: Option<&str>,
    ) -> (PathBuf, u64, String) {
        let caminho = base.join(nome_tar);
        let gz = GzEncoder::new(File::create(&caminho).unwrap(), Compression::fast());
        let mut tar = tar::Builder::new(gz);
        for (nome, dados) in arquivos {
            let interno = subpasta.map_or_else(|| (*nome).to_string(), |s| format!("{s}/{nome}"));
            let mut cab = tar::Header::new_gnu();
            cab.set_size(dados.len() as u64);
            cab.set_mode(0o644);
            tar.append_data(&mut cab, interno, *dados).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
        let bytes = fs::read(&caminho).unwrap();
        let sha: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        (caminho, bytes.len() as u64, sha)
    }

    fn elf_arm64() -> Vec<u8> {
        let mut bytes = vec![0u8; 20];
        bytes[0..4].copy_from_slice(b"\x7fELF");
        bytes[4] = 2;
        bytes[18..20].copy_from_slice(&183u16.to_le_bytes());
        bytes
    }

    fn escrever_indice(base: &Path, entradas: &[(&str, &str, &str, u64, &str)]) -> PathBuf {
        let mut texto = String::from("(versoes: [\n");
        for (versao, plataforma, url, tamanho, sha256) in entradas {
            // `{url:?}` escapa as `\` dos caminhos do Windows.
            texto.push_str(&format!(
                "    (versao: \"{versao}\", plataforma: \"{plataforma}\", url: {url:?}, tamanho: {tamanho}, sha256: \"{sha256}\"),\n"
            ));
        }
        texto.push_str("])\n");
        let caminho = base.join("versoes.ron");
        fs::write(&caminho, texto).unwrap();
        caminho
    }

    #[test]
    fn baixa_e_instala_modelos_web_android_e_windows_do_indice_local() {
        let base = pasta_temp("local");
        let raiz_modelos = base.join("modelos");
        let desc_web = format!("(versao: \"{VERSAO}\", executavel: \"chronos_jogo.js\")");
        let desc_android = format!("(versao: \"{VERSAO}\", executavel: \"libchronos_engine.so\")");
        let desc_win = format!("(versao: \"{VERSAO}\", executavel: \"chronos_engine.exe\")");
        let so = elf_arm64();

        let (tar_web, tam_web, sha_web) = empacotar_modelo(
            &base,
            "web.tar.gz",
            &[
                (ARQUIVO_DO_EDITOR, desc_web.as_bytes()),
                ("chronos_jogo.js", b"export default function() {}"),
                ("chronos_jogo_bg.wasm", b"\0asm\x01\x00\x00\x00"),
            ],
            None,
        );
        let (tar_android, tam_android, sha_android) = empacotar_modelo(
            &base,
            "android.tar.gz",
            &[
                (ARQUIVO_DO_EDITOR, desc_android.as_bytes()),
                ("libchronos_engine.so", &so),
            ],
            Some("android"),
        );
        let (tar_win, tam_win, sha_win) = empacotar_modelo(
            &base,
            "windows.tar.gz",
            &[
                (ARQUIVO_DO_EDITOR, desc_win.as_bytes()),
                ("chronos_engine.exe", b"MZ\x90\x00"),
            ],
            None,
        );

        let indice = escrever_indice(
            &base,
            &[
                (
                    VERSAO,
                    PACOTE_WEB,
                    tar_web.file_name().unwrap().to_str().unwrap(),
                    tam_web,
                    &sha_web,
                ),
                (
                    VERSAO,
                    PACOTE_ANDROID,
                    tar_android.file_name().unwrap().to_str().unwrap(),
                    tam_android,
                    &sha_android,
                ),
                (
                    VERSAO,
                    PACOTE_WINDOWS,
                    tar_win.file_name().unwrap().to_str().unwrap(),
                    tam_win,
                    &sha_win,
                ),
            ],
        );
        let url_indice = format!("file://{}", indice.display());

        let prog = ProgressoModelo::default();
        let d_web =
            baixar_e_instalar_modelo(Plataforma::Web, &url_indice, Some(&raiz_modelos), &prog)
                .unwrap();
        assert!(conferir_modelo_web(&d_web).is_ok());

        let d_android =
            baixar_e_instalar_modelo(Plataforma::Android, &url_indice, Some(&raiz_modelos), &prog)
                .unwrap();
        assert!(conferir_modelo_android(&d_android).is_ok());

        let d_win =
            baixar_e_instalar_modelo(Plataforma::Windows, &url_indice, Some(&raiz_modelos), &prog)
                .unwrap();
        assert!(conferir_modelo_windows(&d_win).is_ok());

        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn recusa_sha_errado_versao_ausente_e_download_http_truncado() {
        let base = pasta_temp("erros");
        let raiz_modelos = base.join("modelos");
        let so = elf_arm64();
        let desc = format!("(versao: \"{VERSAO}\", executavel: \"libchronos_engine.so\")");
        let (tar_android, tam, sha) = empacotar_modelo(
            &base,
            "android.tar.gz",
            &[
                (ARQUIVO_DO_EDITOR, desc.as_bytes()),
                ("libchronos_engine.so", &so),
            ],
            None,
        );

        // SHA-256 inválido.
        let indice_sha = escrever_indice(
            &base,
            &[(
                VERSAO,
                PACOTE_ANDROID,
                &tar_android.display().to_string(),
                tam,
                "0000",
            )],
        );
        let prog = ProgressoModelo::default();
        assert!(
            baixar_e_instalar_modelo(
                Plataforma::Android,
                &indice_sha.display().to_string(),
                Some(&raiz_modelos),
                &prog
            )
            .unwrap_err()
            .contains("SHA-256")
        );

        // Versão ausente no índice.
        let indice_outro = escrever_indice(
            &base,
            &[(
                "0.0.1",
                PACOTE_ANDROID,
                &tar_android.display().to_string(),
                tam,
                &sha,
            )],
        );
        assert!(
            baixar_e_instalar_modelo(
                Plataforma::Android,
                &indice_outro.display().to_string(),
                Some(&raiz_modelos),
                &prog
            )
            .unwrap_err()
            .contains("ainda não está publicado")
        );

        // Servidor HTTP truncando o corpo.
        let servidor = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = servidor.local_addr().unwrap();
        let bytes = fs::read(&tar_android).unwrap();
        let corte = bytes.len() / 2;
        let thread = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = servidor.accept() {
                let mut req = [0u8; 512];
                let _ = stream.read(&mut req);
                let cab = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    corte
                );
                let _ = stream.write_all(cab.as_bytes());
                let _ = stream.write_all(&bytes[..corte]);
            }
        });
        let indice_http = escrever_indice(
            &base,
            &[(
                VERSAO,
                PACOTE_ANDROID,
                &format!("http://{addr}/modelo.tar.gz"),
                tam,
                &sha,
            )],
        );
        assert!(
            baixar_e_instalar_modelo(
                Plataforma::Android,
                &indice_http.display().to_string(),
                Some(&raiz_modelos),
                &prog
            )
            .unwrap_err()
            .contains("incompleto")
        );
        thread.join().unwrap();

        fs::remove_dir_all(base).unwrap();
    }

    /// Sem o modelo, o build espera o download e começa sozinho; com ele, não
    /// baixa de novo. Um pacote que não confere vira o erro do build.
    #[test]
    fn o_build_baixa_o_modelo_que_falta() {
        use crate::exportar::{BuildPedido, EstadoDoBuild, SituacaoDoBuild};
        let base = pasta_temp("depois");
        let assets = base.join("jogo/assets");
        fs::create_dir_all(assets.join("cenas")).unwrap();
        fs::write(assets.join("cenas/principal.ron"), "(objetos: [])").unwrap();
        let desc = format!("(versao: \"{VERSAO}\", executavel: \"chronos_jogo.js\")");
        let (tar, tamanho, sha) = empacotar_modelo(
            &base,
            "web.tar.gz",
            &[
                (ARQUIVO_DO_EDITOR, desc.as_bytes()),
                ("chronos_jogo.js", b"export default function() {}"),
                ("chronos_jogo_bg.wasm", b"\0asm\x01\x00\x00\x00"),
            ],
            None,
        );
        let tar = tar.to_str().unwrap();
        let mut estado = EstadoDoBuild {
            modelos_raiz: Some(base.join("modelos")),
            ..Default::default()
        };
        let pedido = BuildPedido {
            destino: base.join("jogo/build/web"),
            assets,
            destino_exibicao: "build/web".into(),
            nome: "Teste".into(),
            icone: String::new(),
            orientacao_android: Default::default(),
            plataforma: Plataforma::Web,
            servidor: false,
        };
        let terminar = |estado: &mut EstadoDoBuild| {
            for _ in 0..2000 {
                estado.atualizar();
                if !estado.em_andamento() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            format!("{:?}", estado.ultimo().unwrap().situacao)
        };

        let errado = "0".repeat(64);
        let indice = escrever_indice(&base, &[(VERSAO, PACOTE_WEB, tar, tamanho, &errado)]);
        estado.indice = Some(indice.display().to_string());
        estado.iniciar_baixando(pedido.clone()).unwrap();
        assert!(estado.iniciar_baixando(pedido.clone()).is_err());
        let erro = terminar(&mut estado);
        assert!(erro.contains("SHA-256"), "{erro}");
        assert!(!pedido.destino.exists());

        escrever_indice(&base, &[(VERSAO, PACOTE_WEB, tar, tamanho, &sha)]);
        estado.iniciar_baixando(pedido.clone()).unwrap();
        terminar(&mut estado);
        let situacao = &estado.ultimo().unwrap().situacao;
        assert!(
            matches!(situacao, SituacaoDoBuild::Concluido(_)),
            "{situacao:?}"
        );
        assert!(pedido.destino.join("index.html").is_file());

        // Já instalado: nem olha o índice.
        estado.indice = Some("/nao/existe.ron".into());
        estado.iniciar_baixando(pedido).unwrap();
        assert!(estado.download_em_andamento().is_none());
        assert!(terminar(&mut estado).contains("Concluido"));
        fs::remove_dir_all(base).unwrap();
    }
}
