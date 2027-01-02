//! Fonte de áudio e mixer: toca no Play, quando o objeto pede ao iniciar ou
//! quando um script ou evento manda. Cada som passa por um grupo do mixer e,
//! se for 3D, soa conforme onde está em relação à câmera. O `tocar_audio` dos
//! scripts toca um som avulso, sem objeto, que se descarta ao acabar.

mod faixa;
#[cfg(test)]
mod testes;

use std::{
    collections::{HashMap, HashSet},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use bevy::{
    audio::{AddAudioSource, Decodable, PlaybackMode, Volume},
    prelude::*,
};
use serde::{Deserialize, Serialize};

use crate::{
    cena::{NaCena, Tipo},
    console::Console,
    fisica::Mundo,
    jogo::{self, Jogo, Modo},
    logica::Logica,
    opcoes::Opcoes,
    projeto::Projeto,
    scripts::{Pedido, Scripts},
    vigia::{Mudanca, MudouFora},
};

use faixa::{Controles, Faixa};

/// Os limites do tom (velocidade do som).
pub const TOM: std::ops::RangeInclusive<f32> = 0.1..=4.0;
/// Quanto do outro ouvido some com o som totalmente de um lado.
const SEPARACAO: f32 = 0.9;
/// Avulsos tocando ao mesmo tempo. Os que passam disso são ignorados: um script
/// que peça um som a cada quadro, ou uma máquina sem saída de áudio (onde nada
/// acaba), não acumulam sem fim.
const MAXIMO_DE_AVULSOS: usize = 64;

/// Um grupo do mixer.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Grupo {
    #[default]
    Efeitos,
    Musica,
    Voz,
}

impl Grupo {
    pub const TODOS: [Self; 3] = [Self::Musica, Self::Efeitos, Self::Voz];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Musica => "Música",
            Self::Efeitos => "Efeitos",
            Self::Voz => "Voz",
        }
    }

    /// Como os scripts chamam o grupo.
    pub fn chave(self) -> &'static str {
        match self {
            Self::Musica => "musica",
            Self::Efeitos => "efeitos",
            Self::Voz => "voz",
        }
    }

    pub fn da_chave(chave: &str) -> Option<Self> {
        Self::TODOS.into_iter().find(|g| g.chave() == chave)
    }
}

/// Um volume de 0 a 1 para cada grupo.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Volumes {
    pub musica: f32,
    pub efeitos: f32,
    pub voz: f32,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            musica: 1.0,
            efeitos: 1.0,
            voz: 1.0,
        }
    }
}

impl Volumes {
    pub fn de(&self, grupo: Grupo) -> f32 {
        match grupo {
            Grupo::Musica => self.musica,
            Grupo::Efeitos => self.efeitos,
            Grupo::Voz => self.voz,
        }
    }

    pub fn de_mut(&mut self, grupo: Grupo) -> &mut f32 {
        match grupo {
            Grupo::Musica => &mut self.musica,
            Grupo::Efeitos => &mut self.efeitos,
            Grupo::Voz => &mut self.voz,
        }
    }
}

/// Como o volume de um som 3D cai da distância mínima até a máxima.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum Queda {
    /// Rápido perto e devagar longe, como no mundo.
    #[default]
    Natural,
    Linear,
}

fn e_padrao<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

fn um() -> f32 {
    1.0
}

fn e_um(v: &f32) -> bool {
    *v == 1.0
}

const DISTANCIA_MINIMA: f32 = 1.0;
const DISTANCIA_MAXIMA: f32 = 20.0;

fn e_minima(v: &f32) -> bool {
    *v == DISTANCIA_MINIMA
}

fn e_maxima(v: &f32) -> bool {
    *v == DISTANCIA_MAXIMA
}

