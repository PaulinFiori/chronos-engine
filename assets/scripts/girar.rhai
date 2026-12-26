// Roda a cada quadro do Play (60 por segundo).
// `obj` tem x, y, z, rot_x, rot_y e rot_z (graus). Devolva o `obj` no final.
fn atualizar(obj, dt) {
    obj.rot_y += 90.0 * dt;
    obj
}
