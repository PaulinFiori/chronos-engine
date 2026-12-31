fn variaveis() {
    #{ raio: 2.2, vel: 1.1, angulo: 0.5 }
}

fn atualizar(obj, dt, jogo) {
    obj.angulo += dt * obj.vel;
    obj.x = cos(obj.angulo) * obj.raio;
    obj.y = sin(obj.angulo) * (obj.raio * 0.55);
    obj
}
