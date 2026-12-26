//! Mensagens mostradas na aba Console.

use bevy::prelude::*;

/// As mensagens e quantas já foram escritas, contando as descartadas.
#[derive(Resource, Default)]
pub struct Console(pub Vec<String>, u64);

impl Console {
    pub fn escrever(&mut self, mensagem: impl Into<String>) {
        let mensagem = mensagem.into();
        if self.0.last() != Some(&mensagem) {
            self.0.push(mensagem);
            self.1 += 1;
        }
        if self.0.len() > 200 {
            self.0.remove(0);
        }
    }

    pub fn escritas(&self) -> u64 {
        self.1
    }

    /// As mensagens escritas depois da marca que `escritas` deu.
    pub fn desde(&self, marca: u64) -> &[String] {
        let novas = self.1.saturating_sub(marca).min(self.0.len() as u64);
        &self.0[self.0.len() - novas as usize..]
    }
}
