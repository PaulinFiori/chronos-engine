//! O provedor Git, pela CLI do sistema (que já tem as credenciais da pessoa).

use std::{
    fs,
    path::{Path, PathBuf},
};

use super::{
    ArquivoAlterado, CommitResumo, EstadoDoRepositorio, Provedor, Ramo, StatusArquivo,
    comando::{self, PRAZO_DE_REDE, PRAZO_LOCAL, Saida},
    dentro, diff_de_arquivo_novo, garantir_ignorados, guardar_na_lixeira, limitar,
};

const REMOTO: &str = "origin";

pub struct Git {
    pasta: PathBuf,
}

impl Git {
    pub fn new(pasta: &Path) -> Self {
        Self {
            pasta: pasta.into(),
        }
    }

    fn rodar(&self, argumentos: &[&str]) -> Result<Saida, String> {
        self.com_prazo(argumentos, PRAZO_LOCAL)
    }

    fn com_prazo(&self, argumentos: &[&str], prazo: std::time::Duration) -> Result<Saida, String> {
        // Nomes de arquivo valem como estão escritos, sem curingas.
        let mut todos = vec!["--literal-pathspecs", "-c", "core.quotepath=false"];
        todos.extend_from_slice(argumentos);
        comando::rodar("git", &self.pasta, &todos, prazo)
    }

    fn ok(&self, argumentos: &[&str]) -> Result<String, String> {
        self.rodar(argumentos)?.exigir()
    }

    fn rede(&self, argumentos: &[&str]) -> Result<String, String> {
        let saida = self.com_prazo(argumentos, PRAZO_DE_REDE)?;
        if !saida.ok {
            return Err(saida.mensagem());
        }
        // `fetch`, `pull` e `push` contam o que fizeram pelos dois canais.
        Ok(saida.mensagem())
    }

    /// `git init`, sem mexer no que já houver, e o `.gitignore` do projeto.
    pub fn iniciar(&self) -> Result<String, String> {
        if !self.pasta.join(".git").exists() {
            self.ok(&["init"])?;
        }
        garantir_ignorados(&self.pasta.join(".gitignore"))?;
        Ok("Repositório Git iniciado".into())
    }

    fn tem_commits(&self) -> bool {
        self.rodar(&["rev-parse", "--verify", "--quiet", "HEAD"])
            .is_ok_and(|s| s.ok)
    }

    fn no_ultimo_commit(&self, caminho: &str) -> bool {
        self.rodar(&["cat-file", "-e", &format!("HEAD:{caminho}")])
            .is_ok_and(|s| s.ok)
    }

    fn ramo_atual(&self) -> Result<String, String> {
        let nome = self.ok(&["branch", "--show-current"])?.trim().to_string();
        if nome.is_empty() {
            return Err("o repositório não está em um ramo (HEAD solta)".into());
        }
        Ok(nome)
    }

    fn conferir_nome(&self, nome: &str) -> Result<(), String> {
        let valido = !nome.starts_with('-')
            && self
                .rodar(&["check-ref-format", "--branch", nome])
                .is_ok_and(|s| s.ok);
        if valido {
            Ok(())
        } else {
            Err(format!("nome de ramo inválido: {nome}"))
        }
    }
}

