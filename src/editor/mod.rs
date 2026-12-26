//! Editor: barra no topo, hierarquia e projeto à esquerda, inspetor à direita
//! e a vista da cena ou do jogo no meio.

mod arquivos;
mod hierarquia;
mod historico;
mod inspetor;
mod tema;
mod vista;

use bevy::{
    camera::{CameraOutputMode, visibility::RenderLayers},
    ecs::system::SystemParam,
    prelude::*,
    render::render_resource::BlendState,
};
use bevy_egui::{
    EguiContexts, EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass, PrimaryEguiContext, egui,
};

use crate::{
    cena::{
        ArquivoDaCena, DadosDaCena, NaCena, Papel, PedidoDeCena, Tipo, UsaMaterial, UsaScript,
        VersaoDosMateriais, capturar,
    },
    console::Console,
    jogo::{Chronos, Jogo, Modo},
    projeto::Projeto,
    scripts::Scripts,
};
use historico::Historico;
use vista::{Aba, AreaDaVista, Arrasto, CameraDoEditor, Ferramenta, Frente};

pub struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(EguiPlugin::default())
            .init_gizmo_group::<Frente>()
            .init_resource::<Selecionado>()
            .init_resource::<hierarquia::Busca>()
            .init_resource::<Historico>()
            .init_resource::<Aba>()
            .init_resource::<AreaDaVista>()
            .init_resource::<Arrasto>()
            .init_resource::<Ferramenta>()
            .add_systems(Startup, (criar_camera_da_interface, vista::criar_camera))
            .add_systems(Update, (vista::ajustar_cameras, vista::desenhar_guias))
            .add_systems(EguiPrimaryContextPass, desenhar_editor);
    }
}

#[derive(Resource, Default)]
pub struct Selecionado(pub Option<Entity>);

/// A interface usa uma câmera própria, para as câmeras 3D ocuparem só o meio da janela.
fn criar_camera_da_interface(mut commands: Commands, mut config: ResMut<EguiGlobalSettings>) {
    config.auto_create_primary_context = false;
    commands.spawn((
        PrimaryEguiContext,
        Camera2d,
        RenderLayers::none(),
        Camera {
            order: 1,
            output_mode: CameraOutputMode::Write {
                blend_state: Some(BlendState::ALPHA_BLENDING),
                clear_color: ClearColorConfig::None,
            },
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
    ));
}

type Objetos<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut NaCena,
        &'static mut Name,
        &'static mut Transform,
        &'static mut Tipo,
        Option<&'static Papel>,
        Option<&'static UsaMaterial>,
        Option<&'static UsaScript>,
    ),
    Without<CameraDoEditor>,
>;

#[derive(SystemParam)]
struct Estado<'w, 's> {
    selecionado: ResMut<'w, Selecionado>,
    busca: ResMut<'w, hierarquia::Busca>,
    historico: ResMut<'w, Historico>,
    aba: ResMut<'w, Aba>,
    area: ResMut<'w, AreaDaVista>,
    arrasto: ResMut<'w, Arrasto>,
    ferramenta: ResMut<'w, Ferramenta>,
    jogo: ResMut<'w, Jogo>,
    angulos: Local<'s, inspetor::Angulos>,
    painel: Local<'s, arquivos::Painel>,
    projeto: Res<'w, Projeto>,
    console: ResMut<'w, Console>,
    versao: ResMut<'w, VersaoDosMateriais>,
    scripts: ResMut<'w, Scripts>,
    preparado: Local<'s, bool>,
    inicio: Local<'s, bool>,
}

/// O que a barra de cima e os atalhos podem pedir.
#[derive(Clone, Copy)]
enum Comando {
    Salvar,
    Recarregar,
    Desfazer,
    Refazer,
    Jogar,
    Pausar,
    Passo,
}

