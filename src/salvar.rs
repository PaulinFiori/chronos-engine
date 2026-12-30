//! O progresso do jogador: valores por chave e o retrato do jogo, em espaços de
//! salvamento na pasta de dados do usuário.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

use rhai::{Array, Dynamic, Map};
use serde::{Deserialize, Serialize};

/// Um valor de script que vai para o arquivo.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Dado {
    Nada,
    Logico(bool),
    Inteiro(i64),
    Numero(f64),
    Texto(String),
    Lista(Vec<Dado>),
    Mapa(BTreeMap<String, Dado>),
}

impl Dado {
    /// O que não dá para guardar (funções, por exemplo) vira `Nada`.
    pub fn de(valor: &Dynamic) -> Self {
        if let Ok(v) = valor.as_bool() {
            Self::Logico(v)
        } else if let Ok(v) = valor.as_int() {
            Self::Inteiro(v)
        } else if let Ok(v) = valor.as_float() {
            Self::Numero(v)
        } else if let Some(v) = valor.read_lock::<Array>() {
            Self::Lista(v.iter().map(Self::de).collect())
        } else if let Some(v) = valor.read_lock::<Map>() {
            let par = |(k, v): (&rhai::Identifier, &Dynamic)| (k.to_string(), Self::de(v));
            Self::Mapa(v.iter().map(par).collect())
        } else {
            valor.clone().into_string().map_or(Self::Nada, Self::Texto)
        }
    }

    pub fn para(&self) -> Dynamic {
        match self {
            Self::Nada => Dynamic::UNIT,
            Self::Logico(v) => (*v).into(),
            Self::Inteiro(v) => (*v).into(),
            Self::Numero(v) => Dynamic::from_float(*v),
            Self::Texto(v) => v.clone().into(),
            Self::Lista(v) => v.iter().map(Self::para).collect::<Array>().into(),
            Self::Mapa(v) => v
                .iter()
                .map(|(k, v)| (k.as_str().into(), v.para()))
                .collect::<Map>()
                .into(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default)]
pub struct ObjetoSalvo {
    pub posicao: Option<(f32, f32, f32)>,
    /// Quaternião.
    pub rotacao: Option<(f32, f32, f32, f32)>,
    pub variaveis: BTreeMap<String, Dado>,
    pub visivel: Option<bool>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default)]
pub struct Salvamento {
    /// Relativa a `assets/`; vazia enquanto só há valores por chave.
    pub cena: String,
    pub globais: BTreeMap<String, Dado>,
    pub valores: BTreeMap<String, Dado>,
    /// Pelo nome do objeto.
    pub objetos: BTreeMap<String, ObjetoSalvo>,
    /// Os que salvavam algo e já tinham sido destruídos.
    pub destruidos: Vec<String>,
}

/// A pasta de dados deste jogo: a mesma no editor e no build.
/// `CHRONOS_DADOS` troca a pasta, para testes e capturas. Na Web vira prefixo no `localStorage`.
pub fn pasta_de_dados(jogo: &str) -> Option<PathBuf> {
    let mut nome: String = jogo
        .chars()
        .map(|c| match c {
            c if c.is_alphanumeric() || " -_.".contains(c) => c,
            _ => '_',
        })
        .collect();
    if nome.trim_matches(['.', ' ']).is_empty() {
        nome = "jogo".into();
    }
    #[cfg(target_arch = "wasm32")]
    {
        Some(PathBuf::from(format!("chronos-web-{nome}")))
    }
    #[cfg(target_os = "android")]
    {
        let base = bevy::android::ANDROID_APP
            .get()
            .and_then(|app| app.internal_data_path())?;
        Some(base.join("chronos-jogos").join(nome))
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        if let Some(pasta) = std::env::var_os("CHRONOS_DADOS") {
            return Some(pasta.into());
        }
        let variavel = |nome: &str| {
            std::env::var_os(nome)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let base = if cfg!(windows) {
            variavel("APPDATA")
        } else {
            variavel("XDG_DATA_HOME").or_else(|| Some(crate::config::casa()?.join(".local/share")))
        };
        Some(base?.join("chronos-jogos").join(nome))
    }
}

#[cfg(target_arch = "wasm32")]
fn chave_web(caminho: &Path) -> String {
    let texto = caminho.to_string_lossy().replace('\\', "/");
    format!("chronos:{texto}")
}

#[cfg(target_arch = "wasm32")]
fn armazenamento_web() -> Result<web_sys::Storage, String> {
    web_sys::window()
        .ok_or_else(|| "sem janela do navegador".to_string())?
        .local_storage()
        .map_err(|_| "localStorage indisponível".to_string())?
        .ok_or_else(|| "localStorage desabilitado".to_string())
}

/// Lê um texto salvo na pasta de dados (disco no desktop, `localStorage` na Web).
pub fn ler_texto_salvo(caminho: &Path) -> Result<Option<String>, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let storage = armazenamento_web()?;
        storage
            .get_item(&chave_web(caminho))
            .map_err(|_| "erro ao ler localStorage".to_string())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        match fs::read_to_string(caminho) {
            Ok(texto) => Ok(Some(texto)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", caminho.display())),
        }
    }
}

/// Grava ao lado e troca de nome: se o jogo fechar no meio, o arquivo anterior
/// continua inteiro. Na Web grava no `localStorage`.
pub fn gravar_inteiro(caminho: &Path, texto: &str) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        let storage = armazenamento_web()?;
        storage
            .set_item(&chave_web(caminho), texto)
            .map_err(|_| "erro ao gravar no localStorage".to_string())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let erro = |e: std::io::Error| e.to_string();
        let pasta = caminho.parent().ok_or("caminho sem pasta")?;
        fs::create_dir_all(pasta).map_err(erro)?;
        let temporario = caminho.with_extension("tmp");
        let mut arquivo = fs::File::create(&temporario).map_err(erro)?;
        arquivo.write_all(texto.as_bytes()).map_err(erro)?;
        arquivo.sync_all().map_err(erro)?;
        drop(arquivo);
        fs::rename(&temporario, caminho).map_err(erro)?;
        // Garante a troca de nome no disco (no Windows não dá para abrir a pasta).
        #[cfg(unix)]
        fs::File::open(pasta)
            .and_then(|p| p.sync_all())
            .map_err(erro)?;
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default)]
pub struct DadosGlobais {
    pub valores: BTreeMap<String, Dado>,
}

