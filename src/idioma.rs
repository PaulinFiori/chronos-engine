//! Tradução do jogo para outros idiomas (localização), guardada em
//! `assets/idiomas/<codigo>.ron`. Textos da interface que começam com `@chave`
//! são traduzidos automaticamente; scripts usam `traduzir()`, `traduzir_com()`
//! e `idioma()`.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    cena::VersaoDosMateriais, config::ConfigDoProjeto, jogo::Jogo, opcoes::Opcoes, projeto::Projeto,
};

/// Um arquivo de idioma em `assets/idiomas/<codigo>.ron`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Idioma {
    /// Nome legível para menus (ex.: "Português", "English").
    pub nome: String,
    /// Chave -> texto traduzido.
    pub textos: BTreeMap<String, String>,
}

impl Idioma {
    pub fn ler(caminho: &Path) -> Result<Self, String> {
        let texto = fs::read_to_string(caminho).map_err(|e| e.to_string())?;
        Self::interpretar(&texto)
    }

    pub fn interpretar(texto: &str) -> Result<Self, String> {
        ron::from_str(texto).map_err(|e| e.to_string())
    }

    pub fn texto(&self) -> Result<String, String> {
        let formato = ron::ser::PrettyConfig::default();
        ron::ser::to_string_pretty(self, formato).map_err(|e| e.to_string())
    }
}

/// Estado das traduções em memória (usado pela interface, pelos scripts e pelo editor).
#[derive(Resource, Debug, Clone, Default)]
pub struct Traducoes {
    pub idiomas: BTreeMap<String, Idioma>,
    /// Código ativo agora (no Play vem de `Opcoes`; no editor, de `previa` ou `padrao`).
    pub atual: String,
    /// Idioma padrão do projeto (`ConfigDoProjeto::idioma_padrao`), usado como fallback.
    pub padrao: String,
    /// Escolha de prévia no editor, sem alterar `projeto.ron` nem `opcoes.ron`.
    pub previa: Option<String>,
    pub versao: u64,
    carregado: bool,
}

impl Traducoes {
    /// Lê todos os `.ron` válidos da pasta `assets/idiomas/`.
    pub fn carregar(&mut self, raiz: &Path, padrao: &str) {
        let mut novos = BTreeMap::new();
        let pasta = raiz.join("idiomas");
        if let Ok(itens) = fs::read_dir(&pasta) {
            for item in itens.flatten() {
                let caminho = item.path();
                if caminho.extension().and_then(|e| e.to_str()) != Some("ron") || !caminho.is_file()
                {
                    continue;
                }
                let Some(codigo) = caminho.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                match Idioma::ler(&caminho) {
                    Ok(idioma) => {
                        novos.insert(codigo.to_string(), idioma);
                    }
                    Err(erro) => warn!("idiomas/{codigo}.ron: {erro}"),
                }
            }
        }
        self.idiomas = novos;
        self.padrao = self.escolher_padrao(padrao);
        if self.atual.is_empty() || !self.idiomas.contains_key(&self.atual) {
            self.atual = self.padrao.clone();
        }
        self.carregado = true;
        self.versao += 1;
    }

    fn escolher_padrao(&self, pedido: &str) -> String {
        if !pedido.is_empty() && self.idiomas.contains_key(pedido) {
            return pedido.to_string();
        }
        self.idiomas.keys().next().cloned().unwrap_or_default()
    }

    /// Grava um arquivo de idioma em `assets/idiomas/<codigo>.ron` e atualiza a memória.
    pub fn gravar(&mut self, raiz: &Path, codigo: &str, idioma: Idioma) -> Result<(), String> {
        let codigo = codigo.trim();
        if codigo.is_empty() || codigo.contains(['/', '\\', '.', ':']) {
            return Err("código de idioma inválido (ex.: pt-BR, en, es)".into());
        }
        let pasta = raiz.join("idiomas");
        fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
        let caminho = pasta.join(format!("{codigo}.ron"));
        let conteudo = idioma.texto()?;
        fs::write(&caminho, conteudo).map_err(|e| e.to_string())?;
        crate::vigia::anotar(&caminho);
        self.idiomas.insert(codigo.to_string(), idioma);
        if self.padrao.is_empty() {
            self.padrao = codigo.to_string();
        }
        if self.atual.is_empty() {
            self.atual = self.padrao.clone();
        }
        self.versao += 1;
        Ok(())
    }

