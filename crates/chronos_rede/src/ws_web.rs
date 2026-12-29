//! WebSocket pelo navegador. Só cliente: uma página não abre porta.

use std::{cell::RefCell, collections::HashMap};

use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{BinaryType, CloseEvent, MessageEvent, WebSocket, js_sys};

use crate::transporte::{Canal, Con, Evento, Ponta};

struct Aberta {
    soquete: WebSocket,
    eventos: Vec<Evento>,
    _ao_abrir: Closure<dyn FnMut()>,
    _ao_receber: Closure<dyn FnMut(MessageEvent)>,
    _ao_fechar: Closure<dyn FnMut(CloseEvent)>,
}

// Os objetos do navegador não mudam de thread; a ponta guarda só um número.
thread_local! {
    static ABERTAS: RefCell<HashMap<u32, Aberta>> = RefCell::default();
    static PROXIMA: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn anotar(id: u32, evento: Evento) {
    ABERTAS.with_borrow_mut(|a| {
        if let Some(a) = a.get_mut(&id) {
            a.eventos.push(evento);
        }
    });
}

pub struct PontaWeb(u32);

pub fn cliente(url: &str) -> Result<PontaWeb, String> {
    let soquete = WebSocket::new(url).map_err(|_| format!("endereço inválido: {url}"))?;
    soquete.set_binary_type(BinaryType::Arraybuffer);
    let id = PROXIMA.get().wrapping_add(1);
    PROXIMA.set(id);
    let ao_abrir = Closure::<dyn FnMut()>::new(move || anotar(id, Evento::Conectou(0)));
    let ao_receber = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
        let Ok(buffer) = e.data().dyn_into::<js_sys::ArrayBuffer>() else {
            return;
        };
        let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
        if let Some((canal, dados)) = bytes.split_first() {
            let canal = if *canal == 1 {
                Canal::Solto
            } else {
                Canal::Confiavel
            };
            anotar(id, Evento::Dados(0, canal, dados.to_vec()));
        }
    });
    let ao_fechar = Closure::<dyn FnMut(CloseEvent)>::new(move |_| {
        anotar(id, Evento::Caiu(0, "conexão perdida".into()));
    });
    soquete.set_onopen(Some(ao_abrir.as_ref().unchecked_ref()));
    soquete.set_onmessage(Some(ao_receber.as_ref().unchecked_ref()));
    soquete.set_onclose(Some(ao_fechar.as_ref().unchecked_ref()));
    ABERTAS.with_borrow_mut(|a| {
        a.insert(
            id,
            Aberta {
                soquete,
                eventos: Vec::new(),
                _ao_abrir: ao_abrir,
                _ao_receber: ao_receber,
                _ao_fechar: ao_fechar,
            },
        )
    });
    Ok(PontaWeb(id))
}

impl Ponta for PontaWeb {
    fn eventos(&mut self, _: f64) -> Vec<Evento> {
        ABERTAS.with_borrow_mut(|a| {
            a.get_mut(&self.0)
                .map_or_else(Vec::new, |a| std::mem::take(&mut a.eventos))
        })
    }

    fn enviar(&mut self, _: Con, canal: Canal, dados: Vec<u8>) {
        let mut pacote = vec![u8::from(canal == Canal::Solto)];
        pacote.extend(dados);
        ABERTAS.with_borrow(|a| {
            if let Some(a) = a.get(&self.0) {
                let _ = a.soquete.send_with_u8_array(&pacote);
            }
        });
    }

    fn fechar(&mut self, _: Con) {
        ABERTAS.with_borrow(|a| {
            if let Some(a) = a.get(&self.0) {
                let _ = a.soquete.close();
            }
        });
    }
}

impl Drop for PontaWeb {
    fn drop(&mut self) {
        self.fechar(0);
        ABERTAS.with_borrow_mut(|a| {
            if let Some(a) = a.remove(&self.0) {
                a.soquete.set_onopen(None);
                a.soquete.set_onmessage(None);
                a.soquete.set_onclose(None);
            }
        });
    }
}
