//! Editor: menus e barra no topo; o resto são painéis encaixáveis (`paineis.rs`).

mod ajuda;
mod alcas;
mod animador;
mod arquivos;
mod arrastar;
mod barra;
mod completar;
mod controle;
mod desempenho;
mod dobras;
mod eventos;
pub(crate) mod extensoes;
mod externo;
pub(crate) mod hierarquia;
pub(crate) mod historico;
mod icones;
mod inspetor;
mod inspetor_animacao;
mod inspetor_fisica;
mod inspetor_logica;
mod inspetor_navegacao;
mod inspetor_particulas;
mod inspetor_varios;
mod inspetor_visual;
mod interface;
pub(crate) mod janelas;
mod menu;
mod orientacao;
mod paineis;
mod pincel;
pub(crate) mod prefab;
mod realce;
mod recarregar;
mod script;
pub(crate) mod selecao;
mod seletor;
pub mod tema;
mod traducoes;
pub(crate) mod vista;

use bevy::{
    animation::AnimationTargetId,
    camera::{CameraOutputMode, visibility::RenderLayers},
    ecs::system::SystemParam,
    prelude::*,
    render::render_resource::BlendState,
};
use bevy_egui::{
    EguiContexts, EguiGlobalSettings, EguiInput, EguiPlugin, EguiPreUpdateSet,
    EguiPrimaryContextPass, PrimaryEguiContext, egui,
};

use crate::{
    animacao::{Animacao, Clipes, NoOsso, Previa, ossos_de},
    audio::Audio,
    cena::{
        ArquivoDaCena, Cena, DadosDaCena, DoPrefab, Instantaneo, Limites, NaCena, PedidoDeCena,
        Tipo, UsaMaterial, UsaScripts, VersaoDosMateriais, capturar,
    },
    config::{ConfigDoProjeto, Preferencias},
    console::Console,
    cursor::ControleDoCursor,
    exportar,
    fisica::{Fisica, Mundo},
    jogo::{Jogo, Modo},
    logica::Logica,
    mcp::Mcp,
    navegacao::Nav,
    parentesco::Pai,
    particulas::{Particulas, PreviaDeParticulas},
    projeto::{Item, Projeto},
    scripts::Scripts,
    ui::Desenhados,
    vigia::MudouFora,
    visual::Visual,
};
use alcas::{Arrasto, Ferramenta, Frente};
use egui_dock::DockArea;
use historico::Historico;
use paineis::Painel;
use selecao::Selecionado;
use vista::{Aba, AreaDaVista, CameraDoEditor};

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
            .init_resource::<exportar::EstadoDoBuild>()
            .insert_resource(Preferencias::carregar())
            .insert_resource(paineis::Layout::carregar())
            .init_resource::<pincel::Pincel>()
            .add_systems(Update, (pincel::criar_arquivos, pincel::desenhar))
            .add_systems(Startup, (criar_camera_da_interface, vista::criar_camera))
            .add_message::<MudouFora>()
            .add_systems(
                Update,
                (
                    vista::ajustar_cameras,
                    vista::desenhar_guias,
                    vista::desenhar_navegacao,
                    vista::desenhar_ligacoes,
                ),
            )
            .add_systems(Update, (recarregar::arquivos, sair_do_play))
            .add_systems(EguiPrimaryContextPass, desenhar_editor)
            .configure_sets(
                PreUpdate,
                ControleDoCursor.before(EguiPreUpdateSet::ProcessInput),
            )
            .add_systems(
                PreUpdate,
                calar_os_paineis
                    .after(EguiPreUpdateSet::ProcessInput)
                    .before(EguiPreUpdateSet::BeginPass),
            );
    }
}

/// Com o cursor preso no jogo, mouse e teclado não chegam aos painéis. Os
/// atalhos do editor (Ctrl+P) vêm do Bevy e continuam valendo.
fn calar_os_paineis(jogo: Res<Jogo>, mut entradas: Query<&mut EguiInput>) {
    if !jogo.trava.travada() {
        return;
    }
    for mut entrada in &mut entradas {
        entrada.events.clear();
        entrada.events.push(egui::Event::PointerGone);
    }
}

/// No editor, o "Sair" do jogo para o Play.
fn sair_do_play(
    mut jogo: ResMut<Jogo>,
    mut console: ResMut<Console>,
    mut pedidos: MessageWriter<PedidoDeCena>,
) {
    if jogo.quer_sair {
        console.escrever("O jogo pediu para sair: no build ele fecha.");
        jogo.parar(&mut pedidos);
    }
}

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

pub(crate) type Objetos<'w, 's> = Query<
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
        Option<&'static Audio>,
        Option<&'static DoPrefab>,
        Option<&'static Logica>,
        Option<&'static Animacao>,
        Option<&'static Particulas>,
        (
            Option<&'static NoOsso>,
            Option<&'static Nav>,
            Option<&'static Visual>,
        ),
    ),
    Without<CameraDoEditor>,
>;

