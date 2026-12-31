//! Parâmetros nomeados de shaders WGSL (`//@param ...`), empacotamento
//! determinístico em uniform buffer (`std140`, sem recompilar shader) e
//! conversão para/de Rhai e RON.

use std::collections::BTreeMap;

use bevy::{prelude::*, render::render_resource::ShaderType};
use serde::{Deserialize, Serialize};

/// Máximo de `vec4<f32>` empacotados no uniform buffer de parâmetros nomeados
/// (64 floats = 256 bytes). Limite real garantido em todas as GPUs WebGPU/Vulkan/DX12/WebGL2.
pub const MAX_SLOTS_VEC4: usize = 16;

/// Máximo de texturas 2D auxiliares declaradas via `//@param nome: textura`.
pub const MAX_TEXTURAS_AUX: usize = 4;

/// Uniform enviado a cada material com shader (binding 100).
/// Alinhamento std140 garantido: todos os campos são `Vec4`.
#[derive(ShaderType, Debug, Clone, Copy, PartialEq)]
pub struct DadosDoShader {
    /// Parâmetros legados `e.parametros` (`parametro_1` a `parametro_4`).
    pub parametros: Vec4,
    /// `x`: tempo do mundo (segue pausa/escala); `y`: intensidade_affine (0..1);
    /// `z`: largura da vista; `w`: altura da vista.
    pub ambiente: Vec4,
    /// Vento global (G22): `xy` = direção normalizada (X, Z), `z` = força efetiva, `w` = turbulência.
    pub vento: Vec4,
    /// Até 16 `vec4<f32>` (64 floats) para parâmetros nomeados `//@param`.
    pub slots: [Vec4; MAX_SLOTS_VEC4],
}

impl Default for DadosDoShader {
    fn default() -> Self {
        Self {
            parametros: Vec4::ZERO,
            ambiente: Vec4::new(0.0, 0.0, 1280.0, 720.0),
            vento: Vec4::ZERO,
            slots: [Vec4::ZERO; MAX_SLOTS_VEC4],
        }
    }
}

/// Tipo declarado em um `//@param`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum TipoDeParametro {
    Float,
    Inteiro,
    Booleano,
    Vec2,
    Vec3,
    Vec4,
    CorRgb,
    CorRgba,
    Textura,
    Enum(Vec<String>),
}

/// Valor serializável de um parâmetro nomeado (no `.ron` do material ou do objeto).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum ValorDeParametro {
    Float(f32),
    Inteiro(i32),
    Booleano(bool),
    Vec2(f32, f32),
    Vec3(f32, f32, f32),
    Vec4(f32, f32, f32, f32),
    Cor(u8, u8, u8),
    CorRgba(u8, u8, u8, u8),
    Textura(String),
    Enum(u32),
}

impl ValorDeParametro {
    /// Converte um valor Rhai sem conhecer o tipo declarado (para `parametro_pos`).
    pub fn de_rhai_livre(valor: &rhai::Dynamic) -> Option<Self> {
        if let Ok(b) = valor.as_bool() {
            return Some(Self::Booleano(b));
        }
        if let Ok(n) = valor.as_int() {
            return Some(Self::Inteiro(n as i32));
        }
        if let Ok(f) = valor.as_float() {
            return f.is_finite().then_some(Self::Float(f as f32));
        }
        if let Ok(s) = valor.clone().into_string() {
            return Some(Self::Textura(s));
        }
        if let Some(arr) = valor.clone().try_cast::<rhai::Array>() {
            let nums: Option<Vec<f32>> = arr
                .iter()
                .map(|d| {
                    d.as_float()
                        .ok()
                        .or_else(|| d.as_int().ok().map(|n| n as f64))
                        .map(|v| v as f32)
                        .filter(|v| v.is_finite())
                })
                .collect();
            let v = nums?;
            return match v.len() {
                2 => Some(Self::Vec2(v[0], v[1])),
                3 => Some(Self::Vec3(v[0], v[1], v[2])),
                4 => Some(Self::Vec4(v[0], v[1], v[2], v[3])),
                _ => None,
            };
        }
        None
    }