fn desenhar_editor(
    mut contexts: EguiContexts,
    mut commands: Commands,
    mut estado: Estado,
    // As duas consultas tocam em `Transform`, por isso o `ParamSet`.
    mut cena: ParamSet<(DadosDaCena, Objetos)>,
    mut camera: Single<
        (
            &Camera,
            &GlobalTransform,
            &mut Transform,
            &mut CameraDoEditor,
        ),
        Without<NaCena>,
    >,
    arquivo: Res<ArquivoDaCena>,
    teclado: Res<ButtonInput<KeyCode>>,
    mut pedidos: MessageWriter<PedidoDeCena>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if !*estado.preparado {
        tema::aplicar(ctx);
        *estado.preparado = true;
    }

    let retrato = capturar(&cena.p0());
    // `CHRONOS_SELECIONAR=Jogador`, `CHRONOS_ARQUIVO=materiais/metal.ron` e `CHRONOS_JOGAR=1` ajudam nas capturas automáticas.
    let mut comando = None;
    if !*estado.inicio && !retrato.0.is_empty() {
        *estado.inicio = true;
        if let Ok(alvo) = std::env::var("CHRONOS_SELECIONAR") {
            estado.selecionado.0 = cena.p1().iter().find(|o| o.2.as_str() == alvo).map(|o| o.0);
        }
        if let Ok(arquivo) = std::env::var("CHRONOS_ARQUIVO") {
            let caminho = estado.projeto.raiz.join(arquivo);
            estado.painel.selecionar(caminho);
        }
        if std::env::var_os("CHRONOS_JOGAR").is_some() {
            comando = Some(Comando::Jogar);
        }
    }

    if arquivo.is_changed() && !arquivo.aviso.is_empty() {
        estado.console.escrever(arquivo.aviso.clone());
    }

    let editando = !estado.jogo.rodando();
    let digitando = ctx.egui_wants_keyboard_input();
    estado.jogo.teclado_livre = !digitando;
    let mouse_solto = !ctx.input(|i| i.pointer.any_down());
    if editando && mouse_solto && !digitando {
        estado.historico.observar(retrato.clone());
    }
    let alterada = editando && arquivo.salvo.as_ref() != Some(&retrato.cena());

    let ctrl = teclado.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let shift = teclado.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let apertou = |tecla| teclado.just_pressed(tecla);
    let mut acao = None;
    if ctrl && apertou(KeyCode::KeyP) {
        comando = Some(Comando::Jogar);
    }
    if editando && !digitando {
        if ctrl && apertou(KeyCode::KeyS) {
            comando = Some(Comando::Salvar);
        } else if ctrl && (apertou(KeyCode::KeyY) || shift && apertou(KeyCode::KeyZ)) {
            comando = Some(Comando::Refazer);
        } else if ctrl && apertou(KeyCode::KeyZ) {
            comando = Some(Comando::Desfazer);
        }
        // T, W e E trocam de ferramenta, fora de atalhos com Ctrl.
        if !ctrl && apertou(KeyCode::KeyT) {
            *estado.ferramenta = Ferramenta::Tudo;
        } else if !ctrl && apertou(KeyCode::KeyW) {
            *estado.ferramenta = Ferramenta::Mover;
        } else if !ctrl && apertou(KeyCode::KeyE) {
            *estado.ferramenta = Ferramenta::Girar;
        }
        if let Some(alvo) = estado.selecionado.0 {
            if ctrl && apertou(KeyCode::KeyD) {
                acao = Some(hierarquia::Acao::Duplicar(alvo));
            } else if apertou(KeyCode::Delete) {
                acao = Some(hierarquia::Acao::Excluir(alvo));
            } else if apertou(KeyCode::KeyF) {
                if let Ok(item) = cena.p1().get(alvo) {
                    vista::focar(&mut camera.3, item.3.translation);
                }
            }
        }
    }

    let mut tela = egui::Ui::new(
        ctx.clone(),
        "editor".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );

    egui::Panel::top("barra")
        .frame(tema::barra())
        .show(&mut tela, |ui| {
            comando = comando.or(barra_de_cima(ui, &estado, &arquivo));
        });

    let nome_da_cena = arquivo
        .caminho
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        + if alterada { " *" } else { "" };

    egui::Panel::left("esquerda")
        .frame(egui::Frame::new().fill(tema::FUNDO))
        .resizable(true)
        .default_size(230.0)
        .size_range(180.0..=420.0)
        .show(&mut tela, |ui| {
            egui::Panel::bottom("projeto")
                .frame(tema::painel())
                .resizable(true)
                .default_size(320.0)
                .show(ui, |ui| {
                    let pedido = arquivos::desenhar(
                        ui,
                        &mut estado.painel,
                        &estado.projeto,
                        &arquivo,
                        &mut estado.console,
                        editando,
                    );
                    match pedido {
                        Some(arquivos::Pedido::Selecionar) => estado.selecionado.0 = None,
                        Some(arquivos::Pedido::Abrir(caminho)) if editando => {
                            if alterada {
                                estado
                                    .console
                                    .escrever("Salve a cena atual antes de abrir outra.");
                                estado.painel.mostrar_console();
                            } else {
                                estado.selecionado.0 = None;
                                pedidos.write(PedidoDeCena::Abrir(caminho));
                            }
                        }
                        _ => {}
                    }
                });
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    tema::aba(ui, "Hierarquia");
                    tema::painel().show(ui, |ui| {
                        let pedida = hierarquia::desenhar(
                            ui,
                            &cena.p1(),
                            &mut estado.selecionado,
                            &mut estado.busca,
                            &nome_da_cena,
                        );
                        if editando {
                            acao = acao.take().or(pedida);
                        }
                    });
                });
        });

    egui::Panel::right("inspetor")
        .frame(egui::Frame::new().fill(tema::FUNDO))
        .resizable(true)
        .default_size(300.0)
        .size_range(280.0..=460.0)
        .show(&mut tela, |ui| {
            tema::aba(ui, "Inspetor");
            tema::painel().show(ui, |ui| {
                ui.add_enabled_ui(editando, |ui| {
                    // Sem objeto selecionado, o inspetor mostra o arquivo escolhido no Projeto.
                    if estado.selecionado.0.is_none() && estado.painel.selecionado().is_some() {
                        arquivos::inspecionar(
                            ui,
                            &mut estado.painel,
                            &estado.projeto,
                            &mut estado.console,
                            &mut estado.versao,
                        );
                    } else {
                        inspetor::desenhar(
                            ui,
                            &mut commands,
                            &mut cena.p1(),
                            estado.selecionado.0,
                            &mut estado.angulos,
                            &estado.projeto,
                        );
                    }
                });
            });
        });

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(&mut tela, |ui| {
            tema::barra().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut *estado.aba, Aba::Cena, "Cena");
                    ui.selectable_value(&mut *estado.aba, Aba::Jogo, "Jogo");
                    ui.separator();
                    if *estado.aba == Aba::Cena {
                        let ferramenta = &mut *estado.ferramenta;
                        ui.selectable_value(ferramenta, Ferramenta::Tudo, "Tudo (T)");
                        ui.selectable_value(ferramenta, Ferramenta::Mover, "Mover (W)");
                        ui.selectable_value(ferramenta, Ferramenta::Girar, "Girar (E)");
                        ui.separator();
                    }
                    ui.weak(match *estado.aba {
                        Aba::Cena => "Direito: girar · Meio: deslizar · Rolagem: zoom · F: focar",
                        Aba::Jogo => "WASD: mover · Q: Chronos · R: recarregar (teste)",
                    });
                });
            });
            let (area, resposta) =
                ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
            estado.area.0 = Some(area);
            if *estado.aba == Aba::Cena {
                let (camera, global, transform, controle) = &mut *camera;
                vista::usar_mouse(
                    ui,
                    &resposta,
                    (camera, global),
                    controle,
                    transform,
                    &mut cena.p1(),
                    &mut estado.selecionado,
                    &mut estado.arrasto,
                    editando,
                    *estado.ferramenta,
                );
            }
            if estado.jogo.rodando() {
                barra_do_chronos(ui.painter(), area, &estado.jogo.chronos);
            }
        });

    arquivos::janelas(
        ctx,
        &mut estado.painel,
        &estado.projeto,
        &arquivo,
        &mut estado.console,
        &mut estado.versao,
    );

    if let Some(acao) = acao {
        hierarquia::executar(acao, &mut commands, &cena.p1(), &mut estado.selecionado);
    }
    match comando {
        Some(Comando::Salvar) if editando => {
            pedidos.write(PedidoDeCena::Salvar);
        }
        Some(Comando::Recarregar) if editando => {
            pedidos.write(PedidoDeCena::Carregar);
        }
        Some(Comando::Desfazer) if editando => {
            if let Some(cena) = estado.historico.desfazer() {
                pedidos.write(PedidoDeCena::Restaurar(cena));
            }
        }
        Some(Comando::Refazer) if editando => {
            if let Some(cena) = estado.historico.refazer() {
                pedidos.write(PedidoDeCena::Restaurar(cena));
            }
        }
        Some(Comando::Jogar) => {
            if editando {
                estado.scripts.limpar();
                estado.jogo.iniciar(retrato);
                *estado.aba = Aba::Jogo;
            } else {
                estado.jogo.parar(&mut pedidos);
                *estado.aba = Aba::Cena;
            }
        }
        Some(Comando::Pausar) => estado.jogo.alternar_pausa(),
        Some(Comando::Passo) => estado.jogo.avancar_um_quadro(),
        _ => {}
    }
    Ok(())
}

