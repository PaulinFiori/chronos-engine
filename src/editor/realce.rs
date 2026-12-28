//! Cores do código Rhai: o esquema escuro do Godot e um claro equivalente.

use bevy_egui::egui::Color32;

use super::tema::{self, Tema};

struct Cores {
    texto: Color32,
    palavra: Color32,
    fluxo: Color32,
    funcao: Color32,
    da_engine: Color32,
    numero: Color32,
    cadeia: Color32,
    comentario: Color32,
    simbolo: Color32,
}

const ESCURAS: Cores = Cores {
    texto: Color32::from_rgb(205, 207, 210),
    palavra: Color32::from_rgb(255, 112, 133),
    fluxo: Color32::from_rgb(255, 140, 204),
    funcao: Color32::from_rgb(87, 179, 255),
    da_engine: Color32::from_rgb(143, 255, 219),
    numero: Color32::from_rgb(161, 255, 224),
    cadeia: Color32::from_rgb(255, 237, 161),
    comentario: Color32::from_rgb(128, 134, 146),
    simbolo: Color32::from_rgb(171, 201, 255),
};

const CLARAS: Cores = Cores {
    texto: Color32::from_rgb(31, 36, 45),
    palavra: Color32::from_rgb(176, 35, 74),
    fluxo: Color32::from_rgb(154, 38, 138),
    funcao: Color32::from_rgb(26, 95, 180),
    da_engine: Color32::from_rgb(10, 115, 94),
    numero: Color32::from_rgb(14, 105, 122),
    cadeia: Color32::from_rgb(128, 88, 0),
    comentario: Color32::from_rgb(108, 116, 130),
    simbolo: Color32::from_rgb(60, 88, 150),
};

const PALAVRAS: [&str; 9] = [
    "fn", "let", "const", "true", "false", "private", "import", "export", "as",
];
const DE_FLUXO: [&str; 13] = [
    "if", "else", "for", "in", "while", "loop", "do", "return", "break", "continue", "switch",
    "try", "catch",
];
/// O que a engine entrega aos scripts.
const DA_API: [&str; 2] = ["jogo", "obj"];

/// Divide o texto inteiro em trechos, cada um com a sua cor.
pub fn dividir(texto: &str) -> Vec<(&str, Color32)> {
    let cores = match tema::atual() {
        Tema::Escuro => &ESCURAS,
        Tema::Claro => &CLARAS,
    };
    let mut trechos = Vec::new();
    let mut resto = texto;
    while let Some(primeiro) = resto.chars().next() {
        let (tamanho, cor) = if resto.starts_with("//") {
            (resto.find('\n').unwrap_or(resto.len()), cores.comentario)
        } else if let Some(apos) = resto.strip_prefix("/*") {
            let fim = apos.find("*/").map_or(resto.len(), |p| p + 4);
            (fim, cores.comentario)
        } else if matches!(primeiro, '"' | '\'' | '`') {
            (fim_da_cadeia(resto, primeiro), cores.cadeia)
        } else if primeiro.is_ascii_digit() {
            let fim = resto.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'));
            (fim.unwrap_or(resto.len()), cores.numero)
        } else if primeiro.is_alphabetic() || primeiro == '_' {
            let fim = resto.find(|c: char| !(c.is_alphanumeric() || c == '_'));
            let fim = fim.unwrap_or(resto.len());
            let palavra = &resto[..fim];
            let cor = if PALAVRAS.contains(&palavra) {
                cores.palavra
            } else if DE_FLUXO.contains(&palavra) {
                cores.fluxo
            } else if DA_API.contains(&palavra) {
                cores.da_engine
            } else if resto[fim..].starts_with('(') {
                cores.funcao
            } else {
                cores.texto
            };
            (fim, cor)
        } else if primeiro.is_whitespace() {
            (primeiro.len_utf8(), cores.texto)
        } else {
            (primeiro.len_utf8(), cores.simbolo)
        };
        let (trecho, sobra) = resto.split_at(tamanho);
        trechos.push((trecho, cor));
        resto = sobra;
    }
    trechos
}

/// Vai até a aspa de fechar. As aspas simples e duplas não passam da linha.
fn fim_da_cadeia(texto: &str, aspa: char) -> usize {
    let mut escapado = false;
    for (i, c) in texto.char_indices().skip(1) {
        if c == '\n' && aspa != '`' {
            return i;
        }
        if c == aspa && !escapado {
            return i + c.len_utf8();
        }
        escapado = c == '\\' && !escapado;
    }
    texto.len()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn os_trechos_remontam_o_texto() {
        let codigo = "fn f(obj) { // é\n  let s = \"a\\\"b\"; /* x */ 1.5 + raio( 'ç' \"aberta\n`";
        let trechos = dividir(codigo);
        let junto: String = trechos.iter().map(|t| t.0).collect();
        assert_eq!(junto, codigo);
        let cor = |t: &str| trechos.iter().find(|x| x.0 == t).map(|x| x.1);
        assert_eq!(cor("fn"), Some(ESCURAS.palavra));
        assert_eq!(cor("// é"), Some(ESCURAS.comentario));
        assert_eq!(cor("\"a\\\"b\""), Some(ESCURAS.cadeia));
        assert_eq!(cor("raio"), Some(ESCURAS.funcao));
        assert_eq!(cor("1.5"), Some(ESCURAS.numero));
        assert_eq!(cor("\"aberta"), Some(ESCURAS.cadeia));
    }
}
