//! O provedor Plastic SCM (Unity Version Control), pela CLI `cm`. A leitura da
//! saída fica em funções puras, testadas sem o `cm` instalado.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use super::{
    ArquivoAlterado, CommitResumo, EstadoDoRepositorio, Provedor, Ramo, StatusArquivo,
    TravaDeArquivo,
    comando::{self, PRAZO_DE_REDE},
    dentro, diff_de_arquivo_novo, garantir_ignorados, guardar_na_lixeira, limitar,
};

/// Separadores que não aparecem em nomes nem em comentários.
const CAMPO: char = '\u{1f}';
const REGISTRO: char = '\u{1e}';

pub struct Plastic {
    pasta: PathBuf,
}

/// Onde o workspace está: o ramo e `repositório@servidor`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Onde {
    ramo: String,
    repositorio: String,
}

/// Um item de `cm status`, antes de virar arquivo alterado.
#[derive(Debug, PartialEq, Eq)]
struct Item {
    codigos: Vec<String>,
    caminho: String,
    antigo: Option<String>,
}

impl Item {
    fn tem(&self, codigo: &str) -> bool {
        self.codigos.iter().any(|c| c == codigo)
    }

    fn status(&self) -> Option<StatusArquivo> {
        if self.tem("IG") {
            None
        } else if self.tem("DE") || self.tem("LD") {
            Some(StatusArquivo::Excluido)
        } else if self.tem("PR") || self.tem("AD") || self.tem("CP") {
            Some(StatusArquivo::Novo)
        } else if self.tem("MV") || self.tem("LM") {
            Some(StatusArquivo::Renomeado)
        } else {
            Some(StatusArquivo::Modificado)
        }
    }
}

impl Plastic {
    pub fn new(pasta: &Path) -> Self {
        Self {
            pasta: pasta.into(),
        }
    }

    fn com_prazo(&self, argumentos: &[&str], prazo: Duration) -> Result<String, String> {
        comando::rodar("cm", &self.pasta, argumentos, prazo)?.exigir()
    }

    /// Quase todo comando do `cm` fala com o servidor.
    fn ok(&self, argumentos: &[&str]) -> Result<String, String> {
        self.com_prazo(argumentos, PRAZO_DE_REDE)
    }

    /// Cria o workspace nesta pasta, apontando para `repositorio`
    /// (`nome@organizacao@cloud` ou `nome@servidor:porta`).
    pub fn iniciar(&self, repositorio: &str, criar: bool) -> Result<String, String> {
        let repositorio = repositorio.trim();
        if repositorio.is_empty() || repositorio.starts_with('-') {
            return Err("escreva o repositório (ex.: MeuJogo@organizacao@cloud)".into());
        }
        garantir_ignorados(&self.pasta.join("ignore.conf"))?;
        if self.pasta.join(".plastic").is_dir() {
            return Ok("Workspace Plastic já existente".into());
        }
        if criar {
            match repositorio.split_once('@') {
                Some((nome, servidor)) => self.ok(&["repository", servidor, nome])?,
                None => self.ok(&["repository", "create", repositorio])?,
            };
        }
        let pasta = self.pasta.to_string_lossy();
        let base = self.pasta.file_name().map(|n| n.to_string_lossy());
        // O nome do workspace precisa ser único na máquina.
        let agora = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let nome = format!("{}-{agora}", base.as_deref().unwrap_or("chronos"));
        self.ok(&["workspace", "create", &nome, &pasta, repositorio])?;
        Ok(format!("Workspace Plastic ligado a {repositorio}"))
    }

    fn onde(&self) -> Result<Onde, String> {
        let texto = self.ok(&["workspaceinfo"])?;
        interpretar_onde(&texto).ok_or_else(|| format!("não entendi o `cm wi`: {texto}"))
    }

    /// O changeset carregado e os itens pendentes (arquivos e pastas).
    fn pendentes(&self) -> Result<(Option<u64>, Vec<Item>), String> {
        let separador = format!("--fieldseparator={CAMPO}");
        let texto = self.ok(&["status", "--machinereadable", &separador])?;
        Ok(interpretar_status(&texto, &self.pasta))
    }

