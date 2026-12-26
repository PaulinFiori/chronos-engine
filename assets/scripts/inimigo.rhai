// Persegue o objeto chamado "Jogador" e para perto dele.
// Usa `dt`, então o Chronos deixa o inimigo a 30%.
fn atualizar(obj, dt, jogo) {
    let velocidade = 2.5;
    let distancia_minima = 1.4;
    if "Jogador" !in jogo.objetos {
        return obj;
    }
    let alvo = jogo.objetos["Jogador"];
    let x = alvo.x - obj.x;
    let z = alvo.z - obj.z;
    let distancia = (x * x + z * z).sqrt();
    let falta = distancia - distancia_minima;
    if falta > 0.0 {
        let passo = velocidade * dt;
        if passo > falta { passo = falta; }
        obj.x += x / distancia * passo;
        obj.z += z / distancia * passo;
    }
    obj
}
