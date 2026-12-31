//! Arquivos do projeto (pasta `assets/`): criar, listar, ler e excluir.

use crate::guardados::Dados as _;
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use crate::versionamento::TipoDeProvedor;
use crate::{
    cena::Tipo,
    config::{ARQUIVO_DO_PROJETO, ConfigDoProjeto},
    inicio,
};

/// Os `assets/` do projeto dado em `--projeto`; vale para o processo todo.
static ABERTO: OnceLock<PathBuf> = OnceLock::new();

#[derive(Resource, Clone)]
pub struct Projeto {
    pub raiz: PathBuf,
}

impl Default for Projeto {
    fn default() -> Self {
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        {
            Self {
                raiz: PathBuf::from("assets"),
            }
        }
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        {
            // Um build usa os assets ao lado dele; o editor, os do repositório.
            let raiz = crate::exportar::pasta_do_jogo()
                .map(|pasta| pasta.join("assets"))
                .or_else(|| ABERTO.get().cloned())
                .or_else(|| std::env::var_os("CHRONOS_PROJETO").map(PathBuf::from))
                .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"));
            Self { raiz }
        }
    }
}

/// Abre a pasta de um projeto (a que tem `assets/`) no lugar da padrão.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn abrir_pasta(pasta: &Path) -> Result<(), String> {
    // Absoluto: o Bevy leria um caminho relativo a partir de outro lugar.
    // O `dunce` evita o `\\?\` do Windows, que não aceita `/` no caminho.
    let assets = dunce::canonicalize(pasta.join("assets"))
        .map_err(|_| format!("não há um projeto em {}", pasta.display()))?;
    let _ = ABERTO.set(assets);
    Ok(())
}

/// Projeto novo, com câmera, luz/chão (3D) ou câmera ortográfica (2D) e as pastas.
/// Só numa pasta nova ou vazia. Grava o arquivo de ignorados do versionamento;
/// o repositório do Git quem inicia é `versionamento::git`.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn criar_projeto(
    pasta: &Path,
    nome: Option<&str>,
    modo_2d: bool,
    versionamento: Option<TipoDeProvedor>,
) -> Result<(), String> {
    let erro = |e: std::io::Error| e.to_string();
    if fs::read_dir(pasta).is_ok_and(|mut itens| itens.next().is_some()) {
        return Err(format!("a pasta não está vazia: {}", pasta.display()));
    }
    let assets = pasta.join("assets");
    for sub in [
        "cenas",
        "materiais",
        "scripts",
        "audios",
        "prefabs",
        "modelos",
        "imagens",
        "shaders",
        "terrenos",
        "vegetacao",
        "mapas",
        "idiomas",
    ] {
        fs::create_dir_all(assets.join(sub)).map_err(erro)?;
    }
    let nome = nome
        .map(str::to_string)
        .or_else(|| Some(pasta.file_name()?.to_string_lossy().into_owned()))
        .filter(|n| !n.trim().is_empty())
        .ok_or("dê um nome ao projeto")?;
    let config = ConfigDoProjeto {
        nome,
        modo_2d,
        versao_do_editor: inicio::VERSAO.into(),
        ..default()
    };
    fs::write(assets.join(&config.cena_inicial), cena_nova(modo_2d)).map_err(erro)?;
    // Sem versionamento escolhido o `.gitignore` continua sendo gravado.
    let ignorados = match versionamento {
        Some(TipoDeProvedor::Plastic) => "ignore.conf",
        Some(TipoDeProvedor::Git) | None => ".gitignore",
    };
    crate::versionamento::garantir_ignorados(&pasta.join(ignorados))?;
    config.gravar(&Projeto { raiz: assets })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Pasta,
    Cena,
    Material,
    Script,
    Audio,
    Prefab,
    Modelo,
    Imagem,
    Shader,
    Terreno,
    Vegetacao,
    Mapa,
    Idioma,
}

