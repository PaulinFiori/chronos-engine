//! Arquivos do projeto (pasta `assets/`): criar, listar, ler e excluir.

use std::{
    fs,
    path::{Path, PathBuf},
};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::config::ARQUIVO_DO_PROJETO;

#[derive(Resource, Clone)]
pub struct Projeto {
    pub raiz: PathBuf,
}

impl Default for Projeto {
    fn default() -> Self {
        // Um build usa os assets ao lado dele; o editor, os do repositório.
        let raiz = crate::exportar::pasta_do_jogo()
            .map(|pasta| pasta.join("assets"))
            .or_else(|| std::env::var_os("CHRONOS_PROJETO").map(PathBuf::from))
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"));
        Self { raiz }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Pasta,
    Cena,
    Material,
    Script,
    Audio,
}

impl Item {
    pub fn nome(self) -> &'static str {
        match self {
            Self::Pasta => "Pasta",
            Self::Cena => "Cena",
            Self::Material => "Material",
            Self::Script => "Script",
            Self::Audio => "Áudio",
        }
    }

    fn extensao(self) -> Option<&'static str> {
        match self {
            Self::Pasta => None,
            Self::Cena | Self::Material => Some("ron"),
            Self::Script => Some("rhai"),
            Self::Audio => Some("ogg"),
        }
    }

    fn conteudo(self) -> &'static str {
        match self {
            Self::Pasta | Self::Audio => "",
            Self::Cena => CENA_NOVA,
            Self::Material => {
                "(\n    cor: (200, 200, 200),\n    metalico: 0.0,\n    rugosidade: 0.5,\n)\n"
            }
            Self::Script => SCRIPT_NOVO,
        }
    }

    /// Descobre o que é um arquivo. Cenas e materiais são `.ron`; o conteúdo decide.
    pub fn de(caminho: &Path) -> Option<Self> {
        if caminho.is_dir() {
            return Some(Self::Pasta);
        }
        match caminho.extension()?.to_str()? {
            "rhai" => Some(Self::Script),
            "ogg" | "oga" => Some(Self::Audio),
            "ron" if Material::ler(caminho).is_ok() => Some(Self::Material),
            "ron" => Some(Self::Cena),
            _ => None,
        }
    }
}

const CENA_NOVA: &str = "(
    objetos: [
        (
            nome: \"Chao\",
            tipo: Plano(tamanho: 20.0, cor: (90, 110, 95)),
        ),
        (
            nome: \"Sol\",
            posicao: (4.0, 8.0, 4.0),
            rotacao: (-63.4349, 24.0948, 39.2315),
            tipo: Sol(lux: 10000.0),
        ),
        (
            nome: \"Camera\",
            posicao: (0.0, 4.0, 9.0),
            rotacao: (-19.5731, 0.0, 0.0),
            tipo: Camera,
        ),
    ],
)
";

const SCRIPT_NOVO: &str = "// Roda a cada quadro do Play (60 por segundo).
// obj: x, y, z, rot_x, rot_y, rot_z (graus). Devolva o `obj` no final.
// dt: tempo do mundo (segue a câmera lenta). jogo.dt_real: tempo real.
// jogo.tecla.w / a / s / d / espaco / shift / cima / baixo / esquerda / direita
// jogo.objetos[\"Nome\"].x / y / z
fn atualizar(obj, dt, jogo) {
    obj
}
";

/// Material guardado em arquivo, para vários objetos usarem o mesmo.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub cor: (u8, u8, u8),
    pub metalico: f32,
    pub rugosidade: f32,
}

impl Material {
    pub fn ler(caminho: &Path) -> Result<Self, String> {
        let texto = fs::read_to_string(caminho).map_err(|e| e.to_string())?;
        ron::from_str(&texto).map_err(|e| e.to_string())
    }

    pub fn gravar(&self, caminho: &Path) -> Result<(), String> {
        let texto = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| e.to_string())?;
        fs::write(caminho, texto + "\n").map_err(|e| e.to_string())
    }
}

impl Projeto {
    /// Caminho relativo à raiz, como fica gravado na cena.
    pub fn relativo(&self, caminho: &Path) -> String {
        caminho
            .strip_prefix(&self.raiz)
            .unwrap_or(caminho)
            .to_string_lossy()
            .into_owned()
    }

    /// Pastas primeiro, depois arquivos, em ordem alfabética.
    pub fn listar(&self, pasta: &Path) -> Vec<PathBuf> {
        let mut itens: Vec<PathBuf> = fs::read_dir(pasta)
            .into_iter()
            .flatten()
            .filter_map(|item| Some(item.ok()?.path()))
            .filter(|p| {
                let oculto = p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'));
                // As configurações têm janela própria.
                let config = p.file_name().is_some_and(|n| n == ARQUIVO_DO_PROJETO);
                !oculto && !config && !p.extension().is_some_and(|e| e == "tmp")
            })
            .collect();
        itens.sort_by_key(|p| (!p.is_dir(), p.clone()));
        itens
    }