    /// Converte um valor vindo de Rhai (`obj.definir_parametro(nome, valor)`) para o tipo esperado.
    pub fn de_rhai(valor: &rhai::Dynamic, tipo: &TipoDeParametro) -> Option<Self> {
        let num = |d: &rhai::Dynamic| -> Option<f32> {
            d.as_float()
                .ok()
                .or_else(|| d.as_int().ok().map(|n| n as f64))
                .map(|v| v as f32)
                .filter(|v| v.is_finite())
        };
        let lista_f = |d: &rhai::Dynamic, n: usize| -> Option<Vec<f32>> {
            let a = d.clone().try_cast::<rhai::Array>()?;
            if a.len() < n {
                return None;
            }
            a.iter().take(n).map(num).collect()
        };
        match tipo {
            TipoDeParametro::Float => Some(Self::Float(num(valor)?)),
            TipoDeParametro::Inteiro => Some(Self::Inteiro(
                valor
                    .as_int()
                    .ok()
                    .map(|n| n as i32)
                    .or_else(|| valor.as_float().ok().map(|f| f.round() as i32))?,
            )),
            TipoDeParametro::Booleano => Some(Self::Booleano(
                valor
                    .as_bool()
                    .ok()
                    .or_else(|| num(valor).map(|n| n != 0.0))?,
            )),
            TipoDeParametro::Vec2 => {
                let v = lista_f(valor, 2)?;
                Some(Self::Vec2(v[0], v[1]))
            }
            TipoDeParametro::Vec3 => {
                let v = lista_f(valor, 3)?;
                Some(Self::Vec3(v[0], v[1], v[2]))
            }
            TipoDeParametro::Vec4 => {
                let v = lista_f(valor, 4)?;
                Some(Self::Vec4(v[0], v[1], v[2], v[3]))
            }
            TipoDeParametro::CorRgb => {
                let v = lista_f(valor, 3)?;
                let conv = |x: f32| {
                    if v.iter().all(|&c| (0.0..=1.0).contains(&c))
                        && v.iter().any(|&c| c > 0.0 && c < 1.0)
                    {
                        (x * 255.0).clamp(0.0, 255.0).round() as u8
                    } else {
                        x.clamp(0.0, 255.0).round() as u8
                    }
                };
                Some(Self::Cor(conv(v[0]), conv(v[1]), conv(v[2])))
            }
            TipoDeParametro::CorRgba => {
                let v = lista_f(valor, 4)?;
                let normalizado = v.iter().all(|&c| (0.0..=1.0).contains(&c))
                    && v.iter().any(|&c| c > 0.0 && c < 1.0);
                let conv = |x: f32| {
                    if normalizado {
                        (x * 255.0).clamp(0.0, 255.0).round() as u8
                    } else {
                        x.clamp(0.0, 255.0).round() as u8
                    }
                };
                Some(Self::CorRgba(
                    conv(v[0]),
                    conv(v[1]),
                    conv(v[2]),
                    conv(v[3]),
                ))
            }
            TipoDeParametro::Textura => Some(Self::Textura(valor.clone().into_string().ok()?)),
            TipoDeParametro::Enum(opcoes) => {
                if let Ok(texto) = valor.clone().into_string() {
                    let idx = opcoes.iter().position(|o| o.eq_ignore_ascii_case(&texto))?;
                    Some(Self::Enum(idx as u32))
                } else {
                    let n = valor
                        .as_int()
                        .ok()
                        .or_else(|| valor.as_float().ok().map(|f| f.round() as i64))?;
                    let max = opcoes.len().saturating_sub(1) as i64;
                    Some(Self::Enum(n.clamp(0, max) as u32))
                }
            }
        }
    }

    /// Converte para um `rhai::Dynamic` para `obj.ler_parametro(nome)`.
    #[allow(dead_code)]
    pub fn para_rhai(&self) -> rhai::Dynamic {
        use rhai::Dynamic;
        match self {
            Self::Float(v) => Dynamic::from_float(f64::from(*v)),
            Self::Inteiro(v) => Dynamic::from_int(i64::from(*v)),
            Self::Booleano(v) => Dynamic::from_bool(*v),
            Self::Vec2(x, y) => rhai::Array::from([
                Dynamic::from_float(f64::from(*x)),
                Dynamic::from_float(f64::from(*y)),
            ])
            .into(),
            Self::Vec3(x, y, z) => rhai::Array::from([
                Dynamic::from_float(f64::from(*x)),
                Dynamic::from_float(f64::from(*y)),
                Dynamic::from_float(f64::from(*z)),
            ])
            .into(),
            Self::Vec4(x, y, z, w) => rhai::Array::from([
                Dynamic::from_float(f64::from(*x)),
                Dynamic::from_float(f64::from(*y)),
                Dynamic::from_float(f64::from(*z)),
                Dynamic::from_float(f64::from(*w)),
            ])
            .into(),
            Self::Cor(r, g, b) => rhai::Array::from([
                Dynamic::from_float(f64::from(*r) / 255.0),
                Dynamic::from_float(f64::from(*g) / 255.0),
                Dynamic::from_float(f64::from(*b) / 255.0),
            ])
            .into(),
            Self::CorRgba(r, g, b, a) => rhai::Array::from([
                Dynamic::from_float(f64::from(*r) / 255.0),
                Dynamic::from_float(f64::from(*g) / 255.0),
                Dynamic::from_float(f64::from(*b) / 255.0),
                Dynamic::from_float(f64::from(*a) / 255.0),
            ])
            .into(),
            Self::Textura(arq) => Dynamic::from(arq.clone()),
            Self::Enum(i) => Dynamic::from_int(i64::from(*i)),
        }
    }
}

