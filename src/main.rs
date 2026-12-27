//! Executável da Chronos Engine (desktop e Web).
// Sem uma janela de terminal junto, no Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn main() -> std::process::ExitCode {
    chronos_engine::principal()
}

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn main() {}

/// Ponto de entrada Web: recebe o `assets.pak` baixado pelo `index.html` e abre o jogo.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn iniciar_jogo(pacote: &[u8]) -> Result<(), wasm_bindgen::JsValue> {
    chronos_engine::iniciar_web(pacote).map_err(|e| wasm_bindgen::JsValue::from_str(&e))
}