#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Audio {
    /// Relativo a `assets/`. Vazio enquanto não se escolhe.
    pub arquivo: String,
    pub volume: f32,
    pub repetir: bool,
    pub ao_iniciar: bool,
    // Os campos abaixo ficam fora do arquivo se não mudados.
    #[serde(skip_serializing_if = "e_padrao")]
    pub grupo: Grupo,
    /// Velocidade e altura do som: 1 é o do arquivo.
    #[serde(default = "um", skip_serializing_if = "e_um")]
    pub tom: f32,
    /// Segundos para chegar ao volume ao começar.
    #[serde(skip_serializing_if = "e_padrao")]
    pub entrada: f32,
    /// Segundos para sumir ao parar.
    #[serde(skip_serializing_if = "e_padrao")]
    pub saida: f32,
    /// Som 3D: muda com a distância e a direção a partir da câmera.
    #[serde(skip_serializing_if = "e_padrao")]
    pub espacial: bool,
    /// Até aqui o volume é o inteiro.
    #[serde(skip_serializing_if = "e_minima")]
    pub distancia_minima: f32,
    /// Daqui em diante não se ouve.
    #[serde(skip_serializing_if = "e_maxima")]
    pub distancia_maxima: f32,
    #[serde(skip_serializing_if = "e_padrao")]
    pub queda: Queda,
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            arquivo: String::new(),
            volume: 1.0,
            repetir: false,
            ao_iniciar: true,
            grupo: Grupo::default(),
            tom: 1.0,
            entrada: 0.0,
            saida: 0.0,
            espacial: false,
            distancia_minima: DISTANCIA_MINIMA,
            distancia_maxima: DISTANCIA_MAXIMA,
            queda: Queda::default(),
        }
    }
}

impl Audio {
    /// Os números estão dentro do que dá para tocar.
    pub fn conferir(&self) -> Result<(), String> {
        let faixas = [
            ("volume", self.volume, 0.0, 2.0),
            ("tom", self.tom, *TOM.start(), *TOM.end()),
            ("entrada", self.entrada, 0.0, 60.0),
            ("saida", self.saida, 0.0, 60.0),
            ("distancia_minima", self.distancia_minima, 0.01, 10_000.0),
            ("distancia_maxima", self.distancia_maxima, 0.01, 10_000.0),
        ];
        for (nome, valor, minimo, maximo) in faixas {
            if !(minimo..=maximo).contains(&valor) {
                return Err(format!("audio: {nome} vai de {minimo} a {maximo}"));
            }
        }
        if self.distancia_maxima <= self.distancia_minima {
            return Err("audio: a distancia_maxima precisa passar da mínima".into());
        }
        Ok(())
    }

    /// O volume de cada ouvido (esquerdo, direito) de um som em `posicao`
    /// ouvido por `ouvinte`.
    pub fn ouvidos(&self, ouvinte: &Transform, posicao: Vec3) -> [f32; 2] {
        let de_quem_ouve = ouvinte.rotation.inverse() * (posicao - ouvinte.translation);
        let distancia = de_quem_ouve.length();
        let minima = self.distancia_minima.max(0.01);
        let maxima = self.distancia_maxima.max(minima + 0.01);
        let volume = if distancia <= minima {
            1.0
        } else if distancia >= maxima {
            0.0
        } else {
            match self.queda {
                Queda::Linear => (maxima - distancia) / (maxima - minima),
                Queda::Natural => (minima / distancia - minima / maxima) / (1.0 - minima / maxima),
            }
        };
        // Perto de quem ouve o lado pesa menos, para o som não pular.
        let lado = de_quem_ouve.x / distancia.max(minima);
        [
            volume * (1.0 - SEPARACAO * lado.max(0.0)),
            volume * (1.0 - SEPARACAO * (-lado).max(0.0)),
        ]
    }
}

/// Um valor que vai até o pedido aos poucos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rampa {
    pub valor: f32,
    alvo: f32,
    por_segundo: f32,
}

impl Default for Rampa {
    fn default() -> Self {
        Self::em(1.0)
    }
}

impl Rampa {
    pub fn em(valor: f32) -> Self {
        Self {
            valor,
            alvo: valor,
            por_segundo: 0.0,
        }
    }

    /// Chega a `alvo` em `segundos`; sem tempo, na hora.
    pub fn para(&mut self, alvo: f32, segundos: f32) {
        self.alvo = alvo;
        if segundos > 0.0 {
            self.por_segundo = (alvo - self.valor).abs() / segundos;
        } else {
            self.valor = alvo;
        }
    }

    pub fn avancar(&mut self, dt: f32) {
        let passo = self.por_segundo * dt;
        self.valor += (self.alvo - self.valor).clamp(-passo, passo);
    }