/// Metadados completos de um parâmetro declarado no shader via `//@param`.
#[derive(Debug, Clone, PartialEq)]
pub struct DefinicaoDeParametro {
    pub nome: String,
    pub rotulo: String,
    pub tipo: TipoDeParametro,
    pub padrao: ValorDeParametro,
    pub minimo: Option<f32>,
    pub maximo: Option<f32>,
    pub passo: Option<f32>,
    pub descricao: String,
    pub categoria: String,
    pub ordem: i32,
}

/// Posição empacotada de um parâmetro no uniform buffer ou no slot de textura auxiliar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalDoParametro {
    /// Índice no array `slots: [Vec4; 16]` e componente inicial (`0..4`).
    Slot {
        vec4: usize,
        comp: usize,
        qtd: usize,
    },
    /// Índice de textura auxiliar (`0..4` -> `chronos_tex_aux_1..4`).
    Textura(usize),
}

/// Layout determinístico de todos os parâmetros de um shader.
#[derive(Debug, Clone, Default)]
pub struct LayoutDeParametros {
    pub itens: Vec<(DefinicaoDeParametro, LocalDoParametro)>,
}

impl LayoutDeParametros {
    pub fn construir(defs: &[DefinicaoDeParametro]) -> Result<Self, String> {
        let mut itens = Vec::with_capacity(defs.len());
        let mut vec4 = 0usize;
        let mut comp = 0usize;
        let mut tex_idx = 0usize;
        let mut vistos = std::collections::HashSet::new();

        for def in defs {
            if !vistos.insert(def.nome.clone()) {
                return Err(format!("parâmetro duplicado no shader: \"{}\"", def.nome));
            }
            let local = match &def.tipo {
                TipoDeParametro::Textura => {
                    if tex_idx >= MAX_TEXTURAS_AUX {
                        return Err(format!(
                            "máximo de {MAX_TEXTURAS_AUX} texturas auxiliares por shader excedido em \"{}\"",
                            def.nome
                        ));
                    }
                    let l = LocalDoParametro::Textura(tex_idx);
                    tex_idx += 1;
                    l
                }
                tipo => {
                    let qtd = match tipo {
                        TipoDeParametro::Float
                        | TipoDeParametro::Inteiro
                        | TipoDeParametro::Booleano
                        | TipoDeParametro::Enum(_) => 1,
                        TipoDeParametro::Vec2 => 2,
                        TipoDeParametro::Vec3 | TipoDeParametro::CorRgb => 3,
                        TipoDeParametro::Vec4 | TipoDeParametro::CorRgba => 4,
                        TipoDeParametro::Textura => unreachable!(),
                    };
                    if comp + qtd > 4 {
                        vec4 += 1;
                        comp = 0;
                    }
                    if vec4 >= MAX_SLOTS_VEC4 {
                        return Err(format!(
                            "limite de parâmetros do shader ({} valores escalares) excedido em \"{}\"",
                            MAX_SLOTS_VEC4 * 4,
                            def.nome
                        ));
                    }
                    let l = LocalDoParametro::Slot { vec4, comp, qtd };
                    comp += qtd;
                    if comp == 4 {
                        vec4 += 1;
                        comp = 0;
                    }
                    l
                }
            };
            itens.push((def.clone(), local));
        }
        Ok(Self { itens })
    }

