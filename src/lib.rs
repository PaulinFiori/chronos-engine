//! Chronos Engine: carrega a cena de um arquivo e abre o editor por cima.
// Na Web e no Android só o runtime do jogo é compilado (sem editor/MCP).
#![cfg_attr(
    any(target_arch = "wasm32", target_os = "android"),
    allow(dead_code, unused_imports)
)]

mod acoes;
mod animacao;
mod arquivos;
mod audio;
mod cena;
mod config;
mod console;
mod cursor;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod editor;
mod entrada;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod exportar;
mod fisica;
mod fontes;
mod guardados;
mod idioma;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod inicio;
mod jogo;
mod logica;
mod luz;
mod mapa;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod mcp;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod modelos_de_projeto;
mod navegacao;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod obj;
mod opcoes;
mod parentesco;
mod particulas;
mod projeto;
mod rede;
mod registro;
mod salvar;
mod scripts;
mod sprite;
mod terreno;
#[cfg(test)]
mod testes_menus;
mod trechos;
mod ui;
mod vegetacao;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod versionamento;
mod vibracao;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod vigia;
mod visual;

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
mod vigia {
    use bevy::prelude::Message;
    use std::path::PathBuf;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Mudanca {
        Mudou,
        Excluido,
    }

    #[derive(Message, Debug, Clone)]
    pub struct MudouFora {
        pub caminho: PathBuf,
        pub mudanca: Mudanca,
    }