fn barra_de_cima(ui: &mut egui::Ui, estado: &Estado, arquivo: &ArquivoDaCena) -> Option<Comando> {
    let mut comando = None;
    let editando = !estado.jogo.rodando();
    ui.horizontal(|ui| {
        let mut botao = |ui: &mut egui::Ui, texto, atalho, ligado, pedido| {
            let botao = ui.add_enabled(ligado, egui::Button::new(texto));
            if botao.on_hover_text(atalho).clicked() {
                comando = Some(pedido);
            }
        };
        let salvar = editando && arquivo.pode_salvar;
        botao(ui, "Salvar", "Ctrl+S", salvar, Comando::Salvar);
        botao(
            ui,
            "Recarregar",
            "Relê o arquivo",
            editando,
            Comando::Recarregar,
        );
        ui.separator();
        let pode = editando && estado.historico.pode_desfazer();
        botao(ui, "Desfazer", "Ctrl+Z", pode, Comando::Desfazer);
        let pode = editando && estado.historico.pode_refazer();
        botao(ui, "Refazer", "Ctrl+Y", pode, Comando::Refazer);

        // Controles de execução no meio da barra.
        let meio = ui.max_rect().center().x - 90.0;
        ui.add_space((meio - ui.cursor().left()).max(12.0));
        let jogar = if editando { "▶ Play" } else { "■ Parar" };
        botao(ui, jogar, "Ctrl+P", true, Comando::Jogar);
        let pausado = estado.jogo.modo == Modo::Pausado;
        let pausa = if pausado { "Continuar" } else { "Pausar" };
        botao(ui, pausa, "Congela o jogo", !editando, Comando::Pausar);
        botao(ui, "Quadro", "Avança 1/60 s", pausado, Comando::Passo);
    });
    comando
}

fn barra_do_chronos(pintor: &egui::Painter, area: egui::Rect, chronos: &Chronos) {
    let fundo = egui::Rect::from_min_size(
        area.left_bottom() + egui::vec2(20.0, -44.0),
        egui::vec2(260.0, 18.0),
    );
    let mut cheio = fundo;
    cheio.set_width(fundo.width() * chronos.barra / 100.0);
    let cor = if chronos.ativo {
        egui::Color32::from_rgb(90, 200, 255)
    } else {
        tema::DESTAQUE
    };
    pintor.rect_filled(fundo, 3.0, egui::Color32::from_black_alpha(180));
    pintor.rect_filled(cheio, 3.0, cor);
    let limiar = fundo.left() + fundo.width() * Chronos::LIMIAR / 100.0;
    pintor.vline(limiar, fundo.y_range(), (1.0, egui::Color32::WHITE));
    let texto = format!(
        "CHRONOS {:.0}{}",
        chronos.barra,
        if chronos.ativo { "  ATIVO" } else { "" }
    );
    pintor.text(
        fundo.center(),
        egui::Align2::CENTER_CENTER,
        texto,
        egui::FontId::proportional(12.0),
        egui::Color32::WHITE,
    );
}