impl Item {
    pub fn nome(self) -> &'static str {
        match self {
            Self::Pasta => "Pasta",
            Self::Cena => "Cena",
            Self::Material => "Material",
            Self::Script => "Script",
            Self::Audio => "Áudio",
            Self::Prefab => "Prefab",
            Self::Modelo => "Modelo",
            Self::Imagem => "Imagem",
            Self::Shader => "Shader",
            Self::Terreno => "Terreno",
            Self::Vegetacao => "Vegetação",
            Self::Mapa => "Mapa de blocos",
            Self::Idioma => "Idioma",
        }
    }

    fn extensao(self) -> Option<&'static str> {
        match self {
            Self::Pasta => None,
            Self::Cena
            | Self::Material
            | Self::Prefab
            | Self::Terreno
            | Self::Vegetacao
            | Self::Mapa
            | Self::Idioma => Some("ron"),
            Self::Script => Some("rhai"),
            Self::Audio => Some("ogg"),
            Self::Modelo => Some("glb"),
            Self::Imagem => Some("png"),
            Self::Shader => Some("wgsl"),
        }
    }

    fn conteudo(self) -> &'static str {
        match self {
            Self::Pasta | Self::Audio | Self::Prefab | Self::Modelo | Self::Imagem => "",
            Self::Cena => CENA_NOVA,
            Self::Material => {
                "(\n    cor: (200, 200, 200),\n    metalico: 0.0,\n    rugosidade: 0.5,\n)\n"
            }
            Self::Script => SCRIPT_NOVO,
            Self::Shader => SHADER_NOVO,
            // Nasce ao criar o objeto, e não por aqui.
            Self::Terreno | Self::Vegetacao | Self::Mapa => "",
            Self::Idioma => "(\n    nome: \"Português\",\n    textos: {},\n)\n",
        }
    }

    /// Descobre o que é um arquivo. Cenas, materiais e prefabs são `.ron`; o
    /// conteúdo decide: uma lista de objetos sem câmera é um prefab.
    pub fn de(caminho: &Path) -> Option<Self> {
        if caminho.is_dir() {
            return Some(Self::Pasta);
        }
        match caminho.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "rhai" => Some(Self::Script),
            "ogg" | "oga" | "wav" | "mp3" | "flac" => Some(Self::Audio),
            "glb" | "gltf" | "obj" => Some(Self::Modelo),
            // `.hdr` serve de panorama do céu; os demais em materiais, sprites e interface.
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tga" | "hdr" => Some(Self::Imagem),
            "wgsl" => Some(Self::Shader),
            "ron" if Material::ler(caminho).is_ok() => Some(Self::Material),
            "ron" if crate::terreno::Relevo::ler(caminho).is_ok() => Some(Self::Terreno),
            "ron" if crate::vegetacao::Plantio::ler(caminho).is_ok() => Some(Self::Vegetacao),
            "ron" if crate::mapa::MapaDeBlocos::ler(caminho).is_ok() => Some(Self::Mapa),
            "ron" if crate::idioma::Idioma::ler(caminho).is_ok() => Some(Self::Idioma),
            "ron" if e_prefab(caminho) => Some(Self::Prefab),
            "ron" => Some(Self::Cena),
            _ => None,
        }
    }
}

/// Os arquivos de fora (texturas, buffers) que o `.glb` ou `.gltf` aponta.
fn arquivos_do_modelo(caminho: &Path) -> Result<Vec<PathBuf>, String> {
    let invalido = || "o modelo não é um glTF válido".to_string();
    let bytes = fs::read(caminho).map_err(|e| e.to_string())?;
    // No .glb, o JSON é o primeiro bloco, depois de um cabeçalho de 20 bytes.
    let json = if bytes.starts_with(b"glTF") {
        let tamanho = bytes.get(12..16).ok_or_else(invalido)?;
        let tamanho = u32::from_le_bytes(tamanho.try_into().map_err(|_| invalido())?);
        bytes.get(20..20 + tamanho as usize).ok_or_else(invalido)?
    } else {
        &bytes
    };
    let json: serde_json::Value = serde_json::from_slice(json).map_err(|_| invalido())?;
    let mut usados = Vec::new();
    for lista in ["buffers", "images"] {
        for item in json[lista].as_array().into_iter().flatten() {
            let Some(uri) = item["uri"].as_str().filter(|u| !u.starts_with("data:")) else {
                continue;
            };
            let relativo = PathBuf::from(sem_porcento(uri));
            // Só o que está junto do modelo: nada de sair da pasta.
            let dentro = relativo
                .components()
                .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
            if !dentro || uri.contains("://") {
                return Err(format!("o modelo aponta para fora da pasta dele: {uri}"));
            }
            if !usados.contains(&relativo) {
                usados.push(relativo);
            }
        }
    }
    Ok(usados)
}

