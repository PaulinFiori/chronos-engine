//! Realce de sintaxe WGSL, autocompletar e referência rápida da API de shaders da Chronos.

use bevy_egui::egui::{self, Color32, FontId, TextFormat, text::LayoutJob};

use super::tema::{self, Tema};

struct Cores {
    texto: Color32,
    palavra: Color32,
    tipo: Color32,
    funcao: Color32,
    chronos: Color32,
    numero: Color32,
    cadeia: Color32,
    comentario: Color32,
    anotacao: Color32,
}

const ESCURAS: Cores = Cores {
    texto: Color32::from_rgb(208, 212, 218),
    palavra: Color32::from_rgb(255, 118, 140),
    tipo: Color32::from_rgb(132, 224, 212),
    funcao: Color32::from_rgb(100, 185, 255),
    chronos: Color32::from_rgb(255, 200, 108),
    numero: Color32::from_rgb(172, 255, 218),
    cadeia: Color32::from_rgb(255, 234, 155),
    comentario: Color32::from_rgb(126, 134, 148),
    anotacao: Color32::from_rgb(196, 146, 255),
};

const CLARAS: Cores = Cores {
    texto: Color32::from_rgb(30, 36, 46),
    palavra: Color32::from_rgb(176, 35, 74),
    tipo: Color32::from_rgb(10, 120, 112),
    funcao: Color32::from_rgb(24, 92, 180),
    chronos: Color32::from_rgb(156, 86, 0),
    numero: Color32::from_rgb(14, 105, 122),
    cadeia: Color32::from_rgb(128, 88, 0),
    comentario: Color32::from_rgb(108, 116, 130),
    anotacao: Color32::from_rgb(120, 48, 178),
};

const PALAVRAS: &[&str] = &[
    "fn", "let", "var", "const", "struct", "return", "if", "else", "for", "while", "loop", "break",
    "continue", "switch", "case", "default", "discard", "true", "false", "override",
];

const TIPOS: &[&str] = &[
    "f32",
    "i32",
    "u32",
    "bool",
    "vec2",
    "vec3",
    "vec4",
    "mat2x2",
    "mat3x3",
    "mat4x4",
    "array",
    "EntradaVertice",
    "Vertice",
    "Entrada",
    "Superficie",
    "Iluminacao",
    "EntradaPos",
];

const DA_CHRONOS: &[&str] = &[
    "vertice",
    "superficie",
    "apos_iluminacao",
    "efeito",
    "textura",
    "cor_da_cena",
    "profundidade",
    "normal_da_cena",
];

const BUILTINS: &[&str] = &[
    "sin",
    "cos",
    "tan",
    "abs",
    "floor",
    "ceil",
    "round",
    "fract",
    "min",
    "max",
    "clamp",
    "mix",
    "step",
    "smoothstep",
    "pow",
    "sqrt",
    "exp",
    "log",
    "dot",
    "cross",
    "normalize",
    "length",
    "distance",
    "reflect",
    "select",
    "saturate",
    "dpdx",
    "dpdy",
    "fwidth",
];

/// Itens do autocompletar / inserção rápida no editor de shaders.
pub const SUGESTOES: &[(&str, &str, &str)] = &[
    (
        "fn vertice",
        "Etapa de vértices (pós-skinning/morph, vertex snapping, ondas, vento)",
        "fn vertice(e: EntradaVertice, v: Vertice) -> Vertice {\n    var saida = v;\n    return saida;\n}\n",
    ),
    (
        "fn superficie",
        "Etapa pré-iluminação PBR (cor, brilho, metalico, rugosidade)",
        "fn superficie(e: Entrada, s: Superficie) -> Superficie {\n    var saida = s;\n    return saida;\n}\n",
    ),
    (
        "fn apos_iluminacao",
        "Etapa pós-iluminação PBR em HDR linear (toon, PSX, dithering, rim)",
        "fn apos_iluminacao(e: Entrada, r: Iluminacao) -> Iluminacao {\n    var saida = r;\n    return saida;\n}\n",
    ),
    (
        "fn efeito",
        "Shader de pós-processamento na câmera (cor_da_cena, profundidade, normal_da_cena)",
        "fn efeito(e: EntradaPos) -> vec4<f32> {\n    return cor_da_cena(e.uv);\n}\n",
    ),
    (
        "//@param float",
        "Declara slider numérico editável no Inspetor e via Rhai",
        "//@param intensidade: float = 0.5 [0.0..1.0 passo=0.05] \"Descrição\"\n",
    ),
    (
        "//@param cor",
        "Declara seletor de cor RGB editável no Inspetor e via Rhai",
        "//@param cor_destaque: cor = (255, 180, 60) \"Cor\"\n",
    ),
    (
        "//@param textura",
        "Declara textura auxiliar 2D (até 4 por shader)",
        "//@param textura_ruido: textura = \"\" \"Textura auxiliar\"\n",
    ),
];

