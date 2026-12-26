//! F1 no painel Script: o que a API dos scripts diz sobre a função sob o cursor.

use super::janelas::api_dos_scripts;

/// Trechos mostrados de uma vez.
const MAXIMO: usize = 3;

fn letra(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A palavra em que o cursor está, ou em que acabou de passar.
pub fn palavra(texto: &str, cursor: usize) -> Option<String> {
    let letras: Vec<char> = texto.chars().collect();
    let mut inicio = cursor.min(letras.len());
    while inicio > 0 && letra(letras[inicio - 1]) {
        inicio -= 1;
    }
    let mut fim = cursor.min(letras.len());
    while fim < letras.len() && letra(letras[fim]) {
        fim += 1;
    }
    (fim > inicio).then(|| letras[inicio..fim].iter().collect())
}

/// Parágrafos, itens de lista e blocos de código da API, sem as marcas.
fn blocos(api: &str) -> Vec<String> {
    let mut blocos = vec![String::new()];
    let mut codigo = false;
    for linha in api.lines() {
        let cerca = linha.starts_with("```");
        codigo ^= cerca;
        let novo = cerca
            || linha.trim().is_empty()
            || !codigo && (linha.starts_with("- ") || linha.starts_with('#'));
        if novo {
            blocos.push(String::new());
        }
        if !cerca && !linha.trim().is_empty() && !linha.starts_with('#') {
            let bloco = blocos.last_mut().expect("começa com um");
            bloco.push_str(&linha.replace('`', ""));
            bloco.push('\n');
        }
    }
    blocos.retain(|b| !b.is_empty());
    blocos
}

/// Se `nome` aparece como palavra inteira, e se é chamado (`nome(`).
fn menciona(bloco: &str, nome: &str) -> (bool, bool) {
    let mut achou = (false, false);
    for (i, _) in bloco.match_indices(nome) {
        let antes = bloco[..i].chars().next_back();
        let depois = bloco[i + nome.len()..].chars().next();
        if !antes.is_some_and(letra) && !depois.is_some_and(letra) {
            achou.0 = true;
            achou.1 |= depois == Some('(');
        }
    }
    achou
}

/// Os trechos da API sobre `nome`, os que o chamam primeiro.
pub fn sobre(nome: &str) -> Option<String> {
    let mut achados: Vec<(bool, String)> = blocos(api_dos_scripts())
        .into_iter()
        .filter_map(|b| {
            let (achou, chamado) = menciona(&b, nome);
            achou.then_some((!chamado, b))
        })
        .collect();
    achados.sort_by_key(|a| a.0);
    let trechos: Vec<String> = achados.into_iter().take(MAXIMO).map(|a| a.1).collect();
    (!trechos.is_empty()).then(|| trechos.join("\n"))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_a_palavra_e_a_ajuda_de_cada_funcao_da_engine() {
        let texto = "é; trocar_cena(\"a\")";
        assert_eq!(palavra(texto, 3).as_deref(), Some("trocar_cena"));
        assert_eq!(palavra(texto, 14).as_deref(), Some("trocar_cena"));
        assert_eq!(palavra(texto, 2), None);
        for nome in super::super::completar::DA_ENGINE {
            if nome != "obj" && nome != "jogo" {
                assert!(sobre(nome).is_some(), "sem ajuda para {nome}");
            }
        }
        assert!(sobre("trocar_cena").unwrap().contains("fim do quadro"));
        assert_eq!(sobre("nada_disso"), None);
    }
}