    /// Ordenação para exibição no Inspetor: por `ordem` e depois ordem de declaração.
    pub fn ordenados_para_inspetor(&self) -> Vec<&DefinicaoDeParametro> {
        let mut lista: Vec<(usize, &DefinicaoDeParametro)> = self
            .itens
            .iter()
            .enumerate()
            .map(|(i, (d, _))| (i, d))
            .collect();
        lista.sort_by_key(|(i, d)| (d.ordem, *i));
        lista.into_iter().map(|(_, d)| d).collect()
    }

    /// Empacota valores (padrão + material + overrides por objeto + Rhai) nos 16 `Vec4` e 4 texturas.
    pub fn empacotar(
        &self,
        do_material: &BTreeMap<String, ValorDeParametro>,
        do_objeto: Option<&BTreeMap<String, ValorDeParametro>>,
        do_rhai: Option<&rhai::Map>,
    ) -> ([Vec4; MAX_SLOTS_VEC4], [Option<String>; MAX_TEXTURAS_AUX]) {
        let mut slots = [Vec4::ZERO; MAX_SLOTS_VEC4];
        let mut texturas: [Option<String>; MAX_TEXTURAS_AUX] = Default::default();
        for (def, local) in &self.itens {
            let valor = do_rhai
                .and_then(|m| m.get(def.nome.as_str()))
                .and_then(|d| ValorDeParametro::de_rhai(d, &def.tipo))
                .or_else(|| do_objeto.and_then(|m| m.get(&def.nome)).cloned())
                .or_else(|| do_material.get(&def.nome).cloned())
                .unwrap_or_else(|| def.padrao.clone());

            match *local {
                LocalDoParametro::Textura(idx) => {
                    if let ValorDeParametro::Textura(arq) = valor
                        && !arq.is_empty()
                    {
                        texturas[idx] = Some(arq);
                    }
                }
                LocalDoParametro::Slot { vec4, comp, .. } => {
                    let mut escrever = |offset: usize, v: f32| {
                        let alvo = &mut slots[vec4];
                        match comp + offset {
                            0 => alvo.x = v,
                            1 => alvo.y = v,
                            2 => alvo.z = v,
                            3 => alvo.w = v,
                            _ => {}
                        }
                    };
                    match valor {
                        ValorDeParametro::Float(v) => escrever(0, v),
                        ValorDeParametro::Inteiro(v) => escrever(0, v as f32),
                        ValorDeParametro::Booleano(v) => escrever(0, if v { 1.0 } else { 0.0 }),
                        ValorDeParametro::Enum(v) => escrever(0, v as f32),
                        ValorDeParametro::Vec2(x, y) => {
                            escrever(0, x);
                            escrever(1, y);
                        }
                        ValorDeParametro::Vec3(x, y, z) => {
                            escrever(0, x);
                            escrever(1, y);
                            escrever(2, z);
                        }
                        ValorDeParametro::Vec4(x, y, z, w) => {
                            escrever(0, x);
                            escrever(1, y);
                            escrever(2, z);
                            escrever(3, w);
                        }
                        ValorDeParametro::Cor(r, g, b) => {
                            let c = Color::srgb_u8(r, g, b).to_linear();
                            escrever(0, c.red);
                            escrever(1, c.green);
                            escrever(2, c.blue);
                        }
                        ValorDeParametro::CorRgba(r, g, b, a) => {
                            let c = Color::srgba_u8(r, g, b, a).to_linear();
                            escrever(0, c.red);
                            escrever(1, c.green);
                            escrever(2, c.blue);
                            escrever(3, c.alpha);
                        }
                        ValorDeParametro::Textura(_) => {}
                    }
                }
            }
        }
        (slots, texturas)
    }

