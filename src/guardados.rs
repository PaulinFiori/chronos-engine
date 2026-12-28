//! Dados de um objeto que ficam num arquivo à parte (terreno, vegetação):
//! lidos uma vez, mudados na memória pelo pincel e gravados ao fim dele.

use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc, RwLock,
        atomic::{AtomicU64, Ordering},
    },
    time::SystemTime,
};

use bevy::prelude::*;
use serde::{Serialize, de::DeserializeOwned};

pub trait Dados: Serialize + DeserializeOwned + Send + Sync + 'static {
    fn conferir(&self) -> Result<(), String>;

    fn interpretar(texto: &str) -> Result<Self, String> {
        let dados: Self = ron::from_str(texto).map_err(|e| e.to_string())?;
        dados.conferir()?;
        Ok(dados)
    }

    fn ler(caminho: &Path) -> Result<Self, String> {
        Self::interpretar(&crate::arquivos::ler_texto(caminho).map_err(|e| e.to_string())?)
    }

    /// Numa linha só: são milhares de números.
    fn texto(&self) -> Result<String, String> {
        ron::to_string(self)
            .map(|t| t + "\n")
            .map_err(|e| e.to_string())
    }
}

/// Conteúdo anterior (se existia) e novo de um arquivo gravado pelo editor.
pub type DiffDeArquivo = (Option<Vec<u8>>, Vec<u8>);

struct Guardado<T> {
    dados: Arc<T>,
    versao: u64,
    /// Quando o arquivo lido foi gravado.
    gravado: Option<SystemTime>,
    /// Mudado no editor e ainda não gravado.
    pendente: bool,
}

/// A versão muda a cada alteração, para quem desenha saber que precisa refazer.
#[derive(Resource)]
pub struct Guardados<T: Dados> {
    lidos: RwLock<HashMap<String, Guardado<T>>>,
    proxima: AtomicU64,
}

impl<T: Dados> Default for Guardados<T> {
    fn default() -> Self {
        Self {
            lidos: default(),
            proxima: default(),
        }
    }
}

impl<T: Dados> Guardados<T> {
    fn versao_nova(&self) -> u64 {
        1 + self.proxima.fetch_add(1, Ordering::Relaxed)
    }

    /// Muda a cada alteração em qualquer arquivo.
    pub fn ultima_versao(&self) -> u64 {
        self.proxima.load(Ordering::Relaxed)
    }

    /// Os dados e a versão deles. `None` sem arquivo ou com o arquivo ruim.
    pub fn obter(&self, raiz: &Path, arquivo: &str) -> Option<(Arc<T>, u64)> {
        if let Some(g) = self.lidos.read().ok()?.get(arquivo) {
            return Some((g.dados.clone(), g.versao));
        }
        let caminho = raiz.join(arquivo);
        let dados = match T::ler(&caminho) {
            Ok(dados) => Arc::new(dados),
            Err(erro) => {
                if crate::arquivos::existe_arquivo(&caminho) {
                    warn_once!("{arquivo}: {erro}");
                }
                return None;
            }
        };
        let versao = self.versao_nova();
        self.lidos.write().ok()?.insert(
            arquivo.to_string(),
            Guardado {
                dados: dados.clone(),
                versao,
                gravado: modificado(&caminho),
                pendente: false,
            },
        );
        Some((dados, versao))
    }

    /// Muda na memória; `gravar` leva ao disco.
    pub fn definir(&self, arquivo: &str, dados: T) {
        let versao = self.versao_nova();
        if let Ok(mut lidos) = self.lidos.write() {
            let gravado = lidos.get(arquivo).and_then(|g| g.gravado);
            lidos.insert(
                arquivo.to_string(),
                Guardado {
                    dados: Arc::new(dados),
                    versao,
                    gravado,
                    pendente: true,
                },
            );
        }
    }

    /// Grava o que mudou e devolve o conteúdo de antes e de depois, para o
    /// desfazer. `None` se não havia o que gravar.
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    pub fn gravar(&self, raiz: &Path, arquivo: &str) -> Result<Option<DiffDeArquivo>, String> {
        let Ok(mut lidos) = self.lidos.write() else {
            return Ok(None);
        };
        let Some(g) = lidos.get_mut(arquivo).filter(|g| g.pendente) else {
            return Ok(None);
        };
        let caminho = raiz.join(arquivo);
        let antes = std::fs::read(&caminho).ok();
        let depois = g.dados.texto()?.into_bytes();
        crate::mcp::arquivos::gravar(&caminho, &depois)?;
        g.gravado = modificado(&caminho);
        g.pendente = false;
        Ok(Some((antes, depois)))
    }

    /// Esquece os arquivos que mudaram no disco, para serem lidos de novo.
    pub fn reler_mudados(&self, raiz: &Path) {
        if let Ok(mut lidos) = self.lidos.write() {
            lidos.retain(|arquivo, g| g.pendente || modificado(&raiz.join(arquivo)) == g.gravado);
        }
    }
}

fn modificado(caminho: &Path) -> Option<SystemTime> {
    std::fs::metadata(caminho).and_then(|m| m.modified()).ok()
}