    fn absoluto(&self, relativo: &str) -> Result<String, String> {
        Ok(dentro(&self.pasta, relativo)?
            .to_string_lossy()
            .into_owned())
    }

    fn conferir_nome(nome: &str) -> Result<(), String> {
        let invalido = nome.trim_matches('/').is_empty()
            || nome.starts_with('-')
            || nome.contains(['@', '\'', '"', '#']);
        if invalido {
            Err(format!("nome de ramo inválido: {nome}"))
        } else {
            Ok(())
        }
    }
}

/// Acha `/main/x@repo@servidor` na saída de `cm workspaceinfo`.
fn interpretar_onde(texto: &str) -> Option<Onde> {
    texto.lines().find_map(|linha| {
        let inicio = linha.find('/')?;
        let spec = linha[inicio..].split_whitespace().next()?;
        let (ramo, repositorio) = spec.split_once('@')?;
        // `cs:41@rep:nome@repserver:servidor` não é o que se procura aqui.
        Some(Onde {
            ramo: ramo.to_string(),
            repositorio: repositorio.replace("rep:", "").replace("repserver:", ""),
        })
    })
}

/// Lê `cm status --machinereadable` com o separador de campos.
fn interpretar_status(texto: &str, raiz: &Path) -> (Option<u64>, Vec<Item>) {
    let raiz = raiz.to_string_lossy().replace('\\', "/");
    let relativo = |caminho: &str| {
        let caminho = caminho.replace('\\', "/");
        let sem_raiz = caminho.strip_prefix(raiz.as_str()).unwrap_or(&caminho);
        sem_raiz.trim_start_matches('/').to_string()
    };
    let mut changeset = None;
    let mut itens = Vec::new();
    for linha in texto.lines() {
        if let Some(resto) = linha.strip_prefix("STATUS") {
            changeset = resto
                .split(|c: char| c == CAMPO || c.is_whitespace())
                .find_map(|p| p.parse().ok());
            continue;
        }
        let campos: Vec<&str> = linha.split(CAMPO).collect();
        let (Some(codigos), Some(primeiro)) = (campos.first(), campos.get(1)) else {
            continue;
        };
        let codigos: Vec<String> = codigos.split('+').map(str::to_string).collect();
        // Um movido traz a semelhança, o nome antigo e o novo.
        let movido = primeiro.ends_with('%') && campos.len() > 3;
        let (antigo, caminho) = if movido {
            (Some(relativo(campos[2])), relativo(campos[3]))
        } else {
            (None, relativo(primeiro))
        };
        if caminho.is_empty() {
            continue;
        }
        itens.push(Item {
            codigos,
            caminho,
            antigo,
        });
    }
    (changeset, itens)
}

fn interpretar_historico(texto: &str) -> Vec<CommitResumo> {
    texto
        .split(REGISTRO)
        .filter_map(|registro| {
            let mut campos = registro.trim_start_matches(['\r', '\n']).split(CAMPO);
            let id = campos.next()?.trim();
            id.parse::<u64>().ok()?;
            Some(CommitResumo {
                id: id.to_string(),
                autor: campos.next()?.to_string(),
                data: campos.next()?.to_string(),
                mensagem: campos.next()?.trim().to_string(),
            })
        })
        .collect()
}

fn interpretar_ramos(texto: &str, atual: &str) -> Vec<Ramo> {
    texto
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('/'))
        .map(|nome| Ramo {
            nome: nome.to_string(),
            atual: nome == atual,
        })
        .collect()
}

/// Lê `cm lock list --machinereadable`: GUID, usuário, workspace e caminho.
fn interpretar_travas(texto: &str) -> Vec<TravaDeArquivo> {
    texto
        .lines()
        .filter_map(|linha| {
            let campos: Vec<&str> = linha.split(CAMPO).collect();
            let [_, dono, workspace, caminho, ..] = campos[..] else {
                return None;
            };
            Some(TravaDeArquivo {
                caminho: caminho.trim().trim_start_matches('/').to_string(),
                dono: dono.to_string(),
                workspace: workspace.to_string(),
            })
        })
        .collect()
}

