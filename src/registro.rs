//! Registro em arquivo do que ajuda a achar um travamento: panics, quadros muito
//! lentos e paradas. Fica em `registro.log`, ao lado das preferências
//! (`CHRONOS_REGISTRO` troca o arquivo).
//!
//! Uma queda dentro do driver de vídeo não passa por aqui: essa o sistema guarda
//! (no Linux, `coredumpctl list`).
//!
//! `CHRONOS_MEDIR=arquivo.csv` anota a cada 5 s o tempo do quadro, os objetos e
//! a memória.

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use std::{
    backtrace::Backtrace,
    fs,
    io::Write,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use std::{collections::VecDeque, path::Path};

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use bevy::window::PrimaryWindow;
use bevy::{camera::visibility::ViewVisibility, diagnostic::DiagnosticsStore, prelude::*};

use crate::{cena::NaCena, jogo::Jogo};
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use crate::{config::Preferencias, jogo::Modo};

/// Acima disto o registro antigo vira `.velho`.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
const MAXIMO_DE_BYTES: u64 = 1_000_000;
/// Um quadro que demora mais que isto é anotado.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
const QUADRO_LENTO: Duration = Duration::from_millis(250);
/// Sem quadro nenhum por este tempo, o editor está parado.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
const PARADO: Duration = Duration::from_secs(5);
/// No começo os shaders compilam e os quadros demoram mesmo.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
const AQUECIMENTO: Duration = Duration::from_secs(15);
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
const INTERVALO_DA_MEDIDA: Duration = Duration::from_secs(5);

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn caminho() -> Option<PathBuf> {
    if let Some(caminho) = std::env::var_os("CHRONOS_REGISTRO") {
        return Some(caminho.into());
    }
    Some(Preferencias::caminho()?.with_file_name("registro.log"))
}

/// Data e hora em UTC, `2026-12-26 23:14:05`.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn agora() -> String {
    let segundos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    data(segundos)
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn data(segundos: u64) -> String {
    let (dias, resto) = (segundos / 86_400, segundos % 86_400);
    // Do número do dia para ano, mês e dia (algoritmo de Howard Hinnant).
    let z = dias as i64 + 719_468;
    let era = z / 146_097;
    let dia_da_era = z - era * 146_097;
    let ano_da_era =
        (dia_da_era - dia_da_era / 1460 + dia_da_era / 36_524 - dia_da_era / 146_096) / 365;
    let dia_do_ano = dia_da_era - (365 * ano_da_era + ano_da_era / 4 - ano_da_era / 100);
    let mp = (5 * dia_do_ano + 2) / 153;
    let dia = dia_do_ano - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = ano_da_era + era * 400 + i64::from(mes <= 2);
    format!(
        "{ano:04}-{mes:02}-{dia:02} {:02}:{:02}:{:02}",
        resto / 3600,
        resto / 60 % 60,
        resto % 60
    )
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn acrescentar(caminho: &Path, linha: &str) {
    if let Some(pasta) = caminho.parent() {
        let _ = fs::create_dir_all(pasta);
    }
    if fs::metadata(caminho).is_ok_and(|m| m.len() > MAXIMO_DE_BYTES) {
        let _ = fs::rename(caminho, caminho.with_extension("log.velho"));
    }
    if let Ok(mut arquivo) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(caminho)
    {
        let _ = writeln!(arquivo, "{linha}");
    }
}

pub fn anotar(mensagem: impl std::fmt::Display) {
    #[cfg(target_arch = "wasm32")]
    web_sys::console::log_1(&format!("[chronos] {mensagem}").into());
    #[cfg(target_os = "android")]
    info!("[chronos] {mensagem}");
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    if let Some(caminho) = caminho() {
        let linha = format!("{} UTC [{}] {mensagem}", agora(), std::process::id());
        acrescentar(&caminho, &linha);
    }
}

/// Os panics de qualquer thread vão também para o registro.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn anotar_panics() {
    let anterior = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let onde = thread::current().name().unwrap_or("sem nome").to_string();
        anotar(format_args!(
            "PANIC na thread {onde}: {info}\n{}",
            Backtrace::force_capture()
        ));
        anterior(info);
    }));
}

