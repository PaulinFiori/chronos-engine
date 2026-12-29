//! Exportação Android (APK ARM64 via `cargo-ndk` + Android SDK, sem Gradle).

use crate::config::ConfigDoProjeto;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

use super::{
    ALVO_ANDROID, ANDROID_API_MINIMA, DescricaoEditor, MARCADOR, PACOTE_ANDROID, Plataforma,
    conferir_destino,
    empacotar::{copiar_pasta, nome_sanitizado},
    pasta_modelo_android, pasta_tem_arquivos,
    web::escapar_html,
    windows::caminho_compilado,
};
use crate::inicio::{ARQUIVO_DO_EDITOR, VERSAO};

pub fn modelo_android_padrao_valido(modelos_raiz: Option<&Path>) -> bool {
    pasta_modelo_android(modelos_raiz).is_some_and(|p| conferir_modelo_android(&p).is_ok())
}

pub(super) fn dica_modelo_android(pasta_padrao: Option<&Path>) -> String {
    let onde = pasta_padrao.map_or_else(
        || format!("~/.config/chronos-engine/modelos/{VERSAO}/{PACOTE_ANDROID}"),
        |p| p.display().to_string(),
    );
    format!(
        "use o botão \"Baixar modelo\" em Arquivo > Build do jogo, coloque um modelo Android da \
         versão {VERSAO} (com {ARQUIVO_DO_EDITOR} e libchronos_engine.so ARM64) em {onde} ou \
         compile pelo código-fonte com `rustup target add {ALVO_ANDROID}`, \
         `cargo install cargo-ndk` e o Android SDK/NDK em ~/Android/Sdk"
    )
}

/// Confere uma pasta ou `.so` de modelo Android: exige `editor.ron` da mesma
/// versão deste editor e um binário ELF 64-bit ARM64 (`EM_AARCH64`).
pub fn conferir_modelo_android(caminho: &Path) -> Result<PathBuf, String> {
    if !caminho.exists() {
        return Err(format!(
            "modelo Android não encontrado em {}: {}",
            caminho.display(),
            dica_modelo_android(None)
        ));
    }
    let (pasta, so_escolhido) = if caminho.is_dir() {
        (caminho.to_path_buf(), None)
    } else {
        let pai = caminho.parent().ok_or_else(|| {
            format!(
                "caminho inválido para o modelo Android: {}",
                caminho.display()
            )
        })?;
        (pai.to_path_buf(), Some(caminho.to_path_buf()))
    };
    let arquivo_editor = pasta.join(ARQUIVO_DO_EDITOR);
    let texto = fs::read_to_string(&arquivo_editor).map_err(|_| {
        format!(
            "falta {ARQUIVO_DO_EDITOR} em {} para confirmar a versão {VERSAO}: {}",
            pasta.display(),
            dica_modelo_android(None)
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
            "modelo Android da versão {}, mas este editor é {VERSAO}: {}",
            descricao.versao,
            dica_modelo_android(None)
        ));
    }
    let biblioteca = so_escolhido.unwrap_or_else(|| pasta.join(&descricao.executavel));
    if !biblioteca.is_file() {
        return Err(format!(
            "biblioteca Android (.so) não encontrada em {}: {}",
            biblioteca.display(),
            dica_modelo_android(None)
        ));
    }
    if !parece_elf_arm64(&biblioteca)? {
        return Err(format!(
            "{} não é uma biblioteca ELF ARM64 (aarch64) válida para Android",
            biblioteca.display()
        ));
    }
    Ok(biblioteca)
}