pub fn arquivo_do_espaco(pasta: &Path, espaco: u32) -> PathBuf {
    pasta.join(format!("salvamento_{espaco}.ron"))
}

pub fn arquivo_global(pasta: &Path) -> PathBuf {
    pasta.join("global.ron")
}

/// Lê os dados compartilhados entre todos os salvamentos. `None` sem arquivo;
/// erro se o arquivo existir e não puder ser lido.
pub fn ler_globais(pasta: &Path) -> Result<Option<DadosGlobais>, String> {
    let caminho = arquivo_global(pasta);
    match ler_texto_salvo(&caminho)? {
        Some(texto) => ron::from_str(&texto)
            .map(Some)
            .map_err(|e| format!("{}: {e}", caminho.display())),
        None => Ok(None),
    }
}

pub fn gravar_globais(pasta: &Path, dados: &DadosGlobais) -> Result<(), String> {
    let formato = ron::ser::PrettyConfig::default();
    let texto = ron::ser::to_string_pretty(dados, formato).map_err(|e| e.to_string())?;
    gravar_inteiro(&arquivo_global(pasta), &texto)
}

/// `None` sem arquivo; erro se ele existe e não dá para ler.
pub fn ler(pasta: &Path, espaco: u32) -> Result<Option<Salvamento>, String> {
    let caminho = arquivo_do_espaco(pasta, espaco);
    match ler_texto_salvo(&caminho)? {
        Some(texto) => ron::from_str(&texto)
            .map(Some)
            .map_err(|e| format!("{}: {e}", caminho.display())),
        None => Ok(None),
    }
}

pub fn gravar(pasta: &Path, espaco: u32, salvamento: &Salvamento) -> Result<(), String> {
    let formato = ron::ser::PrettyConfig::default();
    let texto = ron::ser::to_string_pretty(salvamento, formato).map_err(|e| e.to_string())?;
    gravar_inteiro(&arquivo_do_espaco(pasta, espaco), &texto)
}