    /// Declarações WGSL geradas antes do código do usuário (`var<private>` e funções `fn <tex>(uv)`).
    /// `real`: quando `true` lê de `chronos_dados.slots` / `chronos_tex_aux_*`; quando `false`
    /// (validação isolada via `naga`), gera stubs válidos com o mesmo tipo.
    pub fn gerar_wgsl(&self, real: bool) -> (String, String) {
        let mut decls = String::new();
        let mut carregar = String::new();
        let swizzle = |comp: usize, qtd: usize| -> String {
            const C: [char; 4] = ['x', 'y', 'z', 'w'];
            (comp..comp + qtd).map(|i| C[i]).collect()
        };
        for (def, local) in &self.itens {
            match *local {
                LocalDoParametro::Textura(idx) => {
                    let n = idx + 1;
                    if real {
                        decls.push_str(&format!(
                            "fn {}(uv: vec2<f32>) -> vec4<f32> {{ return textureSample(chronos_tex_aux_{n}, chronos_samp_aux_{n}, uv); }}\n",
                            def.nome
                        ));
                    } else {
                        decls.push_str(&format!(
                            "fn {}(uv: vec2<f32>) -> vec4<f32> {{ return vec4<f32>(uv, 0.0, 1.0); }}\n",
                            def.nome
                        ));
                    }
                }
                LocalDoParametro::Slot { vec4, comp, qtd } => {
                    let sw = swizzle(comp, qtd);
                    let (wgsl_tipo, expr_real, expr_stub) = match &def.tipo {
                        TipoDeParametro::Float => (
                            "f32",
                            format!("chronos_dados.slots[{vec4}].{sw}"),
                            "0.0".to_string(),
                        ),
                        TipoDeParametro::Inteiro | TipoDeParametro::Enum(_) => (
                            "i32",
                            format!("i32(round(chronos_dados.slots[{vec4}].{sw}))"),
                            "0".to_string(),
                        ),
                        TipoDeParametro::Booleano => (
                            "bool",
                            format!("chronos_dados.slots[{vec4}].{sw} > 0.5"),
                            "false".to_string(),
                        ),
                        TipoDeParametro::Vec2 => (
                            "vec2<f32>",
                            format!("chronos_dados.slots[{vec4}].{sw}"),
                            "vec2<f32>(0.0)".to_string(),
                        ),
                        TipoDeParametro::Vec3 | TipoDeParametro::CorRgb => (
                            "vec3<f32>",
                            format!("chronos_dados.slots[{vec4}].{sw}"),
                            "vec3<f32>(0.0)".to_string(),
                        ),
                        TipoDeParametro::Vec4 | TipoDeParametro::CorRgba => (
                            "vec4<f32>",
                            format!("chronos_dados.slots[{vec4}].{sw}"),
                            "vec4<f32>(0.0)".to_string(),
                        ),
                        TipoDeParametro::Textura => unreachable!(),
                    };
                    decls.push_str(&format!("var<private> {}: {wgsl_tipo};\n", def.nome));
                    let expr = if real { expr_real } else { expr_stub };
                    carregar.push_str(&format!("    {} = {expr};\n", def.nome));
                }
            }
        }
        (decls, carregar)
    }
}

/// Lê todas as anotações `//@param ...` de um arquivo WGSL.
///
/// Sintaxe:
/// `//@param nome: tipo = padrao [min..max passo=p] "Descrição" @rotulo("Nome") @categoria("Cat") @ordem(1)`
pub fn parsear_parametros(codigo: &str) -> Result<Vec<DefinicaoDeParametro>, String> {
    let mut saida = Vec::new();
    for (idx, linha) in codigo.lines().enumerate() {
        let numero = idx + 1;
        let aparada = linha.trim();
        let Some(resto) = aparada.strip_prefix("//@param") else {
            continue;
        };
        let resto = resto.trim();
        if resto.is_empty() {
            return Err(format!("linha {numero}: //@param vazio"));
        }
        let def = parsear_linha_param(resto, numero, saida.len() as i32)?;
        saida.push(def);
    }
    Ok(saida)
}

fn parsear_linha_param(
    linha: &str,
    numero: usize,
    ordem_padrao: i32,
) -> Result<DefinicaoDeParametro, String> {
    let (nome_parte, depois_dois_pontos) = linha
        .split_once(':')
        .ok_or_else(|| format!("linha {numero}: esperei `nome: tipo` em //@param"))?;
    let nome = nome_parte.trim();
    if nome.is_empty()
        || !nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        || nome.starts_with(|c: char| c.is_ascii_digit())
    {
        return Err(format!(
            "linha {numero}: nome de parâmetro inválido \"{nome}\""
        ));
    }
    if nome.starts_with("chronos_") {
        return Err(format!(
            "linha {numero}: nome \"{nome}\" começa com prefixo reservado \"chronos_\""
        ));
    }

    // Extrai tags opcionais @rotulo("..."), @categoria("..."), @ordem(N) e descrição "...".
    let mut texto = depois_dois_pontos.trim().to_string();
    let rotulo = extrair_tag_texto(&mut texto, "@rotulo").unwrap_or_else(|| bonito(nome));
    let categoria = extrair_tag_texto(&mut texto, "@categoria").unwrap_or_default();
    let ordem = extrair_tag_int(&mut texto, "@ordem").unwrap_or(ordem_padrao);

    // Extrai intervalo [min..max passo=p] antes de ler a descrição final.
    let (minimo, maximo, passo) = extrair_faixa(&mut texto, numero)?;

    // Separa tipo e parte "= padrao [descricao]".
    let (tipo_str, resto_padrao) = match texto.split_once('=') {
        Some((t, r)) => (t.trim(), Some(r.trim())),
        None => (texto.trim(), None),
    };
    let tipo = parsear_tipo(tipo_str, numero)?;
    let (padrao, descricao) = match resto_padrao {
        Some(r) => parsear_padrao_e_descricao(r, &tipo, numero)?,
        None => (padrao_do_tipo(&tipo), String::new()),
    };

    Ok(DefinicaoDeParametro {
        nome: nome.to_string(),
        rotulo,
        tipo,
        padrao,
        minimo,
        maximo,
        passo,
        descricao,
        categoria,
        ordem,
    })
}

