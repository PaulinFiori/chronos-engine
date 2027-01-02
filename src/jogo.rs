//! Modo Play: scripts em passo fixo de 60 Hz. O comportamento dos objetos
//! (movimento, perseguição, câmera lenta) mora nos scripts de `assets/scripts/`.

use std::collections::{BTreeSet, HashMap};

use bevy::{
    ecs::system::SystemParam, input::gamepad::GamepadRumbleRequest, input::keyboard::KeyboardInput,
    prelude::*, window::PrimaryWindow,
};
use rhai::Dynamic;

use crate::ui::{interacao::Menus, ponteiro::Ponteiro};
use crate::{
    acoes::{self, Disparo},
    animacao::{self, Animados, Aviso, Clipes, Tocadores},
    audio::{self, AjusteDoSom, Avulsos, Mesa},
    cena::{self, ArquivoDaCena, Instantaneo, NaCena, PedidoDeCena, Tipo, UsaScripts},
    config::ConfigDoProjeto,
    console::Console,
    cursor::Trava,
    entrada::{Entradas, MouseAcumulado, juntar_mouse},
    fisica::{Mundo, alvos_do_raio},
    logica::Logica,
    mapa::{Mapas, MapasNoPlay},
    opcoes::Opcoes,
    parentesco::Pai,
    particulas::Emissores,
    projeto::Projeto,
    rede::{
        FilaDaRede,
        comp::{IdDeRede, MundoDaRede},
    },
    salvar::{self, Dado, ObjetoSalvo},
    scripts::{
        CameraDaVista, Chamada, Comandos, DoObjeto, Dono, Entrada, GLOBAL, Interacao, Pedido,
        Scripts, mapa_das_opcoes, mira_para_rede, para_dynamic, rede::mapa_da_rede,
    },
    trechos::Trechos,
    vibracao::{self, Vibracoes},
    visual::VisualNoPlay,
};

/// Eventos que geram outros eventos param aqui, para não travar o quadro.
const RODADAS_DE_EVENTOS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Modo {
    #[default]
    Editando,
    Jogando,
    Pausado,
}

#[derive(Resource)]
pub struct Jogo {
    pub modo: Modo,
    /// Velocidade do mundo, mudada pelos scripts: 1 é normal, 0.3 é câmera lenta.
    pub escala_do_tempo: f32,
    /// Falso enquanto um campo de texto do editor está em uso.
    pub teclado_livre: bool,
    /// Falso com o ponteiro fora da vista do jogo.
    pub mouse_livre: bool,
    /// Onde a vista do jogo está na janela; `None` se ela não está à mostra.
    pub area_do_jogo: Option<Rect>,
    /// O cursor preso pelo `travar_mouse`.
    pub trava: Trava,
    /// O jogo se pausou: o mundo para e os menus continuam.
    pub pausa_do_jogo: bool,
    /// Um "Sair do jogo" foi pedido.
    pub quer_sair: bool,
    /// A tela de carregamento está à mostra.
    pub carregando: bool,
    /// Há um Mesh Collider de modelo ainda carregando: o jogo espera.
    pub esperando_modelos: bool,
    /// Conta os `trocar_cena`, para o som recomeçar na cena nova.
    pub cenas_trocadas: u32,
    /// A cena que um `trocar_cena` pôs no Play; `None` é a aberta no editor.
    pub cena_do_jogo: Option<String>,
    /// A cena aberta pelo `trocar_cena`, neste Play.
    pub cena_do_play: Option<String>,
    /// O Play acabou de começar.
    comecou: bool,
    antes: Option<Instantaneo>,
    /// Quadros que faltam avançar com o jogo pausado.
    quadros_pedidos: u32,
    /// Quadros simulados neste Play.
    passos: u64,
}

impl Default for Jogo {
    fn default() -> Self {
        Self {
            modo: Modo::default(),
            escala_do_tempo: 1.0,
            teclado_livre: false,
            mouse_livre: false,
            area_do_jogo: None,
            trava: Trava::default(),
            pausa_do_jogo: false,
            quer_sair: false,
            carregando: false,
            cenas_trocadas: 0,
            cena_do_jogo: None,
            cena_do_play: None,
            esperando_modelos: false,
            comecou: false,
            antes: None,
            quadros_pedidos: 0,
            passos: 0,
        }
    }
}

impl Jogo {
    fn deve_avancar(&self) -> bool {
        !self.esperando_modelos
            && !self.carregando
            && (self.modo == Modo::Jogando || self.quadros_pedidos > 0)
    }

    /// O primeiro passo do Play ainda não rodou.
    pub fn comecando(&self) -> bool {
        self.comecou
    }

    pub fn rodando(&self) -> bool {
        self.modo != Modo::Editando
    }

    /// A cena como estava quando o Play começou.
    pub fn cena_antes_do_play(&self) -> Option<&Instantaneo> {
        self.antes.as_ref()
    }

    pub fn iniciar(&mut self, cena: Instantaneo) {
        self.cena_do_play = None;
        self.antes = Some(cena);
        self.comecou = true;
        self.escala_do_tempo = 1.0;
        self.modo = Modo::Jogando;
        self.quadros_pedidos = 0;
        self.passos = 0;
        self.esperando_modelos = false;
        self.pausa_do_jogo = false;
        self.quer_sair = false;
        self.carregando = false;
        self.trava = Trava::default();
    }

    /// Volta a cena ao estado de antes do Play.
    pub fn parar(&mut self, pedidos: &mut MessageWriter<PedidoDeCena>) {
        if let Some(cena) = self.encerrar() {
            pedidos.write(PedidoDeCena::Restaurar(cena));
        }
    }

    /// Sai do Play e devolve a cena de antes dele, para quem chama restaurar.
    pub fn encerrar(&mut self) -> Option<Instantaneo> {
        self.cena_do_play = None;
        self.modo = Modo::Editando;
        self.quadros_pedidos = 0;
        self.pausa_do_jogo = false;
        self.quer_sair = false;
        self.carregando = false;
        self.trava = Trava::default();
        self.antes.take()
    }

    pub fn alternar_pausa(&mut self) {
        self.modo = match self.modo {
            Modo::Jogando => Modo::Pausado,
            Modo::Pausado => Modo::Jogando,
            Modo::Editando => Modo::Editando,
        };
        self.quadros_pedidos = 0;
    }

    pub fn avancar_um_quadro(&mut self) {
        self.avancar(self.quadros_pedidos.max(1));
    }

    /// Com o jogo pausado, simula esta quantidade de quadros.
    pub fn avancar(&mut self, quadros: u32) {
        if self.modo == Modo::Pausado {
            self.quadros_pedidos = quadros;
        }
    }

    /// Falso quando o avanço terminou ou foi interrompido.
    pub fn avancando(&self) -> bool {
        self.quadros_pedidos > 0
    }

    /// Quadros simulados neste Play.
    pub fn passos(&self) -> u64 {
        self.passos
    }
}

/// A interface e quem pede continuam com o jogo pausado.
pub fn roda_na_pausa(tipo: &Tipo, logica: Option<&Logica>) -> bool {
    tipo.e_interface() || logica.is_some_and(|l| l.na_pausa)
}

/// Segundos (em tempo real) do quadro que está sendo simulado, se houver um.
#[derive(Resource, Default)]
pub struct Passo(pub Option<f32>);

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PassoDoJogo;

/// Depois da física: eventos, criação e destruição de objetos.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct FimDoPasso;

pub struct JogoPlugin;

impl Plugin for JogoPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<KeyboardInput>()
            .init_resource::<MundoDaRede>()
            .init_resource::<FilaDaRede>()
            .init_resource::<Jogo>()
            .init_resource::<Scripts>()
            .init_resource::<Console>()
            .init_resource::<Passo>()
            .init_resource::<Mundo>()
            .init_resource::<MouseAcumulado>()
            .init_resource::<Entradas>()
            .init_resource::<Vibracoes>()
            .add_message::<GamepadRumbleRequest>()
            .add_systems(
                Update,
                (
                    vibracao::atender,
                    acoes::aplicar_visibilidade,
                    acoes::aplicar_cor,
                ),
            )
            .insert_resource(Time::<Fixed>::from_hz(60.0))
            // Limita o passo virtual acumulado a ~4 quadros de 60 Hz, evitando a espiral da morte
            // do FixedUpdate caso um quadro pontual atrase.
            .insert_resource(Time::<Virtual>::from_max_delta(
                std::time::Duration::from_millis(67),
            ))
            .configure_sets(FixedUpdate, FimDoPasso.after(PassoDoJogo))
            .add_systems(
                PreUpdate,
                (juntar_mouse, juntar_entradas, avisar_controles).after(bevy::input::InputSystems),
            )
            .add_systems(FixedUpdate, simular.in_set(PassoDoJogo))
            .add_systems(FixedUpdate, despachar.in_set(FimDoPasso));
    }
}