pub(super) fn parece_elf_arm64(caminho: &Path) -> Result<bool, String> {
    let mut arquivo = fs::File::open(caminho).map_err(|e| e.to_string())?;
    let mut cabecalho = [0u8; 20];
    match arquivo.read_exact(&mut cabecalho) {
        Ok(()) => {
            let elf = &cabecalho[0..4] == b"\x7fELF";
            let bits64 = cabecalho[4] == 2;
            let maquina = u16::from_le_bytes([cabecalho[18], cabecalho[19]]);
            Ok(elf && bits64 && maquina == 183)
        }
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) struct FerramentasAndroid {
    android_jar: PathBuf,
    api_alvo: u32,
    aapt2: PathBuf,
    zipalign: PathBuf,
    apksigner: PathBuf,
    ndk: Option<PathBuf>,
}

fn achar_sdk_android() -> Result<FerramentasAndroid, String> {
    let raiz = std::env::var_os("ANDROID_HOME")
        .or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))
        .map(PathBuf::from)
        .or_else(|| Some(crate::config::casa()?.join("Android").join("Sdk")))
        .filter(|p| p.is_dir())
        .ok_or_else(|| {
            "Android SDK não encontrado. Defina ANDROID_HOME ou instale o SDK em ~/Android/Sdk \
             (com platforms;android-34, build-tools;34.0.0 e ndk)."
                .to_string()
        })?;

    // Maior API instalada em platforms/android-*
    let (api_alvo, android_jar) = fs::read_dir(raiz.join("platforms"))
        .map_err(|_| {
            format!(
                "pasta platforms/ não encontrada no Android SDK ({})",
                raiz.display()
            )
        })?
        .flatten()
        .filter_map(|e| {
            let nome = e.file_name().to_string_lossy().into_owned();
            let api: u32 = nome.strip_prefix("android-")?.parse().ok()?;
            let jar = e.path().join("android.jar");
            jar.is_file().then_some((api, jar))
        })
        .max_by_key(|(api, _)| *api)
        .ok_or_else(|| {
            format!(
                "nenhum android.jar encontrado em {}/platforms (instale platforms;android-34)",
                raiz.display()
            )
        })?;

    // Maior versão de build-tools com aapt2, zipalign e apksigner.
    let exe_suf = if cfg!(windows) { ".exe" } else { "" };
    let bat_suf = if cfg!(windows) { ".bat" } else { "" };
    let mut build_tools: Vec<PathBuf> = fs::read_dir(raiz.join("build-tools"))
        .map_err(|_| {
            format!(
                "pasta build-tools/ não encontrada no Android SDK ({})",
                raiz.display()
            )
        })?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    build_tools.sort();
    let bt = build_tools
        .into_iter()
        .rev()
        .find(|p| {
            p.join(format!("aapt2{exe_suf}")).is_file()
                && p.join(format!("zipalign{exe_suf}")).is_file()
                && p.join(format!("apksigner{bat_suf}")).is_file()
        })
        .ok_or_else(|| {
            format!(
                "aapt2, zipalign ou apksigner não encontrados em {}/build-tools (instale build-tools;34.0.0)",
                raiz.display()
            )
        })?;

    let ndk = std::env::var_os("ANDROID_NDK_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| {
            let mut versoes: Vec<PathBuf> = fs::read_dir(raiz.join("ndk"))
                .ok()?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            versoes.sort();
            versoes.pop()
        });

    Ok(FerramentasAndroid {
        android_jar,
        api_alvo,
        aapt2: bt.join(format!("aapt2{exe_suf}")),
        zipalign: bt.join(format!("zipalign{exe_suf}")),
        apksigner: bt.join(format!("apksigner{bat_suf}")),
        ndk,
    })
}

/// Identificador de pacote Java/Android válido derivado do nome do projeto.
pub fn pacote_id_android(nome: &str) -> String {
    let mut limpo: String = nome
        .chars()
        .filter_map(|c| {
            if c.is_ascii_alphanumeric() {
                Some(c.to_ascii_lowercase())
            } else if c == '_' || c == '-' || c == ' ' {
                Some('_')
            } else {
                None
            }
        })
        .collect();
    while limpo.contains("__") {
        limpo = limpo.replace("__", "_");
    }
    let limpo = limpo.trim_matches('_');
    let sufixo = if limpo.is_empty() {
        "jogo".to_string()
    } else if limpo.starts_with(|c: char| c.is_ascii_digit()) {
        format!("j_{limpo}")
    } else {
        limpo.to_string()
    };
    format!("br.chronos.{sufixo}")
}

/// O jogo pede a internet só se o projeto usa o multiplayer: um script que
/// abre ou procura uma sala, ou as configurações dele mudadas.
pub(super) fn projeto_usa_rede(assets: &Path) -> bool {
    let projeto = crate::projeto::Projeto {
        raiz: assets.to_path_buf(),
    };
    if ConfigDoProjeto::carregar(&projeto).rede != Default::default() {
        return true;
    }
    fs::read_dir(assets.join("scripts")).is_ok_and(|itens| {
        itens.flatten().any(|item| {
            fs::read_to_string(item.path()).is_ok_and(|texto| {
                ["hospedar(", "entrar(", "procurar_salas("]
                    .iter()
                    .any(|chamada| texto.contains(chamada))
            })
        })
    })
}