fn bonito(nome: &str) -> String {
    let mut chars = nome.chars();
    let Some(primeiro) = chars.next() else {
        return String::new();
    };
    let mut s = primeiro.to_uppercase().to_string();
    for c in chars {
        s.push(if c == '_' { ' ' } else { c });
    }
    s
}

fn extrair_tag_texto(texto: &mut String, tag: &str) -> Option<String> {
    let inicio = texto.find(tag)?;
    let depois = &texto[inicio + tag.len()..];
    let abre = depois.find("(\"")?;
    let miolo = &depois[abre + 2..];
    let fecha = miolo.find("\")")?;
    let valor = miolo[..fecha].to_string();
    let fim = inicio + tag.len() + abre + 2 + fecha + 2;
    texto.replace_range(inicio..fim, " ");
    Some(valor)
}

fn extrair_tag_int(texto: &mut String, tag: &str) -> Option<i32> {
    let inicio = texto.find(tag)?;
    let depois = &texto[inicio + tag.len()..];
    let abre = depois.find('(')?;
    let miolo = &depois[abre + 1..];
    let fecha = miolo.find(')')?;
    let valor = miolo[..fecha].trim().parse::<i32>().ok()?;
    let fim = inicio + tag.len() + abre + 1 + fecha + 1;
    texto.replace_range(inicio..fim, " ");
    Some(valor)
}

fn extrair_faixa(
    texto: &mut String,
    numero: usize,
) -> Result<(Option<f32>, Option<f32>, Option<f32>), String> {
    let Some(inicio) = texto.find('[') else {
        return Ok((None, None, None));
    };
    let Some(rel_fim) = texto[inicio..].find(']') else {
        return Err(format!("linha {numero}: falta `]` na faixa do parâmetro"));
    };
    let fim = inicio + rel_fim;
    let conteudo = texto[inicio + 1..fim].trim().to_string();
    texto.replace_range(inicio..=fim, " ");

    let mut passo = None;
    let faixa_str = if let Some((antes, p)) = conteudo.split_once("passo=") {
        let p_num = p
            .split_whitespace()
            .next()
            .unwrap_or("")
            .parse::<f32>()
            .map_err(|_| format!("linha {numero}: passo inválido na faixa"))?;
        passo = Some(p_num);
        antes.trim()
    } else {
        conteudo.as_str()
    };
    let (min_s, max_s) = faixa_str
        .split_once("..")
        .ok_or_else(|| format!("linha {numero}: faixa deve ter formato [min..max]"))?;
    let min = min_s
        .trim()
        .parse::<f32>()
        .map_err(|_| format!("linha {numero}: mínimo inválido na faixa"))?;
    let max = max_s
        .trim()
        .parse::<f32>()
        .map_err(|_| format!("linha {numero}: máximo inválido na faixa"))?;
    if max < min {
        return Err(format!("linha {numero}: máximo menor que mínimo na faixa"));
    }
    Ok((Some(min), Some(max), passo))
}