/// Lê `git status --porcelain=v1 -b -z`.
fn interpretar_status(texto: &str) -> EstadoDoRepositorio {
    let mut estado = EstadoDoRepositorio::default();
    let mut itens = texto.split('\0').filter(|i| !i.is_empty());
    while let Some(item) = itens.next() {
        if let Some(cabecalho) = item.strip_prefix("## ") {
            interpretar_ramo(cabecalho, &mut estado);
            continue;
        }
        let (Some(codigo), Some(caminho)) = (item.get(..2), item.get(3..)) else {
            continue;
        };
        let renomeado = codigo.contains('R') || codigo.contains('C');
        // O nome antigo vem no item seguinte.
        let antigo = renomeado.then(|| itens.next()).flatten();
        let status = match codigo {
            "DD" | "AU" | "UD" | "UA" | "DU" | "AA" | "UU" => StatusArquivo::Conflito,
            "??" => StatusArquivo::Novo,
            _ if codigo.contains('D') => StatusArquivo::Excluido,
            _ if codigo.contains('R') => StatusArquivo::Renomeado,
            _ if codigo.contains('A') || codigo.contains('C') => StatusArquivo::Novo,
            _ => StatusArquivo::Modificado,
        };
        estado.arquivos.push(ArquivoAlterado {
            caminho: caminho.to_string(),
            antigo: antigo
                .filter(|_| status == StatusArquivo::Renomeado)
                .map(str::to_string),
            status,
        });
    }
    estado.arquivos.sort_by(|a, b| a.caminho.cmp(&b.caminho));
    estado
}

/// `main...origin/main [ahead 1, behind 2]`.
fn interpretar_ramo(texto: &str, estado: &mut EstadoDoRepositorio) {
    let texto = texto
        .strip_prefix("No commits yet on ")
        .or_else(|| texto.strip_prefix("Initial commit on "))
        .unwrap_or(texto);
    let Some((ramo, resto)) = texto.split_once("...") else {
        estado.ramo = if texto.starts_with("HEAD ") {
            "HEAD solta".into()
        } else {
            texto.to_string()
        };
        return;
    };
    estado.ramo = ramo.to_string();
    if resto.ends_with("[gone]") {
        return;
    }
    estado.a_frente = Some(0);
    estado.atras = Some(0);
    let Some((_, contagens)) = resto.split_once('[') else {
        return;
    };
    for parte in contagens.trim_end_matches(']').split(", ") {
        if let Some(n) = parte.strip_prefix("ahead ") {
            estado.a_frente = n.parse().ok();
        } else if let Some(n) = parte.strip_prefix("behind ") {
            estado.atras = n.parse().ok();
        }
    }
}

impl Provedor for Git {
    fn estado(&self) -> Result<EstadoDoRepositorio, String> {
        let texto = self.ok(&[
            // Olhar o estado não disputa o índice com um terminal aberto.
            "--no-optional-locks",
            "status",
            "--porcelain=v1",
            "-b",
            "-z",
            "--untracked-files=all",
        ])?;
        Ok(interpretar_status(&texto))
    }

    fn diff(&self, arquivo: &ArquivoAlterado) -> Result<String, String> {
        let caminho = dentro(&self.pasta, &arquivo.caminho)?;
        // Sem versão anterior não há com o que comparar.
        if arquivo.antigo.is_none()
            && (!self.tem_commits() || !self.no_ultimo_commit(&arquivo.caminho))
        {
            return diff_de_arquivo_novo(&caminho);
        }
        let mut argumentos = vec!["diff", "HEAD", "--no-color", "--no-ext-diff", "-M", "--"];
        if let Some(antigo) = &arquivo.antigo {
            argumentos.push(antigo);
        }
        argumentos.push(&arquivo.caminho);
        let texto = self.ok(&argumentos)?;
        // O cabeçalho do git não interessa; o que vale começa no primeiro trecho.
        let corpo = match texto.find("\n@@") {
            Some(inicio) => texto[inicio + 1..].to_string(),
            None if texto.contains("Binary files") => "Arquivo binário alterado.".into(),
            None => "Sem diferenças de texto.".into(),
        };
        Ok(limitar(corpo))
    }

