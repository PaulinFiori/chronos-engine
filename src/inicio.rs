//! Argumentos da linha de comando: o que o Chronos Hub (ou o terminal) pede ao
//! editor antes de a janela abrir.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{rede::comp::Partida, versionamento::TipoDeProvedor};

/// Arquivo que diz qual é o editor instalado numa pasta.
pub const ARQUIVO_DO_EDITOR: &str = "editor.ron";
pub const VERSAO: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, PartialEq)]
pub enum Comando {
    /// Sem projeto, vale o `CHRONOS_PROJETO` ou os `assets/` do repositório.
    Editor {
        projeto: Option<PathBuf>,
    },
    Versao,
    NovoProjeto {
        pasta: PathBuf,
        nome: Option<String>,
        modo_2d: bool,
        versionamento: Option<TipoDeProvedor>,
        /// Chave de um projeto-modelo (`--projeto-modelo`).
        modelo: Option<String>,
    },
    ProjetosModelo,
    Instalar(PathBuf),
    /// Roda o projeto como jogo, sem editor: para testar o multiplayer e como
    /// servidor dedicado.
    Jogo {
        projeto: Option<PathBuf>,
        partida: Partida,
    },
}

pub fn interpretar(argumentos: impl IntoIterator<Item = String>) -> Result<Comando, String> {
    let mut argumentos = argumentos.into_iter();
    let mut comando = Comando::Editor { projeto: None };
    let mut nome_pedido = None;
    let mut modo_2d_pedido = false;
    let mut versionamento_pedido = None;
    let mut jogo = false;
    let mut partida = Partida::default();
    let mut modelo_pedido = None;
    while let Some(argumento) = argumentos.next() {
        let mut valor = || {
            argumentos
                .next()
                .ok_or_else(|| format!("falta o valor de {argumento}"))
        };
        match argumento.as_str() {
            "--projeto" => {
                comando = Comando::Editor {
                    projeto: Some(valor()?.into()),
                }
            }
            "--versao" => comando = Comando::Versao,
            "--novo-projeto" => {
                comando = Comando::NovoProjeto {
                    pasta: valor()?.into(),
                    nome: None,
                    modo_2d: false,
                    versionamento: None,
                    modelo: None,
                }
            }
            "--projeto-modelo" => modelo_pedido = Some(valor()?),
            "--projetos-modelo" => comando = Comando::ProjetosModelo,
            "--nome" => nome_pedido = Some(valor()?),
            "--2d" => modo_2d_pedido = true,
            "--versionamento" => versionamento_pedido = TipoDeProvedor::de_argumento(&valor()?)?,
            "--instalar" => comando = Comando::Instalar(valor()?.into()),
            "--jogo" => jogo = true,
            outro => {
                if !partida.argumento(outro, &mut valor)? {
                    return Err(format!("argumento desconhecido: {outro}"));
                }
                jogo = true;
            }
        }
    }
    if jogo && let Comando::Editor { projeto } = comando {
        return Ok(Comando::Jogo { projeto, partida });
    }
    if let Comando::NovoProjeto {
        nome,
        modo_2d,
        versionamento,
        modelo,
        ..
    } = &mut comando
    {
        *modelo = modelo_pedido;
        *nome = nome_pedido;
        *modo_2d = modo_2d_pedido;
        *versionamento = versionamento_pedido;
    }
    Ok(comando)
}