/// Há um jogo salvo (e não só valores soltos) no espaço.
pub fn existe(pasta: &Path, espaco: u32) -> bool {
    matches!(ler(pasta, espaco), Ok(Some(s)) if !s.cena.is_empty())
}

/// O progresso do Play em andamento.
#[derive(Default, Debug)]
pub struct Progresso {
    pub pasta: Option<PathBuf>,
    pub espaco: u32,
    valores: BTreeMap<String, Dado>,
    sujo: bool,
    /// Dados compartilhados entre todos os espaços de salvamento (`global.ron`).
    globais_salvos: BTreeMap<String, Dado>,
    globais_sujo: bool,
    /// Um jogo carregado, esperando a cena dele ser aberta.
    pub aplicar: Option<Salvamento>,
    /// Os objetos desta cena que salvam algo, para saber quais sumiram.
    pub candidatos: BTreeSet<String>,
}

impl Progresso {
    /// Começa um Play: lê os valores do espaço 1 e os dados globais compartilhados.
    pub fn comecar(&mut self, pasta: Option<PathBuf>) -> Result<(), String> {
        *self = Self {
            pasta,
            ..Self::default()
        };
        let mut erro = None;
        if let Some(pasta) = &self.pasta {
            match ler_globais(pasta) {
                Ok(dados) => {
                    self.globais_salvos = dados.map_or_else(BTreeMap::new, |d| d.valores);
                }
                Err(e) => erro = Some(e),
            }
        }
        if let Err(e) = self.usar(1) {
            return Err(e);
        }
        match erro {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// O espaço que `salvar_valor` e `ler_valor` usam. 0 é o atual.
    pub fn usar(&mut self, espaco: u32) -> Result<(), String> {
        if espaco == 0 {
            return Ok(());
        }
        self.gravar_valores()?;
        self.espaco = espaco;
        self.valores = match &self.pasta {
            Some(pasta) => ler(pasta, espaco)?.map_or_else(BTreeMap::new, |s| s.valores),
            None => BTreeMap::new(),
        };
        Ok(())
    }

    pub fn do_espaco(&self, espaco: u32) -> u32 {
        if espaco == 0 {
            self.espaco.max(1)
        } else {
            espaco
        }
    }

    pub fn ler_valor(&self, chave: &str) -> Option<Dynamic> {
        self.valores.get(chave).map(Dado::para)
    }

    pub fn salvar_valor(&mut self, chave: &str, valor: &Dynamic) {
        let dado = Dado::de(valor);
        if self.valores.get(chave) != Some(&dado) {
            self.valores.insert(chave.into(), dado);
            self.sujo = true;
        }
    }

    pub fn apagar_valor(&mut self, chave: &str) {
        self.sujo |= self.valores.remove(chave).is_some();
    }

    pub fn ler_global(&self, chave: &str) -> Option<Dynamic> {
        self.globais_salvos.get(chave).map(Dado::para)
    }

    pub fn salvar_global(&mut self, chave: &str, valor: &Dynamic) {
        let dado = Dado::de(valor);
        if self.globais_salvos.get(chave) != Some(&dado) {
            self.globais_salvos.insert(chave.into(), dado);
            self.globais_sujo = true;
        }
    }

    pub fn apagar_global(&mut self, chave: &str) {
        self.globais_sujo |= self.globais_salvos.remove(chave).is_some();
    }

    pub fn limpar_globais(&mut self) {
        if !self.globais_salvos.is_empty() {
            self.globais_salvos.clear();
            self.globais_sujo = true;
        }
    }

    /// Grava os valores mudados (do espaço e globais), sem tocar no jogo salvo do espaço.
    pub fn gravar_valores(&mut self) -> Result<(), String> {
        let mut erro = None;
        if std::mem::take(&mut self.sujo) {
            match &self.pasta {
                Some(pasta) => {
                    // Um arquivo estragado não é trocado por um vazio.
                    match ler(pasta, self.espaco).and_then(|atual| {
                        let mut salvamento = atual.unwrap_or_default();
                        salvamento.valores = self.valores.clone();
                        gravar(pasta, self.espaco, &salvamento)
                    }) {
                        Ok(()) => {}
                        Err(e) => erro = Some(e),
                    }
                }
                None => erro = Some("sem pasta do usuário para salvar".into()),
            }
        }
        if std::mem::take(&mut self.globais_sujo) {
            match &self.pasta {
                Some(pasta) => {
                    // Um `global.ron` estragado também não é sobrescrito.
                    let gravado = ler_globais(pasta).and_then(|_| {
                        gravar_globais(
                            pasta,
                            &DadosGlobais {
                                valores: self.globais_salvos.clone(),
                            },
                        )
                    });
                    if let Err(e) = gravado
                        && erro.is_none()
                    {
                        erro = Some(e);
                    }
                }
                None if erro.is_none() => erro = Some("sem pasta do usuário para salvar".into()),
                None => {}
            }
        }
        match erro {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// Grava o jogo no espaço, que passa a ser o atual.
    pub fn salvar_jogo(&mut self, espaco: u32, mut jogo: Salvamento) -> Result<(), String> {
        let espaco = self.do_espaco(espaco);
        let pasta = self
            .pasta
            .clone()
            .ok_or("sem pasta do usuário para salvar")?;
        jogo.valores = self.valores.clone();
        gravar(&pasta, espaco, &jogo)?;
        self.espaco = espaco;
        self.sujo = false;
        Ok(())
    }

    /// Lê o espaço e o deixa para ser aplicado; devolve a cena a abrir.
    pub fn carregar_jogo(&mut self, espaco: u32) -> Result<String, String> {
        let espaco = self.do_espaco(espaco);
        let pasta = self.pasta.clone().ok_or("sem pasta do usuário")?;
        let jogo = ler(&pasta, espaco)?
            .filter(|s| !s.cena.is_empty())
            .ok_or_else(|| format!("não há jogo salvo no espaço {espaco}"))?;
        self.gravar_valores()?;
        self.espaco = espaco;
        self.valores = jogo.valores.clone();
        let cena = jogo.cena.clone();
        self.aplicar = Some(jogo);
        Ok(cena)
    }

    pub fn apagar(&mut self, espaco: u32) -> Result<(), String> {
        let espaco = self.do_espaco(espaco);
        let pasta = self.pasta.as_ref().ok_or("sem pasta do usuário")?;
        if espaco == self.espaco {
            self.valores.clear();
            self.sujo = false;
        }
        let caminho = arquivo_do_espaco(pasta, espaco);
        #[cfg(target_arch = "wasm32")]
        {
            let storage = armazenamento_web()?;
            storage
                .remove_item(&chave_web(&caminho))
                .map_err(|_| "erro ao apagar do localStorage".to_string())
        }
        #[cfg(not(target_arch = "wasm32"))]
        match fs::remove_file(caminho) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

pub type ProgressoPartilhado = Arc<RwLock<Progresso>>;

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta(nome: &str) -> PathBuf {
        let pasta =
            std::env::temp_dir().join(format!("chronos-salvar-{}-{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&pasta);
        pasta
    }

    #[test]
    fn valores_e_jogo_ficam_por_espaco_e_sobrevivem() {
        let pasta = pasta("espacos");
        let mut p = Progresso::default();
        p.comecar(Some(pasta.clone())).unwrap();
        p.salvar_valor("moedas", &Dynamic::from(3_i64));
        p.gravar_valores().unwrap();
        assert!(!existe(&pasta, 1), "só valores não é um jogo salvo");
        let jogo = Salvamento {
            cena: "cenas/a.ron".into(),
            ..Default::default()
        };
        p.salvar_jogo(2, jogo).unwrap();
        assert!(existe(&pasta, 2));
        assert_eq!(p.espaco, 2);

        let mut outro = Progresso::default();
        outro.comecar(Some(pasta.clone())).unwrap();
        assert_eq!(outro.ler_valor("moedas").unwrap().as_int(), Ok(3));
        assert_eq!(outro.carregar_jogo(2).unwrap(), "cenas/a.ron");
        assert!(outro.carregar_jogo(3).is_err());
        outro.apagar(2).unwrap();
        assert!(!existe(&pasta, 2));
        fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn um_arquivo_estragado_nao_e_sobrescrito_e_a_gravacao_e_por_troca_de_nome() {
        let pasta = pasta("estragado");
        fs::create_dir_all(&pasta).unwrap();
        let caminho = arquivo_do_espaco(&pasta, 1);
        fs::write(&caminho, "(cena:").unwrap();
        let mut p = Progresso {
            pasta: Some(pasta.clone()),
            espaco: 1,
            ..Default::default()
        };
        p.salvar_valor("x", &Dynamic::from(1_i64));
        assert!(p.gravar_valores().is_err());
        assert_eq!(fs::read_to_string(&caminho).unwrap(), "(cena:");

        // Uma gravação interrompida deixa só o temporário: o anterior vale.
        gravar(
            &pasta,
            1,
            &Salvamento {
                cena: "cenas/a.ron".into(),
                ..Default::default()
            },
        )
        .unwrap();
        fs::write(caminho.with_extension("tmp"), "(cen").unwrap();
        assert_eq!(ler(&pasta, 1).unwrap().unwrap().cena, "cenas/a.ron");
        fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn o_dado_volta_igual() {
        let mut mapa = Map::new();
        mapa.insert("a".into(), vec![Dynamic::from(1_i64), "b".into()].into());
        mapa.insert("c".into(), Dynamic::from_float(1.5));
        let dado = Dado::de(&mapa.into());
        assert_eq!(Dado::de(&dado.para()), dado);
    }

    #[test]
    fn dados_globais_sao_compartilhados_entre_espacos_e_protegidos() {
        let pasta = pasta("globais");
        let mut p = Progresso::default();
        p.comecar(Some(pasta.clone())).unwrap();
        p.salvar_global("bau", &Dynamic::from("espada"));
        p.salvar_global("recorde", &Dynamic::from(42_i64));
        p.salvar_valor("moedas", &Dynamic::from(7_i64));
        p.gravar_valores().unwrap();
        assert!(arquivo_global(&pasta).is_file());

        // Trocar de espaço ou apagar o espaço 1 não afeta o global.
        p.usar(2).unwrap();
        assert!(p.ler_valor("moedas").is_none());
        assert_eq!(
            p.ler_global("bau").unwrap().into_string().unwrap(),
            "espada"
        );
        assert_eq!(p.ler_global("recorde").unwrap().as_int(), Ok(42));
        p.apagar(1).unwrap();
        assert_eq!(p.ler_global("recorde").unwrap().as_int(), Ok(42));

        // Nova sessão relê o global.ron do disco.
        let mut outro = Progresso::default();
        outro.comecar(Some(pasta.clone())).unwrap();
        assert_eq!(
            outro.ler_global("bau").unwrap().into_string().unwrap(),
            "espada"
        );
        assert_eq!(outro.ler_global("recorde").unwrap().as_int(), Ok(42));
        outro.apagar_global("bau");
        outro.gravar_valores().unwrap();

        let mut terceiro = Progresso::default();
        terceiro.comecar(Some(pasta.clone())).unwrap();
        assert!(terceiro.ler_global("bau").is_none());
        assert_eq!(terceiro.ler_global("recorde").unwrap().as_int(), Ok(42));
        terceiro.limpar_globais();
        terceiro.gravar_valores().unwrap();

        let mut quarto = Progresso::default();
        quarto.comecar(Some(pasta.clone())).unwrap();
        assert!(quarto.ler_global("recorde").is_none());

        // Arquivo global.ron corrompido não é sobrescrito.
        fs::write(arquivo_global(&pasta), "(valores:").unwrap();
        quarto.salvar_global("x", &Dynamic::from(1_i64));
        assert!(quarto.gravar_valores().is_err());
        assert_eq!(
            fs::read_to_string(arquivo_global(&pasta)).unwrap(),
            "(valores:"
        );
        fs::remove_dir_all(pasta).unwrap();
    }
}