    fn commit(&self, mensagem: &str, arquivos: &[String]) -> Result<String, String> {
        let mensagem = mensagem.trim();
        if mensagem.is_empty() {
            return Err("escreva a mensagem do commit".into());
        }
        if arquivos.is_empty() {
            return Err("marque pelo menos um arquivo".into());
        }
        let estado = self.estado()?;
        let escolhidos: Vec<&ArquivoAlterado> = estado
            .arquivos
            .iter()
            .filter(|a| arquivos.contains(&a.caminho))
            .collect();
        for arquivo in estado.conflitos() {
            let caminho = dentro(&self.pasta, &arquivo.caminho)?;
            let marcado = fs::read_to_string(caminho)
                .is_ok_and(|t| t.lines().any(|l| l.starts_with("<<<<<<< ")));
            if marcado {
                return Err(format!(
                    "{} está em conflito: resolva fora do editor antes do commit",
                    arquivo.caminho
                ));
            }
        }
        let juntando = self
            .rodar(&["rev-parse", "--verify", "--quiet", "MERGE_HEAD"])
            .is_ok_and(|s| s.ok);
        if escolhidos.len() == estado.arquivos.len() {
            self.ok(&["add", "-A", "--", "."])?;
            return self.ok(&["commit", "-m", mensagem]);
        }
        let mut caminhos: Vec<&str> = Vec::new();
        for arquivo in &escolhidos {
            caminhos.push(&arquivo.caminho);
            caminhos.extend(arquivo.antigo.as_deref());
        }
        let mut argumentos = vec!["update-index", "--add", "--remove", "--"];
        argumentos.extend_from_slice(&caminhos);
        self.ok(&argumentos)?;
        // No meio de um merge o Git não aceita commit parcial: vai o índice.
        if juntando {
            return self.ok(&["commit", "-m", mensagem]);
        }
        let preparados = self.ok(&["diff", "--cached", "--name-only", "--no-renames", "-z"])?;
        let preparados: Vec<&str> = preparados.split('\0').collect();
        caminhos.retain(|c| preparados.contains(c));
        if caminhos.is_empty() {
            return Err("não há nada de novo nos arquivos marcados".into());
        }
        let mut argumentos = vec!["commit", "-m", mensagem, "--"];
        argumentos.extend_from_slice(&caminhos);
        self.ok(&argumentos)
    }

    fn reverter(&self, arquivo: &ArquivoAlterado) -> Result<String, String> {
        let nomes = std::iter::once(&arquivo.caminho).chain(arquivo.antigo.as_ref());
        for caminho in nomes {
            dentro(&self.pasta, caminho)?;
            if self.no_ultimo_commit(caminho) {
                guardar_na_lixeira(&self.pasta, caminho, false)?;
                self.ok(&[
                    "restore",
                    "--source=HEAD",
                    "--staged",
                    "--worktree",
                    "--",
                    caminho,
                ])?;
            } else {
                // Não existia: sai do índice e vai para a lixeira.
                self.ok(&[
                    "rm",
                    "--cached",
                    "--force",
                    "--quiet",
                    "--ignore-unmatch",
                    "--",
                    caminho,
                ])?;
                guardar_na_lixeira(&self.pasta, caminho, true)?;
            }
        }
        Ok(format!(
            "Revertido: {} (a versão de antes está na .lixeira)",
            arquivo.caminho
        ))
    }

    fn historico(&self, limite: usize) -> Result<Vec<CommitResumo>, String> {
        if !self.tem_commits() {
            return Ok(Vec::new());
        }
        let limite = limite.to_string();
        let texto = self.ok(&[
            "log",
            "-n",
            &limite,
            "--date=format:%d/%m/%Y %H:%M",
            "--pretty=format:%h%x1f%an%x1f%ad%x1f%s%x1e",
        ])?;
        Ok(texto
            .split('\x1e')
            .filter_map(|registro| {
                let mut campos = registro.trim_start_matches('\n').split('\x1f');
                Some(CommitResumo {
                    id: campos.next()?.to_string(),
                    autor: campos.next()?.to_string(),
                    data: campos.next()?.to_string(),
                    mensagem: campos.next()?.to_string(),
                })
            })
            .collect())
    }