    /// Lista ordenada de códigos disponíveis.
    pub fn codigos(&self) -> Vec<String> {
        self.idiomas.keys().cloned().collect()
    }

    /// Lista ordenada de `(codigo, nome_para_exibir)`.
    pub fn opcoes(&self) -> Vec<(String, String)> {
        self.idiomas
            .iter()
            .map(|(codigo, idioma)| {
                let rotulo = if idioma.nome.trim().is_empty() {
                    codigo.clone()
                } else {
                    idioma.nome.clone()
                };
                (codigo.clone(), rotulo)
            })
            .collect()
    }

    /// União ordenada de todas as chaves presentes em qualquer idioma.
    pub fn chaves(&self) -> Vec<String> {
        let mut todas = BTreeSet::new();
        for idioma in self.idiomas.values() {
            todas.extend(idioma.textos.keys().cloned());
        }
        todas.into_iter().collect()
    }

    /// Traduz uma chave no idioma ativo, caindo para o padrão; sem tradução, devolve a chave.
    pub fn traduzir<'a>(&'a self, chave: &'a str) -> &'a str {
        if let Some(t) = self
            .idiomas
            .get(&self.atual)
            .and_then(|i| i.textos.get(chave))
            .filter(|s| !s.is_empty())
        {
            return t;
        }
        if let Some(t) = self
            .idiomas
            .get(&self.padrao)
            .and_then(|i| i.textos.get(chave))
            .filter(|s| !s.is_empty())
        {
            return t;
        }
        chave
    }

    /// Traduz uma chave substituindo `{0}`, `{1}`, ... pelos valores dados.
    #[cfg(test)]
    pub fn traduzir_com(&self, chave: &str, args: &[String]) -> String {
        interpolar(self.traduzir(chave), args)
    }

    /// Resolve um texto da interface: se começa com `@chave`, traduz a chave;
    /// caso contrário devolve o texto literal sem alterar.
    pub fn resolver(&self, texto: &str) -> String {
        if let Some(chave) = texto.strip_prefix('@')
            && !chave.is_empty()
        {
            return self.traduzir(chave).to_string();
        }
        texto.to_string()
    }

    /// Mapa efetivo (padrão + sobrescritas do idioma ativo) para os scripts.
    pub fn mapa_efetivo(&self) -> BTreeMap<String, String> {
        let mut mapa = BTreeMap::new();
        if let Some(padrao) = self.idiomas.get(&self.padrao) {
            for (k, v) in &padrao.textos {
                if !v.is_empty() {
                    mapa.insert(k.clone(), v.clone());
                }
            }
        }
        if let Some(atual) = self.idiomas.get(&self.atual) {
            for (k, v) in &atual.textos {
                if !v.is_empty() {
                    mapa.insert(k.clone(), v.clone());
                }
            }
        }
        mapa
    }
}

/// Substitui `{0}`, `{1}`, ... pelos argumentos dados.
pub fn interpolar(texto: &str, args: &[String]) -> String {
    let mut saida = texto.to_string();
    for (i, valor) in args.iter().enumerate() {
        saida = saida.replace(&format!("{{{i}}}"), valor);
    }
    saida
}