/// Recusa um modelo incompleto: recarregá-lo apagaria o que está na tela.
pub fn conferir_modelo(caminho: &Path) -> Result<(), String> {
    let usados = arquivos_do_modelo(caminho)?;
    let pasta = caminho.parent().unwrap_or(Path::new("."));
    if let Some(falta) = usados.iter().find(|u| !pasta.join(u).is_file()) {
        return Err(format!("falta o arquivo {}", falta.display()));
    }
    // O cabeçalho do .glb diz o tamanho do arquivo inteiro.
    let bytes = fs::read(caminho).map_err(|e| e.to_string())?;
    if bytes.starts_with(b"glTF") {
        let total = bytes.get(8..12).and_then(|t| t.try_into().ok());
        if total.map(u32::from_le_bytes) != u32::try_from(bytes.len()).ok() {
            return Err("o arquivo está pela metade".into());
        }
    }
    Ok(())
}

/// Anota o que mudou em `caminho`, um arquivo ou uma pasta inteira que agora
/// está em `onde` (na lixeira, ou no próprio lugar).
pub fn anotar_movidos(caminho: &Path, onde: &Path) {
    if onde.is_dir() {
        for item in fs::read_dir(onde).into_iter().flatten().flatten() {
            anotar_movidos(&caminho.join(item.file_name()), &item.path());
        }
    } else {
        crate::vigia::anotar(caminho);
    }
}

/// O que importar este arquivo lê além dele: texturas e buffers do glTF, e os
/// `.mtl` do `.obj`. Relativos à pasta dele.
pub fn lidos_na_importacao(origem: &Path) -> Result<Vec<PathBuf>, String> {
    let extensao = origem.extension().and_then(|e| e.to_str());
    match extensao.unwrap_or_default().to_ascii_lowercase().as_str() {
        "glb" | "gltf" => arquivos_do_modelo(origem),
        "obj" => Ok(fs::read_to_string(origem)
            .map_err(|e| e.to_string())?
            .lines()
            .filter_map(|l| l.split('#').next()?.trim().strip_prefix("mtllib"))
            .map(|nome| PathBuf::from(nome.trim()))
            .collect()),
        _ => Ok(Vec::new()),
    }
}

/// O texto de uma cena nova.
pub fn cena_nova(modo_2d: bool) -> &'static str {
    if modo_2d { CENA_NOVA_2D } else { CENA_NOVA }
}

/// `meu%20arquivo.png` vira `meu arquivo.png`.
fn sem_porcento(uri: &str) -> String {
    let mut bytes = Vec::new();
    let mut resto = uri.as_bytes();
    while let [primeiro, depois @ ..] = resto {
        let codigo = (*primeiro == b'%')
            .then(|| depois.get(..2))
            .flatten()
            .and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match codigo {
            Some(byte) => {
                bytes.push(byte);
                resto = &depois[2..];
            }
            None => {
                bytes.push(*primeiro);
                resto = depois;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn e_prefab(caminho: &Path) -> bool {
    crate::cena::ler_objetos(caminho).is_ok_and(|cena| {
        !cena.objetos.is_empty() && cena.objetos.iter().all(|o| o.tipo != Tipo::Camera)
    })
}

const CENA_NOVA_2D: &str = "(
    objetos: [
        (
            nome: \"Camera\",
            posicao: (0.0, 0.0, 10.0),
            tipo: Camera,
            visual: Some((
                ortografica: Some(10.0),
                ceu: Some((
                    fundo: Cor((28, 34, 48)),
                )),
            )),
        ),
    ],
)
";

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

pub const SHADER_NOVO: &str = "// Muda a aparência de cada ponto da superfície. Devolva `s`.
// e.uv, e.posicao (mundo), e.normal, e.vista, e.tempo (segundos),
// e.parametros (os 4 números do material). textura(e.uv) lê a textura.
// s.cor (com transparência), s.brilho, s.metalico, s.rugosidade.
fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    saida.cor = s.cor * textura(e.uv);
    return saida;
}
";

const SCRIPT_NOVO: &str = "// Roda uma vez, quando o objeto começa.
fn ao_iniciar(obj) {
    obj
}

// Roda a cada quadro do Play (60 por segundo). Devolva o `obj` no final.
// obj: x, y, z, rot_x, rot_y, rot_z (graus). O que se põe nele fica guardado.
// dt: tempo do mundo (segue a câmera lenta). jogo.dt_real: tempo real.
// jogo.acao.pular, jogo.valor.frente (teclado e controle), jogo.objetos[\"Nome\"].x
// Mais em Ajuda > API dos scripts.
fn atualizar(obj, dt, jogo) {
    obj
}
";

/// Quais faces de uma malha são desenhadas.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FacesVisiveis {
    #[default]
    Frente,
    Tras,
    Ambas,
}

impl FacesVisiveis {
    pub const TODAS: [Self; 3] = [Self::Frente, Self::Tras, Self::Ambas];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Frente => "Frente (padrão)",
            Self::Tras => "Trás (invertido)",
            Self::Ambas => "Ambas (dupla face)",
        }
    }
}