    fn ramos(&self) -> Result<Vec<Ramo>, String> {
        let locais = self.ok(&["branch", "--format=%(HEAD)%(refname:short)"])?;
        let mut ramos: Vec<Ramo> = locais
            .lines()
            // Com a HEAD solta aparece um "(HEAD detached at ...)".
            .filter(|l| !l.get(1..).is_some_and(|n| n.starts_with('(')))
            .filter_map(|linha| {
                Some(Ramo {
                    nome: linha.get(1..)?.to_string(),
                    atual: linha.starts_with('*'),
                })
            })
            .collect();
        // Os que só existem no remoto: trocar para um deles cria o local.
        let remotos = self.ok(&[
            "for-each-ref",
            "--format=%(refname:short)",
            &format!("refs/remotes/{REMOTO}"),
        ])?;
        for nome in remotos
            .lines()
            .filter_map(|l| l.strip_prefix(&format!("{REMOTO}/")))
        {
            if nome != "HEAD" && !ramos.iter().any(|r| r.nome == nome) {
                ramos.push(Ramo {
                    nome: nome.to_string(),
                    atual: false,
                });
            }
        }
        // Antes do primeiro commit o ramo existe só no nome.
        if ramos.is_empty()
            && let Ok(nome) = self.ramo_atual()
        {
            ramos.push(Ramo { nome, atual: true });
        }
        Ok(ramos)
    }

    fn criar_ramo(&self, nome: &str) -> Result<String, String> {
        self.conferir_nome(nome)?;
        self.ok(&["switch", "-c", nome])?;
        Ok(format!("Ramo {nome} criado"))
    }

    fn trocar_ramo(&self, nome: &str) -> Result<String, String> {
        self.conferir_nome(nome)?;
        self.ok(&["switch", nome])?;
        Ok(format!("No ramo {nome}"))
    }

    fn baixar(&self) -> Result<String, String> {
        let ramo = self.ramo_atual()?;
        let ligado = self
            .rodar(&["rev-parse", "--verify", "--quiet", "@{upstream}"])
            .is_ok_and(|s| s.ok);
        let mut argumentos = vec!["pull", "--no-rebase", "--no-edit"];
        if !ligado {
            argumentos.extend([REMOTO, ramo.as_str()]);
        }
        self.rede(&argumentos)
    }

    fn enviar(&self) -> Result<String, String> {
        let ramo = self.ramo_atual()?;
        self.rede(&["push", "--set-upstream", REMOTO, &ramo])
    }

    fn buscar(&self) -> Result<String, String> {
        self.rede(&["fetch", "--prune", REMOTO])
    }

    fn remoto(&self) -> Result<Option<String>, String> {
        let saida = self.rodar(&["remote", "get-url", REMOTO])?;
        Ok(saida.ok.then(|| saida.saida.trim().to_string()))
    }

