//! Exportação Web (`wasm32-unknown-unknown` + `wasm-bindgen` + `assets.pak`).

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

use super::{
    ALVO_WEB, DescricaoEditor, MARCADOR, PACOTE_WEB, Plataforma, WASM_BINDGEN_VERSAO,
    conferir_destino, empacotar::copiar_pasta, pasta_modelo_web, pasta_tem_arquivos,
    windows::caminho_compilado,
};
use crate::inicio::{ARQUIVO_DO_EDITOR, VERSAO};

pub fn modelo_web_padrao_valido(modelos_raiz: Option<&Path>) -> bool {
    pasta_modelo_web(modelos_raiz).is_some_and(|p| conferir_modelo_web(&p).is_ok())
}

pub(super) fn dica_modelo_web(pasta_padrao: Option<&Path>) -> String {
    let onde = pasta_padrao.map_or_else(
        || format!("~/.config/chronos-engine/modelos/{VERSAO}/{PACOTE_WEB}"),
        |p| p.display().to_string(),
    );
    format!(
        "use o botão \"Baixar modelo\" em Arquivo > Build do jogo, coloque um modelo Web da \
         versão {VERSAO} (com {ARQUIVO_DO_EDITOR}, chronos_jogo.js e chronos_jogo_bg.wasm) em {onde} \
         ou compile pelo código-fonte com `rustup target add {ALVO_WEB}` e \
         `cargo install wasm-bindgen-cli --version {WASM_BINDGEN_VERSAO} --locked`"
    )
}

/// Confere uma pasta de modelo Web: exige `editor.ron` da mesma versão,
/// `chronos_jogo.js` e `chronos_jogo_bg.wasm` com cabeçalho WASM (`\0asm`).
pub fn conferir_modelo_web(caminho: &Path) -> Result<(PathBuf, PathBuf), String> {
    if !caminho.exists() {
        return Err(format!(
            "modelo Web não encontrado em {}: {}",
            caminho.display(),
            dica_modelo_web(None)
        ));
    }
    let pasta = if caminho.is_dir() {
        caminho.to_path_buf()
    } else {
        caminho
            .parent()
            .ok_or_else(|| format!("caminho inválido para o modelo Web: {}", caminho.display()))?
            .to_path_buf()
    };
    let arquivo_editor = pasta.join(ARQUIVO_DO_EDITOR);
    let texto = fs::read_to_string(&arquivo_editor).map_err(|_| {
        format!(
            "falta {ARQUIVO_DO_EDITOR} em {} para confirmar a versão {VERSAO}: {}",
            pasta.display(),
            dica_modelo_web(None)
        )
    })?;
    let descricao: DescricaoEditor = ron::from_str(&texto).map_err(|e| {
        format!(
            "{ARQUIVO_DO_EDITOR} inválido em {}: {e}",
            arquivo_editor.display()
        )
    })?;
    if descricao.versao != VERSAO {
        return Err(format!(
            "modelo Web da versão {}, mas este editor é {VERSAO}: {}",
            descricao.versao,
            dica_modelo_web(None)
        ));
    }
    let js = pasta.join(&descricao.executavel);
    let wasm = pasta.join("chronos_jogo_bg.wasm");
    if !js.is_file() || !wasm.is_file() {
        return Err(format!(
            "modelo Web incompleto em {} (precisa de {} e chronos_jogo_bg.wasm)",
            pasta.display(),
            descricao.executavel
        ));
    }
    if !parece_wasm(&wasm)? {
        return Err(format!(
            "{} não é um arquivo WebAssembly válido",
            wasm.display()
        ));
    }
    Ok((js, wasm))
}

pub(super) fn parece_wasm(caminho: &Path) -> Result<bool, String> {
    let mut arquivo = fs::File::open(caminho).map_err(|e| e.to_string())?;
    let mut inicio = [0u8; 4];
    match arquivo.read_exact(&mut inicio) {
        Ok(()) => Ok(&inicio == b"\0asm"),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) struct PedidoWeb<'a> {
    pub engine: &'a Path,
    pub alvo: &'a Path,
    pub do_codigo: bool,
    pub assets: &'a Path,
    pub destino: &'a Path,
    pub nome: &'a str,
    pub icone: &'a str,
    pub modelo: Option<&'a Path>,
    pub pasta_padrao: Option<&'a Path>,
}

pub(super) fn exportar_web(pedido: PedidoWeb<'_>) -> Result<PathBuf, String> {
    let PedidoWeb {
        engine,
        alvo,
        do_codigo,
        assets,
        destino,
        nome,
        icone,
        modelo,
        pasta_padrao,
    } = pedido;
    conferir_destino(destino, assets)?;
    let erro = |e: std::io::Error| e.to_string();
    fs::create_dir_all(destino).map_err(erro)?;
    fs::write(destino.join(MARCADOR), "").map_err(erro)?;

    // Modelo explícito ou padrão -> copia direto sem compilar.
    let par_modelo = if let Some(caminho) = modelo {
        Some(conferir_modelo_web(caminho)?)
    } else if let Some(padrao) = pasta_padrao
        && pasta_tem_arquivos(padrao)
    {
        Some(conferir_modelo_web(padrao)?)
    } else {
        None
    };

    if let Some((js, wasm)) = par_modelo {
        fs::copy(js, destino.join("chronos_jogo.js")).map_err(erro)?;
        fs::copy(wasm, destino.join("chronos_jogo_bg.wasm")).map_err(erro)?;
    } else if do_codigo {
        let wasm = compilar_web(engine, alvo)?;
        gerar_bindgen(&wasm, destino)?;
    } else {
        return Err(format!(
            "falta o modelo Web da versão {VERSAO} para exportar fora do código-fonte: {}",
            dica_modelo_web(pasta_padrao)
        ));
    }

    empacotar_assets_web(assets, destino, nome, icone)
}

