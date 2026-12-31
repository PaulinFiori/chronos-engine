// Move a espada em arco contínuo para exibir o componente Rastro (Trail) em tempo real.
fn ao_iniciar(obj) {
    obj.angulo = 0.0;
    obj.rastro_ativo = true;
    obj
}

fn atualizar(obj, dt, jogo) {
    obj.angulo += dt * 2.8;
    let raio = 1.6;
    obj.x = 2.6 + cos(obj.angulo) * raio;
    obj.y = 1.35 + sin(obj.angulo * 2.0) * 0.45;
    obj.z = sin(obj.angulo) * raio;
    obj.rot_z = obj.angulo * 57.2958;
    obj
}