fn sincronizar(
    mut traducoes: ResMut<Traducoes>,
    projeto: Res<Projeto>,
    config: Option<Res<ConfigDoProjeto>>,
    opcoes: Option<Res<Opcoes>>,
    jogo: Option<Res<Jogo>>,
    versao: Option<Res<VersaoDosMateriais>>,
    mut ultima_versao: Local<u32>,
) {
    let padrao_cfg = config.as_deref().map_or("", |c| c.idioma_padrao.as_str());
    let versao_arq = versao.as_deref().map_or(0, |v| v.0);
    if !traducoes.carregado || versao_arq != *ultima_versao {
        *ultima_versao = versao_arq;
        traducoes.carregar(&projeto.raiz, padrao_cfg);
    }
    let novo_padrao = traducoes.escolher_padrao(padrao_cfg);
    if traducoes.padrao != novo_padrao {
        traducoes.padrao = novo_padrao;
        traducoes.versao += 1;
    }
    let rodando = jogo.as_deref().is_some_and(Jogo::rodando);
    let querido = if rodando {
        opcoes
            .as_deref()
            .map(|o| o.idioma.as_str())
            .filter(|c| !c.is_empty() && traducoes.idiomas.contains_key(*c))
            .map(str::to_string)
            .unwrap_or_else(|| traducoes.padrao.clone())
    } else {
        traducoes
            .previa
            .as_deref()
            .filter(|c| traducoes.idiomas.contains_key(*c))
            .map(str::to_string)
            .unwrap_or_else(|| traducoes.padrao.clone())
    };
    if traducoes.atual != querido {
        traducoes.atual = querido;
        traducoes.versao += 1;
    }
}

pub struct IdiomaPlugin;

impl Plugin for IdiomaPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Traducoes>()
            .add_systems(PreUpdate, sincronizar);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn traduz_com_fallback_interpolacao_e_prefixo_arroba() {
        let mut t = Traducoes::default();
        t.idiomas.insert(
            "pt-BR".into(),
            Idioma {
                nome: "Português".into(),
                textos: [
                    ("menu.jogar".into(), "Jogar".into()),
                    ("hud.pontos".into(), "Pontos: {0} / {1}".into()),
                    ("so.padrao".into(), "Só no padrão".into()),
                ]
                .into(),
            },
        );
        t.idiomas.insert(
            "en".into(),
            Idioma {
                nome: "English".into(),
                textos: [
                    ("menu.jogar".into(), "Play".into()),
                    ("hud.pontos".into(), "Score: {0} / {1}".into()),
                ]
                .into(),
            },
        );
        t.padrao = "pt-BR".into();
        t.atual = "en".into();

        assert_eq!(t.traduzir("menu.jogar"), "Play");
        // Falta em "en": cai para "pt-BR".
        assert_eq!(t.traduzir("so.padrao"), "Só no padrão");
        // Não existe em nenhum: devolve a chave.
        assert_eq!(t.traduzir("desconhecida"), "desconhecida");
        assert_eq!(
            t.traduzir_com("hud.pontos", &["42".into(), "100".into()]),
            "Score: 42 / 100"
        );
        assert_eq!(t.resolver("@menu.jogar"), "Play");
        assert_eq!(t.resolver("Texto literal"), "Texto literal");
    }

    #[test]
    fn grava_e_recarrega_arquivos_da_pasta_idiomas() {
        let raiz = std::env::temp_dir().join(format!("chronos-idiomas-{}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        let mut t = Traducoes::default();
        t.gravar(
            &raiz,
            "pt-BR",
            Idioma {
                nome: "Português".into(),
                textos: [("ola".into(), "Olá".into())].into(),
            },
        )
        .unwrap();
        t.gravar(
            &raiz,
            "en",
            Idioma {
                nome: "English".into(),
                textos: [("ola".into(), "Hello".into())].into(),
            },
        )
        .unwrap();

        let mut lido = Traducoes::default();
        lido.carregar(&raiz, "pt-BR");
        assert_eq!(lido.codigos(), vec!["en", "pt-BR"]);
        assert_eq!(lido.atual, "pt-BR");
        assert_eq!(lido.traduzir("ola"), "Olá");
        lido.atual = "en".into();
        assert_eq!(lido.traduzir("ola"), "Hello");
        fs::remove_dir_all(raiz).unwrap();
    }
}