impl Provedor for Plastic {
    fn estado(&self) -> Result<EstadoDoRepositorio, String> {
        let onde = self.onde()?;
        let (changeset, itens) = self.pendentes()?;
        let mut arquivos: Vec<ArquivoAlterado> = itens
            .into_iter()
            // Pastas não são mostradas: entram junto com o que há nelas.
            .filter(|i| !self.pasta.join(&i.caminho).is_dir())
            .filter_map(|i| {
                Some(ArquivoAlterado {
                    status: i.status()?,
                    caminho: i.caminho,
                    antigo: i.antigo,
                })
            })
            .collect();
        arquivos.sort_by(|a, b| a.caminho.cmp(&b.caminho));
        Ok(EstadoDoRepositorio {
            ramo: onde.ramo,
            arquivos,
            changeset,
            ..Default::default()
        })
    }

    fn diff(&self, arquivo: &ArquivoAlterado) -> Result<String, String> {
        let caminho = dentro(&self.pasta, &arquivo.caminho)?;
        if arquivo.status == StatusArquivo::Novo {
            return diff_de_arquivo_novo(&caminho);
        }
        let changeset = self
            .pendentes()?
            .0
            .ok_or("não sei qual changeset está carregado")?;
        let antes = arquivo.antigo.as_deref().unwrap_or(&arquivo.caminho);
        let revisao = format!("serverpath:/{antes}#cs:{changeset}");
        let temporario = std::env::temp_dir().join(format!("chronos-diff-{}", std::process::id()));
        let saida = format!("--file={}", temporario.display());
        self.ok(&["cat", &revisao, &saida, "--raw"])?;
        let antigo = fs::read(&temporario).map_err(|e| e.to_string());
        let _ = fs::remove_file(&temporario);
        let antigo = antigo?;
        let novo = if arquivo.status == StatusArquivo::Excluido {
            Vec::new()
        } else {
            fs::read(&caminho).map_err(|e| e.to_string())?
        };
        if antigo.contains(&0) || novo.contains(&0) {
            return Ok("Arquivo binário alterado.".into());
        }
        Ok(limitar(diferencas(
            &String::from_utf8_lossy(&antigo),
            &String::from_utf8_lossy(&novo),
        )))
    }

    fn commit(&self, mensagem: &str, arquivos: &[String]) -> Result<String, String> {
        let mensagem = mensagem.trim();
        if mensagem.is_empty() {
            return Err("escreva a mensagem do check-in".into());
        }
        if arquivos.is_empty() {
            return Err("marque pelo menos um arquivo".into());
        }
        let (_, itens) = self.pendentes()?;
        // Os privados (e as pastas privadas acima deles) entram no controle antes.
        let mut novos: Vec<&Item> = itens
            .iter()
            .filter(|i| i.tem("PR"))
            .filter(|i| {
                arquivos
                    .iter()
                    .any(|a| Path::new(a).starts_with(&i.caminho))
            })
            .collect();
        novos.sort_by(|a, b| a.caminho.cmp(&b.caminho));
        let mut caminhos = Vec::new();
        for item in &novos {
            caminhos.push(self.absoluto(&item.caminho)?);
        }
        if !caminhos.is_empty() {
            let mut argumentos = vec!["add", "--coparent"];
            argumentos.extend(caminhos.iter().map(String::as_str));
            self.ok(&argumentos)?;
        }
        for item in &itens {
            let marcado = arquivos.contains(&item.caminho);
            if marcado && !item.tem("PR") {
                caminhos.push(self.absoluto(&item.caminho)?);
                if let Some(antigo) = &item.antigo {
                    caminhos.push(self.absoluto(antigo)?);
                }
            }
        }
        let comentario = format!("-c={mensagem}");
        let mut argumentos = vec!["checkin"];
        argumentos.extend(caminhos.iter().map(String::as_str));
        argumentos.extend([comentario.as_str(), "--all"]);
        self.ok(&argumentos)
    }