/// Modo de transparência explícito do material. `Automatico` usa `opacidade`/`recorte`.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModoDeTransparencia {
    #[default]
    Automatico,
    Opaco,
    Recorte,
    Mistura,
    PreMultiplicado,
    Aditivo,
    Multiplicativo,
    AlphaToCoverage,
}

impl ModoDeTransparencia {
    pub const TODOS: [Self; 8] = [
        Self::Automatico,
        Self::Opaco,
        Self::Recorte,
        Self::Mistura,
        Self::PreMultiplicado,
        Self::Aditivo,
        Self::Multiplicativo,
        Self::AlphaToCoverage,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Automatico => "Automático",
            Self::Opaco => "Opaco",
            Self::Recorte => "Recorte (Alpha clip)",
            Self::Mistura => "Mistura (Blend)",
            Self::PreMultiplicado => "Pré-multiplicado",
            Self::Aditivo => "Aditivo",
            Self::Multiplicativo => "Multiplicativo",
            Self::AlphaToCoverage => "Alpha to Coverage",
        }
    }
}

/// Canal de coordenadas UV usado pelas texturas do material.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CanalUv {
    #[default]
    Uv0,
    Uv1,
}

impl CanalUv {
    pub const TODOS: [Self; 2] = [Self::Uv0, Self::Uv1];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Uv0 => "UV 0 (principal)",
            Self::Uv1 => "UV 1 (secundário)",
        }
    }

    pub fn do_bevy(self) -> bevy::mesh::UvChannel {
        match self {
            Self::Uv0 => bevy::mesh::UvChannel::Uv0,
            Self::Uv1 => bevy::mesh::UvChannel::Uv1,
        }
    }
}