fn parsear_tipo(s: &str, numero: usize) -> Result<TipoDeParametro, String> {
    let limpo = s.trim();
    if let Some(dentro) = limpo
        .strip_prefix("enum(")
        .and_then(|r| r.strip_suffix(')'))
    {
        let opcoes: Vec<String> = dentro
            .split(',')
            .map(|o| o.trim().to_string())
            .filter(|o| !o.is_empty())
            .collect();
        if opcoes.is_empty() {
            return Err(format!("linha {numero}: enum sem opções"));
        }
        return Ok(TipoDeParametro::Enum(opcoes));
    }
    match limpo.to_ascii_lowercase().as_str() {
        "float" | "f32" => Ok(TipoDeParametro::Float),
        "int" | "inteiro" | "i32" => Ok(TipoDeParametro::Inteiro),
        "bool" | "booleano" => Ok(TipoDeParametro::Booleano),
        "vec2" => Ok(TipoDeParametro::Vec2),
        "vec3" => Ok(TipoDeParametro::Vec3),
        "vec4" => Ok(TipoDeParametro::Vec4),
        "cor" | "rgb" | "cor_rgb" => Ok(TipoDeParametro::CorRgb),
        "cor_rgba" | "rgba" => Ok(TipoDeParametro::CorRgba),
        "textura" | "textura2d" => Ok(TipoDeParametro::Textura),
        _ => Err(format!(
            "linha {numero}: tipo desconhecido \"{limpo}\" em //@param"
        )),
    }
}

fn padrao_do_tipo(tipo: &TipoDeParametro) -> ValorDeParametro {
    match tipo {
        TipoDeParametro::Float => ValorDeParametro::Float(0.0),
        TipoDeParametro::Inteiro => ValorDeParametro::Inteiro(0),
        TipoDeParametro::Booleano => ValorDeParametro::Booleano(false),
        TipoDeParametro::Vec2 => ValorDeParametro::Vec2(0.0, 0.0),
        TipoDeParametro::Vec3 => ValorDeParametro::Vec3(0.0, 0.0, 0.0),
        TipoDeParametro::Vec4 => ValorDeParametro::Vec4(0.0, 0.0, 0.0, 0.0),
        TipoDeParametro::CorRgb => ValorDeParametro::Cor(255, 255, 255),
        TipoDeParametro::CorRgba => ValorDeParametro::CorRgba(255, 255, 255, 255),
        TipoDeParametro::Textura => ValorDeParametro::Textura(String::new()),
        TipoDeParametro::Enum(_) => ValorDeParametro::Enum(0),
    }
}

fn parsear_padrao_e_descricao(
    resto: &str,
    tipo: &TipoDeParametro,
    numero: usize,
) -> Result<(ValorDeParametro, String), String> {
    if matches!(tipo, TipoDeParametro::Textura) {
        let mut strings = extrair_strings(resto);
        let padrao = strings.first().cloned().unwrap_or_default();
        let desc = if strings.len() > 1 {
            strings.remove(1)
        } else {
            String::new()
        };
        return Ok((ValorDeParametro::Textura(padrao), desc));
    }
    // Descrição opcional entre aspas ao final.
    let (val_str, desc) = match resto.find('"') {
        Some(pos) => {
            let desc = resto[pos + 1..].split('"').next().unwrap_or("").to_string();
            (resto[..pos].trim(), desc)
        }
        None => (resto.trim(), String::new()),
    };
    if val_str.is_empty() {
        return Ok((padrao_do_tipo(tipo), desc));
    }
    let tupla = |s: &str, n: usize| -> Result<Vec<f32>, String> {
        let miolo = s.trim().trim_start_matches('(').trim_end_matches(')');
        let nums: Result<Vec<f32>, _> = miolo.split(',').map(|p| p.trim().parse::<f32>()).collect();
        let nums = nums.map_err(|_| format!("linha {numero}: valor padrão inválido \"{s}\""))?;
        if nums.len() != n {
            return Err(format!("linha {numero}: esperei {n} números em \"{s}\""));
        }
        Ok(nums)
    };
    let valor = match tipo {
        TipoDeParametro::Float => ValorDeParametro::Float(
            val_str
                .parse::<f32>()
                .map_err(|_| format!("linha {numero}: float inválido \"{val_str}\""))?,
        ),
        TipoDeParametro::Inteiro => ValorDeParametro::Inteiro(
            val_str
                .parse::<i32>()
                .map_err(|_| format!("linha {numero}: inteiro inválido \"{val_str}\""))?,
        ),
        TipoDeParametro::Booleano => ValorDeParametro::Booleano(match val_str {
            "true" | "verdadeiro" | "1" => true,
            "false" | "falso" | "0" => false,
            _ => return Err(format!("linha {numero}: booleano inválido \"{val_str}\"")),
        }),
        TipoDeParametro::Vec2 => {
            let v = tupla(val_str, 2)?;
            ValorDeParametro::Vec2(v[0], v[1])
        }
        TipoDeParametro::Vec3 => {
            let v = tupla(val_str, 3)?;
            ValorDeParametro::Vec3(v[0], v[1], v[2])
        }
        TipoDeParametro::Vec4 => {
            let v = tupla(val_str, 4)?;
            ValorDeParametro::Vec4(v[0], v[1], v[2], v[3])
        }
        TipoDeParametro::CorRgb => {
            let v = tupla(val_str, 3)?;
            let norm = v.iter().all(|&c| (0.0..=1.0).contains(&c))
                && v.iter().any(|&c| c > 0.0 && c < 1.0);
            let f = |x: f32| {
                if norm {
                    (x * 255.0).round() as u8
                } else {
                    x.clamp(0.0, 255.0).round() as u8
                }
            };
            ValorDeParametro::Cor(f(v[0]), f(v[1]), f(v[2]))
        }
        TipoDeParametro::CorRgba => {
            let v = tupla(val_str, 4)?;
            let norm = v.iter().all(|&c| (0.0..=1.0).contains(&c))
                && v.iter().any(|&c| c > 0.0 && c < 1.0);
            let f = |x: f32| {
                if norm {
                    (x * 255.0).round() as u8
                } else {
                    x.clamp(0.0, 255.0).round() as u8
                }
            };
            ValorDeParametro::CorRgba(f(v[0]), f(v[1]), f(v[2]), f(v[3]))
        }
        TipoDeParametro::Enum(opcoes) => {
            if let Ok(i) = val_str.parse::<u32>() {
                ValorDeParametro::Enum(i.min(opcoes.len().saturating_sub(1) as u32))
            } else {
                let idx = opcoes
                    .iter()
                    .position(|o| o.eq_ignore_ascii_case(val_str))
                    .ok_or_else(|| {
                        format!("linha {numero}: opção \"{val_str}\" não está no enum")
                    })?;
                ValorDeParametro::Enum(idx as u32)
            }
        }
        TipoDeParametro::Textura => unreachable!(),
    };
    Ok((valor, desc))
}