    fn reverter(&self, arquivo: &ArquivoAlterado) -> Result<String, String> {
        let caminho = self.absoluto(&arquivo.caminho)?;
        let (_, itens) = self.pendentes()?;
        let privado = itens
            .iter()
            .any(|i| i.caminho == arquivo.caminho && i.tem("PR"));
        if arquivo.status == StatusArquivo::Novo {
            if !privado {
                self.ok(&["undo", &caminho])?;
            }
            guardar_na_lixeira(&self.pasta, &arquivo.caminho, true)?;
        } else {
            guardar_na_lixeira(&self.pasta, &arquivo.caminho, false)?;
            self.ok(&["undo", &caminho])?;
        }
        Ok(format!(
            "Desfeito: {} (a versão de antes está na .lixeira)",
            arquivo.caminho
        ))
    }

    fn historico(&self, limite: usize) -> Result<Vec<CommitResumo>, String> {
        let onde = self.onde()?;
        let consulta = format!(
            "where branch='{}' order by changesetid desc limit {limite}",
            onde.ramo
        );
        let formato = format!(
            "--format={{changesetid}}{CAMPO}{{owner}}{CAMPO}{{date}}{CAMPO}{{comment}}{REGISTRO}"
        );
        let texto = self.ok(&[
            "find",
            "changeset",
            &consulta,
            &formato,
            "--dateformat=dd/MM/yyyy HH:mm",
            "--nototal",
        ])?;
        Ok(interpretar_historico(&texto))
    }

    fn ramos(&self) -> Result<Vec<Ramo>, String> {
        let atual = self.onde()?.ramo;
        let texto = self.ok(&["find", "branch", "--format={name}", "--nototal"])?;
        Ok(interpretar_ramos(&texto, &atual))
    }

    fn criar_ramo(&self, nome: &str) -> Result<String, String> {
        Self::conferir_nome(nome)?;
        // Sem caminho, o ramo novo é filho do atual.
        let completo = if nome.starts_with('/') {
            nome.to_string()
        } else {
            format!("{}/{nome}", self.onde()?.ramo)
        };
        self.ok(&["branch", "create", &format!("br:{completo}")])?;
        self.trocar_ramo(&completo)?;
        Ok(format!("Branch {completo} criado"))
    }

    fn trocar_ramo(&self, nome: &str) -> Result<String, String> {
        Self::conferir_nome(nome)?;
        self.ok(&["switch", &format!("br:{nome}"), "--noinput"])?;
        Ok(format!("No branch {nome}"))
    }

    fn baixar(&self) -> Result<String, String> {
        self.ok(&["update", "--noinput"])?;
        Ok("Workspace atualizado".into())
    }

    fn travas(&self) -> Result<Vec<TravaDeArquivo>, String> {
        let repositorio = format!("--repository={}", self.onde()?.repositorio);
        let separador = format!("--fieldseparator={CAMPO}");
        let texto = self.ok(&[
            "lock",
            "list",
            &repositorio,
            "--machinereadable",
            &separador,
        ])?;
        Ok(interpretar_travas(&texto))
    }

    /// Trava pelo checkout exclusivo, que segue as regras de trava do servidor.
    fn travar(&self, caminho: &str) -> Result<String, String> {
        let absoluto = self.absoluto(caminho)?;
        self.ok(&["checkout", &absoluto])?;
        if self.travas()?.iter().any(|t| t.caminho == caminho) {
            Ok(format!("Travado: {caminho}"))
        } else {
            Err(format!(
                "{caminho} ficou em checkout, mas sem trava: o servidor precisa de uma regra \
                 de trava (lock.conf) para este tipo de arquivo"
            ))
        }
    }

    fn destravar(&self, caminho: &str) -> Result<String, String> {
        let absoluto = self.absoluto(caminho)?;
        // Sem mudanças, desfazer o checkout já solta a trava.
        let _ = self.ok(&["undo", &absoluto, "--unchanged"]);
        let solto = self.ok(&["lock", "unlock", &format!("item:{absoluto}")]);
        if self.travas()?.iter().any(|t| t.caminho == caminho) {
            return Err(solto.err().unwrap_or_else(|| "a trava continua".into()));
        }
        Ok(format!("Destravado: {caminho}"))
    }
}