/// Copia `executavel` para `destino/<versão>/` e grava o arquivo que o descreve.
pub fn instalar(executavel: &Path, destino: &Path) -> Result<PathBuf, String> {
    let pasta = destino.join(VERSAO);
    let erro = |e: std::io::Error| e.to_string();
    let ocupada = fs::read_dir(&pasta).is_ok_and(|mut itens| itens.next().is_some());
    if ocupada && !pasta.join(ARQUIVO_DO_EDITOR).is_file() {
        return Err(format!("a pasta não está vazia: {}", pasta.display()));
    }
    fs::create_dir_all(&pasta).map_err(erro)?;
    let nome = format!("chronos_engine{}", std::env::consts::EXE_SUFFIX);
    let copia = pasta.join(&nome);
    // Instalar por cima de si mesmo apagaria o próprio executável.
    if copia.canonicalize().ok() != executavel.canonicalize().ok() {
        // Um editor aberto não pode ser sobrescrito, mas pode ser trocado.
        let nova = pasta.join(format!("{nome}.novo"));
        fs::copy(executavel, &nova).map_err(erro)?;
        fs::rename(&nova, &copia).map_err(erro)?;
    }
    let descricao = format!("(\n    versao: \"{VERSAO}\",\n    executavel: \"{nome}\",\n)\n");
    fs::write(pasta.join(ARQUIVO_DO_EDITOR), descricao).map_err(erro)?;
    Ok(pasta)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn de(texto: &[&str]) -> Result<Comando, String> {
        interpretar(texto.iter().map(|t| t.to_string()))
    }

    #[test]
    fn os_argumentos_de_rede_viram_um_jogo_sem_editor() {
        let comando = de(&["--projeto", "/a", "--servidor", "--porta", "5000"]);
        let partida = Partida {
            servidor: true,
            porta: Some(5000),
            ..Default::default()
        };
        assert_eq!(
            comando,
            Ok(Comando::Jogo {
                projeto: Some("/a".into()),
                partida,
            })
        );
        assert!(de(&["--porta", "x"]).is_err());
    }

    #[test]
    fn os_argumentos_sao_entendidos() {
        assert_eq!(de(&[]), Ok(Comando::Editor { projeto: None }));
        assert_eq!(
            de(&["--projeto", "/a"]),
            Ok(Comando::Editor {
                projeto: Some("/a".into())
            })
        );
        assert_eq!(
            de(&["--nome", "Jogo", "--novo-projeto", "/b"]),
            Ok(Comando::NovoProjeto {
                pasta: "/b".into(),
                nome: Some("Jogo".into()),
                modo_2d: false,
                versionamento: None,
                modelo: None,
            })
        );
        assert_eq!(
            de(&["--novo-projeto", "/c", "--nome", "Plataforma", "--2d"]),
            Ok(Comando::NovoProjeto {
                pasta: "/c".into(),
                nome: Some("Plataforma".into()),
                modo_2d: true,
                versionamento: None,
                modelo: None,
            })
        );
        assert_eq!(
            de(&["--novo-projeto", "/d", "--versionamento", "git"]),
            Ok(Comando::NovoProjeto {
                pasta: "/d".into(),
                nome: None,
                modo_2d: false,
                versionamento: Some(TipoDeProvedor::Git),
                modelo: None,
            })
        );
        assert!(de(&["--versionamento", "svn"]).is_err());
        assert_eq!(
            de(&["--novo-projeto", "/d", "--projeto-modelo", "aventura-3d"]),
            Ok(Comando::NovoProjeto {
                pasta: "/d".into(),
                nome: None,
                modo_2d: false,
                versionamento: None,
                modelo: Some("aventura-3d".into()),
            })
        );
        assert_eq!(de(&["--projetos-modelo"]), Ok(Comando::ProjetosModelo));
        assert!(de(&["--projeto"]).is_err());
        assert!(de(&["--outra"]).is_err());
    }

    #[test]
    fn instalar_cria_uma_pasta_por_versao() {
        let base = std::env::temp_dir().join(format!("chronos-instalar-{}", std::process::id()));
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join("exe"), "binario").unwrap();
        let pasta = instalar(&base.join("exe"), &base.join("editores")).unwrap();
        assert!(pasta.ends_with(VERSAO));
        assert!(pasta.join(ARQUIVO_DO_EDITOR).is_file());
        // De novo, por cima.
        instalar(&base.join("exe"), &base.join("editores")).unwrap();
        fs::remove_file(pasta.join(ARQUIVO_DO_EDITOR)).unwrap();
        assert!(instalar(&base.join("exe"), &base.join("editores")).is_err());
        fs::remove_dir_all(base).unwrap();
    }
}
