// Segue o herói de lado, sem mostrar além das bordas da fase.
fn atualizar(obj, dt, jogo) {
    let x = jogo.objetos["Heroi"].x;
    if x < -15.0 { x = -15.0; }
    if x > 15.0 { x = 15.0; }
    obj.x = x;
    obj
}
