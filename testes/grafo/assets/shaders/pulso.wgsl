// Gerado pelo grafo de shader da Chronos. Edite o .grafo.ron.
//@param tinta: cor = (240, 170, 60)

fn superficie(e: Entrada, s: Superficie) -> Superficie {
    var saida = s;
    let n2: vec4<f32> = vec4<f32>(0.02121901, 0.045186203, 0.18782076, 1.0);
    let n3: vec3<f32> = tinta;
    let n1: f32 = abs((floor((e.uv).x * f32(8.0)) + floor((e.uv).y * f32(8.0))) % 2.0);
    let n4: vec3<f32> = mix(n2.xyz, n3, vec3<f32>(n1));
    let n5: f32 = pow(1.0 - saturate(dot(e.normal, e.vista)), f32(3.0));
    let n6: vec3<f32> = vec3<f32>(n5) * n3;
    saida.cor = vec4<f32>(s.cor.rgb * n4, s.cor.a);
    saida.brilho = n6;
    return saida;
}
