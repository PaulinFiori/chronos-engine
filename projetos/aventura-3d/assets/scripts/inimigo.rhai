// Patrulha os dois pontos (Inspetor > Navegação). Vendo o herói por perto,
// persegue; quando ele se afasta, volta à patrulha.
fn variaveis() { #{ visao: faixa(5.0, 1.0, 15.0) } }

fn atualizar(obj, dt, jogo) {
    let alvo = jogo.objetos["Heroi"];
    let dx = alvo.x - obj.x;
    let dz = alvo.z - obj.z;
    let perto = sqrt(dx * dx + dz * dz) < obj.visao && jogo.global.fim == "";
    if perto && obj.perseguindo != true {
        obj.perseguindo = true;
        ir_ate("Heroi");
    } else if !perto && obj.perseguindo == true {
        obj.perseguindo = false;
        patrulhar();
    }
    obj
}