/// Diff de linhas pela maior subsequência comum, só com os trechos que mudaram.
fn diferencas(antes: &str, depois: &str) -> String {
    const CONTEXTO: usize = 3;
    let a: Vec<&str> = antes.lines().collect();
    let b: Vec<&str> = depois.lines().collect();
    let iniciais = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let finais = a[iniciais..]
        .iter()
        .rev()
        .zip(b[iniciais..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (meio_a, meio_b) = (
        &a[iniciais..a.len() - finais],
        &b[iniciais..b.len() - finais],
    );
    let mut linhas: Vec<(char, &str)> = a[..iniciais].iter().map(|l| (' ', *l)).collect();
    // A tabela cresce com o produto dos tamanhos: acima disso, tudo sai e entra.
    if meio_a.len().saturating_mul(meio_b.len()) > 4_000_000 {
        linhas.extend(meio_a.iter().map(|l| ('-', *l)));
        linhas.extend(meio_b.iter().map(|l| ('+', *l)));
    } else {
        let largura = meio_b.len() + 1;
        let mut comum = vec![0u32; (meio_a.len() + 1) * largura];
        for i in (0..meio_a.len()).rev() {
            for j in (0..meio_b.len()).rev() {
                comum[i * largura + j] = if meio_a[i] == meio_b[j] {
                    comum[(i + 1) * largura + j + 1] + 1
                } else {
                    comum[(i + 1) * largura + j].max(comum[i * largura + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < meio_a.len() || j < meio_b.len() {
            if i < meio_a.len() && j < meio_b.len() && meio_a[i] == meio_b[j] {
                linhas.push((' ', meio_a[i]));
                i += 1;
                j += 1;
            } else if i < meio_a.len()
                && (j == meio_b.len() || comum[(i + 1) * largura + j] >= comum[i * largura + j + 1])
            {
                linhas.push(('-', meio_a[i]));
                i += 1;
            } else {
                linhas.push(('+', meio_b[j]));
                j += 1;
            }
        }
    }
    linhas.extend(a[a.len() - finais..].iter().map(|l| (' ', *l)));

    let perto = |n: usize| {
        let de = n.saturating_sub(CONTEXTO);
        let ate = (n + CONTEXTO + 1).min(linhas.len());
        linhas[de..ate].iter().any(|(marca, _)| *marca != ' ')
    };
    let mut saida = Vec::new();
    let mut pulando = true;
    for (n, (marca, texto)) in linhas.iter().enumerate() {
        if !perto(n) {
            pulando = true;
            continue;
        }
        if pulando {
            saida.push(format!("@@ linha {} @@", n + 1));
            pulando = false;
        }
        saida.push(format!("{marca}{texto}"));
    }
    if saida.is_empty() {
        "Sem diferenças de texto.".into()
    } else {
        saida.join("\n")
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::versionamento::{TipoDeProvedor, detectar, pasta_de_teste};

    fn linha(campos: &[&str]) -> String {
        campos.join(&CAMPO.to_string())
    }

    #[test]
    fn o_status_vira_itens_relativos_a_pasta() {
        let texto = [
            linha(&["STATUS", "41", "jogo", "org@cloud"]),
            linha(&[
                "CH",
                "/p/jogo/assets/cenas/fase 1.ron",
                "False",
                "NO_MERGES",
            ]),
            linha(&["PR", "/p/jogo/assets/novo.png", "False", "NO_MERGES"]),
            linha(&["LD", "/p/jogo/assets/velho.ron", "False", "NO_MERGES"]),
            linha(&[
                "MV",
                "100%",
                "/p/jogo/assets/a.rhai",
                "/p/jogo/assets/b.rhai",
                "False",
                "NO_MERGES",
            ]),
            linha(&["IG", "/p/jogo/build", "False", "NO_MERGES"]),
            linha(&["CO+CH", "/p/jogo/assets/c.ron", "False", "NO_MERGES"]),
        ]
        .join("\n");
        let (changeset, itens) = interpretar_status(&texto, Path::new("/p/jogo"));
        assert_eq!(changeset, Some(41));
        let lidos: Vec<_> = itens
            .iter()
            .map(|i| (i.caminho.as_str(), i.status()))
            .collect();
        assert_eq!(
            lidos,
            [
                ("assets/cenas/fase 1.ron", Some(StatusArquivo::Modificado)),
                ("assets/novo.png", Some(StatusArquivo::Novo)),
                ("assets/velho.ron", Some(StatusArquivo::Excluido)),
                ("assets/b.rhai", Some(StatusArquivo::Renomeado)),
                ("build", None),
                ("assets/c.ron", Some(StatusArquivo::Modificado)),
            ]
        );
        assert_eq!(itens[3].antigo.as_deref(), Some("assets/a.rhai"));
    }

    #[test]
    fn o_ramo_e_o_repositorio_saem_do_workspaceinfo() {
        let onde = interpretar_onde("  Branch /main/fase-2@MeuJogo@org@cloud\n").unwrap();
        assert_eq!(onde.ramo, "/main/fase-2");
        assert_eq!(onde.repositorio, "MeuJogo@org@cloud");
        let onde = interpretar_onde("Branch /main@rep:jogo@repserver:servidor:8087").unwrap();
        assert_eq!(onde.repositorio, "jogo@servidor:8087");
        assert!(interpretar_onde("nada aqui").is_none());
    }

    #[test]
    fn historico_ramos_e_travas() {
        let registro = |id: &str, comentario: &str| {
            let campos = linha(&[id, "ana", "01/12/2026 10:00", comentario]);
            format!("{campos}{REGISTRO}")
        };
        let texto = format!(
            "{}\n{}\n",
            registro("12", "duas\nlinhas"),
            registro("11", "")
        );
        let historico = interpretar_historico(&texto);
        assert_eq!(historico.len(), 2);
        assert_eq!(historico[0].id, "12");
        assert_eq!(historico[0].mensagem, "duas\nlinhas");

        let ramos = interpretar_ramos("/main\r\n/main/x\r\n\r\nTotal: 2\r\n", "/main/x");
        assert_eq!(ramos.len(), 2);
        assert!(ramos[1].atual && !ramos[0].atual);

        let travas = interpretar_travas(&linha(&["guid", "ana", "wk1", "/assets/casa.glb"]));
        assert_eq!(
            travas,
            [TravaDeArquivo {
                caminho: "assets/casa.glb".into(),
                dono: "ana".into(),
                workspace: "wk1".into(),
            }]
        );
    }

    #[test]
    fn detecta_o_workspace_e_gera_o_ignore_conf() {
        let pasta = pasta_de_teste("plastic");
        fs::create_dir(pasta.join(".plastic")).unwrap();
        assert_eq!(detectar(&pasta), Some(TipoDeProvedor::Plastic));
        // Com o workspace pronto, iniciar não chama o `cm`.
        Plastic::new(&pasta)
            .iniciar("jogo@org@cloud", false)
            .unwrap();
        assert_eq!(
            fs::read_to_string(pasta.join("ignore.conf")).unwrap(),
            "/build\n/.lixeira\n"
        );
        assert!(Plastic::new(&pasta).iniciar("  ", false).is_err());
        assert!(Plastic::conferir_nome("-x").is_err());
        assert!(Plastic::conferir_nome("/main/fase").is_ok());
        fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn o_diff_mostra_so_o_que_mudou_com_contexto() {
        let antes = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj";
        let depois = "a\nb\nc\nd\ne\nf\ng\nH\ni\nj\nk";
        assert_eq!(
            diferencas(antes, depois),
            "@@ linha 5 @@\n e\n f\n g\n-h\n+H\n i\n j\n+k"
        );
        assert_eq!(diferencas("x\n", "x\n"), "Sem diferenças de texto.");
        assert_eq!(diferencas("x", ""), "@@ linha 1 @@\n-x");
    }
}