    pub fn anotar(_: &std::path::Path) {}
}

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
mod inicio {
    pub const VERSAO: &str = env!("CARGO_PKG_VERSION");
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use std::{path::PathBuf, process::ExitCode};

use animacao::AnimacaoPlugin;
use audio::SomPlugin;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::{prelude::*, window::WindowMode};
use cena::{CenaPlugin, DadosDaCena, capturar};
use config::ConfigDoProjeto;
use cursor::CursorPlugin;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use editor::EditorPlugin;
use fisica::FisicaPlugin;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use inicio::Comando;
use jogo::{Jogo, JogoPlugin};
use luz::LuzPlugin;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use mcp::McpPlugin;
use navegacao::NavegacaoPlugin;
use opcoes::OpcoesPlugin;
use particulas::ParticulasPlugin;
use projeto::Projeto;
use rede::{RedePlugin, comp::Partida};
use registro::RegistroPlugin;
use terreno::TerrenoPlugin;
use trechos::TrechosPlugin;
use ui::InterfacePlugin;
use vegetacao::VegetacaoPlugin;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use vigia::VigiaPlugin;
use visual::VisualPlugin;

/// Ponto de entrada no desktop (Linux e Windows).
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn principal() -> ExitCode {
    match preparar() {
        Ok(Some(abertura)) => rodar(abertura),
        Ok(None) => {}
        Err(erro) => {
            eprintln!("Erro: {erro}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// Ponto de entrada Web: recebe o `assets.pak` baixado pelo `index.html` e abre o jogo.
#[cfg(target_arch = "wasm32")]
pub fn iniciar_web(pacote: &[u8]) -> Result<(), String> {
    arquivos::instalar_pacote(pacote)?;
    rodar(Abertura::default());
    Ok(())
}

/// Ponto de entrada Android (`NativeActivity`, via `#[bevy_main]`).
#[cfg(target_os = "android")]
#[bevy_main]
fn main() {
    if let Err(erro) = carregar_pacote_android() {
        error!("Falha ao ler assets.pak no Android: {erro}");
    }
    rodar(Abertura::default());
}

#[cfg(target_os = "android")]
fn carregar_pacote_android() -> Result<(), String> {
    let app = bevy::android::ANDROID_APP
        .get()
        .ok_or("ANDROID_APP não inicializado")?;
    let nome = std::ffi::CString::new("assets.pak").map_err(|e| e.to_string())?;
    let mut ativo = app
        .asset_manager()
        .open(&nome)
        .ok_or("assets.pak não encontrado no APK")?;
    let bytes = ativo.buffer().map_err(|e| e.to_string())?;
    arquivos::instalar_pacote(bytes)
}

/// No Windows release (`windows_subsystem = "windows"`), um comando no terminal
/// (como `--versao`) precisa se anexar ao console pai quando stdout não veio
/// redirecionado por pipe (como no Hub). Sem argumentos ou no jogo exportado,
/// nunca anexa nem abre console.
#[cfg(all(windows, not(debug_assertions)))]
fn anexar_console_se_preciso(servidor: bool) {
    // O servidor dedicado escreve no terminal mesmo sem argumentos.
    if !servidor && std::env::args_os().len() <= 1 {
        return;
    }
    const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    unsafe extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> isize;
        fn AttachConsole(dw_process_id: u32) -> i32;
    }
    unsafe {
        let stdout = GetStdHandle(STD_OUTPUT_HANDLE);
        if stdout == 0 || stdout == -1 {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// Como o programa abre.
#[derive(Default)]
struct Abertura {
    /// Roda o projeto como jogo, sem editor.
    jogo: bool,
    partida: Partida,
}

/// Atende a linha de comando. Devolve como abrir, se é para abrir.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn preparar() -> Result<Option<Abertura>, String> {
    // O jogo exportado só entende os argumentos de rede.
    if let Some(pasta) = exportar::pasta_do_jogo() {
        let mut partida = Partida::dos_argumentos(std::env::args().skip(1));
        partida.servidor |= pasta.join(exportar::MARCADOR_DE_SERVIDOR).is_file();
        #[cfg(all(windows, not(debug_assertions)))]
        if partida.servidor {
            anexar_console_se_preciso(true);
        }
        return Ok(Some(Abertura {
            jogo: true,
            partida,
        }));
    }
    #[cfg(all(windows, not(debug_assertions)))]
    anexar_console_se_preciso(false);
    match inicio::interpretar(std::env::args().skip(1))? {
        Comando::Editor { projeto: None } => return Ok(Some(Abertura::default())),
        Comando::Jogo { projeto, partida } => {
            if let Some(pasta) = projeto {
                projeto::abrir_pasta(&pasta)?;
            }
            return Ok(Some(Abertura {
                jogo: true,
                partida,
            }));
        }
        Comando::Editor {
            projeto: Some(pasta),
        } => {
            projeto::abrir_pasta(&pasta)?;
            let aberto = Projeto::default();
            if let Err(erro) = ConfigDoProjeto::registrar_versao(&aberto, inicio::VERSAO) {
                eprintln!("Aviso: versão do editor não anotada no projeto: {erro}");
            }
            return Ok(Some(Abertura::default()));
        }
        Comando::Versao => println!("{}", inicio::VERSAO),
        Comando::NovoProjeto {
            pasta,
            nome,
            modo_2d,
            versionamento,
            modelo,
        } => {
            match modelo {
                Some(chave) => {
                    modelos_de_projeto::criar(&pasta, nome.as_deref(), &chave, versionamento)?
                }
                None => projeto::criar_projeto(&pasta, nome.as_deref(), modo_2d, versionamento)?,
            }
            // Sem o `git`, o projeto fica criado e o painel oferece iniciar depois.
            if versionamento == Some(versionamento::TipoDeProvedor::Git)
                && let Err(erro) = versionamento::git::Git::new(&pasta).iniciar()
            {
                eprintln!("Aviso: {erro}");
            }
        }
        Comando::ProjetosModelo => print!("{}", modelos_de_projeto::listar()),
        Comando::Conferir { projeto } => {
            if let Some(pasta) = projeto {
                projeto::abrir_pasta(&pasta)?;
            }
            let aberto = Projeto::default();
            let relatorio = inicio::conferir_projeto(&aberto);
            relatorio.imprimir();
            if !relatorio.erros.is_empty() {
                return Err(format!(
                    "{} problema(s) encontrado(s) ao conferir o projeto",
                    relatorio.erros.len()
                ));
            }
        }
        Comando::Instalar(destino) => {
            let atual = std::env::current_exe().map_err(|e| e.to_string())?;
            let pasta = inicio::instalar(&atual, &destino)?;
            println!("Editor instalado em {}", pasta.display());
        }
    }
    Ok(None)
}

/// O servidor dedicado: a engine sem janela nem GPU, a 60 quadros por segundo.
/// Desativa `RenderPlugin` e os plugins de renderização para evitar o erro falso
/// de `ExtractResourcePlugin::<ClearColor>` quando não há `RenderApp`.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn sem_janela(asset_plugin: AssetPlugin) -> bevy::app::PluginGroupBuilder {
    DefaultPlugins
        .set(WindowPlugin {
            primary_window: None,
            exit_condition: bevy::window::ExitCondition::DontExit,
            ..default()
        })
        .set(asset_plugin)
        .disable::<bevy::winit::WinitPlugin>()
        .disable::<bevy::render::RenderPlugin>()
        .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>()
        .disable::<bevy::core_pipeline::CorePipelinePlugin>()
        .disable::<bevy::post_process::PostProcessPlugin>()
        .disable::<bevy::anti_alias::AntiAliasPlugin>()
        .disable::<bevy::sprite_render::SpriteRenderPlugin>()
        .disable::<bevy::ui_render::UiRenderPlugin>()
        .disable::<bevy::pbr::PbrPlugin>()
        .disable::<bevy::gizmos_render::GizmoRenderPlugin>()
        .add(bevy::app::ScheduleRunnerPlugin::run_loop(
            std::time::Duration::from_secs_f64(1.0 / 60.0),
        ))
}

fn rodar(abertura: Abertura) {
    // Ao lado de um build há o marcador: abre o jogo, sem editor. Na Web e Android é sempre jogo.
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    let e_jogo = true;
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let e_jogo = abertura.jogo;
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    let servidor = false;
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let servidor = abertura.partida.servidor;
    let config = ConfigDoProjeto::carregar(&Projeto::default());
    #[cfg(target_arch = "wasm32")]
    let janela = Window {
        title: config.nome.clone(),
        canvas: Some("#chronos-canvas".into()),
        fit_canvas_to_parent: true,
        prevent_default_event_handling: true,
        ..default()
    };
    #[cfg(target_os = "android")]
    let janela = Window {
        title: config.nome.clone(),
        resizable: false,
        mode: WindowMode::BorderlessFullscreen(MonitorSelection::Current),
        ..default()
    };
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let janela = if e_jogo {
        Window {
            title: config.nome.clone(),
            resolution: (config.largura, config.altura).into(),
            mode: if config.tela_cheia {
                WindowMode::BorderlessFullscreen(MonitorSelection::Current)
            } else {
                WindowMode::Windowed
            },
            ..default()
        }
    } else {
        Window {
            title: format!("{} - Chronos Engine", config.nome),
            decorations: false,
            ..default()
        }
    };

    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    let asset_plugin = AssetPlugin {
        file_path: "assets".into(),
        meta_check: bevy::asset::AssetMetaCheck::Never,
        ..default()
    };
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let asset_plugin = AssetPlugin {
        file_path: Projeto::default().raiz.to_string_lossy().into_owned(),
        ..default()
    };

    let mut app = App::new();
    app.insert_resource(config)
        .insert_resource(abertura.partida);
    // Os modelos são lidos da pasta do projeto, como o resto.
    let normais = |asset_plugin| {
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(janela),
                close_when_requested: e_jogo,
                ..default()
            })
            .set(asset_plugin)
    };
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    app.add_plugins(normais(asset_plugin));
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    if servidor {
        app.add_plugins(sem_janela(asset_plugin))
            .insert_resource(bevy::image::CompressedImageFormatSupport(
                bevy::image::CompressedImageFormats::NONE,
            ))
            .init_asset::<StandardMaterial>()
            .init_asset::<bevy::shader::Shader>();
    } else {
        app.add_plugins((
            normais(asset_plugin),
            bevy::render::diagnostic::RenderDiagnosticsPlugin,
            bevy::pbr::wireframe::WireframePlugin::default(),
        ));
    }
    app.add_plugins((
        CenaPlugin,
        JogoPlugin,
        CursorPlugin,
        FisicaPlugin,
        SomPlugin,
        AnimacaoPlugin,
        ParticulasPlugin,
        NavegacaoPlugin,
        InterfacePlugin,
        RegistroPlugin,
        OpcoesPlugin { janela: e_jogo },
        VisualPlugin,
    ))
    // O mundo: o Bevy aceita no máximo 15 plugins por vez.
    .add_plugins((
        TerrenoPlugin,
        VegetacaoPlugin,
        TrechosPlugin,
        LuzPlugin,
        sprite::SpritePlugin,
        mapa::MapaPlugin,
        idioma::IdiomaPlugin,
        RedePlugin,
    ));
    if servidor {
        app.add_systems(Update, (comecar_o_jogo, sair_do_jogo, contar_o_console));
    } else if e_jogo {
        app.add_systems(Update, (comecar_o_jogo, medir_a_vista, sair_do_jogo));
    } else {
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        app.add_plugins((EditorPlugin, McpPlugin, VigiaPlugin));
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    if std::env::var_os("CHRONOS_CONTROLE").is_some() {
        app.add_systems(First, entrada::controles_de_mentira);
    }

    // `CHRONOS_SCREENSHOT=cena.png cargo run` salva uma imagem e fecha.
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    if let Some(caminho) = std::env::var_os("CHRONOS_SCREENSHOT") {
        app.insert_resource(Captura(caminho.into()))
            .add_systems(Update, capturar_e_sair);
    }

    app.run();
}

/// No build, dá Play assim que a cena inicial carrega.
fn comecar_o_jogo(mut jogo: ResMut<Jogo>, objetos: DadosDaCena) {
    if jogo.rodando() {
        return;
    }
    let cena = capturar(&objetos);
    if !cena.0.is_empty() {
        jogo.teclado_livre = true;
        jogo.mouse_livre = true;
        jogo.iniciar(cena);
    }
}

/// Sem janela, o Console sai no terminal.
fn contar_o_console(console: Res<console::Console>, mut ditas: Local<u64>) {
    for mensagem in console.desde(*ditas) {
        println!("{mensagem}");
    }
    *ditas = console.escritas();
}

/// No build a vista do jogo é a janela inteira.
fn medir_a_vista(mut jogo: ResMut<Jogo>, janela: Single<&Window>) {
    jogo.area_do_jogo = Some(Rect::from_corners(Vec2::ZERO, janela.size()));
}

/// O "Sair" do jogo fecha o programa.
fn sair_do_jogo(jogo: Res<Jogo>, mut sair: MessageWriter<AppExit>) {
    if jogo.quer_sair {
        sair.write(AppExit::Success);
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
#[derive(Resource)]
struct Captura(PathBuf);

/// Espera a cena carregar, tira a captura e fecha quando o arquivo existir.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn capturar_e_sair(
    mut commands: Commands,
    captura: Res<Captura>,
    mut quadro: Local<u32>,
    mut sair: MessageWriter<AppExit>,
) {
    *quadro += 1;
    // `CHRONOS_CAPTURA_NO_QUADRO` atrasa a captura (rede, carregamentos).
    let na_hora = std::env::var("CHRONOS_CAPTURA_NO_QUADRO")
        .ok()
        .and_then(|q| q.parse().ok())
        .unwrap_or(180);
    if *quadro == na_hora {
        let _ = std::fs::remove_file(&captura.0);
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(captura.0.clone()));
    } else if *quadro > na_hora + 30 && captura.0.exists() {
        sair.write(AppExit::Success);
    } else if *quadro > na_hora + 420 {
        error!("a captura não foi salva em {}", captura.0.display());
        sair.write(AppExit::error());
    }
}

#[cfg(all(test, not(any(target_arch = "wasm32", target_os = "android"))))]
mod testes_servidor {
    use std::path::Path;

    use super::*;

    #[test]
    fn servidor_sem_janela_inicia_sem_render_app_nem_clear_color() {
        let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cartas/assets");
        let projeto = Projeto {
            raiz: pasta.clone(),
        };
        let config = ConfigDoProjeto::carregar(&projeto);
        let asset_plugin = AssetPlugin {
            file_path: pasta.to_string_lossy().into_owned(),
            ..default()
        };
        let mut app = App::new();
        app.insert_resource(projeto)
            .insert_resource(config)
            .insert_resource(Partida {
                servidor: true,
                porta: Some(0),
                ..default()
            })
            .add_plugins(
                sem_janela(asset_plugin)
                    .disable::<bevy::log::LogPlugin>()
                    .disable::<bevy::app::ScheduleRunnerPlugin>(),
            )
            .insert_resource(bevy::image::CompressedImageFormatSupport(
                bevy::image::CompressedImageFormats::NONE,
            ))
            .init_asset::<StandardMaterial>()
            .init_asset::<bevy::shader::Shader>()
            .add_plugins((
                CenaPlugin,
                JogoPlugin,
                CursorPlugin,
                FisicaPlugin,
                SomPlugin,
                AnimacaoPlugin,
                ParticulasPlugin,
                NavegacaoPlugin,
                InterfacePlugin,
                RegistroPlugin,
                OpcoesPlugin { janela: false },
                VisualPlugin,
            ))
            .add_plugins((
                TerrenoPlugin,
                VegetacaoPlugin,
                TrechosPlugin,
                LuzPlugin,
                sprite::SpritePlugin,
                mapa::MapaPlugin,
                idioma::IdiomaPlugin,
                RedePlugin,
            ));
        // Sem RenderApp, mas com finish/cleanup/update sem pânico.
        assert!(app.get_sub_app(bevy::render::RenderApp).is_none());
        app.finish();
        app.cleanup();
        app.update();
    }
}
