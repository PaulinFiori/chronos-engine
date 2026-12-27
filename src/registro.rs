//! Registro em arquivo do que ajuda a achar um travamento: panics, quadros muito
//! lentos e paradas. Fica em `registro.log`, ao lado das preferências
//! (`CHRONOS_REGISTRO` troca o arquivo).
//!
//! Uma queda dentro do driver de vídeo não passa por aqui: essa o sistema guarda
//! (no Linux, `coredumpctl list`).
//!
//! `CHRONOS_MEDIR=arquivo.csv` anota a cada 5 s o tempo do quadro, os objetos e
//! a memória.

use std::{
    backtrace::Backtrace,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use bevy::{prelude::*, window::PrimaryWindow};

use crate::{
    cena::NaCena,
    config::Preferencias,
    jogo::{Jogo, Modo},
};

/// Acima disto o registro antigo vira `.velho`.
const MAXIMO_DE_BYTES: u64 = 1_000_000;
/// Um quadro que demora mais que isto é anotado.
const QUADRO_LENTO: Duration = Duration::from_millis(250);
/// Sem quadro nenhum por este tempo, o editor está parado.
const PARADO: Duration = Duration::from_secs(5);
/// No começo os shaders compilam e os quadros demoram mesmo.
const AQUECIMENTO: Duration = Duration::from_secs(15);
const INTERVALO_DA_MEDIDA: Duration = Duration::from_secs(5);

pub fn caminho() -> Option<PathBuf> {
    if let Some(caminho) = std::env::var_os("CHRONOS_REGISTRO") {
        return Some(caminho.into());
    }
    Some(Preferencias::caminho()?.with_file_name("registro.log"))
}

/// Data e hora em UTC, `2026-12-26 23:14:05`.
fn agora() -> String {
    let segundos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    data(segundos)
}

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
    if let Some(caminho) = caminho() {
        let linha = format!("{} UTC [{}] {mensagem}", agora(), std::process::id());
        acrescentar(&caminho, &linha);
    }
}

/// Os panics de qualquer thread vão também para o registro.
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
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let linha = status.lines().find(|l| l.starts_with("VmRSS:"))?;
    let kb: u64 = linha.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
}

/// O que a thread que procura paradas lê.
#[derive(Default)]
struct Pulso {
    /// Milissegundos, desde o começo, do último quadro.
    ultimo: AtomicU64,
    focada: AtomicBool,
}

#[derive(Resource)]
struct Registro {
    inicio: Instant,
    pulso: Arc<Pulso>,
    medir: Option<PathBuf>,
}

pub struct RegistroPlugin;

impl Plugin for RegistroPlugin {
    fn build(&self, app: &mut App) {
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
        app.insert_resource(Registro {
            inicio,
            pulso,
            medir,
        })
        .add_systems(First, pulsar)
        .add_systems(Last, (medir_o_quadro, anotar_a_saida));
    }
}

fn pulsar(registro: Res<Registro>, janela: Query<&Window, With<PrimaryWindow>>) {
    let agora = registro.inicio.elapsed().as_millis() as u64;
    registro.pulso.ultimo.store(agora, Ordering::Relaxed);
    let focada = janela.single().is_ok_and(|j| j.focused);
    registro.pulso.focada.store(focada, Ordering::Relaxed);
}

/// Um quadro que nunca termina não se mede de dentro dele.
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

#[allow(clippy::too_many_arguments)]
fn medir_o_quadro(
    registro: Res<Registro>,
    tempo: Res<Time<Real>>,
    jogo: Res<Jogo>,
    objetos: Query<(), With<NaCena>>,
    entidades: Query<Entity>,
    malhas: Option<Res<Assets<Mesh>>>,
    materiais: Option<Res<Assets<StandardMaterial>>>,
    mut medida: Local<Medida>,
) {
    let durou = tempo.delta();
    let modo = match jogo.modo {
        Modo::Editando => "editando",
        Modo::Jogando => "jogando",
        Modo::Pausado => "pausado",
    };
    medida.quadros += 1;
    medida.soma += durou;
    medida.pior = medida.pior.max(durou);
    if durou > QUADRO_LENTO && registro.inicio.elapsed() > AQUECIMENTO {
        medida.lentos += 1;
        medida.pior_lento = medida.pior_lento.max(durou);
    }
    if medida.lentos > 0 && medida.anotado.is_none_or(|q| q.elapsed() > PARADO) {
        anotar(format_args!(
            "quadro lento: {} ms ({} desde o último aviso), {modo}, {} objetos, {} MB",
            medida.pior_lento.as_millis(),
            medida.lentos,
            objetos.iter().count(),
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
            "{},{modo},{},{:.2},{:.2},{},{},{},{},{}",
            registro.inicio.elapsed().as_secs(),
            medida.quadros,
            medida.soma.as_secs_f64() * 1000.0 / f64::from(medida.quadros),
            medida.pior.as_secs_f64() * 1000.0,
            objetos.iter().count(),
            entidades.iter().count(),
            malhas.map_or(0, |a| a.len()),
            materiais.map_or(0, |a| a.len()),
            memoria_mb().unwrap_or(0),
        );
        acrescentar(caminho, &linha);
    }
    medida.quadros = 0;
    medida.soma = Duration::ZERO;
    medida.pior = Duration::ZERO;
}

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
}
