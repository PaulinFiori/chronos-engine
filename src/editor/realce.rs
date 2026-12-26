//! Cores do código Rhai, no esquema escuro do Godot.

use bevy_egui::egui::Color32;

const TEXTO: Color32 = Color32::from_rgb(205, 207, 210);
const PALAVRA: Color32 = Color32::from_rgb(255, 112, 133);
const FLUXO: Color32 = Color32::from_rgb(255, 140, 204);
const FUNCAO: Color32 = Color32::from_rgb(87, 179, 255);
const DA_ENGINE: Color32 = Color32::from_rgb(143, 255, 219);
const NUMERO: Color32 = Color32::from_rgb(161, 255, 224);
const CADEIA: Color32 = Color32::from_rgb(255, 237, 161);
const COMENTARIO: Color32 = Color32::from_rgb(128, 134, 146);
const SIMBOLO: Color32 = Color32::from_rgb(171, 201, 255);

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
    let mut trechos = Vec::new();
    let mut resto = texto;
    while let Some(primeiro) = resto.chars().next() {
        let (tamanho, cor) = if resto.starts_with("//") {
            (resto.find('\n').unwrap_or(resto.len()), COMENTARIO)
        } else if resto.starts_with("/*") {
            let fim = resto[2..].find("*/").map_or(resto.len(), |p| p + 4);
            (fim, COMENTARIO)
        } else if matches!(primeiro, '"' | '\'' | '`') {
            (fim_da_cadeia(resto, primeiro), CADEIA)
        } else if primeiro.is_ascii_digit() {
            let fim = resto.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'));
            (fim.unwrap_or(resto.len()), NUMERO)
        } else if primeiro.is_alphabetic() || primeiro == '_' {
            let fim = resto.find(|c: char| !(c.is_alphanumeric() || c == '_'));
            let fim = fim.unwrap_or(resto.len());
            let palavra = &resto[..fim];
            let cor = if PALAVRAS.contains(&palavra) {
                PALAVRA
            } else if DE_FLUXO.contains(&palavra) {
                FLUXO
            } else if DA_API.contains(&palavra) {
                DA_ENGINE
            } else if resto[fim..].starts_with('(') {
                FUNCAO
            } else {
                TEXTO
            };
            (fim, cor)
        } else if primeiro.is_whitespace() {
            (primeiro.len_utf8(), TEXTO)
        } else {
            (primeiro.len_utf8(), SIMBOLO)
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
        assert_eq!(cor("fn"), Some(PALAVRA));
        assert_eq!(cor("// é"), Some(COMENTARIO));
        assert_eq!(cor("\"a\\\"b\""), Some(CADEIA));
        assert_eq!(cor("raio"), Some(FUNCAO));
        assert_eq!(cor("1.5"), Some(NUMERO));
        assert_eq!(cor("\"aberta"), Some(CADEIA));
    }
}