/// Material guardado em arquivo, para vários objetos usarem o mesmo. Os
/// campos no padrão ficam fora do arquivo.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub cor: (u8, u8, u8),
    pub metalico: f32,
    pub rugosidade: f32,
    /// Imagem `.png` que pinta a superfície (multiplica a cor).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub textura: String,
    /// Relevo (convenção do glTF e do OpenGL: verde para cima).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub normal: String,
    /// Verde: rugosidade; azul: metálico (como no glTF).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub textura_de_metal: String,
    /// Sombra das frestas, no vermelho.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub oclusao: String,
    /// Cor da luz própria; só aparece com `brilho` acima de 0.
    #[serde(default = "branco", skip_serializing_if = "e_branco")]
    pub cor_emissiva: (u8, u8, u8),
    #[serde(default, skip_serializing_if = "e_zero")]
    pub brilho: f32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub textura_emissiva: String,
    /// Quantas vezes a textura se repete em cada direção.
    #[serde(default = "um_por_um", skip_serializing_if = "e_um_por_um")]
    pub repeticao: (f32, f32),
    #[serde(default, skip_serializing_if = "e_origem")]
    pub deslocamento: (f32, f32),
    /// Rotação de UV em graus.
    #[serde(default, skip_serializing_if = "e_zero")]
    pub rotacao_uv: f32,
    /// Canal UV principal usado pelos mapas do material.
    #[serde(default, skip_serializing_if = "e_uv0")]
    pub canal_uv: CanalUv,
    /// Abaixo de 1 é transparente.
    #[serde(default = "um", skip_serializing_if = "e_um")]
    pub opacidade: f32,
    /// Acima de 0, o que na textura for mais transparente que isso some.
    #[serde(default, skip_serializing_if = "e_zero")]
    pub recorte: f32,
    #[serde(default, skip_serializing_if = "desligado")]
    pub dupla_face: bool,
    /// Controle explícito das faces visíveis (sobrescreve `dupla_face` se diferente de `Frente`).
    #[serde(default, skip_serializing_if = "e_faces_padrao")]
    pub faces: FacesVisiveis,
    /// Modo de transparência explícito (`Automatico` mantém o comportamento legado).
    #[serde(default, skip_serializing_if = "e_transp_padrao")]
    pub modo_transparencia: ModoDeTransparencia,
    /// Sem luz nem sombra: a cor como está.
    #[serde(default, skip_serializing_if = "desligado")]
    pub sem_luz: bool,
    /// Refletância / intensidade especular para não-metais (0 a 1; padrão 0.5).
    #[serde(default = "meio", skip_serializing_if = "e_meio")]
    pub refletancia: f32,
    /// Cor que tinge os reflexos especulares de não-metais.
    #[serde(default = "branco", skip_serializing_if = "e_branco")]
    pub cor_especular: (u8, u8, u8),
    /// Inverte o eixo Y do normal map (DirectX -> OpenGL).
    #[serde(default, skip_serializing_if = "desligado")]
    pub inverter_normal_y: bool,
    /// Escala da intensidade do normal map (padrão 1.0).
    #[serde(default = "um", skip_serializing_if = "e_um")]
    pub intensidade_normal: f32,
    /// Força da oclusão ambiente (padrão 1.0).
    #[serde(default = "um", skip_serializing_if = "e_um")]
    pub intensidade_oclusao: f32,
    /// Cor emissiva direta em HDR linear (sobrescreve `cor_emissiva * brilho` se presente).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cor_emissiva_hdr: Option<(f32, f32, f32)>,
    /// Peso da exposição da câmera na emissão (0 = independente, 1 = acompanha).
    #[serde(default, skip_serializing_if = "e_zero")]
    pub peso_exposicao_emissiva: f32,
    /// Se o material recebe neblina da câmera (padrão true).
    #[serde(default = "verdadeiro", skip_serializing_if = "e_verdadeiro")]
    pub receber_neblina: bool,
    /// Se objetos com este material recebem sombras (padrão true).
    #[serde(default = "verdadeiro", skip_serializing_if = "e_verdadeiro")]
    pub receber_sombras: bool,
    /// Se objetos com este material projetam sombras (padrão true).
    #[serde(default = "verdadeiro", skip_serializing_if = "e_verdadeiro")]
    pub projetar_sombras: bool,
    /// Deslocamento de profundidade no depth buffer (evita z-fighting em decalques).
    #[serde(default, skip_serializing_if = "e_zero")]
    pub vies_profundidade: f32,
    /// Interpolação affine de UV sem correção de perspectiva (0 = normal, 1 = affine PS1).
    #[serde(default, skip_serializing_if = "e_zero")]
    pub intensidade_affine: f32,
    /// Margem extra de culling (em metros) para malhas deformadas por vertex shader.
    #[serde(default, skip_serializing_if = "e_zero")]
    pub expansao_culling: f32,
    /// Marca o material para o modo de bloom seletivo explícito.
    #[serde(default, skip_serializing_if = "desligado")]
    pub bloom_explicito: bool,
    /// Arquivo `.wgsl` de `shaders/`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub shader: String,
    /// Os quatro números que o shader recebe (compatibilidade legada).
    #[serde(default, skip_serializing_if = "sem_parametros")]
    pub parametros: (f32, f32, f32, f32),
    /// Parâmetros nomeados declarados por `//@param` no shader.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parametros_nomeados: BTreeMap<String, crate::visual::shader_params::ValorDeParametro>,
    /// Filtragem, mipmaps e repetição das texturas deste material.
    #[serde(
        default,
        skip_serializing_if = "crate::visual::texturas::Amostragem::e_padrao"
    )]
    pub amostragem: crate::visual::texturas::Amostragem,
    /// Sobrescrita opcional de amostragem por mapa ("textura", "normal",
    /// "textura_de_metal", "oclusao", "textura_emissiva").
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub amostragem_por_mapa: BTreeMap<String, crate::visual::texturas::Amostragem>,
}

