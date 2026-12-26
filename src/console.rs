//! Mensagens mostradas na aba Console.

use bevy::prelude::*;

#[derive(Resource, Default)]
pub struct Console(pub Vec<String>);

impl Console {
    pub fn escrever(&mut self, mensagem: impl Into<String>) {
        let mensagem = mensagem.into();
        if self.0.last() != Some(&mensagem) {
            self.0.push(mensagem);
        }
        if self.0.len() > 200 {
            self.0.remove(0);
        }
    }
}
