// Tocha oscilante controlada dinamicamente em tempo real via Rhai (G3).
fn ao_iniciar(obj) {
    obj.t = 0.0;
    obj
}

fn atualizar(obj, dt, jogo) {
    obj.t += dt;
    let onda = sin(obj.t * 9.5) * 0.14 + sin(obj.t * 21.0) * 0.07;
    obj.intensidade_luz = 4800.0 * (1.0 + onda);
    let verde = 128 + (onda * 160.0).to_int();
    obj.cor_luz = [255, verde, 42];
    obj
}