/// O que um script pode alterar de um objeto, e o que o identifica.
pub type Atores<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static NaCena,
        &'static Name,
        &'static mut Transform,
        Option<&'static UsaScripts>,
        Option<&'static Logica>,
    ),
>;

/// Chama a função em todos os scripts do objeto. Devolve se algum a tinha.
#[allow(clippy::too_many_arguments)]
pub fn chamar_nos_scripts(
    scripts: &mut Scripts,
    projeto: &Projeto,
    console: &mut Console,
    dono: Dono,
    usados: Option<&UsaScripts>,
    funcao: &str,
    extras: &[Dynamic],
    transform: &mut Mut<Transform>,
    estado: &mut DoObjeto,
) -> bool {
    let Some(usados) = usados.filter(|u| !u.0.is_empty()) else {
        return false;
    };
    let entrada = scripts.entrada.clone();
    let mut tinha = false;
    for arquivo in &usados.0 {
        let mut novo = **transform;
        let chamada = Chamada {
            funcao,
            extras: extras.to_vec(),
        };
        match scripts.chamar(
            &projeto.raiz,
            arquivo,
            &dono,
            chamada,
            &mut novo,
            estado,
            &entrada,
        ) {
            Ok(chamou) => {
                tinha |= chamou;
                transform.set_if_neq(novo);
            }
            Err(erro) => {
                error!("{erro}");
                console.escrever(format!("Erro no script {erro}"));
            }
        }
    }
    tinha
}

fn chamar_global(
    scripts: &mut Scripts,
    projeto: &Projeto,
    console: &mut Console,
    arquivo: &str,
    funcao: &str,
    extras: &[Dynamic],
) {
    if let Err(erro) = scripts.chamar_global(&projeto.raiz, arquivo, funcao, extras) {
        error!("{erro}");
        console.escrever(format!("Erro no script {erro}"));
    }
}

/// Guarda o que foi apertado até um passo do jogo ver.
#[allow(clippy::too_many_arguments)]
pub(crate) fn juntar_entradas(
    jogo: Res<Jogo>,
    mut entradas: ResMut<Entradas>,
    teclado: Option<Res<ButtonInput<KeyCode>>>,
    botoes: Option<Res<ButtonInput<MouseButton>>>,
    controles: Query<(Entity, &Gamepad, Option<&Name>)>,
    janela: Query<&Window, With<PrimaryWindow>>,
    config: Option<Res<ConfigDoProjeto>>,
    teclas: Option<MessageReader<KeyboardInput>>,
) {
    // O MCP só joga com o jogo pausado, avançando quadros.
    if jogo.modo != Modo::Pausado && entradas.simulada().is_some() {
        entradas.simular(None);
    }
    // Fora do Play (ou pausado) não há passo para ver os toques.
    if !jogo.deve_avancar() {
        entradas.consumir();
    }
    for tecla in teclas
        .into_iter()
        .flat_map(|mut t| t.read().cloned().collect::<Vec<_>>())
    {
        if tecla.state.is_pressed()
            && jogo.deve_avancar()
            && let Some(texto) = &tecla.text
            && entradas.digitado.len() < 64
        {
            entradas
                .digitado
                .extend(texto.chars().filter(|c| !c.is_control()));
        }
    }
    // Em segundo plano, o controle é de outro programa.
    let em_foco = janela.iter().next().is_none_or(|j| j.focused);
    let zona = config.map_or_else(|| ConfigDoProjeto::default().zona_morta, |c| c.zona_morta);
    entradas.juntar(
        teclado.as_deref(),
        botoes.as_deref(),
        controles
            .iter()
            .filter(|_| em_foco)
            .map(|(e, c, n)| (e, c, n.map_or("", Name::as_str))),
        zona,
    );
}

fn avisar_controles(
    novos: Query<Option<&Name>, Added<Gamepad>>,
    mut saidos: RemovedComponents<Gamepad>,
    mut console: ResMut<Console>,
) {
    for nome in &novos {
        let nome = nome.map_or("sem nome", Name::as_str);
        console.escrever(format!("Controle conectado: {nome}"));
    }
    for _ in saidos.read() {
        console.escrever("Controle desconectado.");
    }
}

#[derive(SystemParam)]
struct Controles<'w, 's> {
    entradas: ResMut<'w, Entradas>,
    mouse: ResMut<'w, MouseAcumulado>,
    ponteiro: Option<ResMut<'w, Ponteiro>>,
    janela: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<NaCena>>,
    cameras_apres: Query<
        'w,
        's,
        &'static Camera,
        (
            With<crate::visual::resolucao::CameraDeApresentacao>,
            Without<NaCena>,
        ),
    >,
    resolucao: Option<Res<'w, crate::visual::EstadoResolucaoInterna>>,
    config: Option<Res<'w, ConfigDoProjeto>>,
    opcoes: Option<Res<'w, Opcoes>>,
    tipos: Query<'w, 's, &'static Tipo>,
    mapas: Option<Res<'w, Mapas>>,
    mapas_play: Option<Res<'w, MapasNoPlay>>,
    traducoes: Option<Res<'w, crate::idioma::Traducoes>>,
    vento: Option<Res<'w, crate::visual::VentoAtivo>>,
    clima: Option<Res<'w, crate::visual::EstadoClima>>,
    aguas: Option<Res<'w, crate::visual::AguasAtivas>>,
}

impl Controles<'_, '_> {
    /// Canto superior esquerdo da vista do jogo na janela.
    fn canto_da_vista(&self) -> Vec2 {
        if let Some(res) = self.resolucao.as_deref()
            && res.ativa
            && let Some(cam_e) = res.camera_apresentacao
            && let Ok(cam) = self.cameras_apres.get(cam_e)
        {
            return cam.logical_viewport_rect().map_or(Vec2::ZERO, |r| r.min);
        }
        self.cameras
            .iter()
            .next()
            .and_then(|(c, _)| c.logical_viewport_rect())
            .map_or(Vec2::ZERO, |r| r.min)
    }

    /// Tamanho lógico da viewport da câmera da cena, se disponível.
    fn tamanho_da_vista(&self) -> Option<Vec2> {
        if let Some(res) = self.resolucao.as_deref()
            && res.ativa
            && let Some(cam_e) = res.camera_apresentacao
            && let Ok(cam) = self.cameras_apres.get(cam_e)
        {
            return cam.logical_viewport_size();
        }
        self.cameras
            .iter()
            .next()
            .and_then(|(c, _)| c.logical_viewport_size())
    }

    /// Onde o ponteiro está dentro da vista do jogo, em pixels (`None` fora da janela).
    fn posicao_do_mouse_opcional(&self) -> Option<Vec2> {
        let ponteiro = self.janela.iter().next()?.cursor_position()?;
        Some(ponteiro - self.canto_da_vista())
    }

    /// Onde o ponteiro está dentro da vista do jogo, em pixels.
    fn posicao_do_mouse(&self) -> Vec2 {
        self.posicao_do_mouse_opcional().unwrap_or(Vec2::ZERO)
    }

