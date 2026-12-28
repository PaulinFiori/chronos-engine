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

use bevy::prelude::*;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use bevy::window::PrimaryWindow;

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
}

/// Quantos quadros o gráfico do painel Desempenho guarda.
pub const AMOSTRAS_DO_GRAFICO: usize = 180;

/// Métricas ao vivo para o painel Desempenho, o MCP (`estado`) e `jogo.fps`.
#[derive(Resource, Debug, Clone, Default)]
pub struct Desempenho {
    pub historico: VecDeque<f32>,
    pub ultimo_ms: f32,
    pub media_ms: f32,
    pub pior_ms: f32,
    pub fps: f32,
    pub scripts_ms: f32,
    pub objetos: usize,
    pub entidades: usize,
    pub malhas: usize,
    pub materiais: usize,
    pub imagens: usize,
    pub memoria_mb: Option<u64>,
    pub pausado: bool,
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
        self.fps = if self.media_ms > 0.01 {
            1000.0 / self.media_ms
        } else {
            0.0
        };
        self.objetos = objetos;
        self.entidades = entidades;
        self.malhas = malhas;
        self.materiais = materiais;
        self.imagens = imagens;
        self.memoria_mb = memoria_mb;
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
    mut desempenho: ResMut<Desempenho>,
    mut medida: Local<Medida>,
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
    // Lê `/proc/self/status` a cada 15 quadros para não gastar IO à toa.
    let mem = if medida.quadros.is_multiple_of(15) {
        memoria_mb()
    } else {
        desempenho.memoria_mb
    };
    desempenho.registrar_quadro(AmostraDoQuadro {
        ms: durou.as_secs_f32() * 1000.0,
        objetos: n_obj,
        entidades: n_ent,
        malhas: n_malhas,
        materiais: n_mat,
        imagens: n_img,
        memoria_mb: mem,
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
fn anotar_a_saida(mut saidas: MessageReader<AppExit>) {
    for saida in saidas.read() {
        anotar(format_args!("fechando ({saida:?})"));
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
        };
        d.registrar_quadro(amostra(10.0));
        d.registrar_quadro(amostra(20.0));
        assert!((d.media_ms - 15.0).abs() < 1e-3);
        assert!((d.pior_ms - 20.0).abs() < 1e-3);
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
