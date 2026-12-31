//! Editor: menus e barra no topo; o resto são painéis encaixáveis (`paineis.rs`).

mod ajuda;
mod alcas;
mod animador;
mod arquivos;
mod arrastar;
mod barra;
mod comandos;
mod completar;
mod controle;
mod desempenho;
pub(crate) mod diagnostico;
mod dobras;
pub mod eventos;
pub(crate) mod extensoes;
mod externo;
mod grafo_shader;
pub(crate) mod hierarquia;
pub(crate) mod historico;
mod icones;
mod inspetor;
mod inspetor_animacao;
mod inspetor_fisica;
mod inspetor_logica;
mod inspetor_navegacao;
mod inspetor_particulas;
mod inspetor_rede;
mod inspetor_varios;
mod inspetor_visual;
mod interface;
pub(crate) mod janelas;
mod menu;
mod orientacao;
mod paineis;
mod pincel;
pub(crate) mod prefab;
mod previa_material;
mod realce;
mod realce_wgsl;
mod recarregar;
mod rede;
mod script;
pub(crate) mod selecao;
pub(crate) use chronos_ui::seletor;
pub use chronos_ui::tema;
mod traducoes;
mod tutorial;
mod versionamento;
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
        ArquivoDaCena, DadosDaCena, DoPrefab, Instantaneo, Limites, NaCena, PedidoDeCena, Tipo,
        UsaMaterial, UsaScripts, VersaoDosMateriais, capturar,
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
    rede::comp::NaRede,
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
        app.add_plugins((EguiPlugin::default(), diagnostico::DiagnosticoVisualPlugin))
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
            .init_resource::<previa_material::PreviaDeMaterial>()
            .add_systems(
                Update,
                (
                    pincel::criar_arquivos,
                    pincel::desenhar,
                    previa_material::atualizar,
                ),
            )
            .add_systems(
                Startup,
                (
                    criar_camera_da_interface,
                    vista::criar_camera,
                    previa_material::iniciar,
                ),
            )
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
            .init_resource::<rede::Janelas>()
            .add_systems(Update, rede::acompanhar_play)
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

/// Com o cursor preso no jogo, mouse e teclado não chegam aos painéis. Com o
/// jogo rodando na aba Jogo e nenhum campo de texto do editor focado, só o
/// teclado é retido do egui (impedindo que Tab e setas naveguem pelos menus do
/// editor), mantendo o mouse livre para clicar nos painéis. Os atalhos do
/// editor (Ctrl+P, Ctrl+S) vêm do Bevy e continuam valendo.
fn calar_os_paineis(jogo: Res<Jogo>, mut entradas: Query<&mut EguiInput>) {
    if jogo.trava.travada() {
        for mut entrada in &mut entradas {
            entrada.events.clear();
            entrada.events.push(egui::Event::PointerGone);
        }
        return;
    }
    if deve_reter_teclado_no_jogo(&jogo) {
        for mut entrada in &mut entradas {
            reter_teclado(&mut entrada.events);
        }
    }
}

fn deve_reter_teclado_no_jogo(jogo: &Jogo) -> bool {
    jogo.modo == Modo::Jogando && jogo.teclado_livre && jogo.area_do_jogo.is_some()
}

fn reter_teclado(eventos: &mut Vec<egui::Event>) {
    eventos.retain(|e| {
        !matches!(
            e,
            egui::Event::Key { .. }
                | egui::Event::Text(_)
                | egui::Event::Ime(_)
                | egui::Event::Copy
                | egui::Event::Cut
                | egui::Event::Paste(_)
        )
    });
}

