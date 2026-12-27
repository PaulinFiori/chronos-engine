//! Vigia `assets/` para achar o que outro programa criou, mudou ou excluiu.
//!
//! Compara datas e tamanhos a cada meio segundo, e só conta um arquivo que
//! ficou parado entre duas olhadas: assim quem ainda está sendo escrito espera.
//! O que o próprio editor grava é anotado com [`anotar`] e não vira aviso.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{Duration, SystemTime},
};

use bevy::prelude::*;

use crate::{cena::ArquivoDaCena, projeto::Projeto};

const INTERVALO: Duration = Duration::from_millis(500);

/// O que o editor gravou e a vigia ainda não viu: `None` é ter excluído.
static PROPRIAS: LazyLock<Mutex<HashMap<PathBuf, Option<u64>>>> = LazyLock::new(Mutex::default);

fn soma(caminho: &Path) -> Option<u64> {
    let dados = fs::read(caminho).ok()?;
    Some(dados.iter().fold(0xcbf2_9ce4_8422_2325_u64, |soma, &b| {
        (soma ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    }))
}

/// Chame depois de gravar ou excluir um arquivo do projeto.
pub fn anotar(caminho: &Path) {
    if let Ok(mut proprias) = PROPRIAS.lock() {
        proprias.insert(caminho.to_path_buf(), soma(caminho));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mudanca {
    Criado,
    Mudado,
    Excluido,
}

impl Mudanca {
    pub fn nome(self) -> &'static str {
        match self {
            Self::Criado => "criado",
            Self::Mudado => "mudado",
            Self::Excluido => "excluído",
        }
    }
}

/// Um arquivo que outro programa mexeu.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct MudouFora {
    pub caminho: PathBuf,
    pub mudanca: Mudanca,
}

type Marca = (u64, Option<SystemTime>);

#[derive(Clone, Copy)]
struct Visto {
    marca: Marca,
    soma: Option<u64>,
}

#[derive(Default)]
pub struct Varredura {
    vistos: HashMap<PathBuf, Visto>,
    /// O que mudou na última olhada e espera parar quieto.
    pendentes: HashMap<PathBuf, Option<Marca>>,
}

/// Os arquivos de uma pasta. Ocultos e temporários não contam.
fn listar(pasta: &Path, achados: &mut HashMap<PathBuf, Marca>) {
    for item in fs::read_dir(pasta).into_iter().flatten().flatten() {
        let nome = item.file_name();
        let nome = nome.to_string_lossy();
        if nome.starts_with('.') || nome.ends_with(".tmp") || nome.ends_with('~') {
            continue;
        }
        let caminho = item.path();
        if item.file_type().is_ok_and(|t| t.is_dir()) {
            listar(&caminho, achados);
        } else if let Ok(dados) = fs::metadata(&caminho) {
            achados.insert(caminho, (dados.len(), dados.modified().ok()));
        }
    }
}

impl Varredura {
    pub fn nova(raiz: &Path, extra: &Path) -> Self {
        let vistos = Self::olhar(raiz, extra)
            .into_iter()
            .map(|(c, marca)| {
                let soma = soma(&c);
                (c, Visto { marca, soma })
            })
            .collect();
        Self {
            vistos,
            pendentes: HashMap::new(),
        }
    }

    /// `extra` é a cena aberta, que pode estar fora de `assets/`.
    fn olhar(raiz: &Path, extra: &Path) -> HashMap<PathBuf, Marca> {
        let mut achados = HashMap::new();
        listar(raiz, &mut achados);
        if let Ok(dados) = fs::metadata(extra) {
            achados.insert(extra.to_path_buf(), (dados.len(), dados.modified().ok()));
        }
        achados
    }

    pub fn varrer(&mut self, raiz: &Path, extra: &Path) -> Vec<MudouFora> {
        let agora = Self::olhar(raiz, extra);
        let mut candidatos: HashMap<PathBuf, Option<Marca>> = agora
            .iter()
            .filter(|(c, marca)| self.vistos.get(*c).is_none_or(|v| v.marca != **marca))
            .map(|(c, marca)| (c.clone(), Some(*marca)))
            .collect();
        for caminho in self.vistos.keys().filter(|c| !agora.contains_key(*c)) {
            candidatos.insert(caminho.clone(), None);
        }
        let antes = std::mem::replace(&mut self.pendentes, candidatos);
        let mut mudancas = Vec::new();
        for (caminho, marca) in &self.pendentes {
            if antes.get(caminho) != Some(marca) {
                continue;
            }
            let soma = marca.and_then(|_| soma(caminho));
            let velho = match marca {
                Some(marca) => self.vistos.insert(
                    caminho.clone(),
                    Visto {
                        marca: *marca,
                        soma,
                    },
                ),
                None => self.vistos.remove(caminho),
            };
            let propria = PROPRIAS
                .lock()
                .ok()
                .and_then(|mut p| p.remove(caminho))
                .is_some_and(|gravada| gravada == soma);
            let mudanca = match (&velho, marca) {
                (None, Some(_)) => Mudanca::Criado,
                (Some(_), None) => Mudanca::Excluido,
                // Só a data mudou.
                (Some(v), Some(_)) if v.soma == soma => continue,
                (Some(_), Some(_)) => Mudanca::Mudado,
                (None, None) => continue,
            };
            if !propria {
                mudancas.push(MudouFora {
                    caminho: caminho.clone(),
                    mudanca,
                });
            }
        }
        for mudanca in &mudancas {
            self.pendentes.remove(&mudanca.caminho);
        }
        mudancas.sort_by(|a, b| a.caminho.cmp(&b.caminho));
        mudancas
    }
}

pub struct VigiaPlugin;

impl Plugin for VigiaPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<MudouFora>()
            .add_systems(PreUpdate, vigiar);
    }
}

