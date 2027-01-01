//! Fontes da interface do jogo: conferência dos arquivos, cache compartilhado,
//! herança da fonte do projeto e recarga quando o arquivo muda.
//!
//! Uma referência (`tipografia`) é um caminho relativo a `assets/`, vazia para
//! herdar, ou [`EMBUTIDA`] para a Noto Sans da engine. Nada aqui usa as fontes
//! instaladas no sistema, e a fonte do editor não muda.

use std::{
    collections::HashMap,
    path::{Component, Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{Duration, SystemTime},
};

use bevy::{prelude::*, text::FontSource};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    attribute::Style,
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlinePen},
    string::StringId,
};

use crate::{console::Console, projeto::Projeto};

/// Referência que pede a Noto Sans da engine, mesmo com outra fonte no projeto.
pub const EMBUTIDA: &str = "embutida";
/// A fonte incorporada: o padrão e a reserva dos caracteres que faltam.
pub const BYTES_EMBUTIDA: &[u8] = include_bytes!("../fontes/NotoSans-Regular.ttf");
const MAXIMO: usize = 32 * 1024 * 1024;
const INTERVALO: Duration = Duration::from_millis(500);

/// O que o arquivo diz de si.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub familia: String,
    /// "Regular", "Bold Italic"…
    pub variante: String,
    pub peso: u16,
    pub italico: bool,
}

pub fn e_extensao_de_fonte(caminho: &Path) -> bool {
    caminho
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"))
}

struct Nada;

impl OutlinePen for Nada {
    fn move_to(&mut self, _: f32, _: f32) {}
    fn line_to(&mut self, _: f32, _: f32) {}
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
    fn close(&mut self) {}
}

/// As tabelas declaradas cabem no arquivo? Pega o arquivo pela metade.
fn conferir_tabelas(bytes: &[u8]) -> Result<(), String> {
    let cortado = || "o arquivo está incompleto ou corrompido".to_string();
    let numero = |i: usize| -> Option<u32> {
        Some(u32::from_be_bytes(bytes.get(i..i + 4)?.try_into().ok()?))
    };
    let quantas = usize::from(u16::from_be_bytes(
        bytes.get(4..6).ok_or_else(cortado)?.try_into().unwrap(),
    ));
    for i in 0..quantas {
        let registro = 12 + i * 16;
        let inicio = numero(registro + 8).ok_or_else(cortado)?;
        let tamanho = numero(registro + 12).ok_or_else(cortado)?;
        if u64::from(inicio) + u64::from(tamanho) > bytes.len() as u64 {
            return Err(cortado());
        }
    }
    Ok(())
}

/// Confere se é uma fonte TrueType ou OpenType utilizável e lê os nomes.
pub fn examinar(bytes: &[u8]) -> Result<Info, String> {
    if bytes.len() > MAXIMO {
        return Err("a fonte passa de 32 MiB".into());
    }
    match bytes.get(..4) {
        Some([0, 1, 0, 0] | b"OTTO" | b"true") => {}
        Some(b"ttcf") => return Err("coleções (.ttc) não são aceitas: use um .ttf ou .otf".into()),
        Some(b"wOFF" | b"wOF2") => {
            return Err("WOFF é fonte da Web: use o .ttf ou .otf".into());
        }
        _ => return Err("não é uma fonte TrueType (.ttf) nem OpenType (.otf)".into()),
    }
    conferir_tabelas(bytes)?;
    let fonte = FontRef::new(bytes).map_err(|e| format!("fonte inválida: {e}"))?;
    if fonte.charmap().mappings().next().is_none() {
        return Err("a fonte não mapeia nenhum caractere".into());
    }
    let contornos = fonte.outline_glyphs();
    let mut desenhados = 0;
    for glifo in 0..512u32 {
        let Some(contorno) = contornos.get(GlyphId::new(glifo)) else {
            continue;
        };
        contorno
            .draw(
                DrawSettings::unhinted(Size::new(16.0), LocationRef::default()),
                &mut Nada,
            )
            .map_err(|e| format!("glifo {glifo} corrompido: {e}"))?;
        desenhados += 1;
    }
    if desenhados == 0 && fonte.bitmap_strikes().is_empty() {
        return Err("a fonte não tem desenhos de glifos".into());
    }
    let nome = |ids: [StringId; 2]| {
        ids.into_iter().find_map(|id| {
            let texto = fonte.localized_strings(id).english_or_first()?.to_string();
            (!texto.trim().is_empty()).then_some(texto)
        })
    };
    let atributos = fonte.attributes();
    let italico = atributos.style != Style::Normal;
    Ok(Info {
        familia: nome([StringId::TYPOGRAPHIC_FAMILY_NAME, StringId::FAMILY_NAME])
            .unwrap_or_else(|| "Sem nome".into()),
        variante: nome([
            StringId::TYPOGRAPHIC_SUBFAMILY_NAME,
            StringId::SUBFAMILY_NAME,
        ])
        .unwrap_or_else(|| "Regular".into()),
        peso: atributos.weight.value() as u16,
        italico,
    })
}