    /// Retrato da câmera da cena para projeções de tela e mira no mouse.
    fn camera_da_vista(&self, mouse: Option<Vec2>) -> Option<CameraDaVista> {
        let (camera, transform) = self.cameras.iter().next()?;
        let canto = self.canto_da_vista();
        let layout_resolucao = self
            .resolucao
            .as_deref()
            .filter(|r| r.ativa)
            .and_then(|r| r.layout);
        Some(CameraDaVista {
            camera: camera.clone(),
            transform: *transform,
            canto,
            mouse,
            layout_resolucao,
        })
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct AmbienteSimulacao<'w, 's> {
    jogo: ResMut<'w, Jogo>,
    tempo: Res<'w, Time>,
    controles: Controles<'w, 's>,
    projeto: Res<'w, Projeto>,
    scripts: ResMut<'w, Scripts>,
    console: ResMut<'w, Console>,
    atores: Atores<'w, 's>,
    passo: ResMut<'w, Passo>,
    mundo: ResMut<'w, Mundo>,
    desempenho: Option<ResMut<'w, crate::registro::Desempenho>>,
    rede: ResMut<'w, FilaDaRede>,
    mundo_da_rede: ResMut<'w, MundoDaRede>,
    commands: Commands<'w, 's>,
}

fn simular(env: AmbienteSimulacao, mut versao_traducoes: Local<Option<u64>>) {
    let AmbienteSimulacao {
        mut jogo,
        tempo,
        mut controles,
        projeto,
        mut scripts,
        mut console,
        mut atores,
        mut passo,
        mut mundo,
        mut desempenho,
        mut rede,
        mut mundo_da_rede,
        mut commands,
    } = env;
    passo.0 = None;
    if !jogo.deve_avancar() {
        return;
    }
    let inicio_scripts = bevy::platform::time::Instant::now();
    jogo.quadros_pedidos = jogo.quadros_pedidos.saturating_sub(1);
    jogo.passos += 1;
    let primeiro_passo = std::mem::take(&mut jogo.comecou);
    if primeiro_passo {
        scripts.reiniciar();
        *mundo_da_rede = MundoDaRede::default();
        let nome = controles.config.as_deref().map(|c| c.nome.clone());
        let pasta = nome.and_then(|n| salvar::pasta_de_dados(&n));
        if let Ok(mut progresso) = scripts.progresso.write()
            && let Err(erro) = progresso.comecar(pasta)
        {
            console.escrever(format!("Erro no salvamento: {erro}"));
        }
    }
    if let Some(config) = controles.config.as_deref() {
        scripts.definir_limite_de_operacoes(config.limite_de_operacoes);
    }
    // Voltar a andar sai do ponto de parada.
    scripts.continuar();
    let dt_real = tempo.delta_secs();
    passo.0 = Some(dt_real);
    let parado = jogo.pausa_do_jogo;
    let dt = if parado {
        0.0
    } else {
        dt_real * jogo.escala_do_tempo
    };
    // Na pausa, só a interface e quem pediu continuam.
    let mut continuam = BTreeSet::new();
    let mut nomes_que_continuam = BTreeSet::new();
    for ator in atores.iter() {
        let tipo = controles.tipos.get(ator.0);
        if !parado || tipo.is_ok_and(|t| roda_na_pausa(t, ator.5)) {
            continuam.insert(ator.0);
            nomes_que_continuam.insert(ator.2.to_string());
        }
    }

    let mut nomes = BTreeSet::new();
    let mut grupos: HashMap<String, Vec<String>> = HashMap::new();
    let mut posicoes = Vec::new();
    let mut jogadores = HashMap::new();
    let mut ordem: Vec<_> = atores.iter().map(|a| (a.1.0, a.0)).collect();
    ordem.sort_unstable();
    // Os objetos da cena têm, na rede, a posição deles no arquivo.
    if primeiro_passo {
        for (i, &(_, entidade)) in (0..).zip(&ordem) {
            commands.entity(entidade).insert(IdDeRede(i));
        }
    }
    for &(_, entidade) in &ordem {
        let Ok((_, _, nome, transform, _, logica)) = atores.get(entidade) else {
            continue;
        };
        nomes.insert(nome.to_string());
        if let Some(jogador) = logica.map(|l| l.jogador).filter(|j| *j > 0) {
            jogadores.insert(entidade, jogador);
        }
        for grupo in logica.iter().flat_map(|l| &l.grupos) {
            grupos
                .entry(grupo.clone())
                .or_default()
                .push(nome.to_string());
        }
        // Foto das posições antes do quadro, para a ordem dos scripts não importar.
        posicoes.push((nome.to_string(), transform.translation));
    }
    scripts.definir_objetos(nomes, grupos);
    scripts.definir_jogadores(jogadores);

    // Teclas e mouse não chegam aos scripts enquanto se usa o editor.
    let movimento = std::mem::take(&mut controles.mouse.movimento);
    let rolagem = std::mem::take(&mut controles.mouse.rolagem);
    let travado = jogo.trava.travada();
    let simulada = controles.entradas.simulada().cloned();
    let mouse_livre = jogo.mouse_livre || travado || simulada.is_some();
    let mouse_para_mira = if let Some(simulada) = &simulada {
        simulada.mouse.map(|m| m.posicao)
    } else if mouse_livre {
        match jogo.area_do_jogo.filter(|_| travado) {
            Some(area) => Some(area.half_size()),
            None => controles.posicao_do_mouse_opcional(),
        }
    } else {
        None
    };
    let mouse = if let Some(simulada) = &simulada {
        let mouse = simulada.mouse.unwrap_or_default();
        (mouse.posicao, mouse.movimento, mouse.rolagem)
    } else if mouse_livre {
        // Preso, o ponteiro vale o centro da vista.
        let posicao = match jogo.area_do_jogo.filter(|_| travado) {
            Some(area) => area.half_size(),
            None => controles.posicao_do_mouse(),
        };
        (posicao, movimento, rolagem)
    } else {
        default()
    };
    let canto = controles.canto_da_vista();
    let tamanho_vista_real = controles
        .tamanho_da_vista()
        .or_else(|| jogo.area_do_jogo.map(|r| r.size()))
        .or_else(|| controles.janela.iter().next().map(Window::size))
        .unwrap_or(Vec2::ZERO);
    let tamanho_vista = tamanho_vista_real.max(Vec2::ONE);
    let toques_na_vista: Vec<crate::entrada::Toque> = if mouse_livre {
        controles
            .mouse
            .toques
            .iter()
            .copied()
            .map(|mut t| {
                t.posicao -= canto;
                t.normalizado = Vec2::new(
                    (t.posicao.x / tamanho_vista.x).clamp(0.0, 1.0),
                    (t.posicao.y / tamanho_vista.y).clamp(0.0, 1.0),
                );
                t
            })
            .collect()
    } else {
        Vec::new()
    };
    let comandos = Comandos {
        entradas: &controles.entradas,
        teclado: jogo.teclado_livre || travado || simulada.is_some(),
        botoes: mouse_livre,
        mouse,
        toques: &toques_na_vista,
        acoes: match &controles.opcoes {
            // As teclas que o jogador trocou valem por cima do projeto.
            Some(opcoes) if !opcoes.acoes.is_empty() => &opcoes.acoes,
            _ => controles.config.as_deref().map_or(&[], |c| &c.acoes),
        },
    };
    let mut entrada = Entrada::com_comandos(dt_real, jogo.escala_do_tempo, &comandos, &posicoes);
    for &(_, entidade) in &ordem {
        if let (Ok(ator), Some(estado)) = (atores.get(entidade), mundo.estados.get(&entidade)) {
            entrada.com_variaveis(ator.2.as_str(), &estado.variaveis);
        }
    }
    let espaco = scripts.progresso.read().map_or(1, |p| p.espaco);
    let opcoes = controles.opcoes.as_deref().map(mapa_das_opcoes);
    entrada.com_estado(parado, espaco, opcoes.unwrap_or_default());
    if let Some(traducoes) = controles.traducoes.as_deref() {
        entrada.com_idiomas(&traducoes.atual, &traducoes.codigos());
        if *versao_traducoes != Some(traducoes.versao) {
            *versao_traducoes = Some(traducoes.versao);
            scripts.definir_traducoes(traducoes.mapa_efetivo());
        }
    } else {
        entrada.com_idiomas("", &[]);
    }
    entrada.com_fps(desempenho.as_deref().map_or(0.0, |d| d.fps));
    let vento_padrao = crate::visual::VentoAtivo::default();
    let clima_padrao = crate::visual::EstadoClima::default();
    entrada.com_ambiente(
        controles.vento.as_deref().unwrap_or(&vento_padrao),
        controles.clima.as_deref().unwrap_or(&clima_padrao),
    );
    scripts.definir_aguas(controles.aguas.as_deref().cloned().unwrap_or_default());
    entrada.com_vista(tamanho_vista_real);
    entrada.com_rede(scripts.rede(|r| mapa_da_rede(r)));
    let mut ponteiro = controles.ponteiro.as_deref().cloned().unwrap_or_default();
    // Com o editor em uso, o ponteiro não é do jogo.
    if !mouse_livre {
        ponteiro.posicao = Vec2::ZERO;
        ponteiro.movimento = Vec2::ZERO;
    }
    entrada.com_ponteiro(ponteiro.mapa());
    if let Some(p) = controles.ponteiro.as_mut() {
        p.consumir();
    }
    let camera = controles.camera_da_vista(mouse_para_mira);
    let mira = camera.as_ref().and_then(CameraDaVista::raio_do_mouse);
    scripts.definir_camera(camera);
    let nomes_das_acoes: Vec<String> = comandos.acoes.iter().map(|a| a.nome.clone()).collect();
    rede.local = entrada.resumo_das_acoes(&nomes_das_acoes);
    rede.local.mira = mira.map(mira_para_rede);
    controles.entradas.consumir();
    // O jogador de cada objeto que emite, para o `ao_apertar` ser só do dele.
    let jogador_do_nome: HashMap<String, u8> = ordem
        .iter()
        .filter_map(|(_, e)| atores.get(*e).ok())
        .filter_map(|a| Some((a.2.to_string(), a.5?.jogador)))
        .collect();
    scripts.entrada = entrada;
    scripts.definir_alvos(alvos_do_raio(&mundo, |e| {
        atores.get(e).ok().map(|ator| *ator.3)
    }));
    let mut mapas_2d = HashMap::new();
    for &(_, entidade) in &ordem {
        let Ok((_, _, nome, transform, ..)) = atores.get(entidade) else {
            continue;
        };
        if let Ok(Tipo::MapaDeBlocos { arquivo, .. }) = controles.tipos.get(entidade) {
            if let Some((m, _)) = controles
                .mapas_play
                .as_ref()
                .and_then(|p| p.alterados.get(&entidade))
            {
                mapas_2d.insert(nome.to_string(), (*transform, m.clone()));
            } else if let Some((m, _)) = controles
                .mapas
                .as_ref()
                .and_then(|ms| ms.obter(&projeto.raiz, arquivo))
            {
                mapas_2d.insert(nome.to_string(), (*transform, (*m).clone()));
            }
        }
    }
    scripts.definir_mapas(mapas_2d);

    // Os scripts globais vêm antes dos objetos.
    let globais = controles
        .config
        .as_deref()
        .map_or_else(Vec::new, |c| c.scripts_globais.clone());
    for arquivo in &globais {
        if scripts.globais_iniciados.contains(arquivo) {
            continue;
        }
        scripts.globais_iniciados.push(arquivo.clone());
        if let Err(erro) = scripts.declarar_global(&projeto.raiz, arquivo) {
            console.escrever(format!("Erro no script {erro}"));
            continue;
        }
        chamar_global(
            &mut scripts,
            &projeto,
            &mut console,
            arquivo,
            "ao_iniciar",
            &[],
        );
    }

    // Primeiro o `ao_iniciar` de quem é novo, para todos estarem prontos.
    for &(_, entidade) in &ordem {
        let Ok((_, _, nome, mut transform, usados, logica)) = atores.get_mut(entidade) else {
            continue;
        };
        let estado = mundo.estados.entry(entidade).or_default();
        let novo = !std::mem::replace(&mut estado.registrado, true);
        if novo {
            if logica.is_some_and(|l| !l.salva.nada())
                && let Ok(mut progresso) = scripts.progresso.write()
            {
                progresso.candidatos.insert(nome.to_string());
            }
            // O valor de partida dos controles, para o script ler.
            if let Ok(tipo) = controles.tipos.get(entidade) {
                semear(tipo, controles.opcoes.as_deref(), estado);
            }
            for ligacao in logica.iter().flat_map(|l| &l.eventos) {
                scripts.ligacoes.push((nome.to_string(), ligacao.clone()));
            }
        }
        let do_inspetor = logica.map(|l| l.variaveis.clone()).unwrap_or_default();
        for arquivo in usados.iter().flat_map(|u| &u.0) {
            if estado.iniciados.contains(arquivo) {
                continue;
            }
            estado.iniciados.push(arquivo.clone());
            if let Err(erro) = scripts.declarar(&projeto.raiz, arquivo, &do_inspetor, estado) {
                console.escrever(format!("Erro no script {erro}"));
                continue;
            }
            chamar_nos_scripts(
                &mut scripts,
                &projeto,
                &mut console,
                Dono {
                    objeto: entidade,
                    nome: nome.as_str(),
                },
                Some(&UsaScripts(vec![arquivo.clone()])),
                "ao_iniciar",
                &[],
                &mut transform,
                estado,
            );
        }
        if novo {
            scripts.pedir(Pedido::Emitir {
                origem: nome.to_string(),
                evento: "ao_iniciar".into(),
                outro: nome.to_string(),
                args: Vec::new(),
            });
        }
    }

    scripts.vencer_adiadas(|origem| {
        if parado && nomes_que_continuam.contains(origem) {
            dt_real
        } else {
            dt
        }
    });
    let vencidas = scripts.vencidas(|entidade| {
        if parado && (entidade == GLOBAL || continuam.contains(&entidade)) {
            dt_real
        } else {
            dt
        }
    });
    for (entidade, arquivo, funcao) in vencidas {
        if entidade == GLOBAL {
            chamar_global(&mut scripts, &projeto, &mut console, &arquivo, &funcao, &[]);
            continue;
        }
        let Ok((_, _, nome, mut transform, _, _)) = atores.get_mut(entidade) else {
            continue;
        };
        let estado = mundo.estados.entry(entidade).or_default();
        chamar_nos_scripts(
            &mut scripts,
            &projeto,
            &mut console,
            Dono {
                objeto: entidade,
                nome: nome.as_str(),
            },
            Some(&UsaScripts(vec![arquivo])),
            &funcao,
            &[],
            &mut transform,
            estado,
        );
    }

    let passo_do_tempo = [Dynamic::from_float(dt as f64)];
    for arquivo in &globais {
        chamar_global(
            &mut scripts,
            &projeto,
            &mut console,
            arquivo,
            "atualizar",
            &passo_do_tempo,
        );
    }
    for &(_, entidade) in &ordem {
        if !continuam.contains(&entidade) {
            continue;
        }
        let Ok((_, _, nome, mut transform, usados, _)) = atores.get_mut(entidade) else {
            continue;
        };
        let estado = mundo.estados.entry(entidade).or_default();
        chamar_nos_scripts(
            &mut scripts,
            &projeto,
            &mut console,
            Dono {
                objeto: entidade,
                nome: nome.as_str(),
            },
            usados,
            "atualizar",
            &passo_do_tempo,
            &mut transform,
            estado,
        );
    }
    // O movimento, que numa partida em rede também roda em quem controla o
    // objeto, e o que só mostra, que roda em todas as máquinas.
    for funcao in ["mover", "apresentar"] {
        for &(_, entidade) in &ordem {
            if !continuam.contains(&entidade) {
                continue;
            }
            let Ok((_, _, nome, mut transform, usados, _)) = atores.get_mut(entidade) else {
                continue;
            };
            let estado = mundo.estados.entry(entidade).or_default();
            chamar_nos_scripts(
                &mut scripts,
                &projeto,
                &mut console,
                Dono {
                    objeto: entidade,
                    nome: nome.as_str(),
                },
                usados,
                funcao,
                &passo_do_tempo,
                &mut transform,
                estado,
            );
        }
    }

    // Eventos de tecla: `ao_apertar:pular`.
    let mut avisados = BTreeSet::new();
    let teclas: Vec<(String, String)> = scripts
        .ligacoes
        .iter()
        .filter(|(de, l)| {
            let jogador = jogador_do_nome.get(de).copied().unwrap_or(0);
            l.evento
                .strip_prefix("ao_apertar:")
                .is_some_and(|a| scripts.entrada.apertadas_de(jogador).iter().any(|x| x == a))
        })
        .map(|(origem, l)| (origem.clone(), l.evento.clone()))
        .filter(|par| avisados.insert(par.clone()))
        .collect();
    for (origem, evento) in teclas {
        scripts.pedir(Pedido::Emitir {
            outro: origem.clone(),
            origem,
            evento,
            args: Vec::new(),
        });
    }
    // Vale a partir da física deste quadro.
    if let Some(escala) = scripts.pedido_de_escala() {
        jogo.escala_do_tempo = escala;
    }
    if let Some(d) = desempenho.as_deref_mut()
        && !d.pausado
    {
        d.scripts_ms = inicio_scripts.elapsed().as_secs_f32() * 1000.0;
    }
}

/// O que as animações precisam no fim do quadro.
#[derive(SystemParam)]
pub struct Animacoes<'w, 's> {
    clipes: Option<Res<'w, Clipes>>,
    tocadores: Option<ResMut<'w, Tocadores>>,
    objetos: Animados<'w, 's>,
}

impl Animacoes<'_, '_> {
    fn atender(&mut self, scripts: &Scripts, console: &mut Console, mundo: &mut Mundo) {
        if let (Some(clipes), Some(tocadores)) = (&self.clipes, &mut self.tocadores) {
            animacao::atender(tocadores, clipes, scripts, console, mundo, &self.objetos);
        }
    }
}

/// Atende o que os scripts pediram durante o quadro.
#[allow(clippy::too_many_arguments)]
pub fn despachar(
    mut commands: Commands,
    mut jogo: ResMut<Jogo>,
    passo: Res<Passo>,
    projeto: Res<Projeto>,
    mut scripts: ResMut<Scripts>,
    mut console: ResMut<Console>,
    mut atores: Atores,
    mut mundo: ResMut<Mundo>,
    pais: Query<(Entity, &Pai)>,
    tipos: Query<&Tipo>,
    mut animacoes: Animacoes,
    mut emissores: Option<ResMut<Emissores>>,
    mut vibracoes: Option<ResMut<Vibracoes>>,
    extras: Extras,
) {
    let Extras {
        mut opcoes,
        mut mesa,
        mut avulsos,
        mut visual,
        config,
        arquivo_da_cena,
        logicas,
        mut trechos,
        mapas,
        mut mapas_play,
        mut rede,
        mut mundo_da_rede,
        mut menus,
    } = extras;
    if passo.0.is_none() {
        return;
    }
    let por_nome: HashMap<String, Entity> = atores.iter().map(|a| (a.2.to_string(), a.0)).collect();
    let mut ocupados: BTreeSet<String> = por_nome.keys().cloned().collect();
    let mut destruidos: Vec<Entity> = Vec::new();
    let mut proxima_cena = None;
    let mut base_da_cena = None;

    for _ in 0..RODADAS_DE_EVENTOS {
        // O que se marcou para destruir ainda avisa antes de sumir.
        let marcados: Vec<String> = atores
            .iter()
            .filter(|a| mundo.estados.get(&a.0).is_some_and(|e| e.destruir))
            .map(|a| a.2.to_string())
            .collect();
        for nome in marcados {
            if let Some(estado) = por_nome.get(&nome).and_then(|e| mundo.estados.get_mut(e)) {
                estado.destruir = false;
            }
            scripts.pedir(Pedido::Destruir(nome));
        }
        animacoes.atender(&scripts, &mut console, &mut mundo);
        let pedidos = scripts.tirar_pedidos();
        if pedidos.is_empty() {
            break;
        }
        for pedido in pedidos {
            // (alvo, função, extras)
            let mut chamadas: Vec<(String, String, Vec<Dynamic>)> = Vec::new();
            let mut disparos: Vec<Disparo> = Vec::new();
            match pedido {
                Pedido::Emitir {
                    origem,
                    evento,
                    outro,
                    args,
                } => {
                    for (de, ligacao) in &scripts.ligacoes {
                        if *de != origem || ligacao.evento != evento {
                            continue;
                        }
                        let disparo = Disparo {
                            origem: origem.clone(),
                            ligacao: ligacao.clone(),
                            outro: outro.clone(),
                            args: args.clone(),
                        };
                        if ligacao.atraso > 0.0 {
                            scripts.adiar(disparo);
                        } else {
                            disparos.push(disparo);
                        }
                    }
                }
                Pedido::Disparar(disparo) => disparos.push(*disparo),
                Pedido::Avisar {
                    grupo,
                    funcao,
                    origem,
                } => {
                    for alvo in scripts.do_grupo(&grupo) {
                        let extras = vec![Dynamic::from(origem.clone())];
                        chamadas.push((alvo, funcao.clone(), extras));
                    }
                }
                // Quem segue um anfitrião só troca de cena quando ele manda.
                Pedido::TrocarCena(arquivo) => {
                    if !mundo_da_rede.cliente {
                        proxima_cena = Some(arquivo);
                    }
                }
                Pedido::CenaDaRede { arquivo, base } => {
                    proxima_cena = Some(arquivo);
                    base_da_cena = Some(base);
                }
                Pedido::Rede(pedido) => rede.pedidos.push(pedido),
                Pedido::DaRede { funcao, args } => {
                    for arquivo in config.iter().flat_map(|c| &c.scripts_globais) {
                        chamar_global(&mut scripts, &projeto, &mut console, arquivo, funcao, &args);
                    }
                    let mut ordem: Vec<_> = atores.iter().map(|a| (a.1.0, a.0)).collect();
                    ordem.sort_unstable();
                    for (_, entidade) in ordem {
                        let Ok((_, _, nome, mut transform, usados, _)) = atores.get_mut(entidade)
                        else {
                            continue;
                        };
                        let estado = mundo.estados.entry(entidade).or_default();
                        chamar_nos_scripts(
                            &mut scripts,
                            &projeto,
                            &mut console,
                            Dono {
                                objeto: entidade,
                                nome: nome.as_str(),
                            },
                            usados,
                            funcao,
                            &args,
                            &mut transform,
                            estado,
                        );
                        if scripts
                            .ligacoes
                            .iter()
                            .any(|(de, l)| de == nome.as_str() && l.evento == funcao)
                        {
                            scripts.pedir(Pedido::Emitir {
                                origem: nome.to_string(),
                                evento: funcao.into(),
                                outro: nome.to_string(),
                                args: args.clone(),
                            });
                        }
                    }
                }
                Pedido::Trecho(nome, dentro) => {
                    if let Some(trechos) = &mut trechos {
                        trechos.forcados.insert(nome, dentro);
                    }
                }
                Pedido::MudarBloco { mapa, x, y, valor } => {
                    if let Some(&entidade) = por_nome.get(&mapa)
                        && let Ok(ator) = atores.get(entidade)
                        && let Ok(Tipo::MapaDeBlocos { arquivo, .. }) = tipos.get(entidade)
                        && let Some(no_play) = &mut mapas_play
                    {
                        let base = no_play
                            .alterados
                            .get(&entidade)
                            .map(|(m, _)| m.clone())
                            .or_else(|| {
                                mapas
                                    .as_ref()?
                                    .obter(&projeto.raiz, arquivo)
                                    .map(|(m, _)| (*m).clone())
                            });
                        if let Some(mut m) = base {
                            let local = ator
                                .3
                                .compute_affine()
                                .inverse()
                                .transform_point3(Vec3::new(x, y, ator.3.translation.z));
                            if let Some((cx, cy)) = m.celula_em(Vec2::new(local.x, local.y))
                                && m.definir(cx, cy, valor)
                            {
                                no_play.atualizar(entidade, m);
                            }
                        }
                    }
                }
                Pedido::Pausar(pausar) => {
                    jogo.pausa_do_jogo = pausar.unwrap_or(!jogo.pausa_do_jogo);
                }
                Pedido::Som(entidade, ajuste) => {
                    let estado = mundo.estados.entry(entidade).or_default();
                    match ajuste {
                        AjusteDoSom::Volume(v, s) if v.is_finite() => {
                            estado.volume_do_som.para(v.clamp(0.0, 2.0), s)
                        }
                        AjusteDoSom::Tom(v, s) if v.is_finite() => estado
                            .tom_do_som
                            .para(v.clamp(*audio::TOM.start(), *audio::TOM.end()), s),
                        _ => {}
                    }
                }
                Pedido::TocarSom(entidade, tocar, segundos) => {
                    let estado = mundo.estados.entry(entidade).or_default();
                    estado.som = Some(tocar);
                    estado.transicao_do_som = Some(segundos.max(0.0));
                }
                Pedido::Visual(ajuste) => {
                    if let Some(visual) = &mut visual {
                        visual.ajustes.push(ajuste);
                    }
                }
                Pedido::Focar(nome) => {
                    if let Some(menus) = &mut menus {
                        menus.focar(nome);
                    }
                }
                Pedido::SomAvulso(som) => {
                    if let Some(avulsos) = &mut avulsos {
                        avulsos.pedir(jogo.cenas_trocadas, som);
                    }
                }
                Pedido::Mixer(grupo, volume, segundos) => {
                    if let Some(mesa) = &mut mesa {
                        mesa.mudar(grupo, volume, segundos);
                    }
                }
                Pedido::Sair => jogo.quer_sair = true,
                Pedido::Ajuste(ajuste) => {
                    if let (Some(opcoes), Some(config)) = (&mut opcoes, &config) {
                        opcoes.ajustar(ajuste, config);
                    }
                }
                Pedido::SalvarJogo(_) | Pedido::CarregarJogo(_) if mundo_da_rede.cliente => {
                    console.escrever("Só o anfitrião salva e carrega o jogo.");
                }
                Pedido::SalvarJogo(espaco) => {
                    let cena = jogo.cena_do_play.clone().or_else(|| {
                        let arquivo = arquivo_da_cena.as_ref()?;
                        Some(projeto.relativo(&arquivo.caminho))
                    });
                    let resultado = cena
                        .ok_or_else(|| "a cena não tem arquivo".to_string())
                        .and_then(|cena| {
                            let retrato = retratar(cena, &scripts, &atores, &mundo, &logicas);
                            scripts
                                .progresso
                                .write()
                                .map_err(|e| e.to_string())?
                                .salvar_jogo(espaco, retrato)
                        });
                    match resultado {
                        Ok(()) => console.escrever("Jogo salvo."),
                        Err(erro) => console.escrever(format!("Erro ao salvar: {erro}")),
                    }
                }
                Pedido::CarregarJogo(espaco) => {
                    let lido = scripts
                        .progresso
                        .write()
                        .map_err(|e| e.to_string())
                        .and_then(|mut p| p.carregar_jogo(espaco));
                    match lido {
                        Ok(cena) => proxima_cena = Some(cena),
                        Err(erro) => console.escrever(format!("Erro ao carregar: {erro}")),
                    }
                }
                Pedido::ApagarSalvamento(espaco) => {
                    let apagado = scripts
                        .progresso
                        .write()
                        .map_err(|e| e.to_string())
                        .and_then(|mut p| p.apagar(espaco));
                    if let Err(erro) = apagado {
                        console.escrever(format!("Erro ao apagar: {erro}"));
                    }
                }
                Pedido::Interface(entidade, interacao) => {
                    let Ok((_, _, nome, mut transform, usados, _)) = atores.get_mut(entidade)
                    else {
                        continue;
                    };
                    let (funcao, args) = match interacao {
                        Interacao::Clique => ("ao_clicar", Vec::new()),
                        Interacao::Mudou(valor) => ("ao_mudar", vec![valor]),
                        Interacao::Ponteiro(fase, dados) => {
                            (fase.funcao(), vec![Dynamic::from_map(dados)])
                        }
                    };
                    let estado = mundo.estados.entry(entidade).or_default();
                    chamar_nos_scripts(
                        &mut scripts,
                        &projeto,
                        &mut console,
                        Dono {
                            objeto: entidade,
                            nome: nome.as_str(),
                        },
                        usados,
                        funcao,
                        &args,
                        &mut transform,
                        estado,
                    );
                    // O arrasto vem a cada movimento: só os scripts dele o veem.
                    if funcao != "ao_arrastar" {
                        scripts.pedir(Pedido::Emitir {
                            origem: nome.to_string(),
                            evento: funcao.into(),
                            outro: nome.to_string(),
                            args,
                        });
                    }
                }
                Pedido::Vibrar(vibracao) => {
                    if let Some(vibracoes) = &mut vibracoes {
                        vibracoes.pedir(vibracao);
                    }
                }
                Pedido::PararVibracao => {
                    if let Some(vibracoes) = &mut vibracoes {
                        vibracoes.parar();
                    }
                }
                Pedido::Agente(entidade, destino) => {
                    mundo.estados.entry(entidade).or_default().destino = Some(destino);
                }
                Pedido::Chegou(entidade) => {
                    let Ok((_, _, nome, mut transform, usados, _)) = atores.get_mut(entidade)
                    else {
                        continue;
                    };
                    let estado = mundo.estados.entry(entidade).or_default();
                    chamar_nos_scripts(
                        &mut scripts,
                        &projeto,
                        &mut console,
                        Dono {
                            objeto: entidade,
                            nome: nome.as_str(),
                        },
                        usados,
                        "ao_chegar",
                        &[],
                        &mut transform,
                        estado,
                    );
                    scripts.pedir(Pedido::Emitir {
                        origem: nome.to_string(),
                        evento: "ao_chegar".into(),
                        outro: nome.to_string(),
                        args: Vec::new(),
                    });
                }
                Pedido::Particulas(entidade, rajada) => {
                    if let Some(emissores) = &mut emissores {
                        emissores.pedir(entidade, rajada);
                    }
                }
                Pedido::Animacao(entidade, aviso) => {
                    let Ok((_, _, nome, mut transform, usados, _)) = atores.get_mut(entidade)
                    else {
                        continue;
                    };
                    let (funcao, parametro, evento) = match aviso {
                        Aviso::Marca(marca) => ("ao_animacao", marca.clone(), marca),
                        Aviso::Terminou(clipe) => (
                            "ao_terminar_animacao",
                            clipe,
                            "ao_terminar_animacao".to_string(),
                        ),
                    };
                    let estado = mundo.estados.entry(entidade).or_default();
                    chamar_nos_scripts(
                        &mut scripts,
                        &projeto,
                        &mut console,
                        Dono {
                            objeto: entidade,
                            nome: nome.as_str(),
                        },
                        usados,
                        funcao,
                        &[parametro.into()],
                        &mut transform,
                        estado,
                    );
                    scripts.pedir(Pedido::Emitir {
                        origem: nome.to_string(),
                        evento,
                        outro: nome.to_string(),
                        args: Vec::new(),
                    });
                }
                Pedido::SomTerminou(entidade) => {
                    let Ok((_, _, nome, mut transform, usados, _)) = atores.get_mut(entidade)
                    else {
                        continue;
                    };
                    let estado = mundo.estados.entry(entidade).or_default();
                    chamar_nos_scripts(
                        &mut scripts,
                        &projeto,
                        &mut console,
                        Dono {
                            objeto: entidade,
                            nome: nome.as_str(),
                        },
                        usados,
                        "ao_terminar_som",
                        &[],
                        &mut transform,
                        estado,
                    );
                    scripts.pedir(Pedido::Emitir {
                        origem: nome.to_string(),
                        evento: "ao_terminar_som".into(),
                        outro: nome.to_string(),
                        args: Vec::new(),
                    });
                }
                Pedido::Ligar(de, ligacao) => scripts.ligacoes.push((de, ligacao)),
                Pedido::Desligar(de, ligacao) => scripts.ligacoes.retain(|(d, l)| {
                    *d != de
                        || l.evento != ligacao.evento
                        || l.alvo != ligacao.alvo
                        || l.funcao != ligacao.funcao
                }),
                Pedido::Criar {
                    arquivo,
                    posicao,
                    nome,
                } => {
                    ocupados.insert(nome.clone());
                    let caminho = projeto.raiz.join(&arquivo);
                    let primeiro = scripts.proximo_numero;
                    match cena::instanciar(
                        &mut commands,
                        &caminho,
                        &nome,
                        posicao,
                        primeiro,
                        &mut ocupados,
                        &mut scripts.prefabs_bons,
                    ) {
                        Ok(total) => {
                            scripts.proximo_numero += total;
                            // No cliente, quem cria com número é o anfitrião.
                            if !mundo_da_rede.cliente {
                                mundo_da_rede.criou(&arquivo, &nome, posicao, primeiro, total);
                            }
                        }
                        Err(erro) => console.escrever(format!("Erro ao criar {arquivo}: {erro}")),
                    }
                }
                Pedido::CriarDecal {
                    nome,
                    textura,
                    posicao,
                    rotacao_graus,
                    escala,
                    tempo_de_vida,
                } => {
                    ocupados.insert(nome.clone());
                    let num = scripts.proximo_numero;
                    scripts.proximo_numero += 1;
                    let rot = Quat::from_euler(
                        EulerRot::YXZ,
                        rotacao_graus.y.to_radians(),
                        rotacao_graus.x.to_radians(),
                        rotacao_graus.z.to_radians(),
                    );
                    commands.spawn((
                        NaCena(num),
                        Name::new(nome),
                        Tipo::Vazio,
                        Transform {
                            translation: posicao,
                            rotation: rot,
                            scale: escala,
                        },
                        crate::visual::Visual {
                            decal: Some(crate::visual::ConfigDecal {
                                textura,
                                tempo_de_vida,
                                ..default()
                            }),
                            ..default()
                        },
                    ));
                }
                Pedido::Destruir(nome) => {
                    let Some(&entidade) = por_nome.get(&nome) else {
                        continue;
                    };
                    // O objeto e o que está dentro dele.
                    let mut ramo = vec![entidade];
                    let mut i = 0;
                    while i < ramo.len() {
                        if let Ok(numero) = atores.get(ramo[i]).map(|a| a.1.0) {
                            let dentro: Vec<Entity> = pais
                                .iter()
                                .filter(|(e, p)| p.numero == numero && !ramo.contains(e))
                                .map(|(e, _)| e)
                                .collect();
                            ramo.extend(dentro);
                        }
                        i += 1;
                    }
                    for entidade in ramo {
                        // A câmera não se destrói: a cena ficaria sem imagem.
                        if tipos.get(entidade).is_ok_and(|t| *t == Tipo::Camera) {
                            console.escrever("A câmera não pode ser destruída.");
                            continue;
                        }
                        if destruidos.contains(&entidade) {
                            continue;
                        }
                        let Ok((_, _, nome, mut transform, usados, _)) = atores.get_mut(entidade)
                        else {
                            continue;
                        };
                        destruidos.push(entidade);
                        let estado = mundo.estados.entry(entidade).or_default();
                        let dono = Dono {
                            objeto: entidade,
                            nome: nome.as_str(),
                        };
                        chamar_nos_scripts(
                            &mut scripts,
                            &projeto,
                            &mut console,
                            dono,
                            usados,
                            "ao_destruir",
                            &[],
                            &mut transform,
                            estado,
                        );
                        estado.destruir = false;
                        scripts.pedir(Pedido::Emitir {
                            origem: nome.to_string(),
                            evento: "ao_destruir".into(),
                            outro: nome.to_string(),
                            args: Vec::new(),
                        });
                    }
                }
            }
            for Disparo {
                origem,
                ligacao,
                outro,
                args,
            } in disparos
            {
                let alvo = if ligacao.alvo.is_empty() {
                    origem
                } else {
                    ligacao.alvo
                };
                let Some(acao) = ligacao.acao else {
                    let mut extras = vec![Dynamic::from(outro)];
                    extras.extend(ligacao.args.iter().map(para_dynamic));
                    extras.extend(args);
                    chamadas.push((alvo, ligacao.funcao, extras));
                    continue;
                };
                let Some(&entidade) = por_nome.get(&alvo) else {
                    console.escrever(format!("Evento: não há objeto \"{alvo}\""));
                    continue;
                };
                let Ok((_, _, _, transform, _, _)) = atores.get(entidade) else {
                    continue;
                };
                let alvo = acoes::Alvo {
                    entidade,
                    nome: &alvo,
                    posicao: transform.translation,
                };
                acoes::executar(&acao, alvo, &scripts, &mut mundo, &mut console);
            }
            for (alvo, funcao, extras) in chamadas {
                let Some(&entidade) = por_nome.get(&alvo) else {
                    console.escrever(format!("Evento: não há objeto \"{alvo}\""));
                    continue;
                };
                let Ok((_, _, nome, mut transform, usados, _)) = atores.get_mut(entidade) else {
                    continue;
                };
                let estado = mundo.estados.entry(entidade).or_default();
                let dono = Dono {
                    objeto: entidade,
                    nome: nome.as_str(),
                };
                let tinha = chamar_nos_scripts(
                    &mut scripts,
                    &projeto,
                    &mut console,
                    dono,
                    usados,
                    &funcao,
                    &extras,
                    &mut transform,
                    estado,
                );
                if !tinha {
                    console.escrever(format!(
                        "Evento: \"{alvo}\" não tem a função {funcao} com {} argumento(s) depois do obj",
                        extras.len()
                    ));
                }
            }
        }
    }

    for entidade in destruidos {
        if let Ok((_, _, nome, _, _, _)) = atores.get(entidade) {
            // Um objeto novo com o mesmo nome não herda as ligações.
            let nome = nome.to_string();
            scripts.ligacoes.retain(|(de, _)| *de != nome);
        }
        scripts.esquecer(entidade);
        mundo.estados.remove(&entidade);
        commands.entity(entidade).despawn();
    }
    let gravado = scripts
        .progresso
        .write()
        .map_err(|e| e.to_string())
        .and_then(|mut p| p.gravar_valores());
    if let Err(erro) = gravado {
        console.escrever(format!("Erro no salvamento: {erro}"));
    }
    for mensagem in scripts.tirar_mensagens() {
        console.escrever(mensagem);
    }
    // Um ponto de parada pausa o jogo e interrompe o avanço de vários quadros.
    if scripts.parou() {
        jogo.quadros_pedidos = 0;
        if jogo.modo == Modo::Jogando {
            jogo.modo = Modo::Pausado;
        }
    }
    if let Some(escala) = scripts.pedido_de_escala() {
        jogo.escala_do_tempo = escala;
    }
    if let Some(travar) = scripts.pedido_de_trava() {
        jogo.trava.pedir(travar);
    }
    if let Some(arquivo) = proxima_cena {
        match ler_proxima(&projeto, &arquivo) {
            Ok(nova) => {
                scripts.trocar_de_cena();
                if let Some(visual) = &mut visual {
                    visual.ajustes.clear();
                }
                mundo.recomecar(&mut commands);
                jogo.cenas_trocadas += 1;
                jogo.cena_do_jogo = Some(arquivo.clone());
                if let Some(trechos) = &mut trechos {
                    trechos.forcados.clear();
                }
                jogo.cena_do_play = Some(arquivo.clone());
                // A cena nova começa andando.
                jogo.pausa_do_jogo = false;
                let mut carregado = None;
                if let Ok(mut progresso) = scripts.progresso.write() {
                    progresso.candidatos.clear();
                    carregado = progresso.aplicar.take().filter(|s| s.cena == arquivo);
                }
                if let Some(salvo) = &carregado {
                    let globais = salvo.globais.iter();
                    scripts.globais.repor(
                        globais
                            .map(|(k, v)| (k.as_str().into(), v.para()))
                            .collect(),
                    );
                    if let Ok(mut progresso) = scripts.progresso.write() {
                        progresso
                            .candidatos
                            .extend(salvo.destruidos.iter().cloned());
                    }
                }
                // Depois dos comandos deste quadro, para levar o que foi criado nele.
                commands.queue(|world: &mut World| {
                    let mut consulta = world.query_filtered::<Entity, With<NaCena>>();
                    let velhos: Vec<Entity> = consulta.iter(world).collect();
                    for entidade in velhos {
                        world.despawn(entidade);
                    }
                });
                // Números que a cena aberta no editor não usa: o Parar troca tudo.
                if let Some(base) = base_da_cena {
                    scripts.proximo_numero = base;
                }
                let primeiro = scripts.proximo_numero;
                mundo_da_rede.nova_cena(primeiro);
                let fora = carregado
                    .as_ref()
                    .map_or_else(BTreeSet::new, |s| destruidos_de(&nova, &s.destruidos));
                for (i, mut objeto) in nova.objetos.into_iter().enumerate() {
                    scripts.proximo_numero += 1;
                    if fora.contains(&i) {
                        continue;
                    }
                    objeto.pai = objeto.pai.map(|p| primeiro + p);
                    let salvo = carregado.as_ref().and_then(|s| s.objetos.get(&objeto.nome));
                    let entidade = cena::criar(&mut commands, primeiro + i as u32, objeto.clone());
                    commands.entity(entidade).insert(IdDeRede(i as u32));
                    let Some(salvo) = salvo else {
                        continue;
                    };
                    let mut transform = cena::transform_de(&objeto);
                    if let Some(p) = salvo.posicao {
                        transform.translation = p.into();
                    }
                    if let Some(r) = salvo.rotacao {
                        transform.rotation = Quat::from_array(r.into()).normalize();
                    }
                    commands.entity(entidade).insert(transform);
                    // Entram antes dos scripts: o que foi salvo vale sobre o padrão.
                    let estado = mundo.estados.entry(entidade).or_default();
                    for (chave, dado) in &salvo.variaveis {
                        estado.variaveis.insert(chave.as_str().into(), dado.para());
                    }
                    if let Some(visivel) = salvo.visivel {
                        estado.variaveis.insert("visivel".into(), visivel.into());
                    }
                }
            }
            Err(erro) => console.escrever(format!("Erro ao trocar para {arquivo}: {erro}")),
        }
    }
}

/// O que `despachar` usa para as opções e o salvamento.
#[derive(SystemParam)]
pub(crate) struct Extras<'w, 's> {
    opcoes: Option<ResMut<'w, Opcoes>>,
    mesa: Option<ResMut<'w, Mesa>>,
    avulsos: Option<ResMut<'w, Avulsos>>,
    visual: Option<ResMut<'w, VisualNoPlay>>,
    trechos: Option<ResMut<'w, Trechos>>,
    config: Option<Res<'w, ConfigDoProjeto>>,
    arquivo_da_cena: Option<Res<'w, ArquivoDaCena>>,
    logicas: Query<'w, 's, &'static Logica>,
    mapas: Option<Res<'w, Mapas>>,
    mapas_play: Option<ResMut<'w, MapasNoPlay>>,
    rede: ResMut<'w, FilaDaRede>,
    mundo_da_rede: ResMut<'w, MundoDaRede>,
    menus: Option<ResMut<'w, Menus>>,
}

/// Os controles clicáveis e sprites começam com o valor da cena (ou da opção) no `obj`.
fn semear(tipo: &Tipo, opcoes: Option<&Opcoes>, estado: &mut DoObjeto) {
    let semear_cor = |estado: &mut DoObjeto, chave: &str, (r, g, b): (u8, u8, u8)| {
        estado.variaveis.entry(chave.into()).or_insert_with(|| {
            rhai::Array::from([
                Dynamic::from_int(i64::from(r)),
                Dynamic::from_int(i64::from(g)),
                Dynamic::from_int(i64::from(b)),
            ])
            .into()
        });
    };
    match *tipo {
        Tipo::Sol { lux, cor, ligada } => {
            semear_cor(estado, "cor_luz", cor);
            estado
                .variaveis
                .entry("intensidade_luz".into())
                .or_insert(Dynamic::from_float(f64::from(lux)));
            estado
                .variaveis
                .entry("luz_ligada".into())
                .or_insert(ligada.into());
            return;
        }
        Tipo::LuzPontual {
            lumens,
            alcance,
            cor,
            raio,
            ligada,
        } => {
            semear_cor(estado, "cor_luz", cor);
            estado
                .variaveis
                .entry("intensidade_luz".into())
                .or_insert(Dynamic::from_float(f64::from(lumens)));
            estado
                .variaveis
                .entry("alcance_luz".into())
                .or_insert(Dynamic::from_float(f64::from(alcance)));
            estado
                .variaveis
                .entry("raio_luz".into())
                .or_insert(Dynamic::from_float(f64::from(raio)));
            estado
                .variaveis
                .entry("luz_ligada".into())
                .or_insert(ligada.into());
            return;
        }
        Tipo::Holofote {
            lumens,
            alcance,
            angulo,
            angulo_interno,
            cor,
            raio,
            ligada,
        } => {
            semear_cor(estado, "cor_luz", cor);
            estado
                .variaveis
                .entry("intensidade_luz".into())
                .or_insert(Dynamic::from_float(f64::from(lumens)));
            estado
                .variaveis
                .entry("alcance_luz".into())
                .or_insert(Dynamic::from_float(f64::from(alcance)));
            estado
                .variaveis
                .entry("raio_luz".into())
                .or_insert(Dynamic::from_float(f64::from(raio)));
            estado
                .variaveis
                .entry("angulo_luz".into())
                .or_insert(Dynamic::from_float(f64::from(angulo)));
            estado
                .variaveis
                .entry("angulo_interno_luz".into())
                .or_insert(Dynamic::from_float(f64::from(
                    angulo_interno.unwrap_or(angulo * 0.8),
                )));
            estado
                .variaveis
                .entry("luz_ligada".into())
                .or_insert(ligada.into());
            return;
        }
        _ => {}
    }
    if let Tipo::Sprite {
        espelhar_x,
        espelhar_y,
        quadro,
        camada,
        ordem,
        opacidade,
        ..
    } = *tipo
    {
        estado
            .variaveis
            .entry("espelhar_x".into())
            .or_insert(espelhar_x.into());
        estado
            .variaveis
            .entry("espelhar_y".into())
            .or_insert(espelhar_y.into());
        estado
            .variaveis
            .entry("quadro".into())
            .or_insert((quadro as i64).into());
        estado
            .variaveis
            .entry("camada".into())
            .or_insert((camada as i64).into());
        estado
            .variaveis
            .entry("ordem".into())
            .or_insert((ordem as i64).into());
        estado
            .variaveis
            .entry("opacidade".into())
            .or_insert(Dynamic::from_float(f64::from(opacidade)));
        return;
    }
    if let Tipo::Texto { tipografia, .. }
    | Tipo::Botao { tipografia, .. }
    | Tipo::Marcacao { tipografia, .. }
    | Tipo::Lista { tipografia, .. } = tipo
    {
        // Para o script ler a fonte do elemento; vazia é a herdada.
        estado
            .variaveis
            .entry("tipografia".into())
            .or_insert(tipografia.clone().into());
    }
    if !tipo.e_clicavel() {
        return;
    }
    let atual = crate::ui::estado_do_controle(tipo, None, opcoes, None);
    let (chave, valor) = match tipo {
        Tipo::Barra { .. } => ("valor", Dynamic::from_float(f64::from(atual.valor))),
        Tipo::Marcacao { .. } => ("marcada", atual.marcada.into()),
        Tipo::Lista { .. } => ("escolhida", (atual.escolhida as i64).into()),
        _ => return,
    };
    estado.variaveis.entry(chave.into()).or_insert(valor);
}

/// O que o salvamento guarda: os globais e, de cada objeto, o que o Inspetor
/// marcou.
fn retratar(
    cena: String,
    scripts: &Scripts,
    atores: &Atores,
    mundo: &Mundo,
    logicas: &Query<&Logica>,
) -> salvar::Salvamento {
    let globais = scripts.globais.ler();
    let mut salvamento = salvar::Salvamento {
        cena,
        globais: globais
            .iter()
            .map(|(k, v)| (k.to_string(), Dado::de(v)))
            .collect(),
        ..Default::default()
    };
    let mut presentes = BTreeSet::new();
    for ator in atores.iter() {
        let estado = mundo.estados.get(&ator.0);
        if estado.is_some_and(|e| e.destruir) {
            continue;
        }
        presentes.insert(ator.2.to_string());
        let Ok(logica) = logicas.get(ator.0) else {
            continue;
        };
        let salva = logica.salva;
        if salva.nada() {
            continue;
        }
        let mut objeto = ObjetoSalvo::default();
        if salva.posicao {
            objeto.posicao = Some(ator.3.translation.into());
            objeto.rotacao = Some(ator.3.rotation.to_array().into());
        }
        if let Some(estado) = estado
            && salva.variaveis
        {
            objeto.variaveis = estado
                .variaveis
                .iter()
                .filter(|(k, _)| k.as_str() != "visivel")
                .map(|(k, v)| (k.to_string(), Dado::de(v)))
                .collect();
        }
        if salva.visivel {
            let pedido = estado
                .and_then(|e| e.variaveis.get("visivel"))
                .and_then(|v| v.as_bool().ok());
            objeto.visivel = Some(pedido.unwrap_or(!logica.oculto));
        }
        salvamento.objetos.insert(ator.2.to_string(), objeto);
    }
    if let Ok(progresso) = scripts.progresso.read() {
        salvamento.destruidos = progresso
            .candidatos
            .difference(&presentes)
            .cloned()
            .collect();
    }
    salvamento
}

/// As posições na cena dos objetos destruídos e do que está dentro deles. A
/// câmera fica.
fn destruidos_de(cena: &cena::Cena, nomes: &[String]) -> BTreeSet<usize> {
    let mut fora = BTreeSet::new();
    loop {
        let antes = fora.len();
        for (i, objeto) in cena.objetos.iter().enumerate() {
            let dentro = objeto.pai.is_some_and(|p| fora.contains(&(p as usize)));
            if objeto.tipo != Tipo::Camera && (dentro || nomes.contains(&objeto.nome)) {
                fora.insert(i);
            }
        }
        if fora.len() == antes {
            return fora;
        }
    }
}

/// Um mundo de teste que simula quadros sem a janela nem a física.
#[cfg(test)]
pub fn preparar_passo_de_teste(world: &mut World) {
    world.init_resource::<Time>();
    world.init_resource::<FilaDaRede>();
    world.init_resource::<MundoDaRede>();
    world.init_resource::<Passo>();
    world.init_resource::<MouseAcumulado>();
    world.init_resource::<Entradas>();
    world.init_resource::<ButtonInput<KeyCode>>();
    world.init_resource::<Clipes>();
    world.init_resource::<Tocadores>();
    world.add_schedule(Schedule::new(FixedUpdate));
    world.schedule_scope(FixedUpdate, |_, passo| {
        passo.add_systems((juntar_entradas, simular, animacao::avancar, despachar).chain());
    });
}

fn ler_proxima(projeto: &Projeto, arquivo: &str) -> Result<cena::Cena, String> {
    let caminho = projeto.raiz.join(arquivo);
    // Na Web e no Android a cena está no `assets.pak`, não no disco.
    if !crate::arquivos::existe_arquivo(&caminho) {
        return Err("a cena não existe".into());
    }
    cena::ler(&caminho)
}
