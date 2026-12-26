//! Os objetos selecionados. O último clicado é o principal: é nele que ficam
//! as alças, e dele vêm os valores que o Inspetor mostra.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;

use super::{Objetos, alcas::Alvo};
use crate::parentesco::descende;

#[derive(Resource, Default)]
pub struct Selecionado(Vec<Entity>);

impl Selecionado {
    pub fn principal(&self) -> Option<Entity> {
        self.0.last().copied()
    }

    /// Todos, com o principal por último.
    pub fn todos(&self) -> &[Entity] {
        &self.0
    }

    pub fn vazio(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contem(&self, entidade: Entity) -> bool {
        self.0.contains(&entidade)
    }

    pub fn limpar(&mut self) {
        self.0.clear();
    }

    /// Só este.
    pub fn so(&mut self, entidade: Entity) {
        self.0 = vec![entidade];
    }

    /// Estes; o último vira o principal.
    pub fn definir(&mut self, entidades: Vec<Entity>) {
        self.0 = entidades;
    }

    /// Acrescenta, e vira o principal.
    pub fn somar(&mut self, entidade: Entity) {
        self.0.retain(|&e| e != entidade);
        self.0.push(entidade);
    }

    /// Ctrl+clique: põe se não estava, tira se estava.
    pub fn alternar(&mut self, entidade: Entity) {
        if self.contem(entidade) {
            self.0.retain(|&e| e != entidade);
        } else {
            self.0.push(entidade);
        }
    }

    /// Esquece o que deixou de existir.
    pub fn manter(&mut self, existe: impl Fn(Entity) -> bool) {
        self.0.retain(|&e| existe(e));
    }

    /// O trecho da lista entre o principal e o clicado (Shift+clique). O
    /// principal continua o mesmo, para o próximo Shift partir dele.
    pub fn estender(&mut self, visiveis: &[Entity], clicado: Entity) {
        let onde = |alvo| visiveis.iter().position(|&e| e == alvo);
        let ancora = self.principal();
        match (ancora.and_then(onde), onde(clicado)) {
            (Some(a), Some(b)) => {
                let ancora = visiveis[a];
                self.0 = visiveis[a.min(b)..=a.max(b)].to_vec();
                self.somar(ancora);
            }
            _ => self.so(clicado),
        }
    }
}

/// Para cada selecionado, se ele está fora de todos os outros selecionados.
pub fn alvos(objetos: &Objetos, selecionados: &[Entity]) -> Vec<Alvo> {
    let pai_de: HashMap<u32, u32> = objetos
        .iter()
        .filter_map(|item| Some((item.1.0, item.8?.numero)))
        .collect();
    let numeros: HashSet<u32> = selecionados
        .iter()
        .filter_map(|&e| objetos.get(e).ok().map(|item| item.1.0))
        .collect();
    selecionados
        .iter()
        .filter_map(|&entidade| {
            let numero = objetos.get(entidade).ok()?.1.0;
            let de_fora = !numeros
                .iter()
                .any(|&outro| outro != numero && descende(&pai_de, numero, outro));
            Some(Alvo { entidade, de_fora })
        })
        .collect()
}

/// Os que não estão dentro de outro selecionado, na ordem da cena.
pub fn raizes(objetos: &Objetos, selecionados: &[Entity]) -> Vec<Entity> {
    let mut raizes: Vec<(u32, Entity)> = alvos(objetos, selecionados)
        .into_iter()
        .filter(|alvo| alvo.de_fora)
        .filter_map(|a| Some((objetos.get(a.entidade).ok()?.1.0, a.entidade)))
        .collect();
    raizes.sort();
    raizes.into_iter().map(|(_, entidade)| entidade).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ctrl_alterna_e_shift_pega_o_trecho() {
        let mut mundo = World::new();
        let e: Vec<Entity> = (0..4).map(|_| mundo.spawn_empty().id()).collect();
        let mut selecao = Selecionado::default();
        selecao.so(e[2]);
        selecao.estender(&e, e[0]);
        assert_eq!(selecao.todos(), [e[0], e[1], e[2]]);
        // O ponto de partida continua o mesmo no segundo Shift.
        selecao.estender(&e, e[3]);
        assert_eq!(selecao.todos(), [e[3], e[2]]);
        selecao.alternar(e[2]);
        assert_eq!(selecao.principal(), Some(e[3]));
        selecao.alternar(e[0]);
        assert_eq!(selecao.todos(), [e[3], e[0]]);
    }
}
