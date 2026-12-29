// O modelo é filho do herói: segue-o sozinho. Aqui só se escolhe a animação,
// pelo quanto andou desde o quadro anterior.
fn ao_iniciar(obj) {
    obj.antes_x = obj.x;
    obj.antes_z = obj.z;
    obj
}

fn atualizar(obj, dt) {
    let dx = obj.x - obj.antes_x;
    let dz = obj.z - obj.antes_z;
    obj.antes_x = obj.x;
    obj.antes_z = obj.z;
    let velocidade = if dt > 0.0 { sqrt(dx * dx + dz * dz) / dt } else { 0.0 };
    if velocidade > 0.5 { animar("andando"); } else { animar("parado"); }
    obj
}
