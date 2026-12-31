fn atualizar(obj, dt, jogo) {
    let y = altura_da_agua(obj.x, obj.z);
    if y != () {
        obj.y = y + 0.12;
        obj.rot_z = sin(jogo.hora * 20.0 + obj.x) * 8.0;
    }
    obj
}
