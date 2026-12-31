// Alterna individualmente cada efeito PSX HD-Retro para comparação visual.
fn ao_iniciar(obj) {
    obj.snapping = true;
    obj.quant_luz = true;
    obj.dither = true;
    obj.pos_ativo = true;
    obj.res_retro = false;
    obj.bloom_ativo = true;
    obj
}

fn atualizar(obj, dt, jogo) {
    if jogo.apertou["1"] {
        obj.snapping = !obj.snapping;
        obj.definir_parametro("grade_snapping", if obj.snapping { 240.0 } else { 0.0 });
    }
    if jogo.apertou["2"] {
        obj.quant_luz = !obj.quant_luz;
        obj.definir_parametro("niveis_luz", if obj.quant_luz { 5.0 } else { 0.0 });
    }
    if jogo.apertou["3"] {
        obj.dither = !obj.dither;
        obj.definir_parametro("forca_dither", if obj.dither { 0.25 } else { 0.0 });
    }
    if jogo.apertou["4"] {
        obj.pos_ativo = !obj.pos_ativo;
        ativar_efeito_pos("shaders/pos_psx.wgsl", obj.pos_ativo);
    }
    if jogo.apertou["5"] {
        obj.res_retro = !obj.res_retro;
        if obj.res_retro {
            resolucao_interna(640, 360);
        } else {
            resolucao_interna(0, 0);
        }
    }
    if jogo.apertou["6"] {
        obj.bloom_ativo = !obj.bloom_ativo;
        bloom(if obj.bloom_ativo { 0.3 } else { 0.0 }, 1.2);
    }
    obj
}