pub(super) fn gerar_manifesto_android(
    nome: &str,
    pacote: &str,
    api_alvo: u32,
    orientacao: crate::config::OrientacaoAndroid,
    tem_icone: bool,
    usa_rede: bool,
) -> String {
    let rotulo = escapar_html(if nome.trim().is_empty() {
        "Chronos Engine"
    } else {
        nome.trim()
    });
    let orient = orientacao.atributo();
    let permissoes = if usa_rede {
        "    <uses-permission android:name=\"android.permission.INTERNET\" />\n\n"
    } else {
        ""
    };
    let icone_attr = if tem_icone {
        "\n        android:icon=\"@mipmap/ic_launcher\"\n        android:roundIcon=\"@mipmap/ic_launcher\""
    } else {
        ""
    };
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="{pacote}"
    android:versionCode="1"
    android:versionName="{VERSAO}">

    <uses-sdk
        android:minSdkVersion="{ANDROID_API_MINIMA}"
        android:targetSdkVersion="{api_alvo}" />

{permissoes}    <uses-feature
        android:glEsVersion="0x00030000"
        android:required="true" />

    <application
        android:label="{rotulo}"{icone_attr}
        android:hasCode="false"
        android:extractNativeLibs="false"
        android:resizeableActivity="false">
        <meta-data
            android:name="android.max_aspect"
            android:value="2.4" />
        <activity
            android:name="android.app.NativeActivity"
            android:label="{rotulo}"
            android:exported="true"
            android:screenOrientation="{orient}"
            android:theme="@android:style/Theme.NoTitleBar.Fullscreen"
            android:configChanges="orientation|screenSize|screenLayout|keyboardHidden|keyboard|navigation">
            <meta-data
                android:name="android.app.lib_name"
                android:value="chronos_engine" />
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
"#
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn exportar_android(
    engine: &Path,
    alvo: &Path,
    do_codigo: bool,
    assets: &Path,
    destino: &Path,
    nome: &str,
    icone: &str,
    orientacao: crate::config::OrientacaoAndroid,
    modelo: Option<&Path>,
    pasta_padrao: Option<&Path>,
) -> Result<PathBuf, String> {
    conferir_destino(destino, assets)?;

    let biblioteca_modelo = if let Some(caminho) = modelo {
        Some(conferir_modelo_android(caminho)?)
    } else if let Some(padrao) = pasta_padrao
        && pasta_tem_arquivos(padrao)
    {
        Some(conferir_modelo_android(padrao)?)
    } else {
        None
    };

    if biblioteca_modelo.is_none() && !do_codigo {
        return Err(format!(
            "falta o modelo Android da versão {VERSAO} para exportar fora do código-fonte: {}",
            dica_modelo_android(pasta_padrao)
        ));
    }

    let sdk = achar_sdk_android()?;
    let biblioteca = match biblioteca_modelo {
        Some(so) => so,
        None => compilar_android(engine, alvo, sdk.ndk.as_deref())?,
    };

    empacotar_apk(&sdk, &biblioteca, assets, destino, nome, icone, orientacao)
}

fn compilar_android(engine: &Path, alvo: &Path, ndk: Option<&Path>) -> Result<PathBuf, String> {
    let ndk = ndk.ok_or_else(|| {
        "Android NDK não encontrado. Instale `ndk;27.2.12479018` em ~/Android/Sdk ou defina ANDROID_NDK_HOME."
            .to_string()
    })?;
    let saida = Command::new("cargo")
        .args([
            "ndk",
            "-t",
            "arm64-v8a",
            "--platform",
            &ANDROID_API_MINIMA.to_string(),
            "rustc",
            "--lib",
            "--release",
            "--crate-type",
            "cdylib",
            "--manifest-path",
        ])
        .arg(engine.join("Cargo.toml"))
        .env("ANDROID_NDK_HOME", ndk)
        .output()
        .map_err(|e| format!("não foi possível rodar o cargo ndk: {e}"))?;
    if !saida.status.success() {
        let erros = String::from_utf8_lossy(&saida.stderr);
        if erros.contains("no such command") || erros.contains("cargo-ndk") {
            return Err(format!(
                "cargo-ndk não está instalado. Instale com `rustup target add {ALVO_ANDROID}` \
                 e `cargo install cargo-ndk`, ou {}",
                dica_modelo_android(pasta_modelo_android(None).as_deref())
            ));
        }
        let fim: Vec<&str> = erros.lines().rev().take(10).collect();
        let fim: Vec<&str> = fim.into_iter().rev().collect();
        return Err(fim.join("\n"));
    }
    let binario = caminho_compilado(alvo, Plataforma::Android, false);
    if !binario.is_file() {
        return Err(format!(
            "compilação Android terminou, mas a biblioteca não apareceu em {}",
            binario.display()
        ));
    }
    Ok(binario)
}

fn garantir_keystore_debug() -> Result<PathBuf, String> {
    let base = crate::config::Preferencias::caminho()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(std::env::temp_dir);
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let keystore = base.join("android-debug.keystore");
    if keystore.is_file() {
        return Ok(keystore);
    }
    let saida = Command::new("keytool")
        .args(["-genkeypair", "-keystore"])
        .arg(&keystore)
        .args([
            "-storepass",
            "android",
            "-alias",
            "androiddebugkey",
            "-keypass",
            "android",
            "-keyalg",
            "RSA",
            "-keysize",
            "2048",
            "-validity",
            "10000",
            "-dname",
            "CN=Chronos Debug,O=Chronos,C=BR",
        ])
        .output()
        .map_err(|e| {
            format!("keytool (JDK) não encontrado para gerar a chave de assinatura: {e}")
        })?;
    if !saida.status.success() {
        return Err(format!(
            "erro ao gerar keystore de debug: {}",
            String::from_utf8_lossy(&saida.stderr).trim()
        ));
    }
    Ok(keystore)
}

fn preparar_icone_android(
    sdk: &FerramentasAndroid,
    assets: &Path,
    icone: &str,
    staging: &Path,
) -> Result<Option<PathBuf>, String> {
    let icone = icone.trim();
    if icone.is_empty() {
        return Ok(None);
    }
    let origem = assets.join(icone);
    if !origem.is_file() {
        return Err(format!("ícone do jogo não encontrado em assets/{icone}"));
    }
    let img = image::open(&origem).map_err(|e| format!("ícone inválido ({icone}): {e}"))?;
    let res_dir = staging.join("res");
    for (pasta, lado) in [
        ("mipmap-mdpi", 48u32),
        ("mipmap-hdpi", 72),
        ("mipmap-xhdpi", 96),
        ("mipmap-xxhdpi", 144),
        ("mipmap-xxxhdpi", 192),
    ] {
        let dir = res_dir.join(pasta);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let redim = img.resize_exact(lado, lado, image::imageops::FilterType::Lanczos3);
        redim
            .save_with_format(dir.join("ic_launcher.png"), image::ImageFormat::Png)
            .map_err(|e| format!("erro ao gerar ícone {pasta}: {e}"))?;
    }
    let res_zip = staging.join("res.zip");
    let comp = Command::new(&sdk.aapt2)
        .args(["compile", "--dir"])
        .arg(&res_dir)
        .arg("-o")
        .arg(&res_zip)
        .output()
        .map_err(|e| format!("falha ao compilar ícone com aapt2: {e}"))?;
    if !comp.status.success() {
        return Err(format!(
            "erro no aapt2 compile: {}",
            String::from_utf8_lossy(&comp.stderr).trim()
        ));
    }
    Ok(Some(res_zip))
}

fn empacotar_apk(
    sdk: &FerramentasAndroid,
    biblioteca: &Path,
    assets: &Path,
    destino: &Path,
    nome: &str,
    icone: &str,
    orientacao: crate::config::OrientacaoAndroid,
) -> Result<PathBuf, String> {
    let erro = |e: std::io::Error| e.to_string();
    fs::create_dir_all(destino).map_err(erro)?;
    fs::write(destino.join(MARCADOR), "").map_err(erro)?;

    let staging = destino.join(".tmp-apk");
    let _ = fs::remove_dir_all(&staging);
    let resultado = montar_apk_em(
        sdk, biblioteca, assets, destino, &staging, nome, icone, orientacao,
    );
    let _ = fs::remove_dir_all(&staging);
    resultado
}

#[allow(clippy::too_many_arguments)]
pub(super) fn montar_apk_em(
    sdk: &FerramentasAndroid,
    biblioteca: &Path,
    assets: &Path,
    destino: &Path,
    staging: &Path,
    nome: &str,
    icone: &str,
    orientacao: crate::config::OrientacaoAndroid,
) -> Result<PathBuf, String> {
    let erro = |e: std::io::Error| e.to_string();
    let pasta_assets = staging.join("assets");
    let pasta_lib = staging.join("lib").join("arm64-v8a");
    fs::create_dir_all(&pasta_lib).map_err(erro)?;
    copiar_pasta(assets, &pasta_assets).map_err(erro)?;
    let pacote_bytes = crate::arquivos::empacotar_pasta(assets)?;
    fs::write(pasta_assets.join("assets.pak"), pacote_bytes).map_err(erro)?;
    fs::copy(biblioteca, pasta_lib.join("libchronos_engine.so")).map_err(erro)?;

    let res_zip = preparar_icone_android(sdk, assets, icone, staging)?;

    let manifesto = staging.join("AndroidManifest.xml");
    let pacote_id = pacote_id_android(nome);
    fs::write(
        &manifesto,
        gerar_manifesto_android(
            nome,
            &pacote_id,
            sdk.api_alvo,
            orientacao,
            res_zip.is_some(),
            projeto_usa_rede(assets),
        ),
    )
    .map_err(erro)?;

    let bruto = staging.join("bruto.apk");
    let alinhado = staging.join("alinhado.apk");

    // 1. Compila o manifesto, recursos (ícone) e empacota assets/ no APK base.
    let mut cmd_link = Command::new(&sdk.aapt2);
    cmd_link
        .args(["link", "-o"])
        .arg(&bruto)
        .arg("-I")
        .arg(&sdk.android_jar)
        .arg("--manifest")
        .arg(&manifesto)
        .arg("-A")
        .arg(&pasta_assets)
        .args([
            "--min-sdk-version",
            &ANDROID_API_MINIMA.to_string(),
            "--target-sdk-version",
            &sdk.api_alvo.to_string(),
            "--version-code",
            "1",
            "--version-name",
            VERSAO,
        ]);
    if let Some(ref zip_res) = res_zip {
        cmd_link.arg(zip_res);
    }
    let link = cmd_link
        .output()
        .map_err(|e| format!("falha ao rodar aapt2: {e}"))?;
    if !link.status.success() {
        return Err(format!(
            "erro no aapt2: {}",
            String::from_utf8_lossy(&link.stderr).trim()
        ));
    }

    // 2. Insere lib/arm64-v8a/libchronos_engine.so sem compressão (STORED) para mmap direto.
    let adicionou = Command::new("zip")
        .current_dir(staging)
        .args(["-0", "-r"])
        .arg(&bruto)
        .arg("lib")
        .output()
        .or_else(|_| {
            Command::new("jar")
                .current_dir(staging)
                .arg("uf0")
                .arg(&bruto)
                .arg("lib")
                .output()
        })
        .map_err(|e| {
            format!("precisa de `zip` ou `jar` para adicionar a biblioteca ao APK: {e}")
        })?;
    if !adicionou.status.success() {
        return Err(format!(
            "erro ao adicionar libchronos_engine.so ao APK: {}",
            String::from_utf8_lossy(&adicionou.stderr).trim()
        ));
    }

    // 3. Alinha em fronteiras de página de 4 KiB (obrigatório para extractNativeLibs="false").
    let alinhar = Command::new(&sdk.zipalign)
        .args(["-p", "-f", "4"])
        .arg(&bruto)
        .arg(&alinhado)
        .output()
        .map_err(|e| format!("falha ao rodar zipalign: {e}"))?;
    if !alinhar.status.success() {
        return Err(format!(
            "erro no zipalign: {}",
            String::from_utf8_lossy(&alinhar.stderr).trim()
        ));
    }

    // 4. Assina com keystore de debug (v2/v3).
    let keystore = garantir_keystore_debug()?;
    let apk_final = destino.join(format!("{}.apk", nome_sanitizado(nome)));
    let assinar = Command::new(&sdk.apksigner)
        .args(["sign", "--ks"])
        .arg(&keystore)
        .args([
            "--ks-pass",
            "pass:android",
            "--key-pass",
            "pass:android",
            "--ks-key-alias",
            "androiddebugkey",
            "--out",
        ])
        .arg(&apk_final)
        .arg(&alinhado)
        .output()
        .map_err(|e| format!("falha ao rodar apksigner: {e}"))?;
    if !assinar.status.success() {
        return Err(format!(
            "erro no apksigner: {}",
            String::from_utf8_lossy(&assinar.stderr).trim()
        ));
    }
    Ok(apk_final)
}