fn extrair_strings(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut dentro = false;
    let mut atual = String::new();
    for c in s.chars() {
        if c == '"' {
            if dentro {
                out.push(std::mem::take(&mut atual));
            }
            dentro = !dentro;
        } else if dentro {
            atual.push(c);
        }
    }
    out
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn parseia_e_empacota_todos_os_tipos_de_parametros() {
        let codigo = r#"
//@param intensidade_dithering: float = 0.25 [0.0..1.0 passo=0.05] "Força do dithering" @rotulo("Dithering") @categoria("Retro") @ordem(2)
//@param niveis_iluminacao: int = 4 [1..16] "Faixas de luz" @ordem(1)
//@param pixelado: bool = true
//@param resolucao_virtual: vec2 = (320.0, 240.0)
//@param cor_sombra: cor = (25, 20, 38)
//@param modo: enum(Bayer4, Bayer8, Nenhum) = Bayer8
//@param textura_ruido: textura = "imagens/ruido.png" "Mapa de ruído"
fn superficie(e: Entrada, s: Superficie) -> Superficie { return s; }
"#;
        let defs = parsear_parametros(codigo).unwrap();
        assert_eq!(defs.len(), 7);
        assert_eq!(defs[0].rotulo, "Dithering");
        assert_eq!(defs[0].categoria, "Retro");
        assert_eq!(defs[0].passo, Some(0.05));
        assert_eq!(defs[5].padrao, ValorDeParametro::Enum(1));

        let layout = LayoutDeParametros::construir(&defs).unwrap();
        let ordenados = layout.ordenados_para_inspetor();
        assert_eq!(ordenados[0].nome, "niveis_iluminacao");
        assert_eq!(ordenados[1].nome, "intensidade_dithering");

        let mut do_mat = BTreeMap::new();
        do_mat.insert(
            "intensidade_dithering".into(),
            ValorDeParametro::Float(0.75),
        );
        let mut rhai_map = rhai::Map::new();
        rhai_map.insert("pixelado".into(), false.into());
        let (slots, texs) = layout.empacotar(&do_mat, None, Some(&rhai_map));
        assert!((slots[0].x - 0.75).abs() < 1e-5);
        assert!((slots[0].y - 4.0).abs() < 1e-5);
        assert_eq!(slots[0].z, 0.0); // pixelado sobrescrito para false por Rhai
        assert_eq!(texs[0].as_deref(), Some("imagens/ruido.png"));
    }
}
