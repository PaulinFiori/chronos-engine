// Quem encosta leva um ponto, e a moeda muda de lugar. Só quem tem autoridade.
fn ao_iniciar(obj) {
    if tem_autoridade() {
        for j in 1..5 {
            definir_estado("pontos" + j, 0);
        }
    }
    obj
}

fn atualizar(obj, dt, jogo) {
    for j in 1..5 {
        if na_rede() && !jogadores().some(|p| p.id == j) {
            continue;
        }
        let boneco = jogo.objetos["Jogador" + j];
        let dx = boneco.x - obj.x;
        let dz = boneco.z - obj.z;
        if dx * dx + dz * dz < 0.8 {
            definir_estado("pontos" + j, estado("pontos" + j) + 1);
            obj.x = sortear(-8, 8).to_float();
            obj.z = sortear(-8, 8).to_float();
            break;
        }
    }
    obj
}

// Gira em todas as máquinas, cada uma por sua conta.
fn apresentar(obj, dt, jogo) {
    obj.rot_y += 120.0 * dt;
    obj
}