#[derive(SystemParam)]
struct Estado<'w, 's> {
    pintura: pincel::Pintura<'w>,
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
    codigo: Local<'s, script::Editor>,
    eventos: Local<'s, eventos::Painel>,
    projeto: Res<'w, Projeto>,
    console: ResMut<'w, Console>,
    versao: ResMut<'w, VersaoDosMateriais>,
    clipes: Res<'w, Clipes>,
    previa: ResMut<'w, Previa>,
    previa_de_particulas: ResMut<'w, PreviaDeParticulas>,
    scripts: ResMut<'w, Scripts>,
    mundo: ResMut<'w, Mundo>,
    mcp: ResMut<'w, Mcp>,
    preparado: Local<'s, bool>,
    /// O tema desta sessão: o gravado, ou o de `CHRONOS_TEMA` até trocarem.
    tema: Local<'s, tema::Tema>,
    inicio: Local<'s, bool>,
    layout: ResMut<'w, paineis::Layout>,
    janela: Local<'s, janelas::Janela>,
    copiados: Local<'s, Vec<hierarquia::Copiado>>,
    sair_depois: Local<'s, bool>,
    /// Cópias de prefab alteradas no último salvamento, à espera de resposta.
    perguntas: Local<'s, Vec<(u32, String)>>,
    limites: Query<'w, 's, &'static Limites>,
    interface: Res<'w, Desenhados>,
    nos: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform)>,
    gesto: Local<'s, interface::Gesto>,
    salvar_de_novo: Local<'s, bool>,
    /// A pergunta sobre a cena mudada por fora está na tela.
    conflito_aberto: Local<'s, bool>,
    preferencias: ResMut<'w, Preferencias>,
    config: ResMut<'w, ConfigDoProjeto>,
    escala: Local<'s, f32>,
    build: ResMut<'w, exportar::EstadoDoBuild>,
    /// O `projeto.ron` de quando as configurações foram abertas.
    base_da_config: Local<'s, Option<ConfigDoProjeto>>,
    /// Os selecionados antes de recarregar a cena, para achá-los pelo nome.
    reselecionar: Local<'s, Vec<String>>,
    controles: controle::Controles<'w, 's>,
    animador: Local<'s, animador::Animador>,
    traducoes_painel: Local<'s, traducoes::Painel>,
    traducoes: ResMut<'w, crate::idioma::Traducoes>,
    desempenho: ResMut<'w, crate::registro::Desempenho>,
    extensoes: Local<'s, extensoes::Gerenciador>,
    filhos: Query<'w, 's, &'static Children>,
    nomes_de_ossos:
        Query<'w, 's, &'static Name, (With<AnimationTargetId>, Without<crate::cena::NaCena>)>,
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
    mut arquivo: ResMut<ArquivoDaCena>,
    teclado: Res<ButtonInput<KeyCode>>,
    mut pedidos: MessageWriter<PedidoDeCena>,
    mut sair: MessageWriter<AppExit>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if !*estado.preparado {
        *estado.tema = tema::Tema::do_ambiente().unwrap_or(estado.preferencias.tema);
        tema::aplicar(ctx, *estado.tema);
        *estado.preparado = true;
        // As fontes novas só valem no quadro seguinte.
        return Ok(());
    }

    // Nas Preferências, o tema do rascunho já aparece; Cancelar o desfaz.
    let desejado = match &*estado.janela {
        janelas::Janela::Preferencias(rascunho) => rascunho.tema,
        _ => *estado.tema,
    };
    if desejado != tema::atual() {
        tema::aplicar(ctx, desejado);
    }

    if *estado.escala != estado.preferencias.escala {
        *estado.escala = estado.preferencias.escala;
        ctx.set_zoom_factor(estado.preferencias.escala.clamp(0.75, 2.0));
    }
    if let Some(mensagem) = estado.build.recolher_aviso() {
        estado.console.escrever(mensagem);
        estado.layout.mostrar(Painel::Console);
    }

    atender_o_mcp(&mut estado);
    // A prévia da animação é só do objeto selecionado.
    let principal = estado.selecionado.principal();
    if estado.previa.entidade.is_some_and(|e| Some(e) != principal) {
        *estado.previa = Previa::default();
    }
    // As partículas do selecionado aparecem fora do Play.
    estado.previa_de_particulas.objeto = principal;
    let retrato = capturar(&cena.p0());
    // `CHRONOS_FERRAMENTA=escalar` (ou tudo, mover, girar) também.
    // `CHRONOS_SELECIONAR=Jogador`, `CHRONOS_ARQUIVO=materiais/metal.ron` e `CHRONOS_JOGAR=1` ajudam nas capturas automáticas.
    let mut comando = None;
    if !*estado.inicio && !retrato.0.is_empty() {
        *estado.inicio = true;
        if let Ok(alvo) = std::env::var("CHRONOS_SELECIONAR") {
            // Vários nomes, separados por vírgula; o último é o principal.
            for nome in alvo.split(',') {
                if let Some(item) = cena.p1().iter().find(|o| o.2.as_str() == nome) {
                    estado.selecionado.somar(item.0);
                }
            }
        }
        if let Ok(arquivo) = std::env::var("CHRONOS_ARQUIVO") {
            let caminho = estado.projeto.raiz.join(arquivo);
            if Item::de(&caminho) == Some(Item::Script) {
                abrir_script(&mut estado, &caminho);
            }
            estado.painel.selecionar(caminho);
        }
        if let Ok(nome) = std::env::var("CHRONOS_FERRAMENTA") {
            *estado.ferramenta = match nome.as_str() {
                "mover" => Ferramenta::Mover,
                "girar" => Ferramenta::Girar,
                "escalar" => Ferramenta::Escalar,
                _ => Ferramenta::Tudo,
            };
        }
        // `CHRONOS_ABA=jogo` abre a vista do jogo sem dar Play.
        if std::env::var("CHRONOS_ABA").is_ok_and(|a| a == "jogo") {
            *estado.aba = Aba::Jogo;
        }
        // `CHRONOS_PAINEL=Eventos` traz um painel para a frente.
        if let Ok(nome) = std::env::var("CHRONOS_PAINEL")
            && let Some(painel) = Painel::FECHAVEIS.into_iter().find(|p| p.nome() == nome)
        {
            estado.layout.mostrar(painel);
        }
        // `CHRONOS_PONTO=7` marca um ponto de parada no script aberto.
        if let Some(linha) = std::env::var("CHRONOS_PONTO")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            estado.codigo.marcar_ponto(linha);
        }
        // `CHRONOS_JANELA=configuracoes` abre uma janela de menu.
        if std::env::var("CHRONOS_JANELA").is_ok_and(|n| n == "configuracoes") {
            *estado.janela = janelas::Janela::Configuracoes(estado.config.clone());
        }
        if std::env::var("CHRONOS_JANELA").is_ok_and(|n| n == "mcp") {
            *estado.janela = janelas::Janela::Mcp;
        }
        // `CHRONOS_MARCADOR=3`, `CHRONOS_BUSCAR=obj` e `CHRONOS_AJUDA=raio`, no
        // painel Script.
        if let Some(linha) = std::env::var("CHRONOS_MARCADOR")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            estado.codigo.marcar_linha(linha);
        }
        if let Some(linha) = std::env::var("CHRONOS_DOBRAR")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            estado.codigo.dobrar_linha(linha);
        }
        if let Ok(texto) = std::env::var("CHRONOS_BUSCAR") {
            estado.codigo.procurar_por(&texto, &estado.projeto);
            estado.layout.mostrar(Painel::Script);
        }
        if let Ok(nome) = std::env::var("CHRONOS_AJUDA") {
            estado.codigo.mostrar_ajuda(nome);
            estado.layout.mostrar(Painel::Script);
        }
        // `CHRONOS_ANIMACAO=atacando:16`: a prévia do selecionado nesse quadro.
        if let Ok(pedida) = std::env::var("CHRONOS_ANIMACAO") {
            let (clipe, quadro) = pedida.split_once(':').unwrap_or((&pedida, "0"));
            *estado.previa = Previa {
                entidade: estado.selecionado.principal(),
                clipe: clipe.to_string(),
                quadro: quadro.parse().unwrap_or(0.0),
                tocando: false,
            };
        }
        if std::env::var_os("CHRONOS_JOGAR").is_some() {
            comando = Some(Comando::Jogar);
        }
    }

    if !arquivo.aviso.is_empty() {
        estado.console.escrever(std::mem::take(&mut arquivo.aviso));
    }

    // Uma cena lida há pouco: o salvo é como ela ficou na tela, para um número
    // escrito de outro jeito por fora não contar como mudança da pessoa.
    if arquivo.assentar && !retrato.0.is_empty() && !estado.jogo.rodando() {
        arquivo.assentar = false;
        arquivo.salvo = Some(retrato.cena());
        for nome in std::mem::take(&mut *estado.reselecionar) {
            if let Some(item) = cena.p1().iter().find(|o| o.2.as_str() == nome) {
                estado.selecionado.somar(item.0);
            }
        }
    }

    // O desfazer e a exclusão podem ter levado objetos selecionados.
    {
        let objetos = cena.p1();
        estado.selecionado.manter(|e| objetos.contains(e));
    }

    let editando = !estado.jogo.rodando();
    // Um campo de texto com o foco roubaria as teclas do jogo.
    if estado.jogo.trava.travada() {
        ctx.memory_mut(|m| {
            if let Some(foco) = m.focused() {
                m.surrender_focus(foco);
            }
        });
    }
    let digitando = ctx.egui_wants_keyboard_input();
    estado.jogo.teclado_livre = !digitando;
    let mouse_solto = !ctx.input(|i| i.pointer.any_down());
    if editando && mouse_solto && !digitando {
        estado.historico.observar(retrato.clone());
    }
    if editando && mouse_solto {
        estado.pintura.gravar(
            &estado.projeto,
            &retrato,
            &mut estado.historico,
            &mut estado.console,
        );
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

    // "Salvar e sair": só fecha se o arquivo ficou mesmo igual à cena.
    if estado.perguntas.is_empty()
        && !*estado.salvar_de_novo
        && std::mem::take(&mut *estado.sair_depois)
        && !alterada
        && !estado.codigo.alterado()
    {
        sair.write(AppExit::Success);
    }
    // As outras cópias já mudaram na cena: grava o resultado.
    if std::mem::take(&mut *estado.salvar_de_novo) {
        pedidos.write(PedidoDeCena::Salvar);
    }
    let mut abrir = None;
    let mut editar = None;
    let mut pedido_do_codigo = None;
    let mut pedido_de_evento = None;
    // O ponto de parada só vale durante o Play.
    let parada = estado.scripts.parada().filter(|_| estado.jogo.rodando());
    if estado.codigo.parar(parada, &estado.projeto) {
        estado.layout.mostrar(Painel::Script);
    }
    let acoes: Vec<String> = estado.config.acoes.iter().map(|a| a.nome.clone()).collect();
    let mut solto = None;
    let mut virar_prefab = Vec::new();
    let ctrl = teclado.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let shift = teclado.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let apertou = |tecla| teclado.just_pressed(tecla);
    let mut acao = None;
    if ctrl && apertou(KeyCode::KeyP) {
        comando = Some(Comando::Jogar);
    }
    // Salvar vale mesmo com o cursor em um campo do inspetor.
    if editando && ctrl && apertou(KeyCode::KeyS) && estado.perguntas.is_empty() {
        comando = Some(Comando::Salvar);
    }
    // Os scripts salvam também durante o Play, e valem na hora.
    if ctrl && apertou(KeyCode::KeyS) {
        salvar_scripts(&mut estado);
    }
    let livre = !estado.janela.aberta() && estado.perguntas.is_empty() && !arquivo.recusou;
    if editando && !digitando && livre {
        if ctrl && (apertou(KeyCode::KeyY) || shift && apertou(KeyCode::KeyZ)) {
            comando = Some(Comando::Refazer);
        } else if ctrl && apertou(KeyCode::KeyZ) {
            comando = Some(Comando::Desfazer);
        }
        // T, W, E e R trocam de ferramenta, fora de atalhos com Ctrl.
        if !ctrl && apertou(KeyCode::KeyT) {
            *estado.ferramenta = Ferramenta::Tudo;
        } else if !ctrl && apertou(KeyCode::KeyW) {
            *estado.ferramenta = Ferramenta::Mover;
        } else if !ctrl && apertou(KeyCode::KeyE) {
            *estado.ferramenta = Ferramenta::Girar;
        } else if !ctrl && apertou(KeyCode::KeyR) {
            *estado.ferramenta = Ferramenta::Escalar;
        }
        if ctrl && apertou(KeyCode::KeyV) && !estado.copiados.is_empty() {
            acao = Some(hierarquia::Acao::Colar(estado.copiados.clone()));
        }
        if !estado.selecionado.vazio() {
            let alvos = estado.selecionado.todos().to_vec();
            let recortar = ctrl && apertou(KeyCode::KeyX);
            if recortar || ctrl && apertou(KeyCode::KeyC) {
                let copiados = hierarquia::copiar(&cena.p1(), &alvos);
                // A câmera não se copia, então também não se recorta.
                if !copiados.is_empty() {
                    *estado.copiados = copiados;
                    if recortar {
                        acao = Some(hierarquia::Acao::Excluir(alvos));
                    }
                }
            } else if ctrl && apertou(KeyCode::KeyD) {
                acao = Some(hierarquia::Acao::Duplicar(alvos));
            } else if apertou(KeyCode::Delete) {
                acao = Some(hierarquia::Acao::Excluir(alvos));
            } else if apertou(KeyCode::KeyF) {
                // O meio de tudo o que está selecionado.
                let objetos = cena.p1();
                let posicoes: Vec<Vec3> = objetos
                    .iter_many(&alvos)
                    .flatten()
                    .map(|o| o.3.translation)
                    .collect();
                let soma: Vec3 = posicoes.iter().sum();
                vista::focar(&mut camera.3, soma / posicoes.len().max(1) as f32);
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

    // Os selecionados, para o menu saber o que ligar.
    let (objeto, tem_audio, tem_particulas, fisica) = {
        let objetos = cena.p1();
        let todos: Vec<_> = objetos
            .iter_many(estado.selecionado.todos())
            .flatten()
            .collect();
        let fisica = todos.last().and_then(|ultimo| {
            let iguais = todos.iter().all(|o| o.7 == ultimo.7 && o.4 == ultimo.4);
            iguais.then(|| (ultimo.4.clone(), ultimo.7.cloned().unwrap_or_default()))
        });
        (
            todos.iter().any(|o| *o.4 != Tipo::Camera),
            !todos.is_empty() && todos.iter().all(|o| o.9.is_some()),
            !todos.is_empty() && todos.iter().all(|o| o.13.is_some()),
            fisica,
        )
    };
    estado
        .extensoes
        .atualizar_se_preciso(&estado.projeto.raiz, estado.versao.0);
    let contexto = menu::Contexto {
        editando,
        pode_salvar: arquivo.pode_salvar,
        desfazer: editando && estado.historico.pode_desfazer(),
        refazer: editando && estado.historico.pode_refazer(),
        colar: !estado.copiados.is_empty(),
        colisores_no_play: estado.preferencias.colisores_no_play,
        area_navegavel: estado.preferencias.area_navegavel,
        construindo: estado.build.em_andamento(),
        selecionado: !estado.selecionado.vazio(),
        objeto,
        tem_audio,
        tem_particulas,
        fisica,
        projeto: &estado.projeto,
        mcp_ativo: estado.mcp.ativo(),
        mcp_altera: estado.mcp.permitir_alteracoes,
        modo_2d: estado.config.modo_2d,
        extensoes: &estado.extensoes.lista,
    };
    let mut do_menu = None;
    // Cantos e frestas entre os painéis: só se sabe onde fica a vista depois
    // de desenhar tudo, por isso o lugar do fundo é reservado antes.
    let fundo_da_janela = tela.painter().add(egui::Shape::Noop);
    egui::Panel::top("menus")
        .frame(menu::moldura())
        .show_separator_line(false)
        .show(&mut tela, |ui| {
            do_menu = menu::desenhar(ui, &contexto, &mut estado.layout);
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

    // A vista só liga a câmera se o painel dela estiver à mostra.
    estado.area.0 = None;
    // Sai do recurso durante o desenho, porque os painéis usam o resto do estado.
    let vazio = egui_dock::DockState::new(Vec::new());
    let mut dock = std::mem::replace(&mut estado.layout.dock, vazio);
    let mut desenhar = |ui: &mut egui::Ui, painel: Painel| match painel {
        Painel::Hierarquia => {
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
                if let Some((item, caminho)) = arrastar::arrastado(ui.ctx())
                    && arrastar::cria_objeto(item)
                    && arrastar::zona(ui, ui.clip_rect())
                {
                    solto = Some(arrastar::Solto {
                        item,
                        caminho,
                        alvos: Vec::new(),
                        ponto: None,
                    });
                }
            }
        }
        Painel::Projeto => {
            let mut grade = estado.preferencias.projeto_em_grade;
            let pedido = arquivos::desenhar(
                ui,
                &mut estado.painel,
                &estado.projeto,
                &arquivo,
                editando,
                &mut grade,
            );
            if grade != estado.preferencias.projeto_em_grade {
                estado.preferencias.projeto_em_grade = grade;
                if let Err(erro) = estado.preferencias.gravar() {
                    estado.console.escrever(format!("Erro: {erro}"));
                }
            }
            // Um objeto vindo da Hierarquia vira prefab.
            if editando
                && let Some(entidade) = egui::DragAndDrop::payload::<Entity>(ui.ctx())
                && arrastar::zona_de::<Entity>(ui, ui.clip_rect())
            {
                virar_prefab = if estado.selecionado.contem(*entidade) {
                    estado.selecionado.todos().to_vec()
                } else {
                    vec![*entidade]
                };
            }
            match pedido {
                Some(arquivos::Pedido::Selecionar) => estado.selecionado.limpar(),
                Some(arquivos::Pedido::Abrir(caminho)) => abrir = Some(caminho),
                Some(arquivos::Pedido::Editar(caminho)) => editar = Some(caminho),
                Some(arquivos::Pedido::Externo(caminho)) => externo::abrir_e_avisar(
                    &estado.preferencias.editor_externo,
                    &caminho,
                    &mut estado.console,
                ),
                None => {}
            }
        }
        Painel::Console => arquivos::desenhar_console(ui, &mut estado.console),
        Painel::Controle => {
            let zona = estado.config.zona_morta;
            estado.controles.desenhar(ui, zona);
        }
        Painel::Traducoes => {
            estado.traducoes_painel.desenhar(
                ui,
                &mut estado.traducoes,
                &mut estado.config,
                &estado.projeto,
                &mut estado.console,
            );
        }
        Painel::Desempenho => {
            desempenho::desenhar(
                ui,
                &mut estado.desempenho,
                &estado.projeto,
                &mut estado.console,
            );
        }
        Painel::Animador => {
            let objetos = cena.p1();
            let principal = estado.selecionado.principal();
            let Some(objeto) = principal.and_then(|e| objetos.get(e).ok()) else {
                ui.weak("Selecione um objeto na hierarquia.");
                return;
            };
            let entidade = objeto.0;
            let modelo = match objeto.4 {
                Tipo::Modelo { arquivo } => estado.clipes.0.get(arquivo.as_str()),
                _ => None,
            };
            let ossos = ossos_de(entidade, &estado.filhos, &estado.nomes_de_ossos);
            let acoes: Vec<String> = estado.config.acoes.iter().map(|a| a.nome.clone()).collect();
            let scripts = objeto.6.map_or_else(Vec::new, |s| s.0.clone());
            let variaveis = inspetor_logica::declaradas(&scripts, &estado.projeto)
                .into_iter()
                .map(|d| d.nome)
                .collect::<Vec<_>>();
            let parametros = animador::parametros(&acoes, &variaveis);
            let nome = objeto.2.to_string();
            let contexto = animador::Contexto {
                entidade,
                nome: &nome,
                modelo: modelo.map_or(&[], |m| m.as_slice()),
                ossos: &ossos,
                parametros: &parametros,
            };
            if let Some(nova) = estado.animador.desenhar(ui, &contexto, objeto.12) {
                if nova == Animacao::default() {
                    commands.entity(entidade).remove::<Animacao>();
                } else {
                    commands.entity(entidade).insert(nova);
                }
            }
        }
        Painel::Script => {
            let contexto = script::Contexto {
                acoes: &acoes,
                ligadas: funcoes_ligadas(&cena.p1(), &estado.projeto),
            };
            pedido_do_codigo =
                estado
                    .codigo
                    .desenhar(ui, &estado.projeto, &mut estado.console, &contexto);
        }
        Painel::Eventos => {
            ui.add_enabled_ui(editando, |ui| {
                pedido_de_evento = estado.eventos.desenhar(
                    ui,
                    &mut commands,
                    &cena.p1(),
                    estado.selecionado.todos(),
                    &estado.projeto,
                    &estado.config,
                    &estado.clipes,
                );
            });
        }
        Painel::Inspetor => {
            // No Play os objetos continuam editáveis; os arquivos, não.
            let arquivo_aberto =
                estado.selecionado.vazio() && estado.painel.selecionado().is_some();
            ui.add_enabled_ui(editando || !arquivo_aberto, |ui| {
                // Sem objeto selecionado, o inspetor mostra o arquivo escolhido no Projeto.
                if estado.selecionado.vazio() && estado.painel.selecionado().is_some() {
                    let pedido = arquivos::inspecionar(
                        ui,
                        &mut estado.painel,
                        &estado.projeto,
                        &mut estado.console,
                        &mut estado.versao,
                    );
                    if let Some(arquivos::Pedido::Editar(caminho)) = pedido {
                        editar = Some(caminho);
                    }
                } else {
                    let area = ui.clip_rect();
                    let alvos = estado.selecionado.todos();
                    let antes: Vec<(Entity, Vec3)> = cena
                        .p1()
                        .iter_many(alvos)
                        .flatten()
                        .map(|o| (o.0, o.3.translation))
                        .collect();
                    let play = match estado.selecionado.principal() {
                        Some(e) if !editando => Some(estado.mundo.estados.entry(e).or_default()),
                        _ => None,
                    };
                    // Os ossos do modelo em que o selecionado está dentro.
                    let ossos_do_pai = {
                        let objetos = cena.p1();
                        estado
                            .selecionado
                            .principal()
                            .and_then(|e| objetos.get(e).ok())
                            .and_then(|o| o.8)
                            .and_then(|pai| objetos.iter().find(|o| o.1.0 == pai.numero))
                            .filter(|o| matches!(o.4, Tipo::Modelo { .. }))
                            .map(|o| ossos_de(o.0, &estado.filhos, &estado.nomes_de_ossos))
                    };
                    let ossos = estado.selecionado.principal().map_or_else(Vec::new, |e| {
                        ossos_de(e, &estado.filhos, &estado.nomes_de_ossos)
                    });
                    // As ações do mapa de entrada, para os botões de tecla.
                    let acoes: Vec<String> =
                        estado.config.acoes.iter().map(|a| a.nome.clone()).collect();
                    ui.data_mut(|d| d.insert_temp(inspetor::id_das_acoes(), acoes));
                    let fonte = inspetor::desenhar(
                        ui,
                        &mut commands,
                        &mut cena.p1(),
                        alvos,
                        &mut estado.angulos,
                        &estado.projeto,
                        play,
                        &estado.clipes,
                        &mut estado.previa,
                        &mut estado.previa_de_particulas,
                        ossos_do_pai.as_deref(),
                        &ossos,
                        &mut estado.pintura,
                        estado.config.modo_2d,
                    );
                    if !editando {
                        let objetos = cena.p1();
                        for (entidade, posicao) in antes {
                            if objetos
                                .get(entidade)
                                .is_ok_and(|o| o.3.translation != posicao)
                            {
                                estado.mundo.teleportar(entidade);
                            }
                        }
                    }
                    let arrastado = arrastar::arrastado(ui.ctx()).filter(|_| editando);
                    let alvos = estado.selecionado.todos();
                    if let Some((item, caminho)) = arrastado {
                        // O áudio entra pela Fonte de áudio; o resto, em qualquer ponto.
                        let onde = match item {
                            Item::Audio => fonte,
                            _ => Some(area),
                        };
                        if let Some(onde) = onde
                            && alvos.iter().any(|&a| arrastar::aceita(item, &cena.p1(), a))
                            && arrastar::zona(ui, onde)
                        {
                            solto = Some(arrastar::Solto {
                                item,
                                caminho,
                                alvos: alvos.to_vec(),
                                ponto: None,
                            });
                        }
                    }
                }
            });
        }
        Painel::Vista => {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::Frame::new()
                .fill(tema::paleta().fundo)
                .inner_margin(egui::Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let abas = [(Aba::Cena, "Cena"), (Aba::Jogo, "Jogo")];
                        tema::segmentos(ui, &mut *estado.aba, &abas, tema::paleta().destaque);
                        if *estado.aba == Aba::Cena {
                            let (_, _, transform, controle) = &mut *camera;
                            let antes = controle.modo_2d;
                            tema::segmentos(
                                ui,
                                &mut controle.modo_2d,
                                &[(false, "3D"), (true, "2D")],
                                tema::paleta().destaque,
                            );
                            if controle.modo_2d != antes {
                                **transform = controle.transform();
                            }
                            barra::ferramentas(ui, &mut estado.ferramenta);
                        }
                        ui.add_space(6.0);
                        let em_2d = camera.3.modo_2d;
                        let dica = match *estado.aba {
                            Aba::Cena if em_2d => {
                                "Direito/Meio: deslizar · Rolagem: zoom · F: focar"
                            }
                            Aba::Cena => {
                                "Direito: girar · Meio: deslizar · Rolagem: zoom · F: focar"
                            }
                            Aba::Jogo if editando => {
                                "Arraste a interface · Ctrl: passos de 10 · Ctrl+clique: vários"
                            }
                            Aba::Jogo => "Ctrl+P: parar · Esc: soltar o cursor",
                        };
                        let dica = egui::RichText::new(dica).weak();
                        ui.add(egui::Label::new(dica).truncate());
                    });
                });
            tema::linha(ui);
            let (area, resposta) =
                ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
            let zoom = ui.ctx().zoom_factor();
            // As câmeras medem em pontos da janela, não nos do egui ampliado.
            estado.area.0 = Some(egui::Rect::from_min_max(
                (area.min.to_vec2() * zoom).to_pos2(),
                (area.max.to_vec2() * zoom).to_pos2(),
            ));
            if *estado.aba == Aba::Cena {
                let (camera, global, transform, controle) = &mut *camera;
                let pedido = vista::usar_mouse(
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
                    &estado.preferencias,
                    &estado.limites,
                    &mut estado.pintura,
                    &estado.projeto,
                );
                solto = solto.take().or(pedido);
            } else if editando {
                interface::usar_mouse(
                    ui,
                    &resposta,
                    &estado.interface.caixas(&estado.nos),
                    &mut cena.p1(),
                    &mut estado.selecionado,
                    &mut estado.gesto,
                );
            }
            // Uma cena se solta em qualquer ponto da vista.
            if let Some((Item::Cena, caminho)) = arrastar::arrastado(ui.ctx())
                && editando
                && caminho != arquivo.caminho
                && arrastar::zona(ui, area)
            {
                abrir = Some(caminho);
            }
            barra::contornar(ui.painter(), area, estado.jogo.modo);
        }
    };
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(&mut tela, |ui| {
            let estilo = paineis::estilo(ui);
            DockArea::new(&mut dock)
                .style(estilo)
                .show_leaf_close_all_buttons(false)
                .show_leaf_collapse_buttons(false)
                .show_inside(
                    ui,
                    &mut paineis::Visor {
                        desenhar: &mut desenhar,
                    },
                );
        });
    estado.layout.dock = dock;
    let zoom = ctx.zoom_factor();
    let vista = estado.area.0.map(|a| {
        egui::Rect::from_min_max(
            (a.min.to_vec2() / zoom).to_pos2(),
            (a.max.to_vec2() / zoom).to_pos2(),
        )
    });
    let em_volta = paineis::em_volta(ctx.viewport_rect(), vista);
    tela.painter().set(fundo_da_janela, em_volta);
    match pedido_do_codigo {
        Some(script::Pedido::Novo) => {
            let estado = &mut estado;
            estado.painel.criar(Item::Script, &estado.projeto);
        }
        Some(script::Pedido::Api) => *estado.janela = janelas::Janela::ApiDosScripts,
        Some(script::Pedido::Externo(caminho)) => externo::abrir_e_avisar(
            &estado.preferencias.editor_externo,
            &caminho,
            &mut estado.console,
        ),
        Some(script::Pedido::Salvo) => estado.scripts.limpar(),
        Some(script::Pedido::Continuar) => {
            estado.scripts.continuar();
            if estado.jogo.modo == Modo::Pausado {
                estado.jogo.alternar_pausa();
                estado.layout.mostrar(Painel::Vista);
            }
        }
        None => {}
    }
    match pedido_de_evento {
        Some(eventos::Pedido::Funcao {
            alvo,
            funcao,
            parametros,
        }) => abrir_funcao(
            &mut estado,
            &mut commands,
            &cena.p1(),
            &alvo,
            &funcao,
            parametros.as_deref(),
        ),
        Some(eventos::Pedido::Declarar(evento)) => {
            if !estado.config.eventos.contains(&evento) {
                estado.config.eventos.push(evento);
                if let Err(erro) = estado.config.gravar(&estado.projeto) {
                    estado.console.escrever(format!("Erro: {erro}"));
                }
            }
        }
        None => {}
    }
    // O nome de um script no Inspetor também abre o editor.
    if let Some(arquivo) = inspetor::script_pedido(ctx) {
        editar = Some(estado.projeto.raiz.join(arquivo));
    }
    if let Some(caminho) = editar {
        abrir_script(&mut estado, &caminho);
    }
    // Fora da vista (que já mostra o destino), só o nome do arquivo.
    let na_vista = estado.area.0.is_some_and(|a| {
        let zoom = ctx.zoom_factor();
        ctx.pointer_latest_pos()
            .is_some_and(|p| a.contains((p.to_vec2() * zoom).to_pos2()))
    });
    if !na_vista || *estado.aba != Aba::Cena {
        arrastar::etiqueta(ctx, None);
    }
    match &solto {
        Some(solto) if solto.item == Item::Modelo => {
            let arquivo = estado.projeto.relativo(&solto.caminho);
            // Na lista, nasce na origem.
            let onde = solto.ponto.unwrap_or_default();
            let colisor = estado.config.colisores_de_modelos.get(&arquivo).copied();
            acao = Some(hierarquia::Acao::Modelo(arquivo, onde, colisor));
        }
        Some(solto) if solto.item == Item::Imagem && solto.alvos.is_empty() => {
            let arquivo = estado.projeto.relativo(&solto.caminho);
            let onde = solto.ponto.unwrap_or_default();
            acao = Some(hierarquia::Acao::Sprite(arquivo, onde));
        }
        Some(solto) if solto.item == Item::Prefab => match hierarquia::do_prefab(&solto.caminho) {
            Ok(copiados) => {
                // Solta no ponto, mantendo a altura gravada no prefab.
                let gravado = copiados.first().map_or(Vec3::ZERO, |c| c.posicao());
                let deslocamento = solto
                    .ponto
                    .map_or(Vec3::ZERO, |p| p - Vec3::new(gravado.x, 0.0, gravado.z));
                acao = Some(hierarquia::Acao::Instanciar(copiados, deslocamento));
            }
            Err(erro) => estado.console.escrever(format!("Erro: {erro}")),
        },
        Some(solto) => arrastar::aplicar(&mut commands, &cena.p1(), &estado.projeto, solto),
        None => {}
    }
    if !virar_prefab.is_empty() {
        let raizes = selecao::raizes(&cena.p1(), &virar_prefab);
        for entidade in raizes {
            let objetos = cena.p1();
            let Ok(numero) = objetos.get(entidade).map(|o| o.1.0) else {
                continue;
            };
            // A lista é a do começo do quadro, com os números `NaCena`.
            match prefab::criar(&estado.projeto, &retrato.0, numero) {
                Ok((arquivo, ligacoes)) => {
                    for (numero, ligacao) in ligacoes {
                        if let Some(item) = objetos.iter().find(|o| o.1.0 == numero) {
                            commands.entity(item.0).insert(ligacao);
                        }
                    }
                    estado.console.escrever(format!("Prefab criado: {arquivo}"));
                }
                Err(erro) => {
                    estado.console.escrever(format!("Erro: {erro}"));
                    estado.layout.mostrar(Painel::Console);
                }
            }
        }
    }

    let (erro_ao_criar, criado) = arquivos::janelas(
        ctx,
        &mut estado.painel,
        &estado.projeto,
        &arquivo,
        &mut estado.console,
        &mut estado.versao,
    );

    // Um script recém-criado já abre para escrever.
    if let Some(caminho) = criado.filter(|c| Item::de(c) == Some(Item::Script)) {
        abrir_script(&mut estado, &caminho);
    }
    if erro_ao_criar {
        estado.layout.mostrar(Painel::Console);
    }

    let selecionados = estado.selecionado.todos().to_vec();
    if let Some(pedido) = do_menu {
        use menu::Pedido;
        match pedido {
            Pedido::NovoProjeto => {
                *estado.janela = janelas::Janela::NovoProjeto {
                    nome: String::new(),
                    onde: "~/Jogos".into(),
                    modo_2d: estado.config.modo_2d,
                };
            }
            Pedido::NovaCena if alterada => salve_antes(&mut estado),
            Pedido::NovaCena => *estado.janela = janelas::Janela::NovaCena(String::new()),
            Pedido::AbrirCena => *estado.janela = janelas::Janela::AbrirCena,
            Pedido::Salvar => comando = Some(Comando::Salvar),
            Pedido::SalvarComo => {
                *estado.janela = janelas::Janela::SalvarComo(String::new());
            }
            Pedido::Sair if alterada || estado.codigo.alterado() => {
                *estado.janela = janelas::Janela::ConfirmarSaida
            }
            Pedido::Sair => {
                sair.write(AppExit::Success);
            }
            Pedido::Desfazer => comando = Some(Comando::Desfazer),
            Pedido::Refazer => comando = Some(Comando::Refazer),
            Pedido::Jogar => comando = Some(Comando::Jogar),
            Pedido::Copiar | Pedido::Recortar => {
                *estado.copiados = hierarquia::copiar(&cena.p1(), &selecionados);
                if matches!(pedido, Pedido::Recortar) {
                    acao = Some(hierarquia::Acao::Excluir(selecionados));
                }
            }
            Pedido::Colar => {
                acao = Some(hierarquia::Acao::Colar(estado.copiados.clone()));
            }
            Pedido::Duplicar => acao = Some(hierarquia::Acao::Duplicar(selecionados)),
            Pedido::Excluir => acao = Some(hierarquia::Acao::Excluir(selecionados)),
            Pedido::NovoObjeto(nome, tipo) => {
                acao = Some(hierarquia::Acao::Criar(nome, tipo));
            }
            Pedido::Criar(item) => {
                let estado = &mut estado;
                estado.painel.criar(item, &estado.projeto);
            }
            Pedido::Importar => *estado.janela = janelas::Janela::Importar(String::new()),
            Pedido::Atualizar => {
                estado.versao.0 += 1;
                estado.scripts.limpar();
                estado.console.escrever("Arquivos relidos");
            }
            Pedido::Fisica(fisica) => {
                for &alvo in &selecionados {
                    if fisica.vazia() {
                        commands.entity(alvo).remove::<Fisica>();
                    } else {
                        commands.entity(alvo).insert(fisica.clone());
                    }
                }
            }
            Pedido::Script(arquivo) => {
                for item in cena.p1().iter_many(&selecionados).flatten() {
                    let mut scripts = item.6.map_or_else(Vec::new, |s| s.0.clone());
                    if !scripts.contains(&arquivo) {
                        scripts.push(arquivo.clone());
                        commands.entity(item.0).insert(UsaScripts(scripts));
                    }
                }
            }
            Pedido::MostrarProjeto => {
                estado.layout.mostrar(Painel::Projeto);
            }
            Pedido::MostrarConsole => {
                estado.layout.mostrar(Painel::Console);
            }
            Pedido::RestaurarLayout => estado.layout.restaurar(),
            Pedido::Documentacao => *estado.janela = janelas::Janela::Documentacao,
            Pedido::ApiDosScripts => *estado.janela = janelas::Janela::ApiDosScripts,
            Pedido::Sobre => *estado.janela = janelas::Janela::Sobre,
            Pedido::Mcp => *estado.janela = janelas::Janela::Mcp,
            Pedido::Preferencias => {
                let mut rascunho = estado.preferencias.clone();
                rascunho.tema = tema::atual();
                *estado.janela = janelas::Janela::Preferencias(rascunho);
            }
            Pedido::Tema(novo) => {
                *estado.tema = novo;
                estado.preferencias.tema = novo;
                if let Err(erro) = estado.preferencias.gravar() {
                    estado.console.escrever(format!("Erro: {erro}"));
                }
            }
            Pedido::AreaNavegavel(mostrar) => {
                estado.preferencias.area_navegavel = mostrar;
                if let Err(erro) = estado.preferencias.gravar() {
                    estado.console.escrever(format!("Erro: {erro}"));
                }
            }
            Pedido::ExecutarExtensao(arq, id_acao) => {
                let mut lista = retrato.0.clone();
                let ids: Vec<u32> = {
                    let objs = cena.p1();
                    selecionados
                        .iter()
                        .filter_map(|&e| objs.get(e).ok().map(|o| o.1.0))
                        .collect()
                };
                match extensoes::executar(&estado.projeto.raiz, &arq, &id_acao, &mut lista, &ids) {
                    Ok(res) => {
                        for msg in res.mensagens {
                            estado.console.escrever(msg);
                        }
                        if res.mudou {
                            pedidos.write(PedidoDeCena::Restaurar(Instantaneo(lista)));
                        }
                    }
                    Err(erro) => {
                        estado
                            .console
                            .escrever(format!("Erro na extensão {arq}: {erro}"));
                        estado.layout.mostrar(Painel::Console);
                    }
                }
            }
            Pedido::NovaExtensao => match extensoes::criar_exemplo(&estado.projeto.raiz) {
                Ok(caminho) => {
                    estado.versao.0 += 1;
                    estado.console.escrever(format!(
                        "Extensão criada: {}",
                        estado.projeto.relativo(&caminho)
                    ));
                    abrir_script(&mut estado, &caminho);
                }
                Err(erro) => {
                    estado
                        .console
                        .escrever(format!("Erro ao criar extensão: {erro}"));
                    estado.layout.mostrar(Painel::Console);
                }
            },
            Pedido::RecarregarExtensoes => {
                estado.versao.0 += 1;
                estado
                    .extensoes
                    .recarregar(&estado.projeto.raiz, estado.versao.0);
                estado.console.escrever(format!(
                    "{} extensão(ões) carregada(s)",
                    estado.extensoes.lista.len()
                ));
            }
            Pedido::ColisoresNoPlay(mostrar) => {
                estado.preferencias.colisores_no_play = mostrar;
                if let Err(erro) = estado.preferencias.gravar() {
                    estado.console.escrever(format!("Erro: {erro}"));
                }
            }
            Pedido::Configuracoes => {
                *estado.base_da_config = Some(estado.config.clone());
                let rascunho = estado.config.clone();
                *estado.janela = janelas::Janela::Configuracoes(rascunho);
            }
            Pedido::Build if alterada => {
                estado
                    .console
                    .escrever("Salve a cena antes de fazer o build.");
                estado.layout.mostrar(Painel::Console);
            }
            Pedido::Build => {
                // Ao lado de `assets/`, na pasta do projeto.
                let plataforma = exportar::Plataforma::EsteSistema;
                let pasta =
                    exportar::pasta_sugerida(&estado.projeto.raiz, &estado.config.nome, plataforma);
                *estado.janela = janelas::Janela::Build {
                    pasta: pasta.to_string_lossy().into_owned(),
                    plataforma,
                    nome: estado.config.nome.clone(),
                    modelo: String::new(),
                };
            }
            Pedido::Particulas(particulas) => {
                for item in cena.p1().iter_many(&selecionados).flatten() {
                    if item.13.is_none() {
                        commands.entity(item.0).insert(particulas.clone());
                    }
                }
            }
            Pedido::FonteDeAudio => {
                for item in cena.p1().iter_many(&selecionados).flatten() {
                    if item.9.is_none() {
                        commands.entity(item.0).insert(Audio::default());
                    }
                }
            }
        }
    }

    // O botão "Abrir o Animador" do Inspetor.
    let pediu_animador = egui::Id::new(inspetor_animacao::PEDIU_ANIMADOR);
    if ctx.data_mut(|d| d.remove_temp::<bool>(pediu_animador).is_some()) {
        estado.layout.mostrar(Painel::Animador);
    }

    let resposta = {
        let estado = &mut estado;
        janelas::desenhar(
            ctx,
            &mut estado.janela,
            &estado.projeto,
            &mut estado.console,
            &mut estado.mcp,
            &estado.controles.entradas,
        )
    };
    match resposta {
        Some(janelas::Resposta::Abrir(caminho)) => abrir = Some(caminho),
        Some(janelas::Resposta::SalvarComo(caminho)) => {
            perguntar(&mut estado, &retrato, arquivo.salvo.as_ref());
            pedidos.write(PedidoDeCena::SalvarComo(caminho));
        }
        Some(janelas::Resposta::SalvarESair) => {
            *estado.sair_depois = true;
            comando = Some(Comando::Salvar);
        }
        Some(janelas::Resposta::ImportouModelo(modelo, colisor)) => {
            let antes = estado.config.colisores_de_modelos.clone();
            match colisor {
                Some(c) => estado.config.colisores_de_modelos.insert(modelo, c),
                None => estado.config.colisores_de_modelos.remove(&modelo),
            };
            if antes != estado.config.colisores_de_modelos
                && let Err(erro) = estado.config.gravar(&estado.projeto)
            {
                estado.console.escrever(format!("Erro: {erro}"));
            }
        }
        Some(janelas::Resposta::Sair) => {
            sair.write(AppExit::Success);
        }
        Some(janelas::Resposta::Preferencias(novas)) => {
            if let Err(erro) = novas.gravar() {
                estado.console.escrever(format!("Erro: {erro}"));
            }
            *estado.tema = novas.tema;
            *estado.preferencias = novas;
        }
        // Outro programa mexeu enquanto a janela estava aberta: a pessoa decide.
        Some(janelas::Resposta::Configuracoes(nova))
            if ConfigDoProjeto::tentar_ler(&estado.projeto)
                .ok()
                .is_some_and(|no_disco| Some(&no_disco) != estado.base_da_config.as_ref()) =>
        {
            estado.console.escrever(
                "O projeto.ron mudou no disco: Salvar de novo grava o seu; Cancelar fica com o de fora.",
            );
            estado.layout.mostrar(Painel::Console);
            *estado.base_da_config = ConfigDoProjeto::tentar_ler(&estado.projeto).ok();
            *estado.janela = janelas::Janela::Configuracoes(nova);
        }
        Some(janelas::Resposta::Configuracoes(nova)) => {
            match nova.gravar(&estado.projeto) {
                Ok(()) => estado.console.escrever("Configurações do projeto salvas"),
                Err(erro) => estado.console.escrever(format!("Erro: {erro}")),
            }
            *estado.config = nova;
        }
        Some(janelas::Resposta::Build {
            destino,
            plataforma,
            modelo,
        }) => {
            let inicial = estado.projeto.raiz.join(&estado.config.cena_inicial);
            if inicial.is_file() {
                let exibicao = destino.display().to_string();
                match estado.build.iniciar(
                    estado.projeto.raiz.clone(),
                    destino,
                    exibicao,
                    estado.config.nome.clone(),
                    estado.config.icone.clone(),
                    estado.config.orientacao_android,
                    plataforma,
                    modelo,
                ) {
                    Ok(()) => {
                        estado.console.escrever(format!(
                            "Build ({}) iniciado. A primeira vez pode demorar alguns minutos.",
                            plataforma.rotulo()
                        ));
                    }
                    Err(erro) => estado.console.escrever(format!("Erro: {erro}")),
                }
            } else {
                estado
                    .console
                    .escrever("Erro: a cena inicial não existe. Veja as configurações do projeto.");
            }
            estado.layout.mostrar(Painel::Console);
        }
        None => {}
    }
    if let Some(caminho) = abrir.filter(|_| editando) {
        if alterada {
            salve_antes(&mut estado);
        } else {
            estado.selecionado.limpar();
            // O desfazer da cena anterior não vale na nova.
            estado.historico.trocar_de_cena();
            hierarquia::soltar_da_cena(&mut estado.copiados);
            pedidos.write(PedidoDeCena::Abrir(caminho));
        }
    }

    if let Some(acao) = acao {
        hierarquia::executar(acao, &mut commands, &cena.p1(), &mut estado.selecionado);
    } else if let Some(novo) = estado.pintura.pincel.colocar.pop() {
        match hierarquia::do_prefab(&estado.projeto.raiz.join(&novo.prefab)) {
            Ok(mut copiados) => {
                hierarquia::girar(&mut copiados, novo.giro);
                // No ponto, mantendo a altura gravada no prefab.
                let gravado = copiados.first().map_or(Vec3::ZERO, |c| c.posicao());
                let deslocamento = novo.onde - Vec3::new(gravado.x, 0.0, gravado.z);
                // A seleção continua no objeto que está sendo pintado.
                let mut outra = Selecionado::default();
                hierarquia::executar(
                    hierarquia::Acao::Instanciar(copiados, deslocamento),
                    &mut commands,
                    &cena.p1(),
                    &mut outra,
                );
            }
            Err(erro) => estado.console.escrever(format!("Erro: {erro}")),
        }
    }
    if matches!(comando, Some(Comando::Salvar)) {
        salvar_scripts(&mut estado);
    }
    match comando {
        Some(Comando::Salvar) if editando && estado.perguntas.is_empty() => {
            if arquivo.pode_salvar && !arquivo.mudou_no_disco() {
                perguntar(&mut estado, &retrato, arquivo.salvo.as_ref());
            }
            pedidos.write(PedidoDeCena::Salvar);
        }
        Some(Comando::Recarregar) if editando => {
            pedidos.write(PedidoDeCena::Carregar);
        }
        Some(Comando::Desfazer) if editando => {
            if let Some(volta) = estado.historico.desfazer() {
                voltar(&mut estado, volta, true, &arquivo, alterada, &mut pedidos);
            }
        }
        Some(Comando::Refazer) if editando => {
            if let Some(volta) = estado.historico.refazer() {
                voltar(&mut estado, volta, false, &arquivo, alterada, &mut pedidos);
            }
        }
        Some(Comando::Jogar) => {
            if editando {
                salvar_scripts(&mut estado);
                estado.layout.mostrar(Painel::Vista);
                estado.scripts.limpar();
                estado.jogo.iniciar(retrato.clone());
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
    if editando && let Some((raiz, arquivo_do_prefab)) = estado.perguntas.first().cloned() {
        let mut lista = retrato.0.clone();
        let outras = prefab::contar(&lista, &arquivo_do_prefab).saturating_sub(1);
        let nome = lista
            .iter()
            .find(|i| i.0 == raiz)
            .filter(|_| prefab::difere(&estado.projeto, &lista, raiz, &arquivo_do_prefab))
            .map(|i| i.1.nome.clone());
        match nome {
            // A cópia sumiu ou já está igual: não há o que perguntar.
            None => {
                estado.perguntas.remove(0);
            }
            Some(nome) => {
                match janelas::alterar_as_outras(ctx, &nome, &arquivo_do_prefab, outras) {
                    Some(true) => {
                        estado.perguntas.remove(0);
                        match prefab::propagar(
                            &estado.projeto,
                            &arquivo.caminho,
                            &mut lista,
                            raiz,
                            &arquivo_do_prefab,
                        ) {
                            Ok(()) => {
                                pedidos.write(PedidoDeCena::Restaurar(Instantaneo(lista)));
                                // No quadro seguinte, com os objetos já atualizados.
                                *estado.salvar_de_novo = true;
                                estado
                                    .console
                                    .escrever(format!("Prefab atualizado: {arquivo_do_prefab}"));
                            }
                            Err(erro) => {
                                estado.console.escrever(format!("Erro: {erro}"));
                                estado.layout.mostrar(Painel::Console);
                            }
                        }
                    }
                    Some(false) => {
                        estado.perguntas.remove(0);
                    }
                    None => {}
                }
            }
        }
    }
    // A cena mudada por fora espera o mouse solto e nenhuma outra janela. Já
    // aberta, a pergunta fica durante o clique, ou o botão nunca seria acionado.
    let ocupado = (!mouse_solto && !*estado.conflito_aberto)
        || estado.arrasto.ativo()
        || estado.janela.aberta()
        || estado.painel.com_janela()
        || !estado.perguntas.is_empty()
        || *estado.salvar_de_novo;
    let mut perguntando = false;
    if arquivo.mudou_fora && !ocupado {
        let jogando = estado.jogo.rodando() || matches!(comando, Some(Comando::Jogar));
        let de_fora = recarregar::cena(
            |nome, valida| janelas::cena_mudou_fora(ctx, nome, valida),
            &mut arquivo,
            &retrato,
            jogando,
            &mut estado.console,
        );
        perguntando = de_fora.perguntando;
        if let Some((nova, texto)) = de_fora.recarregar {
            estado.historico.observar(retrato.clone());
            estado
                .historico
                .registrar(recarregar::retrato(&nova), Vec::new());
            estado.historico.reler();
            let objetos = cena.p1();
            *estado.reselecionar = objetos
                .iter_many(estado.selecionado.todos())
                .flatten()
                .map(|o| o.2.to_string())
                .collect();
            estado.selecionado.limpar();
            hierarquia::soltar_da_cena(&mut estado.copiados);
            pedidos.write(PedidoDeCena::Substituir(nova, texto));
        }
    }
    let pontos = estado.codigo.pontos(&estado.projeto);
    estado.scripts.definir_pontos(pontos);
    // Clique fora da vista do jogo não chega aos scripts.
    estado.jogo.mouse_livre = na_vista && *estado.aba == Aba::Jogo;
    // Com uma janela ou um menu abertos, o cursor não fica preso.
    let sem_nada_por_cima = !estado.janela.aberta()
        && !estado.painel.com_janela()
        && estado.perguntas.is_empty()
        && !egui::Popup::is_any_open(ctx);
    estado.jogo.area_do_jogo = estado
        .area
        .0
        .filter(|_| *estado.aba == Aba::Jogo && sem_nada_por_cima)
        .map(|a| Rect::new(a.min.x, a.min.y, a.max.x, a.max.y));
    // Grava só com o mouse solto, para não escrever durante um arrasto.
    if mouse_solto {
        if let Err(erro) = estado.layout.gravar_se_mudou() {
            estado.console.escrever(format!("Erro no layout: {erro}"));
        }
    }
    let projeto = &estado.projeto;
    let textos = estado
        .codigo
        .nao_salvos()
        .filter(|(caminho, _)| caminho.starts_with(&projeto.raiz))
        .map(|(caminho, texto)| (projeto.relativo(caminho), texto.to_string()))
        .collect();
    *estado.conflito_aberto = perguntando;
    estado.mcp.publicar_nao_salvos(textos);
    // Uma janela ou um arrasto em andamento: as ferramentas esperam.
    let janela_aberta = perguntando
        || estado.janela.aberta()
        || estado.painel.com_janela()
        || !estado.perguntas.is_empty();
    let arrastando = !mouse_solto || estado.arrasto.ativo() || *estado.salvar_de_novo;
    estado.mcp.ocupado = if janela_aberta {
        Some("há uma janela aberta no editor")
    } else if arrastando {
        Some("há uma edição em andamento no editor (clique ou arrasto)")
    } else {
        None
    };
    Ok(())
}

/// O que uma ferramenta do MCP deixou para o editor terminar.
fn atender_o_mcp(estado: &mut Estado) {
    let pedido = std::mem::take(&mut estado.mcp.para_o_editor);
    if pedido.cena_trocada {
        estado.selecionado.limpar();
        hierarquia::soltar_da_cena(&mut estado.copiados);
    }
    if pedido.salvar_scripts {
        salvar_scripts(estado);
    }
    // Como o botão de Play, menos salvar os scripts.
    match pedido.play {
        Some(true) => {
            estado.layout.mostrar(Painel::Vista);
            *estado.aba = Aba::Jogo;
        }
        Some(false) => *estado.aba = Aba::Cena,
        None => {}
    }
    if let Some(perguntas) = pedido.perguntas {
        *estado.perguntas = perguntas;
    }
}

/// Aplica um Ctrl+Z ou Ctrl+Y: a cena e os arquivos que a IA mudou.
fn voltar(
    estado: &mut Estado,
    volta: historico::Volta,
    desfazendo: bool,
    arquivo: &ArquivoDaCena,
    alterada: bool,
    pedidos: &mut MessageWriter<PedidoDeCena>,
) {
    if let Some(cena) = volta.cena {
        pedidos.write(PedidoDeCena::Restaurar(cena));
    }
    if volta.arquivos.is_empty() {
        return;
    }
    let aberta = estado.projeto.relativo(&arquivo.caminho);
    let (mudados, avisos) =
        historico::trocar_arquivos(&estado.projeto, &volta.arquivos, desfazendo, |nome| {
            (alterada && nome == aberta)
                .then(|| "é a cena aberta, com mudanças não salvas".to_string())
        });
    for aviso in avisos {
        estado.console.escrever(format!("Aviso: {aviso}"));
        estado.layout.mostrar(Painel::Console);
    }
    if mudados.is_empty() {
        return;
    }
    estado.scripts.limpar();
    estado.versao.0 += 1;
    if mudados
        .iter()
        .any(|c| c == crate::config::ARQUIVO_DO_PROJETO)
    {
        *estado.config = ConfigDoProjeto::carregar(&estado.projeto);
    }
    if mudados.contains(&aberta) {
        pedidos.write(PedidoDeCena::Carregar);
        estado.historico.reler();
    }
}

/// (script, função) que recebem algum evento da cena.
fn funcoes_ligadas(
    objetos: &Objetos,
    projeto: &Projeto,
) -> std::collections::HashSet<(std::path::PathBuf, String)> {
    let mut ligadas = std::collections::HashSet::new();
    for origem in objetos.iter() {
        for ligacao in origem.11.iter().flat_map(|l| &l.eventos) {
            let alvo = if ligacao.alvo.is_empty() {
                Some(origem)
            } else {
                objetos.iter().find(|o| o.2.as_str() == ligacao.alvo)
            };
            for script in alvo.iter().filter_map(|a| a.6).flat_map(|s| &s.0) {
                ligadas.insert((projeto.raiz.join(script), ligacao.funcao.clone()));
            }
        }
    }
    ligadas
}

/// Abre a função no script do alvo. Ligando um evento, cria o que faltar:
/// a função e, se o objeto não tem script, o arquivo.
fn abrir_funcao(
    estado: &mut Estado,
    commands: &mut Commands,
    objetos: &Objetos,
    alvo: &str,
    funcao: &str,
    parametros: Option<&[String]>,
) {
    let Some(objeto) = objetos.iter().find(|o| o.2.as_str() == alvo) else {
        estado.console.escrever(format!("Não há objeto \"{alvo}\""));
        return;
    };
    let scripts = objeto.6.map_or_else(Vec::new, |s| s.0.clone());
    let tem = |arquivo: &&String| {
        std::fs::read_to_string(estado.projeto.raiz.join(arquivo))
            .is_ok_and(|t| t.contains(&format!("fn {funcao}(")))
    };
    let arquivo = match scripts.iter().find(tem).or(scripts.first()) {
        Some(arquivo) => arquivo.clone(),
        None if parametros.is_none() => return,
        None => {
            let nome = format!(
                "scripts/{}.rhai",
                alvo.to_lowercase().replace(['/', '\\', ' '], "_")
            );
            let caminho = estado.projeto.raiz.join(&nome);
            // Um arquivo que já existe é aproveitado, nunca apagado.
            if !caminho.exists() {
                let pasta = estado.projeto.raiz.join("scripts");
                if let Err(erro) = std::fs::create_dir_all(pasta)
                    .and_then(|()| std::fs::write(&caminho, ""))
                    .inspect(|()| crate::vigia::anotar(&caminho))
                {
                    estado.console.escrever(format!("Erro: {erro}"));
                    return;
                }
            }
            commands
                .entity(objeto.0)
                .insert(UsaScripts(vec![nome.clone()]));
            nome
        }
    };
    let caminho = estado.projeto.raiz.join(arquivo);
    match estado.codigo.ir_para_funcao(&caminho, funcao, parametros) {
        Ok(()) => estado.layout.mostrar(Painel::Script),
        Err(erro) => estado.console.escrever(format!("Erro: {erro}")),
    }
}

fn abrir_script(estado: &mut Estado, caminho: &std::path::Path) {
    match estado.codigo.abrir(caminho) {
        Ok(()) => estado.layout.mostrar(Painel::Script),
        Err(erro) => estado.console.escrever(format!("Erro: {erro}")),
    }
}

fn salvar_scripts(estado: &mut Estado) {
    if estado.codigo.salvar_tudo(&mut estado.console) {
        estado.scripts.limpar();
    }
}

/// Guarda as cópias de prefab que este salvamento alterou.
fn perguntar(estado: &mut Estado, retrato: &Instantaneo, salvo: Option<&Cena>) {
    let propagadas = &estado.mcp.propagadas;
    *estado.perguntas = prefab::alteradas(&estado.projeto, &retrato.0, salvo, propagadas);
}

fn salve_antes(estado: &mut Estado) {
    estado
        .console
        .escrever("Salve a cena atual antes de abrir outra.");
    estado.layout.mostrar(Painel::Console);
}
