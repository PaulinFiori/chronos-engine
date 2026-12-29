//! Rede dentro do processo, para os testes: um servidor e quantos clientes se
//! quiser, sem sockets.

use std::sync::{Arc, Mutex};

use crate::transporte::{Canal, Con, Evento, Ponta};

#[derive(Default)]
struct Filas {
    servidor: Vec<Evento>,
    clientes: Vec<Vec<Evento>>,
    abertas: Vec<bool>,
}

#[derive(Clone, Default)]
pub struct Memoria(Arc<Mutex<Filas>>);

impl Memoria {
    pub fn servidor(&self) -> PontaDeMemoria {
        PontaDeMemoria {
            filas: self.clone(),
            cliente: None,
        }
    }

    pub fn conectar(&self) -> PontaDeMemoria {
        let mut f = self.filas();
        let n = f.clientes.len();
        f.clientes.push(vec![Evento::Conectou(0)]);
        f.abertas.push(true);
        f.servidor.push(Evento::Conectou(n as Con));
        drop(f);
        PontaDeMemoria {
            filas: self.clone(),
            cliente: Some(n),
        }
    }

    /// Corta o cabo de um cliente, contando do zero.
    pub fn derrubar(&self, cliente: usize) {
        let mut f = self.filas();
        if f.abertas.get(cliente) == Some(&true) {
            f.abertas[cliente] = false;
            f.servidor
                .push(Evento::Caiu(cliente as Con, "conexão perdida".into()));
            f.clientes[cliente].push(Evento::Caiu(0, "conexão perdida".into()));
        }
    }

    fn filas(&self) -> std::sync::MutexGuard<'_, Filas> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct PontaDeMemoria {
    filas: Memoria,
    cliente: Option<usize>,
}

impl Ponta for PontaDeMemoria {
    fn eventos(&mut self, _agora: f64) -> Vec<Evento> {
        let mut f = self.filas.filas();
        match self.cliente {
            Some(i) => std::mem::take(&mut f.clientes[i]),
            None => std::mem::take(&mut f.servidor),
        }
    }

    fn enviar(&mut self, con: Con, canal: Canal, dados: Vec<u8>) {
        let mut f = self.filas.filas();
        let cliente = self.cliente.unwrap_or(con as usize);
        if f.abertas.get(cliente) != Some(&true) {
            return;
        }
        match self.cliente {
            Some(_) => f.servidor.push(Evento::Dados(cliente as Con, canal, dados)),
            None => f.clientes[cliente].push(Evento::Dados(0, canal, dados)),
        }
    }

    fn fechar(&mut self, con: Con) {
        let cliente = self.cliente.unwrap_or(con as usize);
        self.filas.derrubar(cliente);
    }
}
