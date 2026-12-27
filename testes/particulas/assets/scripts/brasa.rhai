// Fica acesa enquanto o atirador mira.
fn ao_iniciar(obj) {
    ligar("Cano", "mirou", "Brasa", "acender");
    obj
}

fn acender(obj, quem) {
    obj.emitindo = true;
    depois(0.7, "apagar");
    obj
}

fn apagar(obj) {
    obj.emitindo = false;
    obj
}