fn vigiar(
    projeto: Res<Projeto>,
    cena: Res<ArquivoDaCena>,
    tempo: Res<Time<Real>>,
    mut espera: Local<Duration>,
    mut varredura: Local<Option<Varredura>>,
    mut avisos: MessageWriter<MudouFora>,
) {
    let Some(varredura) = varredura.as_mut() else {
        *varredura = Some(Varredura::nova(&projeto.raiz, &cena.caminho));
        return;
    };
    *espera += tempo.delta();
    if *espera < INTERVALO {
        return;
    }
    *espera = Duration::ZERO;
    avisos.write_batch(varredura.varrer(&projeto.raiz, &cena.caminho));
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_o_que_mudou_por_fora_e_ignora_o_que_o_editor_gravou() {
        let raiz = std::env::temp_dir().join(format!("chronos-vigia-{}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        fs::create_dir_all(raiz.join("scripts")).unwrap();
        let a = raiz.join("scripts/a.rhai");
        let b = raiz.join("scripts/b.rhai");
        fs::write(&a, "1").unwrap();
        let extra = raiz.join("nada.ron");
        let mut vigia = Varredura::nova(&raiz, &extra);
        let duas = |v: &mut Varredura| {
            let mut tudo = v.varrer(&raiz, &extra);
            tudo.extend(v.varrer(&raiz, &extra));
            tudo.into_iter()
                .map(|m| (m.caminho, m.mudanca))
                .collect::<Vec<_>>()
        };
        assert!(duas(&mut vigia).is_empty());

        fs::write(&a, "12").unwrap();
        // Na primeira olhada ainda pode estar sendo escrito.
        assert!(vigia.varrer(&raiz, &extra).is_empty());
        fs::write(&a, "123").unwrap();
        assert!(vigia.varrer(&raiz, &extra).is_empty());
        assert_eq!(duas(&mut vigia), [(a.clone(), Mudanca::Mudado)]);

        fs::write(&b, "novo").unwrap();
        fs::write(raiz.join("scripts/.c.mcp-tmp"), "x").unwrap();
        fs::write(raiz.join("scripts/d.ron.tmp"), "x").unwrap();
        assert_eq!(duas(&mut vigia), [(b.clone(), Mudanca::Criado)]);

        // Regravar o mesmo conteúdo não é mudança.
        fs::write(&b, "novo").unwrap();
        assert!(duas(&mut vigia).is_empty());

        fs::write(&a, "do editor").unwrap();
        anotar(&a);
        fs::remove_file(&b).unwrap();
        anotar(&b);
        assert!(duas(&mut vigia).is_empty());

        // Depois de uma gravação do editor, o de fora volta a contar.
        fs::write(&a, "de fora").unwrap();
        assert_eq!(duas(&mut vigia), [(a.clone(), Mudanca::Mudado)]);
        fs::remove_file(&a).unwrap();
        assert_eq!(duas(&mut vigia), [(a, Mudanca::Excluido)]);
        fs::remove_dir_all(raiz).unwrap();
    }
}
