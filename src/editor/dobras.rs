//! Dobrar blocos no painel Script. O texto do `TextEdit` não muda: as linhas
//! dobradas são diagramadas transparentes e com altura zero.

use std::{collections::BTreeSet, ops::Range};

use bevy_egui::egui::{Color32, FontId, TextFormat, text::LayoutJob};

use super::realce;

/// Os blocos entre chaves que dá para dobrar: (linha do `{`, linha do `}`),
/// contando de 1. Chaves em textos e comentários não contam. De cada linha vale
/// o bloco mais longo que começa nela.
pub fn blocos(texto: &str) -> Vec<(usize, usize)> {
    let mut abertas = Vec::new();
    let mut blocos: Vec<(usize, usize)> = Vec::new();
    let mut linha = 1;
    for (trecho, _) in realce::dividir(texto) {
        match trecho {
            "{" => abertas.push(linha),
            "}" => {
                if let Some(inicio) = abertas.pop()
                    && linha > inicio + 1
                {
                    blocos.push((inicio, linha));
                }
            }
            _ => {}
        }
        linha += trecho.matches('\n').count();
    }
    blocos.sort_by_key(|b| (b.0, std::cmp::Reverse(b.1)));
    blocos.dedup_by_key(|b| b.0);
    blocos
}

/// As linhas que somem com essas dobras: as de dentro, sem as das chaves.
pub fn escondidas(texto: &str, dobradas: &BTreeSet<usize>) -> Vec<Range<usize>> {
    let mut faixas: Vec<Range<usize>> = Vec::new();
    for (inicio, fim) in blocos(texto) {
        let dentro = faixas.last().is_some_and(|f| inicio < f.end);
        if dobradas.contains(&inicio) && !dentro {
            faixas.push(inicio + 1..fim);
        }
    }
    faixas
}

/// O texto colorido, com as linhas dobradas sem altura.
pub fn trabalho(texto: &str, fonte: &FontId, dobradas: &BTreeSet<usize>) -> LayoutJob {
    let mut trabalho = LayoutJob::default();
    // Sem quebra: cada linha do arquivo é uma da tela.
    trabalho.wrap.max_width = f32::INFINITY;
    // Onde começa cada linha, em bytes.
    let comecos: Vec<usize> = std::iter::once(0)
        .chain(texto.match_indices('\n').map(|m| m.0 + 1))
        .collect();
    // Do `\n` antes da primeira linha escondida ao `\n` depois da última: a
    // linha da chave que fecha nasce sem altura e ganha a do próprio `}`.
    let cortes: Vec<Range<usize>> = if dobradas.is_empty() {
        Vec::new()
    } else {
        escondidas(texto, dobradas)
            .into_iter()
            .map(|f| comecos[f.start - 1] - 1..comecos[f.end - 1])
            .collect()
    };
    let mut posicao = 0;
    for (trecho, cor) in realce::dividir(texto) {
        let fim = posicao + trecho.len();
        while posicao < fim {
            let corte = cortes.iter().find(|c| c.end > posicao);
            let (ate, escondido) = match corte {
                Some(c) if c.start <= posicao => (c.end.min(fim), true),
                Some(c) => (c.start.min(fim), false),
                None => (fim, false),
            };
            let mut formato = TextFormat::simple(fonte.clone(), cor);
            if escondido {
                formato.color = Color32::TRANSPARENT;
                formato.line_height = Some(0.0);
            }
            trabalho.append(&texto[posicao..ate], 0.0, formato);
            posicao = ate;
        }
    }
    trabalho
}

#[cfg(test)]
mod testes {
    use super::*;
    use bevy_egui::egui;

    const CODIGO: &str =
        "fn a(obj) {\n    let m = #{ x: \"}\" };\n\n    if x {\n        y\n    }\n\n}\nfim";

    #[test]
    fn acha_os_blocos_e_o_que_eles_escondem() {
        assert_eq!(blocos(CODIGO), [(1, 8), (4, 6)]);
        assert_eq!(
            escondidas(CODIGO, &BTreeSet::from([4])),
            std::slice::from_ref(&(5..6))
        );
        // O de dentro some junto com o de fora.
        assert_eq!(
            escondidas(CODIGO, &BTreeSet::from([1, 4])),
            std::slice::from_ref(&(2..8))
        );
    }

    #[test]
    fn as_linhas_dobradas_ficam_sem_altura() {
        let ctx = egui::Context::default();
        let mut alturas = Vec::new();
        for dobradas in [BTreeSet::new(), BTreeSet::from([1])] {
            let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| {
                let trabalho = trabalho(CODIGO, &FontId::monospace(13.0), &dobradas);
                assert_eq!(trabalho.text, CODIGO);
                let galley = ui.fonts_mut(|f| f.layout_job(trabalho));
                alturas.push(galley.rows.iter().map(|r| r.rect().height()).collect());
            });
            saida.textures_delta.clear();
        }
        let [abertas, dobrada]: [Vec<f32>; 2] = alturas.try_into().unwrap();
        assert!(abertas.iter().all(|&a| a > 10.0), "{abertas:?}");
        assert_eq!(dobrada.len(), 9);
        // Inclusive as vazias; a do `}` e as de fora continuam inteiras.
        assert_eq!(dobrada[1..7], [0.0; 6], "{dobrada:?}");
        assert!(dobrada[0] > 10.0 && dobrada[7] > 10.0 && dobrada[8] > 10.0);
    }
}