fn meio() -> f32 {
    0.5
}
fn e_meio(v: &f32) -> bool {
    *v == 0.5
}
fn verdadeiro() -> bool {
    true
}
fn e_verdadeiro(v: &bool) -> bool {
    *v
}
fn e_faces_padrao(f: &FacesVisiveis) -> bool {
    *f == FacesVisiveis::Frente
}
fn e_transp_padrao(m: &ModoDeTransparencia) -> bool {
    *m == ModoDeTransparencia::Automatico
}
fn e_uv0(c: &CanalUv) -> bool {
    *c == CanalUv::Uv0
}

fn branco() -> (u8, u8, u8) {
    (255, 255, 255)
}
fn e_branco(c: &(u8, u8, u8)) -> bool {
    *c == branco()
}
fn e_zero(v: &f32) -> bool {
    *v == 0.0
}
fn um() -> f32 {
    1.0
}
fn e_um(v: &f32) -> bool {
    *v == 1.0
}
fn um_por_um() -> (f32, f32) {
    (1.0, 1.0)
}
fn e_um_por_um(v: &(f32, f32)) -> bool {
    *v == um_por_um()
}
fn e_origem(v: &(f32, f32)) -> bool {
    *v == (0.0, 0.0)
}
fn desligado(v: &bool) -> bool {
    !*v
}
fn sem_parametros(v: &(f32, f32, f32, f32)) -> bool {
    *v == (0.0, 0.0, 0.0, 0.0)
}

impl Default for Material {
    fn default() -> Self {
        Self {
            cor: (200, 200, 200),
            metalico: 0.0,
            rugosidade: 0.5,
            textura: String::new(),
            normal: String::new(),
            textura_de_metal: String::new(),
            oclusao: String::new(),
            cor_emissiva: branco(),
            brilho: 0.0,
            textura_emissiva: String::new(),
            repeticao: um_por_um(),
            deslocamento: (0.0, 0.0),
            rotacao_uv: 0.0,
            canal_uv: CanalUv::Uv0,
            opacidade: 1.0,
            recorte: 0.0,
            dupla_face: false,
            faces: FacesVisiveis::Frente,
            modo_transparencia: ModoDeTransparencia::Automatico,
            sem_luz: false,
            refletancia: 0.5,
            cor_especular: branco(),
            inverter_normal_y: false,
            intensidade_normal: 1.0,
            intensidade_oclusao: 1.0,
            cor_emissiva_hdr: None,
            peso_exposicao_emissiva: 0.0,
            receber_neblina: true,
            receber_sombras: true,
            projetar_sombras: true,
            vies_profundidade: 0.0,
            intensidade_affine: 0.0,
            expansao_culling: 0.0,
            bloom_explicito: false,
            shader: String::new(),
            parametros: (0.0, 0.0, 0.0, 0.0),
            parametros_nomeados: BTreeMap::new(),
            amostragem: crate::visual::texturas::Amostragem::default(),
            amostragem_por_mapa: BTreeMap::new(),
        }
    }
}

impl Material {
    /// Configuração de amostragem efetiva de um mapa específico do material.
    pub fn amostragem_de(&self, mapa: &str) -> &crate::visual::texturas::Amostragem {
        self.amostragem_por_mapa
            .get(mapa)
            .unwrap_or(&self.amostragem)
    }

    pub fn ler(caminho: &Path) -> Result<Self, String> {
        let texto = crate::arquivos::ler_texto(caminho).map_err(|e| e.to_string())?;
        ron::from_str(&texto).map_err(|e| e.to_string())
    }

    pub fn gravar(&self, caminho: &Path) -> Result<(), String> {
        let texto = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| e.to_string())?;
        fs::write(caminho, texto + "\n").map_err(|e| e.to_string())?;
        crate::vigia::anotar(caminho);
        Ok(())
    }
}