fn marca(caminho: &Path) -> Option<(u64, Option<SystemTime>)> {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    {
        crate::arquivos::existe_arquivo(caminho).then_some((0, None))
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        let dados = std::fs::metadata(caminho).ok()?;
        dados
            .is_file()
            .then(|| (dados.len(), dados.modified().ok()))
    }
}

type Lidas = HashMap<PathBuf, ((u64, Option<SystemTime>), Result<Info, String>)>;

static LIDAS: LazyLock<Mutex<Lidas>> = LazyLock::new(Mutex::default);

/// [`examinar`] de um arquivo, relido só quando ele muda (o Inspetor pergunta
/// a cada quadro).
pub fn info(caminho: &Path) -> Result<Info, String> {
    let Some(agora) = marca(caminho) else {
        return Err("arquivo não encontrado".into());
    };
    let mut lidas = LIDAS.lock().map_err(|e| e.to_string())?;
    if let Some((antes, resultado)) = lidas.get(caminho)
        && *antes == agora
    {
        return resultado.clone();
    }
    let resultado = crate::arquivos::ler_bytes(caminho)
        .map_err(|e| e.to_string())
        .and_then(|b| examinar(&b));
    lidas.insert(caminho.to_path_buf(), (agora, resultado.clone()));
    resultado
}

/// O caminho de uma referência, se ela não sai de `assets/`.
pub fn caminho_de(raiz: &Path, referencia: &str) -> Result<PathBuf, String> {
    let relativo = Path::new(referencia);
    if !relativo
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err("o caminho da fonte precisa ficar dentro de assets/".into());
    }
    if !e_extensao_de_fonte(relativo) {
        return Err("a fonte precisa ser um arquivo .ttf ou .otf".into());
    }
    Ok(raiz.join(relativo))
}

/// Vazia, [`EMBUTIDA`] ou um arquivo de fonte válido do projeto.
pub fn conferir_referencia(raiz: &Path, referencia: &str) -> Result<(), String> {
    if referencia.is_empty() || referencia == EMBUTIDA {
        return Ok(());
    }
    let caminho = caminho_de(raiz, referencia)?;
    info(&caminho)
        .map(drop)
        .map_err(|e| format!("fonte {referencia}: {e}"))
}

struct Entrada {
    marca: Option<(u64, Option<SystemTime>)>,
    /// A última leitura boa.
    handle: Option<Handle<Font>>,
}

/// As fontes carregadas, um handle por arquivo.
#[derive(Resource, Default)]
pub struct FontesDoJogo {
    embutida: Handle<Font>,
    entradas: HashMap<String, Entrada>,
    /// O que ainda não foi ao Console.
    avisos: Vec<String>,
}

impl FontesDoJogo {
    pub fn nova(fontes: &mut Assets<Font>) -> Self {
        Self {
            embutida: fontes.add(Font::from_bytes(BYTES_EMBUTIDA.to_vec())),
            ..default()
        }
    }

    /// Lê (ou relê) o arquivo. Um que não abre mantém o handle anterior; um
    /// excluído o perde.
    fn carregar(
        &mut self,
        raiz: &Path,
        referencia: &str,
        fontes: &mut Assets<Font>,
        marca_atual: Option<(u64, Option<SystemTime>)>,
    ) {
        let antes = self.entradas.remove(referencia).and_then(|e| e.handle);
        let lido = caminho_de(raiz, referencia).and_then(|caminho| {
            let bytes = crate::arquivos::ler_bytes(&caminho)
                .map_err(|_| "arquivo não encontrado".to_string())?;
            examinar(&bytes)?;
            Ok(bytes)
        });
        let handle = match lido {
            Ok(bytes) => {
                let igual = antes
                    .as_ref()
                    .and_then(|h| fontes.get(h))
                    .is_some_and(|f| f.data.data() == bytes.as_slice());
                if igual {
                    antes
                } else {
                    // Um handle novo: o Bevy não relê um asset que mudou.
                    if let Some(velho) = &antes {
                        fontes.remove(velho.id());
                        self.avisos.push(format!("Fonte relida: {referencia}"));
                    }
                    Some(fontes.add(Font::from_bytes(bytes)))
                }
            }
            Err(erro) if marca_atual.is_some() && antes.is_some() => {
                self.avisos.push(format!(
                    "Aviso: fonte {referencia}: {erro}; mantive a anterior."
                ));
                antes
            }
            Err(erro) => {
                if let Some(velho) = &antes {
                    fontes.remove(velho.id());
                }
                self.avisos.push(format!(
                    "Aviso: fonte {referencia}: {erro}; usando a fonte reserva."
                ));
                None
            }
        };
        self.entradas.insert(
            referencia.to_string(),
            Entrada {
                marca: marca_atual,
                handle,
            },
        );
    }

