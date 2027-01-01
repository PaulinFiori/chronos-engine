//! Se duas versões da cena são a mesma coisa.
//!
//! A tela não guarda os números como estão no arquivo: o giro vira quaternion, e
//! a captura arredonda a quatro casas. Comparar com `==` acusaria "não salvo"
//! sem ninguém ter mexido em nada. Quem quer saber se há mudanças usa isto.

use bevy::prelude::*;

use super::{Cena, Instantaneo, Objeto, Tipo, transform_de};

/// Sobra do arredondamento a quatro casas (e, longe da origem, do próprio `f32`).
fn mesmo_numero(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-4_f32.max(a.abs() * 4e-7)
}

fn mesmo_vetor(a: (f32, f32, f32), b: (f32, f32, f32)) -> bool {
    mesmo_numero(a.0, b.0) && mesmo_numero(a.1, b.1) && mesmo_numero(a.2, b.2)
}

/// Compara o giro, não os ângulos escritos: -180 e 180, 270 e -90 e os vários
/// jeitos de escrever um polo são o mesmo. A folga é de uns 0,002 graus.
fn mesmo_giro(a: &Objeto, b: &Objeto) -> bool {
    if mesmo_vetor(a.rotacao, b.rotacao) {
        return true;
    }
    let (a, b) = (transform_de(a).rotation, transform_de(b).rotation);
    let (a, b) = (Vec4::from(a), Vec4::from(b));
    a.abs_diff_eq(b, 2e-5) || a.abs_diff_eq(-b, 2e-5)
}

/// Campos vazios não vão para a tela; ausente e vazio são iguais.
fn sem_o_transform(o: &Objeto) -> Objeto {
    let mut o = o.clone();
    o.posicao = default();
    o.rotacao = default();
    o.escala = default();
    o.fisica = o.fisica.filter(|f| !f.vazia());
    o.logica = o.logica.filter(|l| !l.vazia());
    o.visual = o.visual.filter(|v| !v.vazio());
    o
}

/// Dois objetos, com o `pai` no mesmo tipo de número.
///
/// `giro_do_clima`: o clima da câmera gira o Sol, e o giro dele não é uma edição.
pub fn iguais(a: &Objeto, b: &Objeto, giro_do_clima: bool) -> bool {
    // A posição de quem segue um osso é recalculada a cada quadro.
    let no_osso = a.no_osso.is_some();
    let sol = giro_do_clima && matches!(a.tipo, Tipo::Sol { .. });
    mesmo_vetor(a.escala, b.escala)
        && (no_osso || mesmo_vetor(a.posicao, b.posicao))
        && (no_osso || sol || mesmo_giro(a, b))
        && sem_o_transform(a) == sem_o_transform(b)
}

/// Se a câmera tem um clima que gira o Sol.
pub fn clima_gira_o_sol<'a>(objetos: impl IntoIterator<Item = &'a Objeto>) -> bool {
    objetos.into_iter().any(|o| {
        o.tipo == Tipo::Camera
            && o.visual
                .as_ref()
                .and_then(|v| v.clima.as_ref())
                .is_some_and(|c| c.ativo && c.rotacionar_sol)
    })
}

impl Cena {
    /// A mesma cena, mesmo com os números escritos de outro jeito.
    pub fn equivale(&self, outra: &Cena) -> bool {
        let clima = clima_gira_o_sol(&self.objetos);
        self.objetos.len() == outra.objetos.len()
            && self
                .objetos
                .iter()
                .zip(&outra.objetos)
                .all(|(a, b)| iguais(a, b, clima))
    }

    /// Antes de gravar: o que não mudou fica com os números do arquivo.
    pub fn conservar(&mut self, salva: &Cena) {
        let clima = clima_gira_o_sol(&self.objetos);
        for (indice, objeto) in self.objetos.iter_mut().enumerate() {
            let no_lugar = salva.objetos.get(indice);
            let Some(antes) = no_lugar
                .filter(|a| a.nome == objeto.nome)
                .or_else(|| salva.objetos.iter().find(|a| a.nome == objeto.nome))
            else {
                continue;
            };
            if mesmo_vetor(antes.posicao, objeto.posicao) {
                objeto.posicao = antes.posicao;
            }
            let sol = clima && matches!(objeto.tipo, Tipo::Sol { .. });
            if sol || mesmo_giro(antes, objeto) {
                objeto.rotacao = antes.rotacao;
            }
            if mesmo_vetor(antes.escala, objeto.escala) {
                objeto.escala = antes.escala;
            }
        }
    }
}

impl Instantaneo {
    /// Como [`Cena::equivale`], contando também os números dos objetos.
    pub fn equivale(&self, outro: &Instantaneo) -> bool {
        let clima = clima_gira_o_sol(self.0.iter().map(|(_, o)| o));
        self.0.len() == outro.0.len()
            && self
                .0
                .iter()
                .zip(&outro.0)
                .all(|((m, a), (n, b))| m == n && a.pai == b.pai && iguais(a, b, clima))
    }

    /// Se gravar este retrato mudaria o que está salvo.
    pub fn difere_de(&self, salva: Option<&Cena>) -> bool {
        !salva.is_some_and(|s| self.cena().equivale(s))
    }
}
