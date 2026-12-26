//! Editor: barra no topo, hierarquia e projeto à esquerda, inspetor à direita
//! e a vista da cena ou do jogo no meio.

mod arquivos;
mod barra;
mod hierarquia;
mod historico;
mod inspetor;
mod inspetor_fisica;
mod menu;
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
        ArquivoDaCena, DadosDaCena, NaCena, PedidoDeCena, Tipo, UsaMaterial, UsaScripts,
        VersaoDosMateriais, capturar,
    },
    console::Console,
    fisica::Fisica,
    jogo::Jogo,
    parentesco::Pai,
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
        Option<&'static UsaMaterial>,
        Option<&'static UsaScripts>,
        Option<&'static Fisica>,
        Option<&'static Pai>,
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
        // As fontes novas só valem no quadro seguinte.
        return Ok(());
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
    let pendencias = hierarquia::Pendencias {
        cena: alterada,
        objetos: if alterada {
            hierarquia::alterados(&retrato, arquivo.salvo.as_ref())
        } else {
            Default::default()
        },
    };

    let ctrl = teclado.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let shift = teclado.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let apertou = |tecla| teclado.just_pressed(tecla);
    let mut acao = None;
    if ctrl && apertou(KeyCode::KeyP) {
        comando = Some(Comando::Jogar);
    }
    // Salvar vale mesmo com o cursor em um campo do inspetor.
    if editando && ctrl && apertou(KeyCode::KeyS) {
        comando = Some(Comando::Salvar);
    }
    if editando && !digitando {
        if ctrl && (apertou(KeyCode::KeyY) || shift && apertou(KeyCode::KeyZ)) {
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

    let modo = estado.jogo.modo;
    let nome_da_cena = arquivo
        .caminho
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        + if alterada { " *" } else { "" };
    let arquivo_na_barra = arquivo
        .caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        + if alterada { " *" } else { "" };

    egui::Panel::top("menus")
        .frame(menu::moldura())
        .show_separator_line(false)
        .show(&mut tela, |ui| {
            if let Some(item) = menu::desenhar(ui) {
                estado
                    .console
                    .escrever(format!("\"{item}\" ainda não foi implementado."));
            }
        });

    egui::Panel::top("barra")
        .frame(barra::moldura(modo))
        .show(&mut tela, |ui| {
            let ligados = barra::Ligados {
                salvar: editando && arquivo.pode_salvar,
                desfazer: editando && estado.historico.pode_desfazer(),
                refazer: editando && estado.historico.pode_refazer(),
            };
            comando = comando.or(barra::desenhar(ui, modo, ligados, &arquivo_na_barra));
        });

    let margem = |left, right| egui::Margin {
        left,
        right,
        top: 6,
        bottom: 6,
    };
    let lateral = |left, right| {
        egui::Frame::new()
            .fill(tema::JANELA)
            .inner_margin(margem(left, right))
    };

    egui::Panel::left("esquerda")
        .frame(lateral(6, 0))
        .show_separator_line(false)
        .resizable(true)
        .default_size(230.0)
        .size_range(180.0..=420.0)
        .show(&mut tela, |ui| {
            tema::caixa(ui.painter(), ui.max_rect());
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
                    ui.spacing_mut().item_spacing.y = 0.0;
                    tema::aba(ui, "Hierarquia");
                    tema::painel().show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        let pedida = hierarquia::desenhar(
                            ui,
                            &cena.p1(),
                            &mut estado.selecionado,
                            &mut estado.busca,
                            &nome_da_cena,
                            &pendencias,
                        );
                        if editando {
                            acao = acao.take().or(pedida);
                        }
                    });
                });
        });

    egui::Panel::right("inspetor")
        .frame(lateral(0, 6))
        .show_separator_line(false)
        .resizable(true)
        .default_size(300.0)
        .size_range(280.0..=460.0)
        .show(&mut tela, |ui| {
            tema::caixa(ui.painter(), ui.max_rect());
            ui.spacing_mut().item_spacing.y = 0.0;
            tema::aba(ui, "Inspetor");
            tema::painel().show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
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
            // A moldura em volta da vista: o meio fica transparente para a câmera 3D.
            let fora = ui.max_rect();
            let moldura = fora.shrink(6.0);
            let borda = egui::Stroke::new(6.0, tema::JANELA);
            ui.painter()
                .rect_stroke(moldura, 0.0, borda, egui::StrokeKind::Outside);
            let mut dentro = ui.new_child(egui::UiBuilder::new().max_rect(moldura.shrink(1.0)));
            let ui = &mut dentro;
            ui.set_clip_rect(moldura);
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::Frame::new()
                .fill(tema::FUNDO)
                .inner_margin(egui::Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let abas = [(Aba::Cena, "Cena"), (Aba::Jogo, "Jogo")];
                        tema::segmentos(ui, &mut *estado.aba, &abas, tema::DESTAQUE);
                        if *estado.aba == Aba::Cena {
                            let ferramentas = [
                                (Ferramenta::Tudo, "Tudo (T)"),
                                (Ferramenta::Mover, "Mover (W)"),
                                (Ferramenta::Girar, "Girar (E)"),
                            ];
                            let ferramenta = &mut *estado.ferramenta;
                            tema::segmentos(ui, ferramenta, &ferramentas, egui::Color32::WHITE);
                        }
                        ui.add_space(6.0);
                        let dica = match *estado.aba {
                            Aba::Cena => {
                                "Direito: girar · Meio: deslizar · Rolagem: zoom · F: focar"
                            }
                            Aba::Jogo => "Ctrl+P: parar",
                        };
                        let dica = egui::RichText::new(dica).weak();
                        ui.add(egui::Label::new(dica).truncate());
                    });
                });
            tema::linha(ui);
            let (area, resposta) =
                ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
            let contorno = egui::Stroke::new(1.0, tema::BORDA);
            ui.painter()
                .rect_stroke(moldura, 0.0, contorno, egui::StrokeKind::Inside);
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
            barra::contornar(ui.painter(), area, estado.jogo.modo);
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