    fn handle(
        &mut self,
        raiz: &Path,
        referencia: &str,
        fontes: &mut Assets<Font>,
    ) -> Option<Handle<Font>> {
        if referencia.is_empty() {
            return None;
        }
        if referencia == EMBUTIDA {
            return Some(self.embutida.clone());
        }
        if !self.entradas.contains_key(referencia) {
            let agora = caminho_de(raiz, referencia).ok().and_then(|c| marca(&c));
            self.carregar(raiz, referencia, fontes, agora);
        }
        self.entradas.get(referencia)?.handle.clone()
    }

    /// As fontes a tentar, em ordem: a do elemento, a do projeto e a da engine.
    /// A primeira que tiver o caractere o desenha.
    pub fn cadeia(
        &mut self,
        raiz: &Path,
        propria: &str,
        padrao: &str,
        fontes: &mut Assets<Font>,
    ) -> Vec<Handle<Font>> {
        let mut cadeia = Vec::with_capacity(3);
        // Quem pede a da engine não passa pela do projeto.
        let padrao = if propria == EMBUTIDA { "" } else { padrao };
        for referencia in [propria, padrao, EMBUTIDA] {
            if let Some(handle) = self.handle(raiz, referencia, fontes)
                && !cadeia.contains(&handle)
            {
                cadeia.push(handle);
            }
        }
        cadeia
    }

    /// Relê o que mudou no disco.
    pub fn reler(&mut self, raiz: &Path, fontes: &mut Assets<Font>) {
        let mudadas: Vec<_> = self
            .entradas
            .iter()
            .filter_map(|(referencia, entrada)| {
                let agora = caminho_de(raiz, referencia).ok().and_then(|c| marca(&c));
                (agora != entrada.marca).then(|| (referencia.clone(), agora))
            })
            .collect();
        for (referencia, agora) in mudadas {
            self.carregar(raiz, &referencia, fontes, agora);
        }
    }

    pub fn tirar_avisos(&mut self) -> Vec<String> {
        std::mem::take(&mut self.avisos)
    }
}

/// A fonte de um texto a partir da cadeia.
pub fn fonte_do_texto(cadeia: &[Handle<Font>], reserva: &Handle<Font>) -> FontSource {
    match cadeia {
        [] => FontSource::Handle(reserva.clone()),
        [uma] => FontSource::Handle(uma.clone()),
        varias => FontSource::List(varias.iter().cloned().map(FontSource::Handle).collect()),
    }
}

fn preparar(mut commands: Commands, mut fontes: ResMut<Assets<Font>>) {
    commands.insert_resource(FontesDoJogo::nova(&mut fontes));
}

fn vigiar(
    projeto: Option<Res<Projeto>>,
    tempo: Res<Time<Real>>,
    mut espera: Local<Duration>,
    mut cache: ResMut<FontesDoJogo>,
    mut fontes: ResMut<Assets<Font>>,
    mut console: Option<ResMut<Console>>,
) {
    *espera += tempo.delta();
    if let Some(projeto) = projeto
        && *espera >= INTERVALO
    {
        *espera = Duration::ZERO;
        cache.reler(&projeto.raiz, &mut fontes);
    }
    if let Some(console) = console.as_mut() {
        for aviso in cache.tirar_avisos() {
            console.escrever(aviso);
        }
    }
}

pub struct FontesPlugin;