/// Tira o foco de teclado do widget atual do egui, devolvendo as teclas ao jogo.
fn soltar_foco(ctx: &egui::Context) {
    ctx.memory_mut(|m| {
        if let Some(foco) = m.focused() {
            m.surrender_focus(foco);
        }
    });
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
            Option<&'static NaRede>,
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
    previa_de_material: ResMut<'w, previa_material::PreviaDeMaterial>,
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
    /// O modo do Play no quadro anterior, para soltar o foco ao entrar em jogo.
    modo_anterior: Local<'s, Modo>,
    /// A pergunta sobre a cena mudada por fora está na tela.
    conflito_aberto: Local<'s, bool>,
    preferencias: ResMut<'w, Preferencias>,
    config: ResMut<'w, ConfigDoProjeto>,
    rede: Res<'w, crate::rede::Rede>,
    fila_da_rede: ResMut<'w, crate::rede::FilaDaRede>,
    escala: Local<'s, f32>,
    build: ResMut<'w, exportar::EstadoDoBuild>,
    /// O `projeto.ron` de quando as configurações foram abertas.
    base_da_config: Local<'s, Option<ConfigDoProjeto>>,
    /// Os selecionados antes de recarregar a cena, para achá-los pelo nome.
    reselecionar: Local<'s, Vec<String>>,
    controles: controle::Controles<'w, 's>,
    animador: Local<'s, animador::Animador>,
    grafo: Local<'s, grafo_shader::Editor>,
    traducoes_painel: Local<'s, traducoes::Painel>,
    traducoes: ResMut<'w, crate::idioma::Traducoes>,
    desempenho: ResMut<'w, crate::registro::Desempenho>,
    diagnostico: ResMut<'w, diagnostico::DiagnosticoVisual>,
    extensoes: Local<'s, extensoes::Gerenciador>,
    versionamento: Local<'s, versionamento::Painel>,
    mudancas_de_fora: MessageReader<'w, 's, MudouFora>,
    arquivo: ResMut<'w, ArquivoDaCena>,
    teclado: Res<'w, ButtonInput<KeyCode>>,
    pedidos: MessageWriter<'w, PedidoDeCena>,
    sair: MessageWriter<'w, AppExit>,
    fechamentos: MessageReader<'w, 's, bevy::window::WindowCloseRequested>,
    filhos: Query<'w, 's, &'static Children>,
    nomes_de_ossos:
        Query<'w, 's, &'static Name, (With<AnimationTargetId>, Without<crate::cena::NaCena>)>,
}

