// Patrulha dois pontos; vendo o jogador, persegue; perdendo de vista, vai até
// onde o viu por último e volta à patrulha. O `caminho()` só diz por onde ir:
// decidir e andar é com o script.
fn variaveis() {
    #{ velocidade: 3.0, visao: faixa(14.0, 1.0, 30.0) }
}

fn ao_iniciar(obj, jogo) {
    obj.estado = "patrulha";
    obj.vez = 0;
    obj.visto_x = 0.0;
    obj.visto_y = 0.0;
    obj.visto_z = 0.0;
    obj
}

fn atualizar(obj, dt, jogo) {
    let alvo = jogo.objetos["Jogador"];
    let dx = alvo.x - obj.x;
    let dy = alvo.y - obj.y;
    let dz = alvo.z - obj.z;
    let longe = sqrt(dx * dx + dy * dy + dz * dz);
    // O raio ignora o próprio inimigo: se o primeiro toque é o jogador, há visão.
    let toque = raio(obj.x, obj.y, obj.z, dx, dy, dz, obj.visao);
    if longe <= obj.visao && toque != () && toque.nome == "Jogador" {
        obj.estado = "persegue";
        obj.visto_x = alvo.x;
        obj.visto_y = alvo.y;
        obj.visto_z = alvo.z;
    } else if obj.estado == "persegue" {
        obj.estado = "investiga";
    }

    let destino = if obj.estado == "patrulha" {
        if obj.vez == 0 { [-8.0, 0.95, -5.0] } else { [8.0, 0.95, 5.0] }
    } else {
        [obj.visto_x, obj.visto_y, obj.visto_z]
    };
    let c = caminho(obj.x, obj.y, obj.z, destino[0], destino[1], destino[2]);
    let chegou = c == () || c.distancia < 0.6;
    if chegou {
        if obj.estado == "investiga" {
            obj.estado = "patrulha";
        } else if obj.estado == "patrulha" {
            obj.vez = 1 - obj.vez;
        }
        return obj;
    }
    if obj.estado == "persegue" && longe < 1.5 {
        return obj;
    }
    let proximo = c.pontos[0];
    let px = proximo.x - obj.x;
    let pz = proximo.z - obj.z;
    let falta = sqrt(px * px + pz * pz);
    if falta > 0.01 {
        let passo = min(obj.velocidade * dt, falta);
        obj.x += px / falta * passo;
        obj.z += pz / falta * passo;
    }
    obj
}