    pub fn chegou(&self) -> bool {
        (self.valor - self.alvo).abs() < 1e-4
    }
}

/// Uma mudança no som de um objeto, pedida por script.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AjusteDoSom {
    /// (volume, segundos)
    Volume(f32, f32),
    Tom(f32, f32),
}

/// O mixer do jogo, que scripts e eventos mudam durante o Play. Fica por cima
/// do mixer do projeto e das opções do jogador, e volta a 1 ao parar.
#[derive(Resource, Default, Debug)]
pub struct Mesa([Rampa; 3]);

impl Mesa {
    pub fn volume(&self, grupo: Grupo) -> f32 {
        self.0[grupo as usize].valor
    }

    pub fn mudar(&mut self, grupo: Grupo, volume: f32, segundos: f32) {
        if volume.is_finite() {
            self.0[grupo as usize].para(volume.clamp(0.0, 1.0), segundos);
        }
    }
}

/// Um som pedido por `tocar_audio`, sem Fonte de áudio.
#[derive(Debug, Clone, PartialEq)]
pub struct SomAvulso {
    /// Relativo a `assets/`.
    pub arquivo: String,
    pub volume: f32,
    pub tom: f32,
    pub grupo: Grupo,
    /// Continua com o jogo pausado.
    pub na_pausa: bool,
    /// Não é cortado pela troca de cena.
    pub manter_na_troca: bool,
}

impl SomAvulso {
    pub fn novo(arquivo: impl Into<String>) -> Self {
        Self {
            arquivo: arquivo.into(),
            volume: 1.0,
            tom: 1.0,
            grupo: Grupo::default(),
            na_pausa: false,
            manter_na_troca: false,
        }
    }
}

/// Os avulsos esperando tocar, cada um com o número da cena que o pediu.
#[derive(Resource, Default)]
pub struct Avulsos(Vec<(u32, SomAvulso)>);

impl Avulsos {
    pub fn pedir(&mut self, cena: u32, som: SomAvulso) {
        self.0.push((cena, som));
    }
}

/// Um som tocando: o da Fonte de um objeto, ou um avulso.
#[derive(Component)]
pub struct Som {
    /// O objeto que o pediu; os avulsos não têm.
    pub dono: Option<Entity>,
    na_pausa: bool,
    manter_na_troca: bool,
    controles: Arc<Controles>,
    /// A entrada e a saída aos poucos.
    envelope: Rampa,
    saindo: bool,
    /// As medidas e o lugar do dono, para o som acabar mesmo sem ele.
    ajustes: Audio,
    posicao: Vec3,
    tem_posicao: bool,
    /// O volume antes da distância e o tom, como estão valendo.
    pub volume: f32,
    pub tom: f32,
}

impl Som {
    /// Um avulso parado, para quem só precisa lê-lo nos testes.
    #[cfg(test)]
    pub(crate) fn avulso_de_teste(arquivo: &str) -> Self {
        Self {
            dono: None,
            na_pausa: false,
            manter_na_troca: false,
            controles: Controles::novos([1.0, 1.0], false),
            envelope: Rampa::em(1.0),
            saindo: false,
            ajustes: Audio {
                arquivo: arquivo.into(),
                ..default()
            },
            posicao: Vec3::ZERO,
            tem_posicao: false,
            volume: 1.0,
            tom: 1.0,
        }
    }

    pub fn arquivo(&self) -> &str {
        &self.ajustes.arquivo
    }

    pub fn grupo(&self) -> Grupo {
        self.ajustes.grupo
    }

    /// O que chega a cada ouvido, sem contar o volume geral dos dois.
    pub fn ouvidos(&self) -> [f32; 2] {
        self.controles.ouvidos()
    }

    pub fn saindo(&self) -> bool {
        self.saindo
    }
}

#[derive(Default)]
struct Estado {
    cenas_trocadas: u32,
    carregados: HashMap<String, Option<AudioSource>>,
    /// As fontes que já tiveram a vez do "ao iniciar".
    vistas: HashSet<Entity>,
}