    fn definir_remoto(&self, url: &str) -> Result<String, String> {
        let url = url.trim();
        if url.starts_with('-') {
            return Err("endereço inválido".into());
        }
        let existe = self.remoto()?.is_some();
        match (existe, url.is_empty()) {
            (false, true) => return Ok("Sem remoto".into()),
            (true, true) => self.ok(&["remote", "remove", REMOTO])?,
            (true, false) => self.ok(&["remote", "set-url", REMOTO, url])?,
            (false, false) => self.ok(&["remote", "add", REMOTO, url])?,
        };
        Ok(if url.is_empty() {
            "Remoto removido".into()
        } else {
            "Remoto configurado".into()
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::versionamento::{TipoDeProvedor, detectar, pasta_de_teste};

    /// Um repositório isolado da configuração da máquina.
    fn repositorio(nome: &str) -> (PathBuf, Git) {
        let pasta = pasta_de_teste(nome);
        let git = Git::new(&pasta);
        git.iniciar().unwrap();
        for (chave, valor) in [
            ("user.name", "Teste"),
            ("user.email", "teste@exemplo.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
            ("core.hooksPath", "nenhum"),
        ] {
            git.ok(&["config", chave, valor]).unwrap();
        }
        git.ok(&["symbolic-ref", "HEAD", "refs/heads/principal"])
            .unwrap();
        (pasta, git)
    }

    fn achar(git: &Git, caminho: &str) -> ArquivoAlterado {
        let estado = git.estado().unwrap();
        let achado = estado.arquivos.iter().find(|a| a.caminho == caminho);
        achado.cloned().unwrap_or_else(|| panic!("sem {caminho}"))
    }

    fn tudo(git: &Git) -> Vec<String> {
        let estado = git.estado().unwrap();
        estado.arquivos.into_iter().map(|a| a.caminho).collect()
    }

    #[test]
    fn o_fluxo_completo_num_repositorio_de_verdade() {
        let (pasta, git) = repositorio("fluxo");
        assert_eq!(detectar(&pasta), Some(TipoDeProvedor::Git));
        assert_eq!(
            fs::read_to_string(pasta.join(".gitignore")).unwrap(),
            "/build\n/.lixeira\n"
        );
        assert!(git.historico(10).unwrap().is_empty());

        fs::create_dir_all(pasta.join("assets/cenas")).unwrap();
        fs::create_dir_all(pasta.join("build")).unwrap();
        fs::write(pasta.join("build/jogo"), "x").unwrap();
        fs::write(pasta.join("assets/cenas/fase 1.ron"), "um\n").unwrap();
        fs::write(pasta.join("assets/nota.md"), "a\n").unwrap();
        let estado = git.estado().unwrap();
        assert_eq!(estado.ramo, "principal");
        // O build é ignorado e os nomes com espaço vêm inteiros.
        assert_eq!(
            tudo(&git),
            [".gitignore", "assets/cenas/fase 1.ron", "assets/nota.md"]
        );
        let novo = achar(&git, "assets/nota.md");
        assert_eq!(novo.status, StatusArquivo::Novo);
        assert_eq!(git.diff(&novo).unwrap(), "+a");

        // Só os marcados entram.
        git.commit("primeiro", &[".gitignore".into(), "assets/nota.md".into()])
            .unwrap();
        assert_eq!(tudo(&git), ["assets/cenas/fase 1.ron"]);
        git.commit("cena", &tudo(&git)).unwrap();
        assert!(tudo(&git).is_empty());
        let historico = git.historico(10).unwrap();
        assert_eq!(historico.len(), 2);
        assert_eq!(historico[0].mensagem, "cena");
        assert_eq!(historico[0].autor, "Teste");
        assert!(git.commit("  ", &["x".into()]).is_err());

        // Diff e reversão de um modificado: o que se perde fica na lixeira.
        fs::write(pasta.join("assets/nota.md"), "b\n").unwrap();
        let modificado = achar(&git, "assets/nota.md");
        assert_eq!(modificado.status, StatusArquivo::Modificado);
        let diff = git.diff(&modificado).unwrap();
        assert!(diff.contains("-a") && diff.contains("+b"), "{diff}");
        git.reverter(&modificado).unwrap();
        assert_eq!(
            fs::read_to_string(pasta.join("assets/nota.md")).unwrap(),
            "a\n"
        );
        assert_eq!(
            fs::read_to_string(pasta.join(".lixeira/1-nota.md")).unwrap(),
            "b\n"
        );

        // Excluído volta; novo vai para a lixeira.
        fs::remove_file(pasta.join("assets/nota.md")).unwrap();
        let excluido = achar(&git, "assets/nota.md");
        assert_eq!(excluido.status, StatusArquivo::Excluido);
        git.reverter(&excluido).unwrap();
        assert!(pasta.join("assets/nota.md").is_file());
        fs::write(pasta.join("assets/extra.ron"), "x").unwrap();
        git.reverter(&achar(&git, "assets/extra.ron")).unwrap();
        assert!(!pasta.join("assets/extra.ron").exists());
        assert!(tudo(&git).is_empty());

        // Ramos.
        git.criar_ramo("fase-2").unwrap();
        assert!(git.criar_ramo("-x").is_err());
        fs::write(pasta.join("assets/so_no_ramo.ron"), "x").unwrap();
        git.commit("no ramo", &tudo(&git)).unwrap();
        let ramos = git.ramos().unwrap();
        assert!(ramos.contains(&Ramo {
            nome: "fase-2".into(),
            atual: true
        }));
        git.trocar_ramo("principal").unwrap();
        assert!(!pasta.join("assets/so_no_ramo.ron").exists());
        git.trocar_ramo("fase-2").unwrap();
        assert!(pasta.join("assets/so_no_ramo.ron").exists());
        fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn renomeado_e_conflito_sao_sinalizados() {
        let (pasta, git) = repositorio("conflito");
        fs::write(pasta.join("a.ron"), "linha\noutra\nmais uma\n").unwrap();
        git.commit("base", &tudo(&git)).unwrap();
        git.ok(&["mv", "a.ron", "b.ron"]).unwrap();
        let renomeado = achar(&git, "b.ron");
        assert_eq!(renomeado.status, StatusArquivo::Renomeado);
        assert_eq!(renomeado.antigo.as_deref(), Some("a.ron"));
        git.reverter(&renomeado).unwrap();
        assert!(pasta.join("a.ron").exists() && !pasta.join("b.ron").exists());

        git.criar_ramo("outro").unwrap();
        fs::write(pasta.join("a.ron"), "deles\n").unwrap();
        git.commit("deles", &tudo(&git)).unwrap();
        git.trocar_ramo("principal").unwrap();
        fs::write(pasta.join("a.ron"), "meu\n").unwrap();
        git.commit("meu", &tudo(&git)).unwrap();
        assert!(!git.rodar(&["merge", "outro"]).unwrap().ok);
        let conflito = achar(&git, "a.ron");
        assert_eq!(conflito.status, StatusArquivo::Conflito);
        let erro = git.commit("junta", &tudo(&git)).unwrap_err();
        assert!(erro.contains("conflito"), "{erro}");
        // Resolvido fora, o commit passa.
        fs::write(pasta.join("a.ron"), "os dois\n").unwrap();
        git.commit("junta", &tudo(&git)).unwrap();
        assert!(tudo(&git).is_empty());
        fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn envia_e_baixa_de_um_remoto_local() {
        let (pasta, git) = repositorio("remoto");
        let servidor = pasta_de_teste("remoto-servidor");
        Git::new(&servidor).ok(&["init", "--bare"]).unwrap();
        fs::write(pasta.join("a.ron"), "a\n").unwrap();
        git.commit("base", &tudo(&git)).unwrap();
        assert_eq!(git.remoto().unwrap(), None);
        let url = servidor.to_string_lossy().into_owned();
        git.definir_remoto(&url).unwrap();
        assert_eq!(git.remoto().unwrap(), Some(url));
        git.enviar().unwrap();
        assert_eq!(git.estado().unwrap().a_frente, Some(0));
        fs::write(pasta.join("a.ron"), "b\n").unwrap();
        git.commit("mais", &tudo(&git)).unwrap();
        assert_eq!(git.estado().unwrap().a_frente, Some(1));
        git.buscar().unwrap();
        git.baixar().unwrap();
        git.definir_remoto("").unwrap();
        assert_eq!(git.remoto().unwrap(), None);
        fs::remove_dir_all(pasta).unwrap();
        fs::remove_dir_all(servidor).unwrap();
    }

    #[test]
    fn o_cabecalho_do_status_traz_frente_e_atras() {
        let estado = interpretar_status("## main...origin/main [ahead 2, behind 3]\0 M a\0");
        assert_eq!(
            (estado.ramo.as_str(), estado.a_frente, estado.atras),
            ("main", Some(2), Some(3))
        );
        let novo = interpretar_status("## No commits yet on main\0");
        assert_eq!((novo.ramo.as_str(), novo.a_frente), ("main", None));
        let sumido = interpretar_status("## x...origin/x [gone]\0");
        assert_eq!((sumido.ramo.as_str(), sumido.atras), ("x", None));
    }
}
