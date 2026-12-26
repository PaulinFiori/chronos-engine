//! Desfazer e refazer, guardando retratos da cena inteira.

use bevy::prelude::*;

use crate::cena::Instantaneo;

const LIMITE: usize = 200;

#[derive(Resource, Default)]
pub struct Historico {
    pub atual: Option<Instantaneo>,
    passado: Vec<Instantaneo>,
    futuro: Vec<Instantaneo>,
    ressincronizar: bool,
}

impl Historico {
    /// Chamado quando nenhuma edição está no meio (mouse solto).
    pub fn observar(&mut self, novo: Instantaneo) {
        if novo.0.is_empty() {
            return;
        }
        // Depois de restaurar, os arredondamentos podem diferir: não é uma edição nova.
        if std::mem::take(&mut self.ressincronizar) {
            self.atual = Some(novo);
            return;
        }
        if self.atual.as_ref() == Some(&novo) {
            return;
        }
        if let Some(anterior) = self.atual.replace(novo) {
            self.passado.push(anterior);
            if self.passado.len() > LIMITE {
                self.passado.remove(0);
            }
            self.futuro.clear();
        }
    }

    pub fn pode_desfazer(&self) -> bool {
        !self.passado.is_empty()
    }

    pub fn pode_refazer(&self) -> bool {
        !self.futuro.is_empty()
    }

    pub fn desfazer(&mut self) -> Option<Instantaneo> {
        let alvo = self.passado.pop()?;
        self.futuro.extend(self.atual.replace(alvo.clone()));
        self.ressincronizar = true;
        Some(alvo)
    }

    pub fn refazer(&mut self) -> Option<Instantaneo> {
        let alvo = self.futuro.pop()?;
        self.passado.extend(self.atual.replace(alvo.clone()));
        self.ressincronizar = true;
        Some(alvo)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::{Objeto, Tipo};

    fn retrato(nome: &str) -> Instantaneo {
        Instantaneo(vec![(
            0,
            Objeto {
                nome: nome.into(),
                pai: None,
                material: None,
                scripts: Vec::new(),
                script: None,
                papel: None,
                posicao: (0.0, 0.0, 0.0),
                rotacao: (0.0, 0.0, 0.0),
                escala: (1.0, 1.0, 1.0),
                tipo: Tipo::Camera,
                fisica: None,
                audio: None,
                prefab: None,
                logica: None,
            },
        )])
    }

    #[test]
    fn desfaz_refaz_e_uma_edicao_nova_apaga_o_futuro() {
        let mut historico = Historico::default();
        historico.observar(retrato("a"));
        historico.observar(retrato("b"));

        assert_eq!(historico.desfazer(), Some(retrato("a")));
        historico.observar(retrato("a"));
        assert_eq!(historico.refazer(), Some(retrato("b")));
        historico.observar(retrato("b"));

        historico.desfazer();
        historico.observar(retrato("a"));
        historico.observar(retrato("c"));
        assert!(!historico.pode_refazer());
        assert_eq!(historico.desfazer(), Some(retrato("a")));
    }
}
