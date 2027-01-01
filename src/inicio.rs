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
    /// Valida `projeto.ron`, cenas, prefabs, materiais, shaders e scripts sem abrir janela.
    Conferir {
        projeto: Option<PathBuf>,
    },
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
    let mut conferir = false;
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
            "--conferir" => conferir = true,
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
    if conferir && jogo {
        return Err("--conferir não pode ser usado junto com --jogo ou rede".into());
    }
    if conferir && let Comando::Editor { projeto } = comando {
        return Ok(Comando::Conferir { projeto });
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

/// Resultado de `--conferir`: contagens conferidas e todos os problemas achados.
#[derive(Debug, Default)]
pub struct RelatorioDeConferencia {
    pub cenas: usize,
    pub prefabs: usize,
    pub materiais: usize,
    pub shaders: usize,
    pub scripts: usize,
    pub idiomas: usize,
    pub fontes: usize,
    pub erros: Vec<String>,
}

impl RelatorioDeConferencia {
    pub fn imprimir(&self) {
        if self.erros.is_empty() {
            println!(
                "Projeto conferido sem erros ({} cena(s), {} prefab(s), {} material(is), {} shader(s), {} script(s), {} idioma(s), {} fonte(s)).",
                self.cenas,
                self.prefabs,
                self.materiais,
                self.shaders,
                self.scripts,
                self.idiomas,
                self.fontes
            );
        } else {
            for erro in &self.erros {
                eprintln!("- {erro}");
            }
        }
    }
}

fn listar_com_extensao(base: &Path, extensao: &str) -> Vec<PathBuf> {
    let mut saida = Vec::new();
    if !base.is_dir() {
        return saida;
    }
    let mut pilha = vec![base.to_path_buf()];
    while let Some(pasta) = pilha.pop() {
        let Ok(entradas) = fs::read_dir(&pasta) else {
            continue;
        };
        for entrada in entradas.flatten() {
            let caminho = entrada.path();
            if caminho.is_dir() {
                pilha.push(caminho);
            } else if caminho.extension().and_then(|e| e.to_str()) == Some(extensao) {
                saida.push(caminho);
            }
        }
    }
    saida.sort();
    saida
}

/// Anota o arquivo citado que não existe; vazio é "nenhum".
fn citado(raiz: &Path, origem: &str, rotulo: &str, arquivo: &str, erros: &mut Vec<String>) {
    if !arquivo.is_empty() && !raiz.join(arquivo).is_file() {
        erros.push(format!("{origem}: {rotulo} não encontrado: {arquivo}"));
    }
}

/// Confere `projeto.ron`, cenas, prefabs, materiais, shaders, idiomas, dados de terreno,
/// vegetação e mapas, os arquivos que eles citam e a sintaxe de todos os scripts.
pub fn conferir_projeto(projeto: &crate::projeto::Projeto) -> RelatorioDeConferencia {
    use crate::{
        acoes::AcaoPronta,
        cena::{self, Objeto, Tipo},
        config::{
            ARQUIVO_DO_PROJETO, ConfigDoProjeto, LIMITE_DE_OPERACOES_MAX, LIMITE_DE_OPERACOES_MIN,
        },
        guardados::Dados,
        idioma::Idioma,
        mapa::MapaDeBlocos,
        projeto::Material,
        terreno::Relevo,
        vegetacao::Plantio,
        visual::{Fundo, shader},
    };

    let mut rel = RelatorioDeConferencia::default();
    let raiz = &projeto.raiz;

    // 1. projeto.ron
    let caminho_config = raiz.join(ARQUIVO_DO_PROJETO);
    if caminho_config.exists() {
        match ConfigDoProjeto::tentar_ler(projeto) {
            Ok(c) => {
                if c.nome.trim().is_empty() {
                    rel.erros
                        .push(format!("{ARQUIVO_DO_PROJETO}: o nome do jogo está vazio"));
                }
                if !(LIMITE_DE_OPERACOES_MIN..=LIMITE_DE_OPERACOES_MAX)
                    .contains(&c.limite_de_operacoes)
                {
                    rel.erros.push(format!(
                        "{ARQUIVO_DO_PROJETO}: limite_de_operacoes ({}) fora da faixa ({LIMITE_DE_OPERACOES_MIN}..={LIMITE_DE_OPERACOES_MAX})",
                        c.limite_de_operacoes
                    ));
                }
                if !raiz.join(&c.cena_inicial).is_file() {
                    rel.erros.push(format!(
                        "{ARQUIVO_DO_PROJETO}: cena inicial não encontrada: {}",
                        c.cena_inicial
                    ));
                }
                citado(raiz, ARQUIVO_DO_PROJETO, "ícone", &c.icone, &mut rel.erros);
                if let Err(erro) = crate::fontes::conferir_referencia(raiz, &c.tipografia_padrao) {
                    rel.erros.push(format!("{ARQUIVO_DO_PROJETO}: {erro}"));
                }
                citado(
                    raiz,
                    ARQUIVO_DO_PROJETO,
                    "imagem de carregamento",
                    &c.carregamento.imagem,
                    &mut rel.erros,
                );
                for script in &c.scripts_globais {
                    if !raiz.join(script).is_file() {
                        rel.erros.push(format!(
                            "{ARQUIVO_DO_PROJETO}: script global não encontrado: {script}"
                        ));
                    }
                }
                if !c.idioma_padrao.is_empty() {
                    let arq = format!("idiomas/{}.ron", c.idioma_padrao);
                    if !raiz.join(&arq).is_file() {
                        rel.erros.push(format!(
                            "{ARQUIVO_DO_PROJETO}: idioma padrão não encontrado: {arq}"
                        ));
                    }
                }
            }
            Err(erro) => rel.erros.push(format!("{ARQUIVO_DO_PROJETO}: {erro}")),
        }
    } else {
        let padrao = ConfigDoProjeto::default();
        if !raiz.join(&padrao.cena_inicial).is_file() {
            rel.erros.push(format!(
                "{ARQUIVO_DO_PROJETO} ausente e cena inicial padrão não encontrada: {}",
                padrao.cena_inicial
            ));
        }
    }

    let conferir_refs = |origem: &str, objetos: &[Objeto], erros: &mut Vec<String>| {
        for obj in objetos {
            if let Some(mat) = &obj.material
                && !raiz.join(mat).is_file()
            {
                erros.push(format!(
                    "{origem} ({}): material não encontrado: {mat}",
                    obj.nome
                ));
            }
            for script in &obj.scripts {
                if !raiz.join(script).is_file() {
                    erros.push(format!(
                        "{origem} ({}): script não encontrado: {script}",
                        obj.nome
                    ));
                }
            }
            let origem_do_objeto = format!("{origem} ({})", obj.nome);
            if let Tipo::Texto { tipografia, .. }
            | Tipo::Botao { tipografia, .. }
            | Tipo::Marcacao { tipografia, .. }
            | Tipo::Lista { tipografia, .. } = &obj.tipo
                && let Err(erro) = crate::fontes::conferir_referencia(raiz, tipografia)
            {
                erros.push(format!("{origem_do_objeto}: {erro}"));
            }
            if let Some(vis) = &obj.visual {
                for ef in &vis.efeitos_pos {
                    if !ef.arquivo.is_empty() && !raiz.join(&ef.arquivo).is_file() {
                        erros.push(format!(
                            "{origem_do_objeto}: efeito de pós-processamento não encontrado: {}",
                            ef.arquivo
                        ));
                    }
                }
            }
            for emissor in obj.particulas.iter().flat_map(|p| p.emissores()) {
                if let Err(erro) = emissor.amostragem.conferir() {
                    erros.push(format!("{origem_do_objeto}: partículas: {erro}"));
                }
            }
            if let Some(visual) = &obj.visual {
                if let Err(erro) = visual.conferir(&obj.tipo) {
                    erros.push(format!("{origem_do_objeto}: visual: {erro}"));
                }
                for (slot, sub) in &visual.materiais_do_modelo {
                    if let Some(m) = &sub.material
                        && !m.is_empty()
                        && !raiz.join(m).is_file()
                    {
                        erros.push(format!(
                            "{origem_do_objeto} (material {slot}): material não encontrado: {m}"
                        ));
                    }
                    if let Some(s) = &sub.shader
                        && !s.is_empty()
                        && !raiz.join(s).is_file()
                    {
                        erros.push(format!(
                            "{origem_do_objeto} (material {slot}): shader não encontrado: {s}"
                        ));
                    }
                }
            }
            let mut tambem = |rotulo: &str, arquivo: &str| {
                citado(raiz, &origem_do_objeto, rotulo, arquivo, erros);
            };
            if let Some(audio) = &obj.audio {
                tambem("som", &audio.arquivo);
            }
            for emissor in obj.particulas.iter().flat_map(|p| p.emissores()) {
                if let Some(textura) = &emissor.textura {
                    tambem("textura de partícula", textura);
                }
                if let Some(mat) = &emissor.material {
                    tambem("material de partícula", mat);
                }
                if let Some(shd) = &emissor.shader {
                    tambem("shader de partícula", shd);
                }
            }
            if let Some(rastro) = obj.visual.as_ref().and_then(|v| v.rastro.as_ref()) {
                if let Some(tex) = &rastro.textura {
                    tambem("textura de rastro", tex);
                }
                if let Some(mat) = &rastro.material {
                    tambem("material de rastro", mat);
                }
            }
            if let Some(lod) = obj.visual.as_ref().and_then(|v| v.lod.as_ref()) {
                for nivel in &lod.niveis {
                    if !nivel.ocultar && !nivel.modelo.is_empty() {
                        tambem("modelo de LOD", &nivel.modelo);
                    }
                }
            }
            if let Some(decal) = obj.visual.as_ref().and_then(|v| v.decal.as_ref()) {
                tambem("textura de decal", &decal.textura);
                tambem("normal de decal", &decal.normal);
                tambem("emissivo de decal", &decal.emissivo);
            }
            if let Some(sonda) = obj.visual.as_ref().and_then(|v| v.sonda.as_ref()) {
                tambem("cubemap de sonda", &sonda.cubemap);
            }
            if let Some(ef2d) = obj.visual.as_ref().and_then(|v| v.efeito_2d.as_ref()) {
                tambem("shader 2D", &ef2d.shader);
                tambem("normal map 2D", &ef2d.normal_map);
            }
            if let Some(Fundo::Imagem(imagem)) = obj
                .visual
                .iter()
                .filter_map(|v| v.ceu.as_ref())
                .map(|c| &c.fundo)
                .next()
            {
                tambem("imagem do céu", imagem);
            }
            for ligacao in obj.logica.iter().flat_map(|l| &l.eventos) {
                match &ligacao.acao {
                    Some(AcaoPronta::Criar(prefab)) => tambem("prefab do evento", prefab),
                    Some(AcaoPronta::TrocarCena(cena)) => tambem("cena do evento", cena),
                    _ => {}
                }
            }
            if let Tipo::Sprite { arquivo, .. } | Tipo::Imagem { arquivo, .. } = &obj.tipo {
                tambem("imagem", arquivo);
            }
            match &obj.tipo {
                Tipo::Modelo { arquivo } if !arquivo.is_empty() => {
                    let p = raiz.join(arquivo);
                    if !p.is_file() {
                        erros.push(format!(
                            "{origem} ({}): modelo não encontrado: {arquivo}",
                            obj.nome
                        ));
                    } else if let Err(erro) = crate::projeto::conferir_modelo(&p) {
                        erros.push(format!(
                            "{origem} ({}): modelo inválido ({arquivo}): {erro}",
                            obj.nome
                        ));
                    }
                }
                Tipo::Terreno { arquivo }
                | Tipo::Vegetacao { arquivo }
                | Tipo::MapaDeBlocos { arquivo, .. }
                    if !arquivo.is_empty() && !raiz.join(arquivo).is_file() =>
                {
                    erros.push(format!(
                        "{origem} ({}): arquivo não encontrado: {arquivo}",
                        obj.nome
                    ));
                }
                Tipo::Trecho { cena, .. } if !cena.is_empty() && !raiz.join(cena).is_file() => {
                    erros.push(format!(
                        "{origem} ({}): cena de trecho não encontrada: {cena}",
                        obj.nome
                    ));
                }
                _ => {}
            }
        }
    };

    // 2. Cenas
    for caminho in listar_com_extensao(&raiz.join("cenas"), "ron") {
        rel.cenas += 1;
        let nome = projeto.relativo(&caminho);
        match cena::ler(&caminho) {
            Ok(cena) => conferir_refs(&nome, &cena.objetos, &mut rel.erros),
            Err(erro) => rel.erros.push(format!("{nome}: {erro}")),
        }
    }

    // 3. Prefabs
    for caminho in listar_com_extensao(&raiz.join("prefabs"), "ron") {
        rel.prefabs += 1;
        let nome = projeto.relativo(&caminho);
        match cena::ler_objetos(&caminho) {
            Ok(prefab) => {
                if prefab.objetos.is_empty() {
                    rel.erros.push(format!("{nome}: prefab vazio"));
                }
                if prefab.objetos.iter().any(|o| o.tipo == Tipo::Camera) {
                    rel.erros
                        .push(format!("{nome}: prefab não pode conter câmera"));
                }
                conferir_refs(&nome, &prefab.objetos, &mut rel.erros);
            }
            Err(erro) => rel.erros.push(format!("{nome}: {erro}")),
        }
    }

    // 4. Materiais (incluindo herança de mestres e detecção de ciclos)
    for caminho in listar_com_extensao(&raiz.join("materiais"), "ron") {
        rel.materiais += 1;
        let nome = projeto.relativo(&caminho);
        match Material::ler_resolvido(&raiz, &nome) {
            Ok(mat) => {
                if let Some(ref pai) = mat.pai
                    && !pai.is_empty()
                    && !raiz.join(pai).is_file()
                {
                    rel.erros
                        .push(format!("{nome}: material mestre não encontrado: {pai}"));
                }
                if !mat.shader.is_empty() && !raiz.join(&mat.shader).is_file() {
                    rel.erros
                        .push(format!("{nome}: shader não encontrado: {}", mat.shader));
                }
                for (rotulo, arq) in [
                    ("textura", &mat.textura),
                    ("normal", &mat.normal),
                    ("textura_de_metal", &mat.textura_de_metal),
                    ("oclusao", &mat.oclusao),
                    ("textura_emissiva", &mat.textura_emissiva),
                ] {
                    if !arq.is_empty() && !raiz.join(arq).is_file() {
                        rel.erros
                            .push(format!("{nome}: {rotulo} não encontrada: {arq}"));
                    }
                }
                if let Err(erro) = mat.amostragem.conferir() {
                    rel.erros.push(format!("{nome}: {erro}"));
                }
                for (mapa, a) in &mat.amostragem_por_mapa {
                    if let Err(erro) = a.conferir() {
                        rel.erros.push(format!("{nome} ({mapa}): {erro}"));
                    }
                }
                for (pnome, pval) in &mat.parametros_nomeados {
                    if let crate::visual::shader_params::ValorDeParametro::Textura(arq) = pval
                        && !arq.is_empty()
                        && !raiz.join(arq).is_file()
                    {
                        rel.erros.push(format!(
                            "{nome} (parâmetro {pnome}): textura não encontrada: {arq}"
                        ));
                    }
                }
            }
            Err(erro) => rel.erros.push(format!("{nome}: {erro}")),
        }
    }

    // Terrenos, vegetação e mapas de blocos, com o que cada um cita.
    for caminho in listar_com_extensao(&raiz.join("terrenos"), "ron") {
        let nome = projeto.relativo(&caminho);
        match Relevo::ler(&caminho) {
            Ok(relevo) => {
                for camada in &relevo.camadas {
                    citado(raiz, &nome, "textura", &camada.textura, &mut rel.erros);
                }
            }
            Err(erro) => rel.erros.push(format!("{nome}: {erro}")),
        }
    }
    for caminho in listar_com_extensao(&raiz.join("vegetacao"), "ron") {
        let nome = projeto.relativo(&caminho);
        match Plantio::ler(&caminho) {
            Ok(plantio) => {
                for especie in &plantio.especies {
                    citado(raiz, &nome, "modelo", &especie.modelo, &mut rel.erros);
                    citado(raiz, &nome, "material", &especie.material, &mut rel.erros);
                }
            }
            Err(erro) => rel.erros.push(format!("{nome}: {erro}")),
        }
    }
    for caminho in listar_com_extensao(&raiz.join("mapas"), "ron") {
        let nome = projeto.relativo(&caminho);
        match MapaDeBlocos::ler(&caminho) {
            Ok(mapa) => citado(raiz, &nome, "folha de blocos", &mapa.imagem, &mut rel.erros),
            Err(erro) => rel.erros.push(format!("{nome}: {erro}")),
        }
    }

    // 5. Shaders (.wgsl)
    for caminho in listar_com_extensao(&raiz.join("shaders"), "wgsl") {
        rel.shaders += 1;
        let nome = projeto.relativo(&caminho);
        match fs::read_to_string(&caminho) {
            Ok(codigo) => {
                if let Err(erro) = shader::conferir(&codigo) {
                    rel.erros.push(format!("{nome}: {erro}"));
                }
            }
            Err(erro) => rel.erros.push(format!("{nome}: {erro}")),
        }
    }

    // Grafos de shader: cada um precisa gerar o seu `.wgsl`.
    for caminho in listar_com_extensao(&raiz.join("shaders"), "ron") {
        let nome = projeto.relativo(&caminho);
        if !nome.ends_with(crate::visual::grafo::SUFIXO) {
            continue;
        }
        let conferido = fs::read_to_string(&caminho)
            .map_err(|e| e.to_string())
            .and_then(|t| crate::visual::grafo::Grafo::interpretar(&t))
            .and_then(|g| g.compilar());
        if let Err(erro) = conferido {
            rel.erros.push(format!("{nome}: {erro}"));
        }
    }

    // 6. Scripts Rhai (scripts/ e extensoes/)
    let mut motor = rhai::Engine::new();
    // Mesmo limite de profundidade de expressão do motor dos scripts (`scripts/mod.rs`).
    motor.set_max_expr_depths(128, 128);
    for pasta in ["scripts", "extensoes"] {
        for caminho in listar_com_extensao(&raiz.join(pasta), "rhai") {
            rel.scripts += 1;
            let nome = projeto.relativo(&caminho);
            match fs::read_to_string(&caminho) {
                Ok(codigo) => {
                    if let Err(erro) = motor.compile(&codigo) {
                        rel.erros.push(format!("{nome}: {erro}"));
                    }
                }
                Err(erro) => rel.erros.push(format!("{nome}: {erro}")),
            }
        }
    }

    // Fontes do projeto, citadas ou não (em qualquer pasta).
    for extensao in ["ttf", "otf", "TTF", "OTF"] {
        for caminho in listar_com_extensao(raiz, extensao) {
            rel.fontes += 1;
            if let Err(erro) = crate::fontes::info(&caminho) {
                rel.erros
                    .push(format!("{}: {erro}", projeto.relativo(&caminho)));
            }
        }
    }

    // 7. Idiomas
    for caminho in listar_com_extensao(&raiz.join("idiomas"), "ron") {
        rel.idiomas += 1;
        let nome = projeto.relativo(&caminho);
        match fs::read_to_string(&caminho) {
            Ok(texto) => {
                if let Err(erro) = Idioma::interpretar(&texto) {
                    rel.erros.push(format!("{nome}: {erro}"));
                }
            }
            Err(erro) => rel.erros.push(format!("{nome}: {erro}")),
        }
    }

    rel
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
        assert_eq!(de(&["--conferir"]), Ok(Comando::Conferir { projeto: None }));
        assert_eq!(
            de(&["--projeto", "/p", "--conferir"]),
            Ok(Comando::Conferir {
                projeto: Some("/p".into())
            })
        );
        assert_eq!(
            de(&["--conferir", "--projeto", "/p"]),
            Ok(Comando::Conferir {
                projeto: Some("/p".into())
            })
        );
        assert!(de(&["--conferir", "--servidor"]).is_err());
        assert!(de(&["--projeto"]).is_err());
        assert!(de(&["--outra"]).is_err());
    }

    #[test]
    fn conferir_projeto_valida_valido_e_detecta_erros() {
        let base = std::env::temp_dir().join(format!("chronos-conferir-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        crate::projeto::criar_projeto(&base, Some("Teste"), false, None).unwrap();
        let projeto = crate::projeto::Projeto {
            raiz: base.join("assets"),
        };

        // Projeto recém-criado passa limpo.
        let ok = conferir_projeto(&projeto);
        assert!(ok.erros.is_empty(), "erros inesperados: {:?}", ok.erros);
        assert_eq!(ok.cenas, 1);

        // Adiciona um material válido, um shader válido e um script válido.
        fs::write(
            projeto.raiz.join("shaders/bom.wgsl"),
            crate::projeto::SHADER_NOVO,
        )
        .unwrap();
        fs::write(
            projeto.raiz.join("materiais/bom.ron"),
            "(cor: (200, 100, 50), metalico: 0.0, rugosidade: 0.5, shader: \"shaders/bom.wgsl\")",
        )
        .unwrap();
        fs::write(
            projeto.raiz.join("scripts/bom.rhai"),
            "fn atualizar(obj, dt) { obj }\n",
        )
        .unwrap();
        let ok2 = conferir_projeto(&projeto);
        assert!(ok2.erros.is_empty(), "erros inesperados: {:?}", ok2.erros);
        assert_eq!((ok2.materiais, ok2.shaders, ok2.scripts), (1, 1, 1));

        // Introduz erros em projeto.ron, cena, prefab, material, shader e script.
        fs::write(
            projeto.raiz.join("projeto.ron"),
            "(nome: \"X\", campo_invalido: 1)",
        )
        .unwrap();
        fs::write(projeto.raiz.join("cenas/sem_cam.ron"), "(objetos: [])").unwrap();
        fs::write(
            projeto.raiz.join("prefabs/ruim.ron"),
            "(objetos: [(nome: \"Cam\", tipo: Camera)])",
        )
        .unwrap();
        fs::write(
            projeto.raiz.join("materiais/ruim.ron"),
            "(cor: (255, 0, 0), metalico: 0.0, rugosidade: 0.5, shader: \"shaders/falta.wgsl\")",
        )
        .unwrap();
        fs::write(projeto.raiz.join("shaders/ruim.wgsl"), "fn errado() {}").unwrap();
        fs::write(
            projeto.raiz.join("scripts/ruim.rhai"),
            "fn atualizar(obj { ",
        )
        .unwrap();

        let ruim = conferir_projeto(&projeto);
        assert!(
            ruim.erros.len() >= 6,
            "esperava ao menos 6 erros, achou: {:?}",
            ruim.erros
        );
        let junto = ruim.erros.join("\n");
        assert!(junto.contains("projeto.ron"), "{junto}");
        assert!(junto.contains("cenas/sem_cam.ron"), "{junto}");
        assert!(junto.contains("prefabs/ruim.ron"), "{junto}");
        assert!(junto.contains("materiais/ruim.ron"), "{junto}");
        assert!(junto.contains("shaders/ruim.wgsl"), "{junto}");
        assert!(junto.contains("scripts/ruim.rhai"), "{junto}");

        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn conferir_projeto_acusa_arquivos_citados_que_faltam() {
        let base =
            std::env::temp_dir().join(format!("chronos-conferir-citados-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        crate::projeto::criar_projeto(&base, Some("Teste"), false, None).unwrap();
        let raiz = base.join("assets");
        let gravar = |arquivo: &str, texto: &str| {
            let caminho = raiz.join(arquivo);
            fs::create_dir_all(caminho.parent().unwrap()).unwrap();
            fs::write(caminho, texto).unwrap();
        };
        gravar(
            "projeto.ron",
            "(nome: \"X\", icone: \"imagens/icone.png\", carregamento: (imagem: \"imagens/espera.png\"))",
        );
        gravar(
            "cenas/principal.ron",
            r#"(objetos: [
                (nome: "Camera", tipo: Camera,
                 visual: Some((ceu: Some((fundo: Imagem("imagens/ceu.png")))))),
                (nome: "Heroi", tipo: Sprite(arquivo: "imagens/heroi.png"),
                 audio: Some((arquivo: "audios/passo.ogg")),
                 particulas: Some((textura: Some("imagens/faisca.png"))),
                 logica: Some((eventos: [
                    (evento: "ao_iniciar", acao: Some(Criar("prefabs/bala.ron"))),
                    (evento: "ao_iniciar", acao: Some(TrocarCena("cenas/fim.ron"))),
                 ]))),
            ])"#,
        );
        gravar(
            "mapas/fase.ron",
            "(largura: 1, altura: 1, imagem: \"imagens/blocos.png\", blocos: [0])",
        );
        let projeto = crate::projeto::Projeto { raiz: raiz.clone() };
        let junto = conferir_projeto(&projeto).erros.join("\n");
        for faltando in [
            "imagens/icone.png",
            "imagens/espera.png",
            "imagens/ceu.png",
            "imagens/heroi.png",
            "audios/passo.ogg",
            "imagens/faisca.png",
            "prefabs/bala.ron",
            "cenas/fim.ron",
            "imagens/blocos.png",
        ] {
            assert!(junto.contains(faltando), "faltou {faltando}:\n{junto}");
        }
        fs::remove_dir_all(base).unwrap();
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
