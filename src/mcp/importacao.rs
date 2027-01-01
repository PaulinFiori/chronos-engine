//! O que a IA pode ler de fora do projeto: só imagem, som e modelo 3D das
//! pastas que a pessoa liberou, e o que um desses modelos usa, com a mesma
//! regra. Cenas, scripts e o resto ficam de fora.

use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use crate::projeto::{Item, lidos_na_importacao};

/// Somando o que o modelo usa.
pub const MAIOR_IMPORTACAO: u64 = 256 * 1024 * 1024;
/// Quantos itens e quantas pastas para dentro a lista mostra.
const LISTADOS: usize = 500;
const FUNDURA: usize = 6;

fn e_importavel(caminho: &Path) -> bool {
    // `Item::de` abriria o arquivo se fosse um `.ron`; aqui basta o nome.
    let extensao = caminho.extension().and_then(|e| e.to_str());
    extensao.is_some_and(|e| !e.eq_ignore_ascii_case("ron"))
        && matches!(
            Item::de(caminho),
            Some(Item::Imagem | Item::Audio | Item::Modelo | Item::Fonte)
        )
}

/// O caminho real, se fica dentro de uma pasta liberada e nada nele é oculto.
/// Quem está fora e quem não existe recebem a mesma resposta.
fn dentro(caminho: &Path, liberadas: &[PathBuf]) -> Option<PathBuf> {
    let real = dunce::canonicalize(caminho).ok()?;
    let visivel = |relativo: &Path| {
        relativo.components().all(
            |c| matches!(c, Component::Normal(nome) if !nome.to_string_lossy().starts_with('.')),
        )
    };
    liberadas
        .iter()
        .any(|pasta| real.strip_prefix(pasta).is_ok_and(visivel))
        .then_some(real)
}

/// Confere `origem` e tudo o que importá-lo leria. Devolve o caminho real.
pub fn conferir(origem: &str, liberadas: &[PathBuf]) -> Result<PathBuf, String> {
    if liberadas.is_empty() {
        return Err(
            "nenhuma pasta liberada: peça para a pessoa adicionar a pasta dos arquivos \
                    em Editar > Acesso para IAs (MCP)"
                .into(),
        );
    }
    let caminho = Path::new(origem);
    let real = dentro(caminho, liberadas)
        .filter(|p| caminho.is_absolute() && p.is_file())
        .ok_or_else(|| {
            format!(
                "\"{origem}\" não está nas pastas liberadas: passe o caminho completo de um \
                 arquivo visível dentro de uma das pastas_liberadas do estado"
            )
        })?;
    if !e_importavel(&real) {
        return Err(
            "só se importa imagem (.png, .jpg, .webp, .bmp, .tga, .hdr), áudio (.ogg, .wav, \
             .mp3, .flac) e modelo (.glb, .gltf, .obj); escreva cenas e scripts com \
             escrever_arquivo"
                .into(),
        );
    }
    let tamanho = |p: &Path| fs::metadata(p).map_or(0, |d| d.len());
    let grande = || format!("mais de {} MB", MAIOR_IMPORTACAO / 1024 / 1024);
    let mut total = tamanho(&real);
    if total > MAIOR_IMPORTACAO {
        return Err(grande());
    }
    let pasta = real.parent().unwrap_or(Path::new("/"));
    for usado in lidos_na_importacao(&real)? {
        let caminho = pasta.join(&usado);
        // O que falta é dito por quem importa; aqui importa o que seria lido.
        if fs::symlink_metadata(&caminho).is_err() {
            continue;
        }
        let aceito = dentro(&caminho, liberadas).is_some_and(|p| {
            let extensao = p.extension().and_then(|e| e.to_str());
            let extensao = extensao.unwrap_or_default().to_ascii_lowercase();
            p.is_file() && (matches!(extensao.as_str(), "bin" | "mtl") || e_importavel(&p))
        });
        if !aceito {
            return Err(format!(
                "o modelo usa \"{}\", que não é uma imagem ou um .bin das pastas liberadas",
                usado.display()
            ));
        }
        total += tamanho(&caminho);
        if total > MAIOR_IMPORTACAO {
            return Err(grande());
        }
    }
    Ok(real)
}

/// Os arquivos das pastas liberadas que se podem importar, e se a lista foi
/// cortada.
pub fn listar(liberadas: &[PathBuf]) -> (Vec<(PathBuf, u64)>, bool) {
    let mut achados = Vec::new();
    let mut pastas: Vec<(PathBuf, usize)> =
        liberadas.iter().rev().map(|p| (p.clone(), 0)).collect();
    let mut cortada = false;
    while let Some((pasta, fundura)) = pastas.pop() {
        let mut itens: Vec<_> = fs::read_dir(&pasta)
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        itens.sort_by_key(fs::DirEntry::file_name);
        for item in itens {
            let oculto = item.file_name().to_string_lossy().starts_with('.');
            // Links não são seguidos: podem sair da pasta ou andar em círculo.
            let Some(tipo) = item.file_type().ok().filter(|_| !oculto) else {
                continue;
            };
            if tipo.is_dir() {
                cortada |= fundura == FUNDURA;
                if fundura < FUNDURA {
                    pastas.push((item.path(), fundura + 1));
                }
            } else if tipo.is_file() && e_importavel(&item.path()) {
                if achados.len() == LISTADOS {
                    return (achados, true);
                }
                achados.push((item.path(), item.metadata().map_or(0, |d| d.len())));
            }
        }
    }
    (achados, cortada)
}