impl Projeto {
    /// Caminho relativo à raiz, como fica gravado na cena.
    pub fn relativo(&self, caminho: &Path) -> String {
        let relativo = caminho
            .strip_prefix(&self.raiz)
            .unwrap_or(caminho)
            .to_string_lossy();
        // As cenas guardam `/`, inclusive no Windows.
        relativo.replace(std::path::MAIN_SEPARATOR, "/")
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
        } else if item == Item::Cena && ConfigDoProjeto::carregar(self).modo_2d {
            fs::write(&caminho, CENA_NOVA_2D)
        } else {
            fs::write(&caminho, item.conteudo())
        };
        resultado.map_err(|e| e.to_string())?;
        crate::vigia::anotar(&caminho);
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
            Some(Item::Prefab) => "prefabs",
            Some(Item::Modelo) => return self.importar_modelo(origem),
            Some(Item::Imagem) => "imagens",
            Some(Item::Shader) => "shaders",
            Some(Item::Idioma) => "idiomas",
            _ => {
                return Err(
                    "formatos aceitos: .ron, .rhai, .wgsl, áudio (.ogg, .wav, .mp3, .flac), \
                     imagem (.png, .jpg, .webp, .bmp, .tga, .hdr) e modelo (.glb, .gltf, .obj)"
                        .into(),
                );
            }
        };
        let pasta = self.raiz.join(pasta);
        fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
        let destino = pasta.join(origem.file_name().ok_or("sem nome")?);
        if destino.exists() {
            return Err(format!("já existe: {}", self.relativo(&destino)));
        }
        fs::copy(origem, &destino).map_err(|e| e.to_string())?;
        crate::vigia::anotar(&destino);
        Ok(destino)
    }

    /// O modelo e os arquivos que ele usa, em `modelos/`. Um sozinho fica
    /// solto; com dependências, ganha uma pasta com o nome dele. `.obj` é
    /// convertido para `.glb` ao importar.
    fn importar_modelo(&self, origem: &Path) -> Result<PathBuf, String> {
        if origem
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("obj"))
        {
            #[cfg(any(target_arch = "wasm32", target_os = "android"))]
            return Err("importação de .obj não existe nesta plataforma".into());
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            {
                let glb = crate::obj::converter_para_glb(origem)?;
                let pasta = self.raiz.join("modelos");
                fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
                let stem = origem.file_stem().ok_or("sem nome")?;
                let destino = pasta.join(format!("{}.glb", stem.to_string_lossy()));
                if destino.exists() {
                    return Err(format!("já existe: {}", self.relativo(&destino)));
                }
                fs::write(&destino, glb).map_err(|e| e.to_string())?;
                crate::vigia::anotar(&destino);
                return Ok(destino);
            }
        }
        let usados = arquivos_do_modelo(origem)?;
        let nome = origem.file_name().ok_or("sem nome")?;
        let mut pasta = self.raiz.join("modelos");
        if !usados.is_empty() {
            pasta.push(origem.file_stem().ok_or("sem nome")?);
            if pasta.exists() {
                return Err(format!("já existe: {}", self.relativo(&pasta)));
            }
        }
        let destino = pasta.join(nome);
        if destino.exists() {
            return Err(format!("já existe: {}", self.relativo(&destino)));
        }
        let de = origem.parent().unwrap_or(Path::new("."));
        // Confere tudo antes de copiar, para não deixar o modelo pela metade.
        if let Some(falta) = usados.iter().find(|u| !de.join(u).is_file()) {
            return Err(format!(
                "o modelo usa um arquivo que não existe: {}",
                falta.display()
            ));
        }
        let copiar = |de: &Path, para: &Path| {
            if let Some(acima) = para.parent() {
                fs::create_dir_all(acima)?;
            }
            fs::copy(de, para)?;
            crate::vigia::anotar(para);
            Ok::<_, std::io::Error>(())
        };
        for usado in &usados {
            copiar(&de.join(usado), &pasta.join(usado)).map_err(|e| e.to_string())?;
        }
        copiar(origem, &destino).map_err(|e| e.to_string())?;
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
        anotar_movidos(caminho, &destino);
        Ok(destino)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn um_projeto_novo_abre_e_nao_sobrescreve() {
        let pasta = std::env::temp_dir().join(format!("chronos-novo-{}", std::process::id()));
        let _ = fs::remove_dir_all(&pasta);
        criar_projeto(&pasta, Some("Meu RPG"), false, None).unwrap();
        let projeto = Projeto {
            raiz: pasta.join("assets"),
        };
        let config = ConfigDoProjeto::carregar(&projeto);
        assert_eq!(config.nome, "Meu RPG");
        assert!(!config.modo_2d);
        assert_eq!(config.versao_do_editor, inicio::VERSAO);
        assert!(crate::cena::ler(&projeto.raiz.join(&config.cena_inicial)).is_ok());
        assert!(criar_projeto(&pasta, None, false, None).is_err());
        fs::remove_dir_all(&pasta).unwrap();

        // Projeto 2D: grava modo_2d e cria cena com câmera ortográfica.
        let pasta_2d = std::env::temp_dir().join(format!("chronos-novo-2d-{}", std::process::id()));
        let _ = fs::remove_dir_all(&pasta_2d);
        let plastic = Some(TipoDeProvedor::Plastic);
        criar_projeto(&pasta_2d, Some("Plataforma"), true, plastic).unwrap();
        assert!(pasta_2d.join("ignore.conf").is_file());
        assert!(!pasta_2d.join(".gitignore").exists());
        let proj_2d = Projeto {
            raiz: pasta_2d.join("assets"),
        };
        let cfg_2d = ConfigDoProjeto::carregar(&proj_2d);
        assert!(cfg_2d.modo_2d);
        let cena_2d = crate::cena::ler(&proj_2d.raiz.join(&cfg_2d.cena_inicial)).unwrap();
        assert_eq!(
            cena_2d.objetos[0]
                .visual
                .as_ref()
                .and_then(|v| v.ortografica),
            Some(10.0)
        );
        fs::remove_dir_all(pasta_2d).unwrap();
    }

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

        // Um .gltf leva junto o que ele usa; apontar para fora é recusado.
        let gltf = base.join("casa.gltf");
        fs::create_dir_all(base.join("tex")).unwrap();
        fs::write(base.join("tex/a b.png"), "png").unwrap();
        let texto = r#"{"images":[{"uri":"tex/a%20b.png"}],"buffers":[{"uri":"data:x"}]}"#;
        fs::write(&gltf, texto).unwrap();
        let importado = projeto.importar(&gltf).unwrap();
        assert_eq!(projeto.relativo(&importado), "modelos/casa/casa.gltf");
        assert!(projeto.raiz.join("modelos/casa/tex/a b.png").is_file());
        fs::write(&gltf, r#"{"buffers":[{"uri":"../segredo"}]}"#).unwrap();
        assert!(projeto.importar(&gltf).is_err());

        assert!(projeto.excluir(&projeto.raiz).is_err());
        assert!(projeto.excluir(&base).is_err());
        let destino = projeto.excluir(&pasta).unwrap();
        assert!(!pasta.exists());
        assert!(destino.join("fase1.ron").exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn importa_novos_formatos_de_imagem_audio_e_converte_obj() {
        let base = std::env::temp_dir().join(format!("chronos-formatos-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let raiz = base.join("assets");
        fs::create_dir_all(&raiz).unwrap();
        let projeto = Projeto { raiz };

        for (nome, esperado) in [
            ("foto.jpg", "imagens/foto.jpg"),
            ("sprite.WEBP", "imagens/sprite.WEBP"),
            ("efeito.wav", "audios/efeito.wav"),
            ("musica.mp3", "audios/musica.mp3"),
            ("voz.flac", "audios/voz.flac"),
        ] {
            let origem = base.join(nome);
            fs::write(&origem, b"dados").unwrap();
            let destino = projeto.importar(&origem).unwrap();
            assert_eq!(projeto.relativo(&destino), esperado);
        }

        let obj = base.join("piramide.obj");
        fs::write(&obj, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
        let destino = projeto.importar(&obj).unwrap();
        assert_eq!(projeto.relativo(&destino), "modelos/piramide.glb");
        let bytes = fs::read(&destino).unwrap();
        assert!(bytes.starts_with(b"glTF"));

        fs::remove_dir_all(base).unwrap();
    }
}
