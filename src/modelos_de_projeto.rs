//! Os projetos-modelo, embutidos no executável: o editor instalado os cria sem
//! o código-fonte. As pastas ficam em `projetos/`; um teste exige que a lista
//! daqui tenha todos os arquivos delas.

use crate::versionamento::TipoDeProvedor;
use std::{fs, path::Path};

use crate::{config::ConfigDoProjeto, inicio, projeto::Projeto};

pub struct ModeloDeProjeto {
    /// Nome na linha de comando (`--projeto-modelo`).
    pub chave: &'static str,
    pub titulo: &'static str,
    pub descricao: &'static str,
    pub modo_2d: bool,
    /// Caminho dentro do projeto e conteúdo.
    arquivos: &'static [(&'static str, &'static [u8])],
}

macro_rules! arquivos {
    ($pasta:literal, [$($caminho:literal),* $(,)?]) => {
        &[$((
            $caminho,
            include_bytes!(concat!("../projetos/", $pasta, "/", $caminho)),
        )),*]
    };
}

pub const MODELOS: [ModeloDeProjeto; 4] = [
    ModeloDeProjeto {
        chave: "vazio-3d",
        titulo: "Vazio 3D",
        descricao: "Chão, luz, câmera, ações e menu de pausa.",
        modo_2d: false,
        arquivos: arquivos!(
            "vazio-3d",
            [
                "LEIA-ME.md",
                "assets/cenas/principal.ron",
                "assets/projeto.ron",
            ]
        ),
    },
    ModeloDeProjeto {
        chave: "vazio-2d",
        titulo: "Vazio 2D",
        descricao: "Câmera 2D, chão, ações e menu de pausa.",
        modo_2d: true,
        arquivos: arquivos!(
            "vazio-2d",
            [
                "LEIA-ME.md",
                "assets/cenas/principal.ron",
                "assets/projeto.ron",
            ]
        ),
    },
    ModeloDeProjeto {
        chave: "aventura-3d",
        titulo: "Aventura 3D",
        descricao: "Terceira pessoa: cristais, um guarda, vitória e derrota.",
        modo_2d: false,
        arquivos: arquivos!(
            "aventura-3d",
            [
                "LEIA-ME.md",
                "assets/audios/coleta.ogg",
                "assets/audios/dano.ogg",
                "assets/audios/derrota.ogg",
                "assets/audios/musica.ogg",
                "assets/audios/pulo.ogg",
                "assets/audios/vitoria.ogg",
                "assets/cenas/principal.ron",
                "assets/imagens/grama.png",
                "assets/imagens/icone.png",
                "assets/imagens/pedra.png",
                "assets/materiais/cristal.ron",
                "assets/materiais/grama.ron",
                "assets/materiais/pedra.ron",
                "assets/modelos/heroi.glb",
                "assets/projeto.ron",
                "assets/scripts/boneco.rhai",
                "assets/scripts/camera.rhai",
                "assets/scripts/cristal.rhai",
                "assets/scripts/fim_derrota.rhai",
                "assets/scripts/fim_vitoria.rhai",
                "assets/scripts/heroi.rhai",
                "assets/scripts/inicio.rhai",
                "assets/scripts/inimigo.rhai",
                "assets/scripts/placar.rhai",
                "assets/scripts/placar_na_tela.rhai",
            ]
        ),
    },
    ModeloDeProjeto {
        chave: "plataforma-2d",
        titulo: "Plataforma 2D",
        descricao: "Mapa de blocos, moedas, perigos e bandeira.",
        modo_2d: true,
        arquivos: arquivos!(
            "plataforma-2d",
            [
                "LEIA-ME.md",
                "assets/audios/coleta.ogg",
                "assets/audios/dano.ogg",
                "assets/audios/derrota.ogg",
                "assets/audios/musica.ogg",
                "assets/audios/pulo.ogg",
                "assets/audios/vitoria.ogg",
                "assets/cenas/principal.ron",
                "assets/imagens/bandeira_folha.png",
                "assets/imagens/blocos.png",
                "assets/imagens/espinhos.png",
                "assets/imagens/fundo.png",
                "assets/imagens/gosma_folha.png",
                "assets/imagens/heroi_folha.png",
                "assets/imagens/icone.png",
                "assets/imagens/moeda_folha.png",
                "assets/mapas/fase.ron",
                "assets/projeto.ron",
                "assets/scripts/bandeira.rhai",
                "assets/scripts/camera.rhai",
                "assets/scripts/fim_derrota.rhai",
                "assets/scripts/fim_vitoria.rhai",
                "assets/scripts/fundo.rhai",
                "assets/scripts/gosma.rhai",
                "assets/scripts/heroi.rhai",
                "assets/scripts/inicio.rhai",
                "assets/scripts/moeda.rhai",
                "assets/scripts/placar.rhai",
                "assets/scripts/placar_na_tela.rhai",
            ]
        ),
    },
];

pub fn procurar(chave: &str) -> Option<&'static ModeloDeProjeto> {
    MODELOS.iter().find(|m| m.chave == chave)
}

/// Uma linha por modelo, separada por tabulações, para o Chronos Hub.
pub fn listar() -> String {
    MODELOS
        .iter()
        .map(|m| {
            let tipo = if m.modo_2d { "2d" } else { "3d" };
            format!("{}\t{tipo}\t{}\t{}\n", m.chave, m.titulo, m.descricao)
        })
        .collect()
}

/// Cria um projeto a partir do modelo, numa pasta nova ou vazia. Sem `nome`,
/// vale o da pasta.
pub fn criar(
    pasta: &Path,
    nome: Option<&str>,
    chave: &str,
    versionamento: Option<TipoDeProvedor>,
) -> Result<(), String> {
    let modelo = procurar(chave).ok_or_else(|| {
        let chaves: Vec<&str> = MODELOS.iter().map(|m| m.chave).collect();
        format!("não há o modelo \"{chave}\"; há: {}", chaves.join(", "))
    })?;
    // As pastas e o `.gitignore` são os de um projeto qualquer.
    crate::projeto::criar_projeto(pasta, nome, modelo.modo_2d, versionamento)?;
    let erro = |e: std::io::Error| e.to_string();
    let assets = pasta.join("assets");
    let nome = ConfigDoProjeto::carregar(&Projeto {
        raiz: assets.clone(),
    })
    .nome;
    for (caminho, conteudo) in modelo.arquivos {
        let destino = pasta.join(caminho);
        if let Some(mae) = destino.parent() {
            fs::create_dir_all(mae).map_err(erro)?;
        }
        fs::write(destino, conteudo).map_err(erro)?;
    }
    let projeto = Projeto { raiz: assets };
    let mut config = ConfigDoProjeto::tentar_ler(&projeto)?;
    config.nome = nome;
    config.versao_do_editor = inicio::VERSAO.into();
    config.gravar(&projeto)
}

#[cfg(test)]
mod testes;
