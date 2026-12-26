//! Objeto dentro de objeto. O `Transform` continua sendo o do mundo (física,
//! scripts e setas não mudam): quando o pai anda ou gira, o filho vai junto.
//! A escala do pai não passa para o filho.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::cena::NaCena;

#[derive(Component, Debug, Clone, Copy)]
pub struct Pai {
    /// O `NaCena` do pai.
    pub numero: u32,
    /// Onde o pai estava da última vez. Vazio logo depois de ligar ou restaurar,
    /// para o filho não andar de novo.
    visto: Option<Transform>,
}

impl Pai {
    pub fn novo(numero: u32) -> Self {
        Self {
            numero,
            visto: None,
        }
    }
}

/// Se `numero` é `ancestral` ou está dentro dele. `pai_de` diz o pai de cada um.
pub fn descende(pai_de: &HashMap<u32, u32>, numero: u32, ancestral: u32) -> bool {
    let mut atual = Some(numero);
    // O limite protege de um ciclo.
    for _ in 0..=pai_de.len() {
        match atual {
            Some(n) if n == ancestral => return true,
            Some(n) => atual = pai_de.get(&n).copied(),
            None => break,
        }
    }
    false
}

/// Aplica nos filhos o que o pai andou e girou desde a última vez.
pub fn seguir_pais(mut objetos: Query<(Entity, &NaCena, &mut Transform, Option<&mut Pai>)>) {
    let mut entidades = HashMap::new();
    let mut pai_de = HashMap::new();
    for (entidade, numero, _, pai) in &objetos {
        entidades.insert(numero.0, entidade);
        if let Some(pai) = pai {
            pai_de.insert(numero.0, pai.numero);
        }
    }
    // Pais antes dos filhos, para o movimento descer a árvore toda no mesmo quadro.
    let nivel = |mut n: u32| {
        let mut nivel = 0;
        while let Some(&acima) = pai_de.get(&n).filter(|_| nivel <= pai_de.len()) {
            n = acima;
            nivel += 1;
        }
        nivel
    };
    let mut filhos: Vec<u32> = pai_de.keys().copied().collect();
    filhos.sort_by_key(|&n| (nivel(n), n));

    for numero in filhos {
        let Some(pai) = entidades
            .get(&pai_de[&numero])
            .and_then(|&e| objetos.get(e).ok())
            .map(|item| *item.2)
        else {
            continue;
        };
        let Ok((_, _, mut transform, Some(mut ligacao))) = objetos.get_mut(entidades[&numero])
        else {
            continue;
        };
        if let Some(antes) = ligacao.visto {
            if antes.translation != pai.translation || antes.rotation != pai.rotation {
                let giro = pai.rotation * antes.rotation.inverse();
                transform.translation =
                    pai.translation + giro * (transform.translation - antes.translation);
                transform.rotation = (giro * transform.rotation).normalize();
            }
        }
        ligacao.visto = Some(pai);
    }
}