impl Estado {
    /// A fonte de um arquivo, lida uma vez por Play. Um problema é avisado só
    /// na primeira vez.
    fn fonte(
        &mut self,
        projeto: &Projeto,
        console: &mut Console,
        arquivo: &str,
    ) -> Option<AudioSource> {
        self.carregados
            .entry(arquivo.to_string())
            .or_insert_with(|| match carregar(projeto, arquivo) {
                Ok(fonte) => Some(fonte),
                Err(erro) => {
                    console.escrever(format!("Erro no áudio {arquivo}: {erro}"));
                    None
                }
            })
            .clone()
    }
}

pub struct SomPlugin;

impl Plugin for SomPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<MudouFora>()
            .init_resource::<Mesa>()
            .init_resource::<Avulsos>()
            .add_audio_source::<Faixa>()
            .add_systems(Update, tocar);
    }
}

/// Lê o arquivo e confere se dá para decodificar: o Bevy quebraria no meio do
/// jogo com um arquivo estragado.
fn carregar(projeto: &Projeto, arquivo: &str) -> Result<AudioSource, String> {
    let bytes =
        crate::arquivos::ler_bytes(&projeto.raiz.join(arquivo)).map_err(|e| e.to_string())?;
    let fonte = AudioSource {
        bytes: bytes.into(),
    };
    catch_unwind(AssertUnwindSafe(|| {
        fonte.decoder();
    }))
    .map_err(|_| "não é um áudio válido".to_string())?;
    Ok(fonte)
}

/// Põe o som para tocar.
fn soltar(
    commands: &mut Commands,
    faixas: &mut Assets<Faixa>,
    fonte: AudioSource,
    som: Som,
    pausado: bool,
) {
    commands.spawn((
        AudioPlayer(faixas.add(Faixa {
            fonte,
            controles: som.controles.clone(),
            espacial: som.tem_posicao,
        })),
        PlaybackSettings {
            // Quem repete é a faixa; quem descarta é o `tocar`.
            mode: PlaybackMode::Once,
            volume: Volume::Linear(som.volume),
            speed: som.tom,
            paused: pausado,
            ..default()
        },
        som,
    ));
}

/// O que se soma ao volume do próprio som.
struct Niveis<'a> {
    projeto: f32,
    opcoes: Option<&'a Opcoes>,
    mesa: &'a Mesa,
}

impl Niveis<'_> {
    fn de(&self, grupo: Grupo) -> f32 {
        let jogador = self.opcoes.map_or(1.0, |o| o.volume * o.grupos.de(grupo));
        self.projeto * jogador * self.mesa.volume(grupo)
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct Mixagem<'w> {
    opcoes: Option<Res<'w, Opcoes>>,
    config: Option<Res<'w, crate::config::ConfigDoProjeto>>,
    mesa: ResMut<'w, Mesa>,
    avulsos: ResMut<'w, Avulsos>,
}

type Fontes<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Audio,
        &'static Transform,
        &'static Tipo,
        Option<&'static Logica>,
    ),
>;

