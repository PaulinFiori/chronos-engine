// A fonte de um texto trocada durante o Play. `tipografia` é um arquivo de
// assets/, "" para herdar a do projeto ou "embutida" para a Noto Sans.

fn fontes() {
    ["", "fontes/NotoSerif-Bold.ttf", "fontes/NotoSerif-Italic.ttf",
     "fontes/Cantarell-VF.otf", "embutida"]
}

fn nomes() {
    ["padrão do projeto", "Noto Serif Bold", "Noto Serif Italic",
     "Cantarell", "Noto Sans da engine"]
}

fn ao_iniciar(obj) {
    obj.indice = 0;
    obj
}

fn atualizar(obj, dt, jogo) {
    if jogo.apertou["1"] { obj.indice = 0; obj.tipografia = fontes()[0]; }
    if jogo.apertou["2"] { obj.indice = 1; obj.tipografia = fontes()[1]; }
    if jogo.apertou["3"] { obj.indice = 2; obj.tipografia = fontes()[2]; }
    if jogo.apertou["4"] { obj.indice = 3; obj.tipografia = fontes()[3]; }
    obj.texto = "Fonte dinâmica: " + nomes()[obj.indice] + " (ção, ÁÉÍ)";
    obj
}

// Do botão "Próxima fonte".
fn proxima(obj, quem) {
    obj.indice = (obj.indice + 1) % fontes().len();
    obj.tipografia = fontes()[obj.indice];
    obj
}

// Da lista de opções.
fn escolher(obj, quem, indice) {
    obj.indice = indice;
    obj.tipografia = fontes()[indice];
    obj
}