impl Plugin for FontesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, preparar)
            .add_systems(Update, vigiar);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const OUTRA: &[u8] = include_bytes!("../fontes/NotoSansMono-Regular.ttf");

    fn pasta(nome: &str) -> PathBuf {
        let raiz =
            std::env::temp_dir().join(format!("chronos-fontes-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(raiz.join("fontes")).unwrap();
        raiz
    }

    #[test]
    fn examina_e_recusa_o_que_nao_e_fonte() {
        let info = examinar(BYTES_EMBUTIDA).unwrap();
        assert_eq!(info.familia, "Noto Sans");
        assert_eq!((info.variante.as_str(), info.peso), ("Regular", 400));
        assert!(!info.italico);
        assert!(examinar(b"isto nao e uma fonte").is_err());
        assert!(examinar(b"wOF2....").unwrap_err().contains("WOFF"));
        assert!(examinar(b"ttcf....").unwrap_err().contains(".ttc"));
        assert!(examinar(&BYTES_EMBUTIDA[..BYTES_EMBUTIDA.len() / 2]).is_err());
        assert!(examinar(&[0, 1, 0, 0]).is_err());
    }

    #[test]
    fn a_referencia_nao_sai_de_assets() {
        let raiz = pasta("caminho");
        for ruim in ["../x.ttf", "/etc/x.ttf", "fontes/x.png", "fontes/falta.ttf"] {
            assert!(conferir_referencia(&raiz, ruim).is_err(), "{ruim}");
        }
        assert!(conferir_referencia(&raiz, "").is_ok());
        assert!(conferir_referencia(&raiz, EMBUTIDA).is_ok());
        std::fs::remove_dir_all(raiz).unwrap();
    }

    #[test]
    fn herda_substitui_reaproveita_e_cai_na_reserva() {
        let raiz = pasta("cadeia");
        std::fs::write(raiz.join("fontes/a.ttf"), OUTRA).unwrap();
        std::fs::write(raiz.join("fontes/b.ttf"), OUTRA).unwrap();
        std::fs::write(raiz.join("fontes/ruim.ttf"), "lixo").unwrap();
        let mut assets = Assets::<Font>::default();
        let mut cache = FontesDoJogo::nova(&mut assets);
        let noto = cache.embutida.clone();
        let mut cadeia = |c: &mut FontesDoJogo, propria: &str, padrao: &str| {
            c.cadeia(&raiz, propria, padrao, &mut assets)
        };

        assert_eq!(cadeia(&mut cache, "", ""), vec![noto.clone()]);
        let herdada = cadeia(&mut cache, "", "fontes/a.ttf");
        assert_eq!(herdada.len(), 2);
        let propria = cadeia(&mut cache, "fontes/b.ttf", "fontes/a.ttf");
        assert_eq!(propria.len(), 3);
        assert_eq!(propria[1], herdada[0]);
        // O mesmo arquivo, o mesmo handle.
        assert_eq!(cadeia(&mut cache, "fontes/a.ttf", "")[0], herdada[0]);
        assert_eq!(
            cadeia(&mut cache, EMBUTIDA, "fontes/a.ttf"),
            vec![noto.clone()]
        );
        assert_eq!(
            cadeia(&mut cache, "fontes/falta.ttf", ""),
            vec![noto.clone()]
        );
        assert_eq!(cadeia(&mut cache, "fontes/ruim.ttf", ""), vec![noto]);
        let avisos = cache.tirar_avisos();
        assert_eq!(avisos.len(), 2, "{avisos:?}");
        // Não repete o aviso a cada quadro.
        cadeia(&mut cache, "fontes/ruim.ttf", "");
        assert!(cache.tirar_avisos().is_empty());
        std::fs::remove_dir_all(raiz).unwrap();
    }

    #[test]
    fn rele_o_arquivo_mudado_e_mantem_a_boa_se_o_novo_nao_abre() {
        let raiz = pasta("recarga");
        let arquivo = raiz.join("fontes/a.ttf");
        std::fs::write(&arquivo, OUTRA).unwrap();
        let mut assets = Assets::<Font>::default();
        let mut cache = FontesDoJogo::nova(&mut assets);
        let primeira = cache.cadeia(&raiz, "fontes/a.ttf", "", &mut assets)[0].clone();

        std::fs::write(&arquivo, BYTES_EMBUTIDA).unwrap();
        cache.reler(&raiz, &mut assets);
        let segunda = cache.cadeia(&raiz, "fontes/a.ttf", "", &mut assets)[0].clone();
        assert_ne!(primeira, segunda);
        assert!(assets.get(&primeira).is_none());

        std::fs::write(&arquivo, &OUTRA[..100]).unwrap();
        cache.reler(&raiz, &mut assets);
        assert_eq!(
            cache.cadeia(&raiz, "fontes/a.ttf", "", &mut assets)[0],
            segunda
        );

        std::fs::remove_file(&arquivo).unwrap();
        cache.reler(&raiz, &mut assets);
        assert_eq!(
            cache.cadeia(&raiz, "fontes/a.ttf", "", &mut assets).len(),
            1
        );

        std::fs::write(&arquivo, OUTRA).unwrap();
        cache.reler(&raiz, &mut assets);
        assert_eq!(
            cache.cadeia(&raiz, "fontes/a.ttf", "", &mut assets).len(),
            2
        );
        std::fs::remove_dir_all(raiz).unwrap();
    }
}