use comandos::{
    Comando, abrir_funcao, abrir_script, atender_o_mcp, executar_comando, executar_pedido_do_menu,
    executar_resposta_da_janela, funcoes_ligadas, salvar_scripts, salve_antes,
};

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
    mut janela_app: Single<&mut Window>,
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
        if let Ok(nome) = std::env::var("CHRONOS_JANELA") {
            match nome.as_str() {
                "configuracoes" => {
                    *estado.janela =
                        janelas::Janela::Configuracoes(Box::new(estado.config.clone()));
                }
                "mcp" => *estado.janela = janelas::Janela::Mcp,
                "documentacao" => *estado.janela = janelas::Janela::Documentacao,
                "api" => *estado.janela = janelas::Janela::ApiDosScripts,
                "preferencias" => {
                    *estado.janela = janelas::Janela::Preferencias(estado.preferencias.clone());
                }
                "build" => {
                    let nome_projeto = estado.config.nome.clone();
                    let plataforma = exportar::Plataforma::EsteSistema;
                    let pasta =
                        exportar::pasta_sugerida(&estado.projeto.raiz, &nome_projeto, plataforma)
                            .to_string_lossy()
                            .into_owned();
                    *estado.janela = janelas::Janela::Build {
                        pasta,
                        plataforma,
                        nome: nome_projeto,
                        modelo: String::new(),
                        servidor: false,
                    };
                }
                "sobre" => *estado.janela = janelas::Janela::Sobre,
                _ => {}
            }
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

    if !estado.arquivo.aviso.is_empty() {
        let aviso = std::mem::take(&mut estado.arquivo.aviso);
        estado.console.escrever(aviso);
    }

    // Uma cena lida há pouco: o salvo é como ela ficou na tela, para um número
    // escrito de outro jeito por fora não contar como mudança da pessoa.
    if estado.arquivo.assentar && !retrato.0.is_empty() && !estado.jogo.rodando() {
        estado.arquivo.assentar = false;
        estado.arquivo.salvo = Some(retrato.cena());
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
        soltar_foco(ctx);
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
    let alterada = editando && estado.arquivo.salvo.as_ref() != Some(&retrato.cena());
    let pendencias = hierarquia::Pendencias {
        cena: alterada,
        objetos: if alterada {
            hierarquia::alterados(&retrato, estado.arquivo.salvo.as_ref())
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
        estado.sair.write(AppExit::Success);
    }
    // As outras cópias já mudaram na cena: grava o resultado.
    if std::mem::take(&mut *estado.salvar_de_novo) {
        estado.pedidos.write(PedidoDeCena::Salvar);
    }
    let mut abrir = None;
    let mut editar = None;
    let mut pedido_do_codigo = None;
    let mut pedido_de_evento = None;
    let contexto_de_versao = acompanhar_versionamento(&mut estado, alterada, janela_app.focused);
    // Enquanto os arquivos do projeto são trocados, nada de salvar nem jogar.
    let trocando_arquivos = estado.versionamento.gerente.mexendo_no_disco();
    // O ponto de parada só vale durante o Play.
    let parada = estado.scripts.parada().filter(|_| estado.jogo.rodando());
    if estado.codigo.parar(parada, &estado.projeto) {
        estado.layout.mostrar(Painel::Script);
    }
    let acoes: Vec<String> = estado.config.acoes.iter().map(|a| a.nome.clone()).collect();
    let mut solto = None;
    let mut salvar_para_versionar = false;
    let mut virar_prefab = Vec::new();
    let ctrl = estado
        .teclado
        .any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let shift = estado
        .teclado
        .any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let mut acao = None;
    let apertou_p = estado.teclado.just_pressed(KeyCode::KeyP);
    let apertou_s = estado.teclado.just_pressed(KeyCode::KeyS);
    if ctrl && apertou_p {
        comando = Some(Comando::Jogar);
    }
    // Salvar vale mesmo com o cursor em um campo do inspetor.
    if editando && ctrl && apertou_s && estado.perguntas.is_empty() {
        comando = Some(Comando::Salvar);
    }
    // Os scripts salvam também durante o Play, e valem na hora.
    if ctrl && apertou_s && !trocando_arquivos {
        salvar_scripts(&mut estado);
    }
    let apertou = |tecla| estado.teclado.just_pressed(tecla);
    let livre = !estado.janela.aberta()
        && !estado.versionamento.com_janela()
        && estado.perguntas.is_empty()
        && !estado.arquivo.recusou;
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
    let nome_da_cena = estado
        .arquivo
        .caminho
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        + if alterada { " *" } else { "" };
    let arquivo_na_barra = estado
        .arquivo
        .caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    // Os selecionados e contagem total, para o menu e a barra de status.
    let (objeto, tem_audio, tem_particulas, fisica, total_objetos) = {
        let objetos = cena.p1();
        let total = objetos.iter().count();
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
            total,
        )
    };
    estado
        .extensoes
        .atualizar_se_preciso(&estado.projeto.raiz, estado.versao.0);
    let contexto = menu::Contexto {
        editando,
        pode_salvar: estado.arquivo.pode_salvar,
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
        tela_cheia: !matches!(janela_app.mode, bevy::window::WindowMode::Windowed),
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
                salvar: editando && estado.arquivo.pode_salvar,
                desfazer: editando && estado.historico.pode_desfazer(),
                refazer: editando && estado.historico.pode_refazer(),
            };
            comando = comando.or(barra::desenhar(
                ui,
                modo,
                ligados,
                &estado.config.nome,
                &arquivo_na_barra,
                alterada,
            ));
        });

    desenhar_barra_de_status(&mut tela, &mut estado, total_objetos, alterada);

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
                estado.config.modo_2d,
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
        Painel::Rede => rede::desenhar(
            ui,
            &mut estado.preferencias,
            &estado.rede,
            &mut estado.fila_da_rede,
            &estado.scripts,
            estado.jogo.rodando(),
            &mut estado.console,
        ),
        Painel::Versionamento => {
            salvar_para_versionar |= estado.versionamento.desenhar(ui, contexto_de_versao);
        }
        Painel::Projeto => {
            estado.painel.travas = estado.versionamento.plastic();
            let mut grade = estado.preferencias.projeto_em_grade;
            let pedido = arquivos::desenhar(
                ui,
                &mut estado.painel,
                &estado.projeto,
                &estado.arquivo,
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
                Some(arquivos::Pedido::Travar(caminho, travar)) => {
                    estado
                        .versionamento
                        .travar(&caminho, travar, &mut estado.console);
                }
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
                Some(&mut estado.diagnostico),
                &estado.projeto,
                &mut estado.console,
            );
        }
        Painel::Tutorial => tutorial::desenhar(ui),
        Painel::Grafo => {
            let saida = estado.grafo.desenhar(
                ui,
                &estado.projeto,
                &mut estado.previa_de_material,
                &mut estado.console,
                editando,
            );
            if saida.mudou {
                estado.versao.0 += 1;
            }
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
                        &mut estado.previa_de_material,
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
                        let aba_antes = *estado.aba;
                        let abas = [(Aba::Cena, "Cena"), (Aba::Jogo, "Jogo")];
                        tema::segmentos(ui, &mut *estado.aba, &abas, tema::paleta().destaque);
                        if !editando && aba_antes != Aba::Jogo && *estado.aba == Aba::Jogo {
                            soltar_foco(ui.ctx());
                        }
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
            } else if resposta.hovered()
                && ui.input(|i| i.pointer.any_pressed())
                && !egui::Popup::is_any_open(ui.ctx())
            {
                soltar_foco(ui.ctx());
            }
            // Uma cena se solta em qualquer ponto da vista.
            if let Some((Item::Cena, caminho)) = arrastar::arrastado(ui.ctx())
                && editando
                && caminho != estado.arquivo.caminho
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
        Some(eventos::Pedido::Declarar(evento)) if !estado.config.eventos.contains(&evento) => {
            estado.config.eventos.push(evento);
            if let Err(erro) = estado.config.gravar(&estado.projeto) {
                estado.console.escrever(format!("Erro: {erro}"));
            }
        }
        Some(eventos::Pedido::Declarar(_)) | None => {}
    }
    // O nome de um script no Inspetor também abre o editor.
    if let Some(arquivo) = inspetor::script_pedido(ctx) {
        editar = Some(estado.projeto.raiz.join(arquivo));
    }
    if abrir
        .as_ref()
        .is_some_and(|c| Item::de(c) == Some(Item::Grafo))
        && let Some(caminho) = abrir.take()
    {
        match estado.grafo.abrir(&caminho) {
            Ok(()) => estado.layout.mostrar(Painel::Grafo),
            Err(erro) => estado.console.escrever(format!("Erro: {erro}")),
        }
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
        &estado.arquivo,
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
    if estado.fechamentos.read().count() > 0 {
        do_menu = Some(menu::Pedido::Sair);
    }
    if let Some(pedido) = do_menu {
        let res = executar_pedido_do_menu(
            pedido,
            &mut estado,
            &mut commands,
            &mut cena,
            &mut janela_app,
            comandos::ContextoMenu {
                retrato: &retrato,
                alterada,
                selecionados,
            },
        );
        if res.comando.is_some() {
            comando = res.comando;
        }
        if res.acao.is_some() {
            acao = res.acao;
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
            janelas::Contexto {
                projeto: &estado.projeto,
                console: &mut estado.console,
                mcp: &mut estado.mcp,
                entradas: &estado.controles.entradas,
                build: &mut estado.build,
            },
        )
    };
    if let Some(resposta) = resposta {
        executar_resposta_da_janela(resposta, &mut estado, &retrato, &mut abrir, &mut comando);
    }
    estado.versionamento.janelas(ctx, contexto_de_versao);
    if salvar_para_versionar && editando {
        comando = Some(Comando::Salvar);
    }
    if trocando_arquivos {
        comando = None;
        abrir = None;
    }
    if let Some(caminho) = abrir.filter(|_| editando) {
        if alterada {
            salve_antes(&mut estado);
        } else {
            estado.selecionado.limpar();
            // O desfazer da cena anterior não vale na nova.
            estado.historico.trocar_de_cena();
            hierarquia::soltar_da_cena(&mut estado.copiados);
            estado.pedidos.write(PedidoDeCena::Abrir(caminho));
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
    executar_comando(comando, &mut estado, &retrato, editando, alterada);
    // Ao iniciar ou retomar o Play, devolve o foco do teclado para o jogo.
    if *estado.modo_anterior != Modo::Jogando && estado.jogo.modo == Modo::Jogando {
        soltar_foco(ctx);
    }
    *estado.modo_anterior = estado.jogo.modo;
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
                            &estado.arquivo.caminho,
                            &mut lista,
                            raiz,
                            &arquivo_do_prefab,
                        ) {
                            Ok(()) => {
                                estado
                                    .pedidos
                                    .write(PedidoDeCena::Restaurar(Instantaneo(lista)));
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
        || estado.versionamento.com_janela()
        || !estado.perguntas.is_empty()
        || *estado.salvar_de_novo;
    let mut perguntando = false;
    if estado.arquivo.mudou_fora && !ocupado {
        let jogando = estado.jogo.rodando() || matches!(comando, Some(Comando::Jogar));
        let de_fora = recarregar::cena(
            |nome, valida| janelas::cena_mudou_fora(ctx, nome, valida),
            &mut estado.arquivo,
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
            estado.pedidos.write(PedidoDeCena::Substituir(nova, texto));
        }
    }
    let pontos = estado.codigo.pontos(&estado.projeto);
    estado.scripts.definir_pontos(pontos);
    // Clique fora da vista do jogo não chega aos scripts.
    estado.jogo.mouse_livre = na_vista && *estado.aba == Aba::Jogo;
    // Atualiza depois dos painéis e do Play, para o próximo PreUpdate já saber se o teclado é do jogo.
    estado.jogo.teclado_livre = !ctx.egui_wants_keyboard_input();
    // Com uma janela ou um menu abertos, o cursor não fica preso.
    let sem_nada_por_cima = !estado.janela.aberta()
        && !estado.painel.com_janela()
        && !estado.versionamento.com_janela()
        && estado.perguntas.is_empty()
        && !egui::Popup::is_any_open(ctx);
    estado.jogo.area_do_jogo = estado
        .area
        .0
        .filter(|_| *estado.aba == Aba::Jogo && sem_nada_por_cima)
        .map(|a| Rect::new(a.min.x, a.min.y, a.max.x, a.max.y));
    // Grava só com o mouse solto, para não escrever durante um arrasto.
    if mouse_solto && let Err(erro) = estado.layout.gravar_se_mudou() {
        estado.console.escrever(format!("Erro no layout: {erro}"));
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
        || estado.versionamento.com_janela()
        || !estado.perguntas.is_empty();
    let arrastando = !mouse_solto || estado.arrasto.ativo() || *estado.salvar_de_novo;
    estado.mcp.ocupado = if janela_aberta {
        Some("há uma janela aberta no editor")
    } else if arrastando {
        Some("há uma edição em andamento no editor (clique ou arrasto)")
    } else {
        None
    };
    if let Some(borda) = tema::bordas_de_redimensionamento(
        ctx,
        matches!(janela_app.mode, bevy::window::WindowMode::Windowed) && !estado.jogo.rodando(),
    ) {
        janela_app.start_drag_resize(borda.octante());
    }
    tema::contorno_da_janela(
        ctx,
        !matches!(janela_app.mode, bevy::window::WindowMode::Windowed),
    );
    Ok(())
}

/// Mantém o versionamento em dia e, quando ele troca arquivos, relê o projeto.
fn acompanhar_versionamento(
    estado: &mut Estado,
    alterada: bool,
    com_foco: bool,
) -> versionamento::Contexto {
    let scripts_alterados = estado.codigo.alterado();
    let sinais = versionamento::Sinais {
        nao_salvo: alterada || scripts_alterados,
        versao: estado.versao.0,
        com_foco,
        mudou_fora: estado.mudancas_de_fora.read().count() > 0,
    };
    let pasta = estado.projeto.raiz.parent().unwrap_or(&estado.projeto.raiz);
    let concluida = estado
        .versionamento
        .atualizar(pasta, sinais, &mut estado.console);
    if let Some(concluida) = concluida {
        // Um `pull` com conflito falha, mas já mexeu nos arquivos. A cena quem
        // relê é o vigia, que recusa um arquivo inválido.
        if concluida.resultado.mudou_o_disco {
            estado.versao.0 += 1;
            estado.scripts.limpar();
        }
        if !concluida.resultado.sucesso {
            estado.layout.mostrar(Painel::Console);
        }
    }
    versionamento::Contexto {
        bloqueio: crate::versionamento::bloqueio(
            estado.jogo.rodando(),
            alterada,
            scripts_alterados,
        ),
        cena_alterada: alterada,
        scripts_alterados,
    }
}

/// Barra inferior de status com a última mensagem do Console e indicadores técnicos.
fn desenhar_barra_de_status(
    tela: &mut egui::Ui,
    estado: &mut Estado,
    total_objetos: usize,
    alterada: bool,
) {
    egui::Panel::bottom("status")
        .frame(
            egui::Frame::new()
                .fill(tema::paleta().janela)
                .inner_margin(egui::Margin::symmetric(10, 3)),
        )
        .show_separator_line(true)
        .show(tela, |ui| {
            let cores = tema::paleta();
            let qtd_sel = estado.selecionado.todos().len();
            let ultima = estado.console.0.last().map(String::as_str);
            ui.horizontal(|ui| {
                ui.set_min_height(18.0);
                // Última mensagem do Console à esquerda (clique abre o Console).
                let (cor_ponto, texto_msg) = match ultima {
                    Some(msg) if msg.starts_with("Erro") => (cores.erro, msg),
                    Some(msg) if msg.starts_with("Aviso") || msg.starts_with("MCP") => {
                        (cores.destaque, msg)
                    }
                    Some(msg) => (cores.sucesso, msg),
                    None => (cores.fraco, "Pronto"),
                };
                let (ponto, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), egui::Sense::hover());
                ui.painter().circle_filled(ponto.center(), 3.0, cor_ponto);
                let lim_chars = 90;
                let resumo = if texto_msg.chars().count() > lim_chars {
                    let corte: String = texto_msg.chars().take(lim_chars).collect();
                    format!("{corte}…")
                } else {
                    texto_msg.to_string()
                };
                let resp = ui.add(
                    egui::Label::new(egui::RichText::new(resumo).size(11.5).color(cores.fraco))
                        .sense(egui::Sense::click()),
                );
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Clique para abrir o Console")
                    .clicked()
                {
                    estado.layout.mostrar(Painel::Console);
                }

                // Indicadores técnicos à direita.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let modo_txt = if estado.config.modo_2d { "2D" } else { "3D" };
                    tema::selo(ui, modo_txt, cores.selecao, cores.destaque);
                    if let Some(selo) = estado.versionamento.selo() {
                        let texto = egui::RichText::new(selo).size(11.5).color(cores.fraco);
                        if ui
                            .add(egui::Label::new(texto).sense(egui::Sense::click()))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Ramo e arquivos pendentes. Clique para abrir")
                            .clicked()
                        {
                            estado.layout.mostrar(Painel::Versionamento);
                        }
                    }
                    if estado.jogo.rodando() {
                        ui.label(
                            egui::RichText::new(format!("{:.0} FPS", estado.desempenho.fps))
                                .monospace()
                                .size(11.0)
                                .color(cores.fraco),
                        );
                    }
                    let contagem = match qtd_sel {
                        0 => format!(
                            "{total_objetos} {}",
                            if total_objetos == 1 {
                                "objeto"
                            } else {
                                "objetos"
                            }
                        ),
                        1 => format!("{total_objetos} objetos · 1 selecionado"),
                        n => format!("{total_objetos} objetos · {n} selecionados"),
                    };
                    ui.label(egui::RichText::new(contagem).size(11.5).color(cores.fraco));
                    if alterada {
                        ui.label(
                            egui::RichText::new("● Não salvo")
                                .size(11.5)
                                .color(cores.destaque),
                        );
                    }
                });
            });
        });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn retem_teclado_no_jogo_so_jogando_com_vista_e_sem_campo_focado() {
        let vista = Some(Rect::new(0.0, 0.0, 800.0, 600.0));
        let mut jogo = Jogo::default();
        assert!(!deve_reter_teclado_no_jogo(&jogo));

        jogo.modo = Modo::Jogando;
        jogo.teclado_livre = true;
        jogo.area_do_jogo = vista;
        assert!(deve_reter_teclado_no_jogo(&jogo));

        // Digitando em um campo do Inspetor ou Script durante o Play.
        jogo.teclado_livre = false;
        assert!(!deve_reter_teclado_no_jogo(&jogo));

        // Aba Cena, menu aberto ou modal sobre a vista.
        jogo.teclado_livre = true;
        jogo.area_do_jogo = None;
        assert!(!deve_reter_teclado_no_jogo(&jogo));

        // Jogo pausado pelo editor (ou em ponto de parada).
        jogo.area_do_jogo = vista;
        jogo.modo = Modo::Pausado;
        assert!(!deve_reter_teclado_no_jogo(&jogo));
    }

    #[test]
    fn reter_teclado_tira_tab_e_teclas_mas_mantem_mouse() {
        let mut eventos = vec![
            egui::Event::PointerMoved(egui::pos2(10.0, 20.0)),
            egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::Key {
                key: egui::Key::ArrowDown,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::Text("a".into()),
            egui::Event::Copy,
            egui::Event::PointerButton {
                pos: egui::pos2(10.0, 20.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];

        reter_teclado(&mut eventos);

        assert_eq!(eventos.len(), 2);
        assert!(matches!(eventos[0], egui::Event::PointerMoved(_)));
        assert!(matches!(eventos[1], egui::Event::PointerButton { .. }));
    }
}
