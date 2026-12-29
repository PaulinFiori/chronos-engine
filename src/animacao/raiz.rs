//! Movimento da raiz (root motion): o quanto o primeiro osso de uma animação
//! anda, lido das chaves do arquivo glTF, para mover o objeto no lugar dele.

use std::path::Path;

use base64::Engine as _;
use bevy::prelude::*;

/// O caminho da raiz de uma animação.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Trilho {
    /// Nome do osso, para ele ficar parado no lugar.
    pub osso: String,
    pub tempos: Vec<f32>,
    /// Translação como está no arquivo (no espaço do pai do osso).
    pub locais: Vec<Vec3>,
    /// Leva a translação para o espaço do modelo.
    pub base: Mat3,
}

impl Trilho {
    fn local(&self, tempo: f32) -> Vec3 {
        let i = self.tempos.partition_point(|t| *t <= tempo);
        match (i.checked_sub(1), self.locais.get(i)) {
            (None, Some(&v)) => v,
            (Some(a), Some(&v)) => {
                let trecho = self.tempos[i] - self.tempos[a];
                self.locais[a].lerp(v, (tempo - self.tempos[a]) / trecho.max(1e-6))
            }
            _ => self.locais.last().copied().unwrap_or_default(),
        }
    }

    /// Posição no espaço do modelo depois de `total` segundos tocando.
    fn percorrido(&self, total: f32, duracao: f32, repete: bool) -> Vec3 {
        let inicio = self.local(0.0);
        let (voltas, tempo) = if repete && duracao > 0.0 {
            ((total / duracao).floor(), total.rem_euclid(duracao))
        } else {
            (0.0, total.min(duracao))
        };
        let volta = self.local(duracao) - inicio;
        self.base * (volta * voltas + self.local(tempo) - inicio)
    }

    /// Quanto andou no chão (sem a altura) entre os dois instantes.
    pub fn deslocamento(&self, antes: f32, depois: f32, duracao: f32, repete: bool) -> Vec3 {
        let d = self.percorrido(depois, duracao, repete) - self.percorrido(antes, duracao, repete);
        Vec3::new(d.x, 0.0, d.z)
    }

    /// Onde o osso deve ficar: no lugar do começo, só subindo e descendo.
    pub fn parado(&self, agora: Vec3) -> Vec3 {
        let inicio = self.local(0.0);
        let para_o_modelo = self.base * (agora - inicio);
        inicio + self.base.inverse() * Vec3::new(0.0, para_o_modelo.y, 0.0)
    }
}

/// Os dados de cada buffer do arquivo, de dentro dele ou dos vizinhos.
pub fn ler_buffers(documento: &gltf::Gltf, pasta: &Path) -> Result<Vec<Vec<u8>>, String> {
    documento
        .buffers()
        .map(|buffer| match buffer.source() {
            gltf::buffer::Source::Bin => documento
                .blob
                .clone()
                .ok_or_else(|| "o .glb não tem os dados".to_string()),
            gltf::buffer::Source::Uri(uri) => match uri.split_once(";base64,") {
                Some((_, dados)) => base64::engine::general_purpose::STANDARD
                    .decode(dados)
                    .map_err(|e| e.to_string()),
                None => crate::arquivos::ler_bytes(&pasta.join(uri.replace("%20", " ")))
                    .map_err(|e| format!("{uri}: {e}")),
            },
        })
        .collect()
}

/// Um trilho por animação do arquivo, na ordem dele. A raiz é o nó mais alto
/// que a animação translada.
pub fn ler(caminho: &Path) -> Result<Vec<Option<Trilho>>, String> {
    let bytes = crate::arquivos::ler_bytes(caminho).map_err(|e| e.to_string())?;
    let documento = gltf::Gltf::from_slice(&bytes).map_err(|e| e.to_string())?;
    let buffers = ler_buffers(&documento, caminho.parent().unwrap_or(Path::new(".")))?;
    let mut pais = vec![None; documento.nodes().count()];
    for no in documento.nodes() {
        for filho in no.children() {
            pais[filho.index()] = Some(no.index());
        }
    }
    let nos: Vec<_> = documento.nodes().collect();
    let profundidade = |mut i: usize| {
        let mut n = 0;
        while let Some(pai) = pais[i] {
            i = pai;
            n += 1;
        }
        n
    };
    let base_de = |mut i: usize| {
        let mut base = Mat3::IDENTITY;
        while let Some(pai) = pais[i] {
            let (_, rotacao, escala) = nos[pai].transform().decomposed();
            base = Mat3::from_quat(Quat::from_array(rotacao))
                * Mat3::from_diagonal(escala.into())
                * base;
            i = pai;
        }
        base
    };
    let mut trilhos = Vec::new();
    for animacao in documento.animations() {
        let canal = animacao
            .channels()
            .filter(|c| c.target().property() == gltf::animation::Property::Translation)
            .min_by_key(|c| profundidade(c.target().node().index()));
        let Some(canal) = canal else {
            trilhos.push(None);
            continue;
        };
        let leitor = canal.reader(|b| buffers.get(b.index()).map(Vec::as_slice));
        let tempos: Vec<f32> = leitor.read_inputs().map_or_else(Vec::new, |t| t.collect());
        let locais: Vec<Vec3> = match leitor.read_outputs() {
            Some(gltf::animation::util::ReadOutputs::Translations(v)) => {
                v.map(Vec3::from).collect()
            }
            _ => Vec::new(),
        };
        // Nas curvas cúbicas há três valores por chave: o do meio é o ponto.
        let locais: Vec<Vec3> = if locais.len() == tempos.len() * 3 {
            locais.chunks(3).map(|c| c[1]).collect()
        } else {
            locais
        };
        let no = canal.target().node();
        trilhos.push(
            (locais.len() == tempos.len() && !tempos.is_empty()).then(|| Trilho {
                osso: no.name().unwrap_or_default().to_string(),
                tempos,
                locais,
                base: base_de(no.index()),
            }),
        );
    }
    Ok(trilhos)
}