/// Memória residente do processo, em MB. Só no Linux.
pub fn memoria_mb() -> Option<u64> {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    {
        None
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        let status = fs::read_to_string("/proc/self/status").ok()?;
        let linha = status.lines().find(|l| l.starts_with("VmRSS:"))?;
        let kb: u64 = linha.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb / 1024)
    }
}

/// O que a thread que procura paradas lê.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
#[derive(Default)]
struct Pulso {
    /// Milissegundos, desde o começo, do último quadro.
    ultimo: AtomicU64,
    focada: AtomicBool,
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
#[derive(Resource)]
struct Registro {
    inicio: Instant,
    pulso: Arc<Pulso>,
    medir: Option<PathBuf>,
    perfil: Option<PathBuf>,
}

/// Quantos quadros o gráfico do painel Desempenho guarda.
pub const AMOSTRAS_DO_GRAFICO: usize = 180;

/// Métricas ao vivo para o painel Desempenho, o MCP (`estado` e `metricas_graficas`) e `jogo.fps`.
///
/// Diferencia explicitamente valores medidos na CPU, medições reais de GPU
/// (quando timestamp queries estão disponíveis no driver) e estimativas.
#[derive(Resource, Debug, Clone, Default)]
pub struct Desempenho {
    pub historico: VecDeque<f32>,
    /// Buffer reaproveitado para ordenar percentis sem alocar `Vec` por quadro.
    scratch_ord: Vec<f32>,
    pub ultimo_ms: f32,
    pub media_ms: f32,
    pub pior_ms: f32,
    /// Percentil 95 do tempo de quadro no histórico atual (ms).
    pub p95_ms: f32,
    /// Percentil 99 do tempo de quadro no histórico atual (ms).
    pub p99_ms: f32,
    /// 1% low FPS (derivado do percentil 99).
    pub fps_1_low: f32,
    pub fps: f32,
    pub scripts_ms: f32,
    /// Tempo real de renderização na GPU (ms), preenchido SOMENTE via timestamp queries de GPU.
    /// `None` quando indisponível (nunca é preenchido com tempo de CPU).
    pub gpu_ms: Option<f32>,
    /// Tempo de GPU dos passes de sombra (ms), quando disponível via timestamp queries.
    pub sombras_gpu_ms: Option<f32>,
    /// Tempo de GPU dos passes de pós-processamento (ms), quando disponível via timestamp queries.
    pub pos_gpu_ms: Option<f32>,
    /// Tempo de CPU reportado pelos passes de renderização (ms), quando disponível.
    pub render_cpu_ms: Option<f32>,
    pub objetos: usize,
    pub entidades: usize,
    pub malhas: usize,
    pub materiais: usize,
    pub materiais_shader: usize,
    pub imagens: usize,
    /// Malhas com `ViewVisibility` ativa (estimativa superior de draw calls antes de batching).
    pub draw_calls_estimados: usize,
    pub objetos_visiveis: usize,
    pub objetos_descartados: usize,
    pub triangulos_visiveis: usize,
    pub vertices_visiveis: usize,
    /// Memória estimada das texturas carregadas na CPU/GPU (MB).
    pub vram_texturas_estimada_mb: f32,
    /// Memória total de GPU (wgpu não expõe diretamente; `None` quando indisponível).
    pub memoria_gpu_mb: Option<f32>,
    pub luzes_ativas: usize,
    pub luzes_com_sombra: usize,
    pub emissores_ativos: usize,
    pub particulas_vivas: usize,
    pub particulas_cpu: usize,
    pub particulas_gpu: usize,
    pub efeitos_pos_ativos: usize,
    pub memoria_mb: Option<u64>,
    pub pausado: bool,
}

/// Métricas gráficas detalhadas coletadas no quadro.
#[derive(Default, Clone, Copy)]
pub struct MetricasGraficasQuadro {
    pub gpu_ms: Option<f32>,
    pub sombras_gpu_ms: Option<f32>,
    pub pos_gpu_ms: Option<f32>,
    pub render_cpu_ms: Option<f32>,
    pub materiais_shader: usize,
    pub draw_calls_estimados: usize,
    pub objetos_visiveis: usize,
    pub objetos_descartados: usize,
    pub triangulos_visiveis: usize,
    pub vertices_visiveis: usize,
    pub vram_texturas_estimada_mb: f32,
    pub luzes_ativas: usize,
    pub luzes_com_sombra: usize,
    pub emissores_ativos: usize,
    pub particulas_vivas: usize,
    pub particulas_cpu: usize,
    pub particulas_gpu: usize,
    pub efeitos_pos_ativos: usize,
}

/// Métricas de um quadro registradas no painel Desempenho.
pub struct AmostraDoQuadro {
    pub ms: f32,
    pub objetos: usize,
    pub entidades: usize,
    pub malhas: usize,
    pub materiais: usize,
    pub imagens: usize,
    pub memoria_mb: Option<u64>,
    pub graficas: MetricasGraficasQuadro,
}

fn percentil(ordenado: &[f32], p: f32) -> f32 {
    if ordenado.is_empty() {
        return 0.0;
    }
    let idx = ((ordenado.len() - 1) as f32 * p).round() as usize;
    ordenado[idx.min(ordenado.len() - 1)]
}

impl Desempenho {
    pub fn registrar_quadro(&mut self, amostra: AmostraDoQuadro) {
        let AmostraDoQuadro {
            ms,
            objetos,
            entidades,
            malhas,
            materiais,
            imagens,
            memoria_mb,
            graficas,
        } = amostra;
        if self.pausado {
            return;
        }
        let ms = ms.clamp(0.0, 5000.0);
        self.ultimo_ms = ms;
        if self.historico.len() >= AMOSTRAS_DO_GRAFICO {
            self.historico.pop_front();
        }
        self.historico.push_back(ms);
        let soma: f32 = self.historico.iter().sum();
        self.media_ms = soma / self.historico.len().max(1) as f32;
        self.pior_ms = self.pior_ms.max(ms);
        self.scratch_ord.clear();
        self.scratch_ord.extend(self.historico.iter().copied());
        self.scratch_ord.sort_by(f32::total_cmp);
        self.p95_ms = percentil(&self.scratch_ord, 0.95);
        self.p99_ms = percentil(&self.scratch_ord, 0.99);
        self.fps_1_low = if self.p99_ms > 0.01 {
            1000.0 / self.p99_ms
        } else {
            0.0
        };
        self.fps = if self.media_ms > 0.01 {
            1000.0 / self.media_ms
        } else {
            0.0
        };
        self.objetos = objetos;
        self.entidades = entidades;
        self.malhas = malhas;
        self.materiais = materiais;
        self.materiais_shader = graficas.materiais_shader;
        self.imagens = imagens;
        self.memoria_mb = memoria_mb;
        self.gpu_ms = graficas.gpu_ms;
        self.sombras_gpu_ms = graficas.sombras_gpu_ms;
        self.pos_gpu_ms = graficas.pos_gpu_ms;
        self.render_cpu_ms = graficas.render_cpu_ms;
        self.draw_calls_estimados = graficas.draw_calls_estimados;
        self.objetos_visiveis = graficas.objetos_visiveis;
        self.objetos_descartados = graficas.objetos_descartados;
        self.triangulos_visiveis = graficas.triangulos_visiveis;
        self.vertices_visiveis = graficas.vertices_visiveis;
        self.vram_texturas_estimada_mb = graficas.vram_texturas_estimada_mb;
        self.luzes_ativas = graficas.luzes_ativas;
        self.luzes_com_sombra = graficas.luzes_com_sombra;
        self.emissores_ativos = graficas.emissores_ativos;
        self.particulas_vivas = graficas.particulas_vivas;
        self.particulas_cpu = graficas.particulas_cpu;
        self.particulas_gpu = graficas.particulas_gpu;
        self.efeitos_pos_ativos = graficas.efeitos_pos_ativos;
    }

