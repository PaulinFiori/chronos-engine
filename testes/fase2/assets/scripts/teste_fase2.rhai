// Demonstração Fase 2 (G17–G21):
// - Cria um decal temporário via `criar_decal` ao iniciar o Play.
// - Teclas 1 e 2 alternam a câmera entre a Praça (exterior) e a Cripta (VolumeVisual + Sonda fria).
fn ao_iniciar(obj) {
    criar_decal("imagens/decal_rachadura.png", -2.2, 0.05, 1.4, 1.8, 30.0);
    obj.modo = 1;
    obj
}

fn atualizar(obj, dt, jogo) {
    if jogo.apertou["1"] {
        obj.modo = 1;
    }
    if jogo.apertou["2"] {
        obj.modo = 2;
    }
    let alvo_x = if obj.modo == 1 { 0.0 } else { 7.5 };
    let alvo_y = if obj.modo == 1 { 4.2 } else { 2.6 };
    let alvo_z = if obj.modo == 1 { 10.5 } else { 5.0 };
    let k = (dt * 4.0).min(1.0);
    obj.x = obj.x + (alvo_x - obj.x) * k;
    obj.y = obj.y + (alvo_y - obj.y) * k;
    obj.z = obj.z + (alvo_z - obj.z) * k;
    obj
}
