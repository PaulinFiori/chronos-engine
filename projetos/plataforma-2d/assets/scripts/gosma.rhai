// Vai e volta em torno de onde começou.
fn variaveis() { #{ alcance: 2.0, velocidade: 1.5 } }

fn ao_iniciar(obj) {
    obj.meio = obj.x;
    obj.sentido = 1.0;
    obj
}

fn atualizar(obj, dt) {
    obj.x += obj.sentido * obj.velocidade * dt;
    if obj.x > obj.meio + obj.alcance { obj.sentido = -1.0; }
    if obj.x < obj.meio - obj.alcance { obj.sentido = 1.0; }
    obj.espelhar_x = obj.sentido < 0.0;
    obj
}