fn compilar_web(engine: &Path, alvo: &Path) -> Result<PathBuf, String> {
    let mut rustflags = std::env::var("RUSTFLAGS").unwrap_or_default();
    if !rustflags.contains("getrandom_backend") {
        if !rustflags.is_empty() {
            rustflags.push(' ');
        }
        rustflags.push_str("--cfg getrandom_backend=\"wasm_js\"");
    }
    let saida = Command::new("cargo")
        .args([
            "build",
            "--release",
            "--bin",
            "chronos_engine",
            "--target",
            ALVO_WEB,
            "--manifest-path",
        ])
        .arg(engine.join("Cargo.toml"))
        .env("RUSTFLAGS", rustflags)
        .output()
        .map_err(|e| format!("não foi possível rodar o cargo: {e}"))?;
    if !saida.status.success() {
        let erros = String::from_utf8_lossy(&saida.stderr);
        if erros.contains(ALVO_WEB) && erros.contains("target may not be installed") {
            return Err(format!(
                "alvo {ALVO_WEB} não instalado. Instale com `rustup target add {ALVO_WEB}` \
                 e `cargo install wasm-bindgen-cli --version {WASM_BINDGEN_VERSAO} --locked`"
            ));
        }
        let fim: Vec<&str> = erros.lines().rev().take(8).collect();
        let fim: Vec<&str> = fim.into_iter().rev().collect();
        return Err(fim.join("\n"));
    }
    let binario = caminho_compilado(alvo, Plataforma::Web, false);
    if !binario.is_file() {
        return Err(format!(
            "compilação Web terminou, mas o .wasm não apareceu em {}",
            binario.display()
        ));
    }
    Ok(binario)
}

fn gerar_bindgen(wasm: &Path, destino: &Path) -> Result<(), String> {
    let saida = Command::new("wasm-bindgen")
        .args([
            "--target",
            "web",
            "--no-typescript",
            "--out-name",
            "chronos_jogo",
            "--out-dir",
        ])
        .arg(destino)
        .arg(wasm)
        .output()
        .map_err(|e| {
            format!(
                "wasm-bindgen não encontrado ({e}). Instale com \
                 `cargo install wasm-bindgen-cli --version {WASM_BINDGEN_VERSAO} --locked`"
            )
        })?;
    if !saida.status.success() {
        let erros = String::from_utf8_lossy(&saida.stderr);
        return Err(format!(
            "erro no wasm-bindgen (confira a versão {WASM_BINDGEN_VERSAO}): {}",
            erros.trim()
        ));
    }
    Ok(())
}

pub(super) fn empacotar_assets_web(
    assets: &Path,
    destino: &Path,
    nome: &str,
    icone: &str,
) -> Result<PathBuf, String> {
    let erro = |e: std::io::Error| e.to_string();
    let copia = destino.join("assets");
    if copia.exists() {
        fs::remove_dir_all(&copia).map_err(erro)?;
    }
    copiar_pasta(assets, &copia).map_err(erro)?;
    let pacote = crate::arquivos::empacotar_pasta(assets)?;
    fs::write(destino.join("assets.pak"), pacote).map_err(erro)?;
    let html = gerar_index_html(nome, icone);
    let index = destino.join("index.html");
    fs::write(&index, html).map_err(erro)?;
    Ok(index)
}

pub(super) fn escapar_html(texto: &str) -> String {
    texto
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(super) fn gerar_index_html(nome: &str, icone: &str) -> String {
    let titulo = escapar_html(if nome.trim().is_empty() {
        "Chronos Engine"
    } else {
        nome.trim()
    });
    let favicon = if icone.trim().is_empty() {
        String::new()
    } else {
        format!(
            "\n  <link rel=\"icon\" href=\"./assets/{}\" />",
            escapar_html(icone.trim())
        )
    };
    format!(
        r#"<!DOCTYPE html>
<html lang="pt-BR">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>{titulo}</title>{favicon}
  <style>
    html, body {{
      margin: 0;
      padding: 0;
      width: 100%;
      height: 100%;
      overflow: hidden;
      background: #14161a;
      color: #e6e8ec;
      font-family: system-ui, -apple-system, sans-serif;
    }}
    #chronos-canvas {{
      width: 100vw;
      height: 100vh;
      display: block;
      outline: none;
    }}
    #estado {{
      position: fixed;
      inset: 0;
      display: flex;
      align-items: center;
      justify-content: center;
      padding: 24px;
      text-align: center;
      background: #14161a;
      z-index: 10;
    }}
  </style>
</head>
<body>
  <div id="estado">Carregando {titulo}...</div>
  <canvas id="chronos-canvas" tabindex="0"></canvas>
  <script type="module">
    const estado = document.getElementById('estado');
    if (location.protocol === 'file:') {{
      estado.textContent = 'Abra por um servidor HTTP (ex.: python3 -m http.server), não por file://.';
    }} else {{
      import('./chronos_jogo.js')
        .then(async (modulo) => {{
          const resp = await fetch('./assets.pak');
          if (!resp.ok) throw new Error('Falha ao baixar assets.pak (' + resp.status + ')');
          const pacote = new Uint8Array(await resp.arrayBuffer());
          await modulo.default();
          estado.style.display = 'none';
          try {{
            modulo.iniciar_jogo(pacote);
          }} catch (e) {{
            const msg = String(e || '');
            if (!msg.includes('Using exceptions for control flow')) throw e;
          }}
        }})
        .catch((erro) => {{
          estado.style.display = 'flex';
          estado.textContent = 'Erro ao iniciar o jogo: ' + erro;
          console.error(erro);
        }});
    }}
  </script>
</body>
</html>
"#
    )
}