#[allow(clippy::too_many_arguments)]
fn tocar(
    mut commands: Commands,
    jogo: Res<Jogo>,
    tempo: Res<Time>,
    projeto: Res<Projeto>,
    mut mundo: ResMut<Mundo>,
    mut console: ResMut<Console>,
    mut faixas: ResMut<Assets<Faixa>>,
    objetos: Fontes,
    mut sons: Query<(Entity, &mut Som, Option<&mut AudioSink>)>,
    cameras: Query<(&Transform, &Tipo), With<NaCena>>,
    scripts: Res<Scripts>,
    mut estado: Local<Estado>,
    mut de_fora: MessageReader<MudouFora>,
    mut volumes: Mixagem,
) {
    // Um áudio mudado por outro programa: relê, se der para tocar.
    for mudanca in de_fora.read() {
        let arquivo = projeto.relativo(&mudanca.caminho);
        if !arquivo.ends_with(".ogg") && !arquivo.ends_with(".oga") {
            continue;
        }
        if mudanca.mudanca == Mudanca::Excluido {
            console.escrever(format!("Áudio excluído do disco: {arquivo}"));
            continue;
        }
        match carregar(&projeto, &arquivo) {
            Ok(fonte) => {
                if let Some(carregado) = estado.carregados.get_mut(&arquivo) {
                    *carregado = Some(fonte);
                }
                console.escrever(format!("Áudio relido do disco: {arquivo}"));
            }
            Err(erro) => console.escrever(format!(
                "Aviso: {arquivo} mudou no disco, mas não deu para ler: {erro}"
            )),
        }
    }
    if !jogo.rodando() {
        for (som, ..) in &sons {
            commands.entity(som).despawn();
        }
        // Relê os arquivos no próximo Play.
        *estado = Estado::default();
        *volumes.mesa = Mesa::default();
        volumes.avulsos.0.clear();
        return;
    }
    // Na cena nova, o que era da antiga cala (menos o avulso que pede para
    // ficar) e o "ao iniciar" vale de novo.
    if std::mem::replace(&mut estado.cenas_trocadas, jogo.cenas_trocadas) != jogo.cenas_trocadas {
        for (entidade, som, _) in &sons {
            if !som.manter_na_troca {
                commands.entity(entidade).despawn();
            }
        }
        estado.vistas.clear();
        return;
    }

    let dt = if jogo.modo == Modo::Pausado {
        0.0
    } else {
        tempo.delta_secs()
    };
    for rampa in &mut volumes.mesa.0 {
        rampa.avancar(dt);
    }
    let ouvinte = cameras
        .iter()
        .find(|(_, tipo)| **tipo == Tipo::Camera)
        .map_or_else(Transform::default, |(t, _)| *t);
    // Na pausa do jogo, seguem os sons da interface e de quem continua.
    let parado = |tipo: &Tipo, logica: Option<&Logica>| {
        jogo.modo == Modo::Pausado || (jogo.pausa_do_jogo && !jogo::roda_na_pausa(tipo, logica))
    };
    let niveis = |grupo: Grupo, mesa: &Mesa| {
        Niveis {
            projeto: volumes.config.as_ref().map_or(1.0, |c| c.mixer.de(grupo)),
            opcoes: volumes.opcoes.as_deref(),
            mesa,
        }
        .de(grupo)
    };

    estado.vistas.retain(|e| objetos.contains(*e));
    for (objeto, audio, transform, tipo, logica) in &objetos {
        // Nova no Play: as do começo e as criadas depois.
        let nova = estado.vistas.insert(objeto);
        let mut pedido = None;
        let mut transicao = None;
        let (mut volume, mut tom) = (1.0, 1.0);
        if let Some(do_objeto) = mundo.estados.get_mut(&objeto) {
            if !parado(tipo, logica) {
                do_objeto.volume_do_som.avancar(dt);
                do_objeto.tom_do_som.avancar(dt);
            }
            pedido = do_objeto.som.take();
            transicao = do_objeto.transicao_do_som.take();
            volume = do_objeto.volume_do_som.valor;
            tom = do_objeto.tom_do_som.valor;
        }
        let comecar = pedido.unwrap_or(nova && audio.ao_iniciar);
        // Parar, ou recomeçar do zero.
        if pedido.is_some() {
            let segundos = transicao.unwrap_or(audio.saida);
            for (entidade, mut som, _) in &mut sons {
                if som.dono != Some(objeto) {
                    continue;
                }
                if segundos > 0.0 {
                    som.saindo = true;
                    som.envelope.para(0.0, segundos);
                } else {
                    // Não volta a aparecer adiante, antes de o comando valer.
                    som.saindo = true;
                    som.envelope = Rampa::em(0.0);
                    commands.entity(entidade).despawn();
                }
            }
        }
        if !comecar || audio.arquivo.is_empty() {
            continue;
        }
        let Some(fonte) = estado.fonte(&projeto, &mut console, &audio.arquivo) else {
            continue;
        };
        let mut envelope = Rampa::em(0.0);
        envelope.para(1.0, transicao.unwrap_or(audio.entrada));
        let tem_posicao = audio.espacial && !tipo.e_interface();
        let ouvidos = if tem_posicao {
            audio.ouvidos(&ouvinte, transform.translation)
        } else {
            [1.0, 1.0]
        };
        let volume = audio.volume * volume * envelope.valor * niveis(audio.grupo, &volumes.mesa);
        let tom = (audio.tom * tom).clamp(*TOM.start(), *TOM.end());
        let som = Som {
            dono: Some(objeto),
            na_pausa: false,
            manter_na_troca: false,
            controles: Controles::novos(ouvidos, audio.repetir),
            envelope,
            saindo: false,
            ajustes: audio.clone(),
            posicao: transform.translation,
            tem_posicao,
            volume,
            tom,
        };
        soltar(&mut commands, &mut faixas, fonte, som, false);
    }

    let mut avulsos = sons.iter().filter(|(_, s, _)| s.dono.is_none()).count();
    for (cena, pedido) in std::mem::take(&mut volumes.avulsos.0) {
        // Pedido antes de uma troca de cena: é cortado como os outros.
        if cena != jogo.cenas_trocadas && !pedido.manter_na_troca {
            continue;
        }
        if avulsos >= MAXIMO_DE_AVULSOS {
            continue;
        }
        let Some(fonte) = estado.fonte(&projeto, &mut console, &pedido.arquivo) else {
            continue;
        };
        avulsos += 1;
        let ajustes = Audio {
            arquivo: pedido.arquivo,
            volume: pedido.volume,
            tom: pedido.tom,
            grupo: pedido.grupo,
            ao_iniciar: false,
            ..default()
        };
        let parado = jogo.modo == Modo::Pausado || (jogo.pausa_do_jogo && !pedido.na_pausa);
        let volume = ajustes.volume * niveis(ajustes.grupo, &volumes.mesa);
        let tom = ajustes.tom.clamp(*TOM.start(), *TOM.end());
        let som = Som {
            dono: None,
            na_pausa: pedido.na_pausa,
            manter_na_troca: pedido.manter_na_troca,
            controles: Controles::novos([1.0, 1.0], false),
            envelope: Rampa::em(1.0),
            saindo: false,
            ajustes,
            posicao: Vec3::ZERO,
            tem_posicao: false,
            volume,
            tom,
        };
        soltar(&mut commands, &mut faixas, fonte, som, parado);
    }

    for (entidade, mut som, saida) in &mut sons {
        let mut som_parado = jogo.modo == Modo::Pausado;
        let mut do_dono = None;
        if som.dono.is_none() {
            som_parado |= jogo.pausa_do_jogo && !som.na_pausa;
        } else if let Some((dono, (_, audio, transform, tipo, logica))) =
            som.dono.and_then(|d| Some((d, objetos.get(d).ok()?)))
        {
            som_parado = parado(tipo, logica);
            som.posicao = transform.translation;
            // O arquivo só troca quando o som recomeça.
            let arquivo = std::mem::take(&mut som.ajustes.arquivo);
            som.ajustes = Audio {
                arquivo,
                ..audio.clone()
            };
            do_dono = mundo.estados.get(&dono);
        } else if som.ajustes.repetir {
            // Sem o objeto, o que repete não acabaria nunca.
            commands.entity(entidade).despawn();
            continue;
        }
        if !som_parado {
            som.envelope.avancar(dt);
        }
        let acabou = saida.as_ref().is_some_and(|s| s.empty());
        if acabou || (som.saindo && som.envelope.chegou()) {
            commands.entity(entidade).despawn();
            // Só o fim natural avisa: `parar_som` passa pela saída.
            if acabou
                && !som.saindo
                && let Some(dono) = som.dono.filter(|d| objetos.contains(*d))
            {
                scripts.pedir(Pedido::SomTerminou(dono));
            }
            continue;
        }
        let (volume, tom) =
            do_dono.map_or((1.0, 1.0), |d| (d.volume_do_som.valor, d.tom_do_som.valor));
        som.volume = som.ajustes.volume
            * volume
            * som.envelope.valor
            * niveis(som.ajustes.grupo, &volumes.mesa);
        som.tom = (som.ajustes.tom * tom).clamp(*TOM.start(), *TOM.end());
        let ouvidos = if som.tem_posicao {
            som.ajustes.ouvidos(&ouvinte, som.posicao)
        } else {
            [1.0, 1.0]
        };
        som.controles.definir(ouvidos, som.ajustes.repetir);
        if let Some(mut saida) = saida {
            if som_parado {
                saida.pause();
            } else {
                saida.play();
            }
            saida.set_volume(Volume::Linear(som.volume));
            saida.set_speed(som.tom);
        }
    }
}