    pub fn limpar_picos(&mut self) {
        self.pior_ms = self.historico.iter().copied().fold(0.0_f32, f32::max);
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    pub fn exportar_csv(&self, caminho: &Path) -> Result<(), String> {
        let mut saida = String::from("quadro,ms,fps\n");
        for (i, &ms) in self.historico.iter().enumerate() {
            let fps = if ms > 0.01 { 1000.0 / ms } else { 0.0 };
            saida.push_str(&format!("{},{ms:.3},{fps:.1}\n", i + 1));
        }
        fs::write(caminho, saida).map_err(|e| e.to_string())
    }
}

pub struct RegistroPlugin;

impl Plugin for RegistroPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        {
            anotar(concat!("abriu, versão ", env!("CARGO_PKG_VERSION")));
            app.init_resource::<Desempenho>()
                .add_systems(Last, medir_o_quadro_simples);
        }
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        {
            anotar_panics();
            anotar(concat!("abriu, versão ", env!("CARGO_PKG_VERSION")));
            let inicio = Instant::now();
            let pulso = Arc::new(Pulso::default());
            vigiar_paradas(inicio, pulso.clone());
            let medir = std::env::var_os("CHRONOS_MEDIR").map(PathBuf::from);
            let perfil = std::env::var_os("CHRONOS_PERFIL").map(PathBuf::from);
            if let Some(caminho) = &medir {
                let _ = fs::write(
                    caminho,
                    "segundos,modo,quadros,media_ms,pior_ms,objetos,entidades,malhas,materiais,memoria_mb\n",
                );
            }
            app.init_resource::<Desempenho>()
                .insert_resource(Registro {
                    inicio,
                    pulso,
                    medir,
                    perfil,
                })
                .add_systems(First, pulsar)
                .add_systems(Last, (medir_o_quadro, anotar_a_saida));
        }
    }
}

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
#[allow(clippy::too_many_arguments)]
fn medir_o_quadro_simples(
    tempo: Res<Time<Real>>,
    jogo: Res<Jogo>,
    objetos: Query<(), With<NaCena>>,
    entidades: Query<Entity>,
    malhas: Option<Res<Assets<Mesh>>>,
    materiais: Option<Res<Assets<StandardMaterial>>>,
    imagens: Option<Res<Assets<Image>>>,
    mut desempenho: ResMut<Desempenho>,
) {
    desempenho.registrar_quadro(AmostraDoQuadro {
        ms: tempo.delta().as_secs_f32() * 1000.0,
        objetos: objetos.iter().count(),
        entidades: entidades.iter().count(),
        malhas: malhas.as_deref().map_or(0, Assets::len),
        materiais: materiais.as_deref().map_or(0, Assets::len),
        imagens: imagens.as_deref().map_or(0, Assets::len),
        memoria_mb: None,
        graficas: MetricasGraficasQuadro::default(),
    });
    if !jogo.rodando() {
        desempenho.scripts_ms = 0.0;
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn pulsar(registro: Res<Registro>, janela: Query<&Window, With<PrimaryWindow>>) {
    let agora = registro.inicio.elapsed().as_millis() as u64;
    registro.pulso.ultimo.store(agora, Ordering::Relaxed);
    let focada = janela.single().is_ok_and(|j| j.focused);
    registro.pulso.focada.store(focada, Ordering::Relaxed);
}

/// Um quadro que nunca termina não se mede de dentro dele.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn vigiar_paradas(inicio: Instant, pulso: Arc<Pulso>) {
    let _ = thread::Builder::new()
        .name("registro".into())
        .spawn(move || {
            let mut parado_desde = None;
            loop {
                thread::sleep(Duration::from_secs(1));
                let ultimo = Duration::from_millis(pulso.ultimo.load(Ordering::Relaxed));
                let sem_quadro = inicio.elapsed().saturating_sub(ultimo);
                match parado_desde {
                    None if sem_quadro > PARADO && inicio.elapsed() > AQUECIMENTO => {
                        // Uma janela escondida também para de desenhar no Wayland.
                        anotar(format_args!(
                            "PARADO: {} s sem quadro (janela em foco no último: {}), {} MB",
                            sem_quadro.as_secs(),
                            pulso.focada.load(Ordering::Relaxed),
                            memoria_mb().unwrap_or(0),
                        ));
                        parado_desde = Some(ultimo);
                    }
                    Some(antes) if ultimo > antes => {
                        let durou = ultimo.saturating_sub(antes).as_secs();
                        anotar(format_args!("voltou depois de {durou} s parado"));
                        parado_desde = None;
                    }
                    _ => {}
                }
            }
        });
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
#[derive(Default)]
struct Medida {
    quadros: u32,
    soma: Duration,
    pior: Duration,
    /// Quadros lentos ainda não anotados, para não encher o arquivo.
    lentos: u32,
    pior_lento: Duration,
    anotado: Option<Instant>,
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
#[derive(bevy::ecs::system::SystemParam)]
struct ColetaGrafica<'w, 's> {
    diagnosticos: Option<Res<'w, DiagnosticsStore>>,
    materiais_shader: Option<Res<'w, Assets<crate::visual::shader::ComShader>>>,
    malhas_visiveis: Query<'w, 's, (&'static Mesh3d, &'static ViewVisibility)>,
    luzes_sol: Query<'w, 's, &'static DirectionalLight>,
    luzes_ponto: Query<'w, 's, &'static PointLight>,
    luzes_holofote: Query<'w, 's, &'static SpotLight>,
    emissores: Option<Res<'w, crate::particulas::Emissores>>,
    particulas_gpu: Option<Res<'w, crate::particulas::ContagemParticulasGpu>>,
    pilhas_pos: Query<'w, 's, &'static crate::visual::PilhaDePos>,
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
const JANELA_DIAGNOSTICO_ATIVO: Duration = Duration::from_secs(1);

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn coletar_metricas_graficas(
    coleta: &ColetaGrafica,
    malhas: Option<&Assets<Mesh>>,
    vram_texturas_mb: f32,
) -> MetricasGraficasQuadro {
    let mut g = MetricasGraficasQuadro {
        materiais_shader: coleta.materiais_shader.as_deref().map_or(0, Assets::len),
        vram_texturas_estimada_mb: vram_texturas_mb,
        ..default()
    };
    if let Some(store) = coleta.diagnosticos.as_deref() {
        let mut soma_gpu = 0.0_f64;
        let mut tem_gpu = false;
        let mut soma_sombras = 0.0_f64;
        let mut tem_sombras = false;
        let mut soma_pos = 0.0_f64;
        let mut tem_pos = false;
        let mut soma_cpu = 0.0_f64;
        let mut tem_cpu = false;
        for d in store.iter() {
            let p = d.path().as_str();
            // Ignora passes one-shot antigos que não executaram no último segundo.
            let Some(m) = d.measurement() else {
                continue;
            };
            if m.time.elapsed() > JANELA_DIAGNOSTICO_ATIVO {
                continue;
            }
            let Some(v) = d.smoothed() else {
                continue;
            };
            if p.ends_with("/elapsed_gpu") {
                soma_gpu += v;
                tem_gpu = true;
                if p.contains("shadow") {
                    soma_sombras += v;
                    tem_sombras = true;
                }
                if p.contains("bloom")
                    || p.contains("tonemapping")
                    || p.contains("post_process")
                    || p.contains("chronos_pos")
                    || p.contains("chronos_neblina")
                {
                    soma_pos += v;
                    tem_pos = true;
                }
            } else if p.starts_with("render/") && p.ends_with("/elapsed_cpu") {
                soma_cpu += v;
                tem_cpu = true;
            }
        }
        if tem_gpu {
            g.gpu_ms = Some(soma_gpu as f32);
        }
        if tem_sombras {
            g.sombras_gpu_ms = Some(soma_sombras as f32);
        }
        if tem_pos {
            g.pos_gpu_ms = Some(soma_pos as f32);
        }
        if tem_cpu {
            g.render_cpu_ms = Some(soma_cpu as f32);
        }
    }
    for (mesh_h, vis) in &coleta.malhas_visiveis {
        if vis.get() {
            g.objetos_visiveis += 1;
            g.draw_calls_estimados += 1;
            if let Some(m) = malhas.and_then(|ms| ms.get(&mesh_h.0)) {
                g.vertices_visiveis += m.count_vertices();
                let tris = match m.indices() {
                    Some(idx) => idx.len() / 3,
                    None => m.count_vertices() / 3,
                };
                g.triangulos_visiveis += tris;
            }
        } else {
            g.objetos_descartados += 1;
        }
    }
    for l in &coleta.luzes_sol {
        if l.illuminance > 0.0 {
            g.luzes_ativas += 1;
            if l.shadow_maps_enabled {
                g.luzes_com_sombra += 1;
            }
        }
    }
    for l in &coleta.luzes_ponto {
        if l.intensity > 0.0 {
            g.luzes_ativas += 1;
            if l.shadow_maps_enabled {
                g.luzes_com_sombra += 1;
            }
        }
    }
    for l in &coleta.luzes_holofote {
        if l.intensity > 0.0 {
            g.luzes_ativas += 1;
            if l.shadow_maps_enabled {
                g.luzes_com_sombra += 1;
            }
        }
    }
    if let Some(ems) = coleta.emissores.as_deref() {
        for em in ems.0.values() {
            let mut contar = |e: &crate::particulas::Emissor| {
                if !e.particulas.is_empty() {
                    g.emissores_ativos += 1;
                    g.particulas_cpu += e.particulas.len();
                }
            };
            contar(em);
            for outro in &em.outros {
                contar(outro);
            }
        }
    }
    if let Some(gpu) = coleta.particulas_gpu.as_deref() {
        g.emissores_ativos += gpu.emissores;
        g.particulas_gpu += gpu.ativas;
    }
    g.particulas_vivas = g.particulas_cpu + g.particulas_gpu;
    g.efeitos_pos_ativos = coleta
        .pilhas_pos
        .iter()
        .map(|p| p.efeitos.len())
        .max()
        .unwrap_or(0);
    g
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
#[allow(clippy::too_many_arguments)]
fn medir_o_quadro(
    registro: Res<Registro>,
    tempo: Res<Time<Real>>,
    jogo: Res<Jogo>,
    objetos: Query<(), With<NaCena>>,
    entidades: Query<Entity>,
    malhas: Option<Res<Assets<Mesh>>>,
    materiais: Option<Res<Assets<StandardMaterial>>>,
    imagens: Option<Res<Assets<Image>>>,
    coleta: ColetaGrafica,
    mut desempenho: ResMut<Desempenho>,
    mut medida: Local<Medida>,
    mut vram_cache: Local<(bool, f32)>,
) {
    let durou = tempo.delta();
    let modo = match jogo.modo {
        Modo::Editando => "editando",
        Modo::Jogando => "jogando",
        Modo::Pausado => "pausado",
    };
    let n_obj = objetos.iter().count();
    let n_ent = entidades.iter().count();
    let n_malhas = malhas.as_deref().map_or(0, Assets::len);
    let n_mat = materiais.as_deref().map_or(0, Assets::len);
    let n_img = imagens.as_deref().map_or(0, Assets::len);
    // Só recalcula a estimativa de VRAM de texturas quando `Assets<Image>` mudar.
    if let Some(imgs) = imagens.as_ref()
        && (!vram_cache.0 || imgs.is_changed())
    {
        let bytes: usize = imgs
            .iter()
            .map(|(_, img)| img.data.as_ref().map_or(0, Vec::len))
            .sum();
        *vram_cache = (true, bytes as f32 / (1024.0 * 1024.0));
    }
    // Lê `/proc/self/status` a cada 15 quadros para não gastar IO à toa.
    let mem = if medida.quadros.is_multiple_of(15) {
        memoria_mb()
    } else {
        desempenho.memoria_mb
    };
    let graficas = coletar_metricas_graficas(&coleta, malhas.as_deref(), vram_cache.1);
    desempenho.registrar_quadro(AmostraDoQuadro {
        ms: durou.as_secs_f32() * 1000.0,
        objetos: n_obj,
        entidades: n_ent,
        malhas: n_malhas,
        materiais: n_mat,
        imagens: n_img,
        memoria_mb: mem,
        graficas,
    });
    if !jogo.rodando() {
        desempenho.scripts_ms = 0.0;
    }
    medida.quadros += 1;
    medida.soma += durou;
    medida.pior = medida.pior.max(durou);
    if durou > QUADRO_LENTO && registro.inicio.elapsed() > AQUECIMENTO {
        medida.lentos += 1;
        medida.pior_lento = medida.pior_lento.max(durou);
    }
    if medida.lentos > 0 && medida.anotado.is_none_or(|q| q.elapsed() > PARADO) {
        anotar(format_args!(
            "quadro lento: {} ms ({} desde o último aviso), {modo}, {n_obj} objetos, {} MB",
            medida.pior_lento.as_millis(),
            medida.lentos,
            memoria_mb().unwrap_or(0),
        ));
        medida.lentos = 0;
        medida.pior_lento = Duration::ZERO;
        medida.anotado = Some(Instant::now());
    }
    if medida.soma < INTERVALO_DA_MEDIDA {
        return;
    }
    if let Some(caminho) = &registro.medir {
        let linha = format!(
            "{},{modo},{},{:.2},{:.2},{n_obj},{n_ent},{n_malhas},{n_mat},{}",
            registro.inicio.elapsed().as_secs(),
            medida.quadros,
            medida.soma.as_secs_f64() * 1000.0 / f64::from(medida.quadros),
            medida.pior.as_secs_f64() * 1000.0,
            memoria_mb().unwrap_or(0),
        );
        acrescentar(caminho, &linha);
    }
    medida.quadros = 0;
    medida.soma = Duration::ZERO;
    medida.pior = Duration::ZERO;
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn anotar_a_saida(
    mut saidas: MessageReader<AppExit>,
    registro: Res<Registro>,
    desempenho: Res<Desempenho>,
    diagnosticos: Option<Res<DiagnosticsStore>>,
) {
    for saida in saidas.read() {
        anotar(format_args!("fechando ({saida:?})"));
        if let Some(caminho) = &registro.perfil {
            gravar_perfil(caminho, &desempenho, diagnosticos.as_deref());
        }
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn gravar_perfil(caminho: &Path, d: &Desempenho, store: Option<&DiagnosticsStore>) {
    let mut passes = serde_json::Map::new();
    if let Some(store) = store {
        let mut entradas: Vec<(&str, f64)> = store
            .iter()
            .filter_map(|diag| {
                let p = diag.path().as_str();
                if p.starts_with("render/")
                    && diag
                        .measurement()
                        .is_some_and(|m| m.time.elapsed() <= JANELA_DIAGNOSTICO_ATIVO)
                {
                    diag.smoothed().map(|v| (p, v))
                } else {
                    None
                }
            })
            .collect();
        entradas.sort_by(|a, b| a.0.cmp(b.0));
        for (k, v) in entradas {
            passes.insert(k.to_string(), serde_json::json!(v));
        }
    }
    let json = serde_json::json!({
        "fps": d.fps,
        "fps_1_low": d.fps_1_low,
        "ultimo_ms": d.ultimo_ms,
        "media_ms": d.media_ms,
        "p95_ms": d.p95_ms,
        "p99_ms": d.p99_ms,
        "pior_ms": d.pior_ms,
        "scripts_ms": d.scripts_ms,
        "render_cpu_ms": d.render_cpu_ms,
        "gpu_ms": d.gpu_ms,
        "sombras_gpu_ms": d.sombras_gpu_ms,
        "pos_gpu_ms": d.pos_gpu_ms,
        "objetos": d.objetos,
        "entidades": d.entidades,
        "malhas": d.malhas,
        "materiais": d.materiais,
        "materiais_shader": d.materiais_shader,
        "imagens": d.imagens,
        "draw_calls_estimados": d.draw_calls_estimados,
        "objetos_visiveis": d.objetos_visiveis,
        "objetos_descartados": d.objetos_descartados,
        "triangulos_visiveis": d.triangulos_visiveis,
        "vertices_visiveis": d.vertices_visiveis,
        "vram_texturas_estimada_mb": d.vram_texturas_estimada_mb,
        "memoria_mb": d.memoria_mb,
        "luzes_ativas": d.luzes_ativas,
        "luzes_com_sombra": d.luzes_com_sombra,
        "emissores_ativos": d.emissores_ativos,
        "particulas_vivas": d.particulas_vivas,
        "particulas_cpu": d.particulas_cpu,
        "particulas_gpu": d.particulas_gpu,
        "efeitos_pos_ativos": d.efeitos_pos_ativos,
        "passes_render": passes,
    });
    if let Some(pasta) = caminho.parent() {
        let _ = fs::create_dir_all(pasta);
    }
    if let Ok(texto) = serde_json::to_string_pretty(&json) {
        let _ = fs::write(caminho, texto);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_data_e_o_arquivo_que_nao_cresce_sem_fim() {
        assert_eq!(data(0), "1970-01-01 00:00:00");
        assert_eq!(data(1_798_329_600 + 3_661), "2026-12-27 01:01:01");

        let pasta = std::env::temp_dir().join(format!("chronos-registro-{}", std::process::id()));
        let caminho = pasta.join("registro.log");
        acrescentar(&caminho, "um");
        acrescentar(&caminho, "dois");
        assert_eq!(fs::read_to_string(&caminho).unwrap(), "um\ndois\n");
        fs::write(&caminho, "x".repeat(MAXIMO_DE_BYTES as usize + 1)).unwrap();
        acrescentar(&caminho, "novo");
        assert_eq!(fs::read_to_string(&caminho).unwrap(), "novo\n");
        assert!(caminho.with_extension("log.velho").is_file());
        fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn desempenho_calcula_media_fps_picos_e_exporta_csv() {
        let mut d = Desempenho::default();
        let amostra = |ms| AmostraDoQuadro {
            ms,
            objetos: 5,
            entidades: 20,
            malhas: 3,
            materiais: 2,
            imagens: 1,
            memoria_mb: Some(128),
            graficas: MetricasGraficasQuadro::default(),
        };
        d.registrar_quadro(amostra(10.0));
        d.registrar_quadro(amostra(20.0));
        assert!((d.media_ms - 15.0).abs() < 1e-3);
        assert!((d.pior_ms - 20.0).abs() < 1e-3);
        assert!((d.p95_ms - 20.0).abs() < 1e-3);
        assert!((d.fps_1_low - 50.0).abs() < 1e-1);
        assert!(d.gpu_ms.is_none());
        assert!((d.fps - (1000.0 / 15.0)).abs() < 1e-1);
        d.pausado = true;
        d.registrar_quadro(amostra(50.0));
        assert_eq!(d.historico.len(), 2);

        let csv = std::env::temp_dir().join(format!("chronos-perf-{}.csv", std::process::id()));
        d.exportar_csv(&csv).unwrap();
        let texto = fs::read_to_string(&csv).unwrap();
        assert!(texto.starts_with("quadro,ms,fps\n1,10.000,"));
        fs::remove_file(csv).unwrap();
    }
}