    /// Todos os arquivos de um tipo, em qualquer subpasta.
    pub fn todos(&self, item: Item) -> Vec<String> {
        let mut achados = Vec::new();
        let mut pastas = vec![self.raiz.clone()];
        while let Some(pasta) = pastas.pop() {
            for caminho in self.listar(&pasta) {
                if caminho.is_dir() {
                    pastas.push(caminho);
                } else if Item::de(&caminho) == Some(item) {
                    achados.push(self.relativo(&caminho));
                }
            }
        }
        achados.sort();
        achados
    }

    /// Cria dentro de `pasta`, sem nunca sobrescrever.
    pub fn criar(&self, pasta: &Path, item: Item, nome: &str) -> Result<PathBuf, String> {
        let nome = nome.trim();
        let problema = if nome.is_empty() {
            Some("o nome está vazio")
        } else if nome.starts_with('.') {
            Some("o nome não pode começar com ponto")
        } else if nome.contains(['/', '\\']) {
            Some("o nome não pode ter / nem \\")
        } else {
            None
        };
        if let Some(problema) = problema {
            let o_que = item.nome().to_lowercase();
            return Err(format!(
                "não foi possível criar {o_que} \"{nome}\": {problema}"
            ));
        }
        let mut caminho = pasta.join(nome);
        if let Some(extensao) = item.extensao() {
            caminho.set_extension(extensao);
        }
        if caminho.exists() {
            return Err(format!("já existe: {}", self.relativo(&caminho)));
        }
        let resultado = if item == Item::Pasta {
            fs::create_dir(&caminho)
        } else {
            fs::write(&caminho, item.conteudo())
        };
        resultado.map_err(|e| e.to_string())?;
        Ok(caminho)
    }

    /// Copia um arquivo de fora para a pasta do tipo dele, sem sobrescrever.
    pub fn importar(&self, origem: &Path) -> Result<PathBuf, String> {
        if !origem.is_file() {
            return Err(format!("arquivo não encontrado: {}", origem.display()));
        }
        let pasta = match Item::de(origem) {
            Some(Item::Cena) => "cenas",
            Some(Item::Material) => "materiais",
            Some(Item::Script) => "scripts",
            Some(Item::Audio) => "audios",
            _ => return Err("a engine só usa arquivos .ron, .rhai e .ogg".into()),
        };
        let pasta = self.raiz.join(pasta);
        fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
        let destino = pasta.join(origem.file_name().ok_or("sem nome")?);
        if destino.exists() {
            return Err(format!("já existe: {}", self.relativo(&destino)));
        }
        fs::copy(origem, &destino).map_err(|e| e.to_string())?;
        Ok(destino)
    }

    /// Move para `.lixeira/`, ao lado de `assets/`, em vez de apagar de vez.
    pub fn excluir(&self, caminho: &Path) -> Result<PathBuf, String> {
        if caminho == self.raiz || !caminho.starts_with(&self.raiz) {
            return Err("só dá para excluir itens de dentro do projeto".into());
        }
        let lixeira = self
            .raiz
            .parent()
            .ok_or("projeto sem pasta acima")?
            .join(".lixeira");
        fs::create_dir_all(&lixeira).map_err(|e| e.to_string())?;
        let nome = caminho.file_name().ok_or("sem nome")?.to_string_lossy();
        let destino = (1..)
            .map(|n| lixeira.join(format!("{n}-{nome}")))
            .find(|p| !p.exists())
            .ok_or("lixeira cheia")?;
        fs::rename(caminho, &destino).map_err(|e| e.to_string())?;
        Ok(destino)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cria_sem_sobrescrever_e_exclui_para_a_lixeira() {
        let base = std::env::temp_dir().join(format!("chronos-proj-{}", std::process::id()));
        let projeto = Projeto {
            raiz: base.join("assets"),
        };
        fs::create_dir_all(&projeto.raiz).unwrap();

        let pasta = projeto
            .criar(&projeto.raiz, Item::Pasta, "inimigos")
            .unwrap();
        let material = projeto.criar(&pasta, Item::Material, "vidro").unwrap();
        let cena = projeto.criar(&pasta, Item::Cena, "fase1").unwrap();
        let script = projeto.criar(&pasta, Item::Script, "andar").unwrap();
        assert_eq!(Item::de(&material), Some(Item::Material));
        assert_eq!(Item::de(&cena), Some(Item::Cena));
        assert_eq!(Item::de(&script), Some(Item::Script));
        assert_eq!(projeto.todos(Item::Material), ["inimigos/vidro.ron"]);
        assert!(projeto.criar(&pasta, Item::Material, "vidro").is_err());
        assert!(projeto.criar(&pasta, Item::Pasta, "../fora").is_err());
        assert_eq!(
            projeto.criar(&pasta, Item::Cena, "  ").unwrap_err(),
            "não foi possível criar cena \"\": o nome está vazio"
        );

        let fora = base.join("pular.rhai");
        fs::write(&fora, "").unwrap();
        let importado = projeto.importar(&fora).unwrap();
        assert_eq!(projeto.relativo(&importado), "scripts/pular.rhai");
        assert!(projeto.importar(&fora).is_err());

        assert!(projeto.excluir(&projeto.raiz).is_err());
        assert!(projeto.excluir(&base).is_err());
        let destino = projeto.excluir(&pasta).unwrap();
        assert!(!pasta.exists());
        assert!(destino.join("fase1.ron").exists());
        fs::remove_dir_all(base).unwrap();
    }
}
