use super::android::*;
use super::empacotar::*;
use super::web::*;
use super::windows::*;
use crate::inicio::ARQUIVO_DO_EDITOR;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

fn pasta_temp(tag: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let base = std::env::temp_dir().join(format!("chronos-{tag}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    base
}

fn gravar_modelo(pasta: &Path, versao: &str, bytes_exe: &[u8]) -> PathBuf {
    fs::create_dir_all(pasta).unwrap();
    let exe = pasta.join("chronos_engine.exe");
    fs::write(&exe, bytes_exe).unwrap();
    let desc =
        format!("(\n    versao: \"{versao}\",\n    executavel: \"chronos_engine.exe\",\n)\n");
    fs::write(pasta.join(ARQUIVO_DO_EDITOR), desc).unwrap();
    exe
}

#[test]
fn o_build_nao_apaga_pasta_alheia_e_renova_os_assets() {
    let base = pasta_temp("build");
    let assets = base.join("assets");
    fs::create_dir_all(assets.join("cenas")).unwrap();
    fs::write(assets.join("cenas/a.ron"), "a").unwrap();
    fs::write(base.join("exe"), "MZbinario").unwrap();

    let ocupada = base.join("ocupada");
    fs::create_dir_all(&ocupada).unwrap();
    fs::write(ocupada.join("foto.png"), "x").unwrap();
    assert!(
        empacotar(
            &base.join("exe"),
            &assets,
            &ocupada,
            "Jogo",
            Plataforma::EsteSistema
        )
        .is_err()
    );
    assert!(
        empacotar(
            &base.join("exe"),
            &assets,
            &assets.join("b"),
            "Jogo",
            Plataforma::EsteSistema
        )
        .is_err()
    );

    let destino = base.join("saida");
    let jogo = empacotar(
        &base.join("exe"),
        &assets,
        &destino,
        "Meu Jogo",
        Plataforma::EsteSistema,
    )
    .unwrap();
    assert!(
        jogo.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("Meu_Jogo")
    );
    fs::rename(assets.join("cenas/a.ron"), assets.join("cenas/b.ron")).unwrap();
    empacotar(
        &base.join("exe"),
        &assets,
        &destino,
        "Meu Jogo",
        Plataforma::EsteSistema,
    )
    .unwrap();
    assert!(destino.join("assets/cenas/b.ron").exists());
    assert!(!destino.join("assets/cenas/a.ron").exists());

    // No alvo Windows, a extensão é sempre .exe independente do SO onde roda.
    let destino_win = base.join("saida_win");
    let jogo_win = empacotar(
        &base.join("exe"),
        &assets,
        &destino_win,
        "Meu Jogo",
        Plataforma::Windows,
    )
    .unwrap();
    assert_eq!(jogo_win.file_name().unwrap(), "Meu_Jogo.exe");
    assert!(destino_win.join(MARCADOR).is_file());
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn caminho_compilado_usa_target_windows_no_build_cruzado() {
    let alvo = Path::new("alvo");
    let win = caminho_compilado(alvo, Plataforma::Windows, true);
    assert_eq!(
        win,
        alvo.join("x86_64-pc-windows-msvc")
            .join("release")
            .join("chronos_engine.exe")
    );
    let nativo = caminho_compilado(alvo, Plataforma::EsteSistema, false);
    assert_eq!(
        nativo,
        alvo.join("release")
            .join(format!("chronos_engine{}", std::env::consts::EXE_SUFFIX))
    );
}

#[test]
fn modelo_windows_valida_versao_e_cabecalho_pe() {
    let base = pasta_temp("modelo");

    // Modelo válido da mesma versão (pasta ou arquivo .exe).
    let bom = base.join("bom");
    let exe_bom = gravar_modelo(&bom, VERSAO, b"MZ\x90\x00");
    assert_eq!(conferir_modelo_windows(&bom).unwrap(), exe_bom);
    assert_eq!(conferir_modelo_windows(&exe_bom).unwrap(), exe_bom);

    // Versão diferente é recusada com dica de onde baixar.
    let velho = base.join("velho");
    gravar_modelo(&velho, "0.0.1", b"MZ\x90\x00");
    let erro = conferir_modelo_windows(&velho).unwrap_err();
    assert!(erro.contains("0.0.1"));
    assert!(erro.contains(VERSAO));
    assert!(erro.contains(URL_RELEASES));

    // Sem editor.ron é recusado.
    let sem_ron = base.join("sem_ron");
    fs::create_dir_all(&sem_ron).unwrap();
    fs::write(sem_ron.join("chronos_engine.exe"), b"MZ\x90\x00").unwrap();
    assert!(conferir_modelo_windows(&sem_ron).is_err());

    // Executável ELF disfarçado de .exe é recusado.
    let elf = base.join("elf");
    gravar_modelo(&elf, VERSAO, b"\x7fELF");
    assert!(conferir_modelo_windows(&elf).is_err());

    fs::remove_dir_all(base).unwrap();
}

#[test]
fn editor_instalado_nunca_copia_a_si_mesmo_no_alvo_windows() {
    let base = pasta_temp("instalado");
    let atual_linux = base.join("chronos_engine");
    fs::write(&atual_linux, b"\x7fELF").unwrap();
    let padrao_vazia = base.join("modelos").join(VERSAO).join(PACOTE_WINDOWS);

    // Editor instalado, sem modelo: erro explicando onde baixar; nunca retorna atual_linux.
    let erro = resolver_executavel(
        PedidoExecutavel {
            atual: &atual_linux,
            engine: &base,
            alvo: &base.join("target"),
            do_codigo: false,
            plataforma: Plataforma::Windows,
            cruzado: true,
            modelo: None,
            pasta_padrao: Some(&padrao_vazia),
        },
        |_, _, _, _| unreachable!("editor instalado não compila"),
    )
    .unwrap_err();
    assert!(erro.contains(VERSAO));
    assert!(erro.contains(URL_RELEASES));

    // Com modelo válido na pasta padrão: usa o modelo .exe.
    let exe_modelo = gravar_modelo(&padrao_vazia, VERSAO, b"MZ\x90\x00");
    let escolhido = resolver_executavel(
        PedidoExecutavel {
            atual: &atual_linux,
            engine: &base,
            alvo: &base.join("target"),
            do_codigo: false,
            plataforma: Plataforma::Windows,
            cruzado: true,
            modelo: None,
            pasta_padrao: Some(&padrao_vazia),
        },
        |_, _, _, _| unreachable!("com modelo não precisa compilar"),
    )
    .unwrap();
    assert_eq!(escolhido, exe_modelo);

    // Editor do código-fonte sem modelo: chama o compilador cruzado.
    let padrao_ausente = base.join("vazio");
    let mut compilou_cruzado = false;
    let saida_compilada = base.join("target/x86_64-pc-windows-msvc/release/chronos_engine.exe");
    let res = resolver_executavel(
        PedidoExecutavel {
            atual: &atual_linux,
            engine: &base,
            alvo: &base.join("target"),
            do_codigo: true,
            plataforma: Plataforma::Windows,
            cruzado: true,
            modelo: None,
            pasta_padrao: Some(&padrao_ausente),
        },
        |_, _, plat, cruzado| {
            compilou_cruzado = plat == Plataforma::Windows && cruzado;
            Ok(saida_compilada.clone())
        },
    )
    .unwrap();
    assert!(compilou_cruzado);
    assert_eq!(res, saida_compilada);

    fs::remove_dir_all(base).unwrap();
}

#[test]
fn destino_mcp_fica_preso_em_build() {
    let base = pasta_temp("mcp-dest");
    let assets = base.join("assets");
    let (dest, exib) = destino_mcp(&assets, Plataforma::Windows, "Meu Jogo", None).unwrap();
    assert_eq!(dest, base.join("build").join("Meu_Jogo-windows"));
    assert_eq!(exib, "build/Meu_Jogo-windows");

    let (dest2, exib2) =
        destino_mcp(&assets, Plataforma::EsteSistema, "Jogo", Some("demo")).unwrap();
    assert_eq!(dest2, base.join("build").join("demo"));
    assert_eq!(exib2, "build/demo");

    let (dest3, exib3) = destino_mcp(&assets, Plataforma::Web, "Meu Jogo", None).unwrap();
    assert_eq!(dest3, base.join("build").join("Meu_Jogo-web"));
    assert_eq!(exib3, "build/Meu_Jogo-web");

    for ruim in [
        "", " ", ".", ".oculto", "../fora", "a/b", "a\\b", "/tmp/x", "C:x",
    ] {
        assert!(
            destino_mcp(&assets, Plataforma::Windows, "Jogo", Some(ruim)).is_err(),
            "deveria recusar {ruim:?}"
        );
    }
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn exportar_web_valida_modelo_gera_index_e_assets_pak() {
    let base = pasta_temp("web");
    let assets = base.join("assets");
    fs::create_dir_all(assets.join("cenas")).unwrap();
    fs::write(assets.join("projeto.ron"), "(nome: \"Jogo <Web>\")").unwrap();
    fs::write(assets.join("cenas/principal.ron"), "(objetos: [])").unwrap();

    let modelo = base.join("modelo_web");
    fs::create_dir_all(&modelo).unwrap();
    fs::write(
        modelo.join("chronos_jogo.js"),
        "export default async () => {};",
    )
    .unwrap();
    fs::write(
        modelo.join("chronos_jogo_bg.wasm"),
        b"\0asm\x01\x00\x00\x00",
    )
    .unwrap();
    fs::write(
        modelo.join(ARQUIVO_DO_EDITOR),
        format!("(versao: \"{VERSAO}\", executavel: \"chronos_jogo.js\")\n"),
    )
    .unwrap();

    // Modelo válido da mesma versão gera index.html, assets.pak e assets/.
    let destino = base.join("saida_web");
    let index = exportar_web(PedidoWeb {
        engine: &base,
        alvo: &base.join("target"),
        do_codigo: false,
        assets: &assets,
        destino: &destino,
        nome: "Jogo <Web>",
        icone: "imagens/icone.png",
        modelo: Some(&modelo),
        pasta_padrao: None,
    })
    .unwrap();
    assert_eq!(index, destino.join("index.html"));
    assert!(destino.join(MARCADOR).is_file());
    assert!(destino.join("chronos_jogo.js").is_file());
    assert!(destino.join("chronos_jogo_bg.wasm").is_file());
    assert!(destino.join("assets/cenas/principal.ron").is_file());
    let html = fs::read_to_string(&index).unwrap();
    assert!(html.contains("Jogo &lt;Web&gt;"));
    assert!(html.contains("./assets/imagens/icone.png"));
    let pak = fs::read(destino.join("assets.pak")).unwrap();
    let mapa = crate::arquivos::desempacotar(&pak).unwrap();
    assert!(mapa.contains_key("cenas/principal.ron"));
    assert!(mapa.contains_key("projeto.ron"));

    // Editor instalado sem modelo Web recusa com erro claro.
    let sem_modelo = base.join("saida_sem_modelo");
    assert!(
        exportar_web(PedidoWeb {
            engine: &base,
            alvo: &base.join("target"),
            do_codigo: false,
            assets: &assets,
            destino: &sem_modelo,
            nome: "Jogo",
            icone: "",
            modelo: None,
            pasta_padrao: Some(&base.join("nao_existe")),
        })
        .is_err()
    );

    // WASM corrompido é recusado.
    fs::write(modelo.join("chronos_jogo_bg.wasm"), b"NAO_WASM").unwrap();
    assert!(conferir_modelo_web(&modelo).is_err());

    fs::remove_dir_all(base).unwrap();
}

#[test]
fn android_valida_modelo_elf_arm64_pacote_e_manifesto() {
    let base = pasta_temp("android");

    // Pacote Java válido para vários nomes.
    assert_eq!(pacote_id_android("Meu Jogo 2D"), "br.chronos.meu_jogo_2d");
    assert_eq!(pacote_id_android("123!"), "br.chronos.j_123");
    assert_eq!(pacote_id_android("!!!"), "br.chronos.jogo");

    // Manifesto escapa XML, trava horizontal em tela cheia e declara ícone quando há um.
    let xml = gerar_manifesto_android(
        "A & B <2D>",
        "br.chronos.a_b",
        34,
        crate::config::OrientacaoAndroid::Horizontal,
        true,
        false,
    );
    assert!(xml.contains("package=\"br.chronos.a_b\""));
    assert!(xml.contains("android:label=\"A &amp; B &lt;2D&gt;\""));
    assert!(xml.contains("android.app.NativeActivity"));
    assert!(xml.contains("android:value=\"chronos_engine\""));
    assert!(xml.contains("android:screenOrientation=\"sensorLandscape\""));
    assert!(xml.contains("Theme.NoTitleBar.Fullscreen"));
    assert!(xml.contains("android:icon=\"@mipmap/ic_launcher\""));
    let xml_sem_icone = gerar_manifesto_android(
        "Jogo",
        "br.chronos.jogo",
        34,
        crate::config::OrientacaoAndroid::Vertical,
        false,
        false,
    );
    assert!(xml_sem_icone.contains("android:screenOrientation=\"sensorPortrait\""));
    assert!(!xml_sem_icone.contains("android:icon="));

    // Cabeçalho ELF 64-bit ARM64 (EM_AARCH64 = 183 = 0xB7).
    let mut elf_arm64 = [0u8; 20];
    elf_arm64[0..4].copy_from_slice(b"\x7fELF");
    elf_arm64[4] = 2; // ELFCLASS64
    elf_arm64[18..20].copy_from_slice(&183u16.to_le_bytes());

    let modelo = base.join("modelo_android");
    fs::create_dir_all(&modelo).unwrap();
    let so = modelo.join("libchronos_engine.so");
    fs::write(&so, elf_arm64).unwrap();
    fs::write(
        modelo.join(ARQUIVO_DO_EDITOR),
        format!("(versao: \"{VERSAO}\", executavel: \"libchronos_engine.so\")\n"),
    )
    .unwrap();

    assert_eq!(conferir_modelo_android(&modelo).unwrap(), so);
    assert_eq!(conferir_modelo_android(&so).unwrap(), so);

    // ELF x86_64 (EM_X86_64 = 62) é recusado.
    let mut elf_x64 = elf_arm64;
    elf_x64[18..20].copy_from_slice(&62u16.to_le_bytes());
    fs::write(&so, elf_x64).unwrap();
    assert!(conferir_modelo_android(&modelo).is_err());

    // Versão errada é recusada.
    fs::write(&so, elf_arm64).unwrap();
    fs::write(
        modelo.join(ARQUIVO_DO_EDITOR),
        "(versao: \"0.0.1\", executavel: \"libchronos_engine.so\")\n",
    )
    .unwrap();
    assert!(conferir_modelo_android(&modelo).is_err());

    // Editor instalado sem modelo Android recusa antes mesmo de procurar SDK.
    let assets = base.join("assets");
    fs::create_dir_all(&assets).unwrap();
    assert!(
        exportar_android(
            &base,
            &base.join("target"),
            false,
            &assets,
            &base.join("saida"),
            "Jogo",
            "",
            crate::config::OrientacaoAndroid::Horizontal,
            None,
            Some(&base.join("vazio")),
        )
        .is_err()
    );

    let (dest, exib) = destino_mcp(&assets, Plataforma::Android, "Meu Jogo", None).unwrap();
    assert_eq!(dest, base.join("build").join("Meu_Jogo-android"));
    assert_eq!(exib, "build/Meu_Jogo-android");

    fs::remove_dir_all(base).unwrap();
}

#[test]
fn android_so_pede_internet_quando_o_projeto_usa_a_rede() {
    let engine = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(super::android::projeto_usa_rede(
        &engine.join("testes/arena/assets")
    ));
    assert!(!super::android::projeto_usa_rede(
        &engine.join("testes/menus/assets")
    ));
    let manifesto = |usa| {
        super::android::gerar_manifesto_android(
            "x",
            "br.chronos.x",
            35,
            Default::default(),
            false,
            usa,
        )
    };
    assert!(manifesto(true).contains("android.permission.INTERNET"));
    assert!(!manifesto(false).contains("uses-permission"));
}

#[test]
fn o_marcador_do_servidor_entra_e_sai_do_build() {
    let pasta = std::env::temp_dir().join(format!("chronos-servidor-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    super::marcar_servidor(&pasta, true).unwrap();
    assert!(pasta.join(super::MARCADOR_DE_SERVIDOR).is_file());
    super::marcar_servidor(&pasta, false).unwrap();
    assert!(!pasta.join(super::MARCADOR_DE_SERVIDOR).exists());
    std::fs::remove_dir_all(&pasta).unwrap();
}

#[test]
fn as_fontes_vao_no_build_e_no_pacote_web_e_android() {
    let base = pasta_temp("fontes-no-build");
    let assets = base.join("assets");
    fs::create_dir_all(assets.join("fontes")).unwrap();
    fs::write(assets.join("fontes/a.otf"), crate::fontes::BYTES_EMBUTIDA).unwrap();
    fs::write(base.join("exe"), "MZbinario").unwrap();
    let destino = base.join("saida");
    empacotar(
        &base.join("exe"),
        &assets,
        &destino,
        "Jogo",
        Plataforma::EsteSistema,
    )
    .unwrap();
    assert_eq!(
        fs::read(destino.join("assets/fontes/a.otf")).unwrap(),
        crate::fontes::BYTES_EMBUTIDA
    );
    // Web e Android leem do `assets.pak`.
    let pacote = crate::arquivos::empacotar_pasta(&assets).unwrap();
    let dentro = crate::arquivos::desempacotar(&pacote).unwrap();
    assert_eq!(dentro["fontes/a.otf"], crate::fontes::BYTES_EMBUTIDA);
    fs::remove_dir_all(base).unwrap();
}