/// Documentação contextual das variáveis disponíveis em cada etapa.
pub const REFERENCIA: &[(&str, &str)] = &[
    (
        "EntradaVertice (e)",
        "posicao_local, posicao_mundo, posicao_camera, posicao_clip, normal, tangente, uv, uv_b, cor, tempo, resolucao, camera, parametros, mundo_de_local, clip_de_mundo, camera_de_mundo",
    ),
    (
        "Vertice (v)",
        "posicao_mundo, posicao_clip, usar_clip (true usa posicao_clip direto p/ snapping), normal, uv, uv_b, cor",
    ),
    (
        "Entrada (e)",
        "uv, posicao, normal, vista, tempo, parametros (vec4 legado), tela (px), resolucao, camera, uv_b, uv_affine",
    ),
    (
        "Superficie (s)",
        "cor (vec4), brilho (vec3 HDR), metalico, rugosidade",
    ),
    (
        "Iluminacao (r)",
        "cor (vec4 HDR sem emissão), emissao (vec3 HDR), cor_base, metalico, rugosidade",
    ),
    (
        "EntradaPos (e)",
        "uv, pixel, resolucao, tempo, parametros, camera, clip_de_mundo, mundo_de_clip; funções: cor_da_cena(uv), profundidade(uv), normal_da_cena(uv)",
    ),
    (
        "Parâmetros //@param",
        "Tipos: float, int, bool, vec2, vec3, vec4, cor, cor_rgba, textura, enum(A, B). Tags: [min..max passo=p] \"Desc\" @rotulo(\"...\") @categoria(\"...\") @ordem(N)",
    ),
];

/// Monta o `LayoutJob` colorido do WGSL destacando opcionalmente a linha com erro `naga`.
pub fn diagramar(
    ui: &egui::Ui,
    texto: &str,
    largura_wrap: f32,
    linha_erro: Option<usize>,
) -> LayoutJob {
    let cores = match tema::atual() {
        Tema::Escuro => &ESCURAS,
        Tema::Claro => &CLARAS,
    };
    let fonte = FontId::monospace(12.5);
    let fundo_erro = tema::paleta().perigo.gamma_multiply(0.18);
    let mut job = LayoutJob::default();
    job.wrap.max_width = largura_wrap;

    for (idx, linha) in texto.split_inclusive('\n').enumerate() {
        let bg = if linha_erro == Some(idx + 1) {
            fundo_erro
        } else {
            Color32::TRANSPARENT
        };
        let mut resto = linha;
        while !resto.is_empty() {
            let (trecho, cor) = proximo_token(resto, cores);
            job.append(
                trecho,
                0.0,
                TextFormat {
                    font_id: fonte.clone(),
                    color: cor,
                    background: bg,
                    ..Default::default()
                },
            );
            resto = &resto[trecho.len()..];
        }
    }
    if texto.is_empty() {
        let _ = ui;
    }
    job
}

fn proximo_token<'a>(s: &'a str, cores: &Cores) -> (&'a str, Color32) {
    if s.starts_with("//@") {
        let fim = s.find('\n').unwrap_or(s.len());
        return (&s[..fim], cores.anotacao);
    }
    if s.starts_with("//") {
        let fim = s.find('\n').unwrap_or(s.len());
        return (&s[..fim], cores.comentario);
    }
    if s.starts_with('"') {
        let mut fim = 1;
        let bytes = s.as_bytes();
        while fim < bytes.len() {
            if bytes[fim] == b'"' && bytes[fim - 1] != b'\\' {
                fim += 1;
                break;
            }
            fim += 1;
        }
        return (&s[..fim], cores.cadeia);
    }
    let primeiro = s.chars().next().unwrap();
    if primeiro.is_ascii_digit() {
        let fim = s
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
            .unwrap_or(s.len());
        return (&s[..fim], cores.numero);
    }
    if primeiro.is_ascii_alphabetic() || primeiro == '_' {
        let fim = s
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(s.len());
        let palavra = &s[..fim];
        let cor = if PALAVRAS.contains(&palavra) {
            cores.palavra
        } else if TIPOS.contains(&palavra) {
            cores.tipo
        } else if DA_CHRONOS.contains(&palavra) {
            cores.chronos
        } else if BUILTINS.contains(&palavra) {
            cores.funcao
        } else {
            cores.texto
        };
        return (palavra, cor);
    }
    let tam = primeiro.len_utf8();
    (&s[..tam], cores.texto)
}

/// Extrai o número da linha (1-based) de um erro retornado por `shader::conferir`.
pub fn linha_do_erro(erro: &str) -> Option<usize> {
    let resto = erro.strip_prefix("linha ")?;
    let (num, _) = resto.split_once(':')?;
    num.trim().parse::<usize>().ok()
}
