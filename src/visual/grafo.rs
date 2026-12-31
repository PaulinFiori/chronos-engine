//! Grafo de shader: nós ligados que viram um `.wgsl` comum da Chronos.
//!
//! O grafo fica em `shaders/nome.grafo.ron` e gera `shaders/nome.wgsl` ao lado.
//! Os materiais usam o `.wgsl`, então não há outro caminho na GPU: a validação,
//! os `//@param`, o build e a Web valem como em qualquer shader escrito à mão.

use std::{
    collections::{BTreeMap, HashSet},
    fmt::Write as _,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

pub const SUFIXO: &str = ".grafo.ron";
/// Primeira linha do `.wgsl` gerado. Sem ela o arquivo é da pessoa e não é sobrescrito.
pub const CABECALHO: &str = "// Gerado pelo grafo de shader da Chronos. Edite o .grafo.ron.";

/// Quantos valores o fio carrega.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tipo {
    Num,
    Vetor2,
    Vetor3,
    Vetor4,
}

impl Tipo {
    fn wgsl(self) -> &'static str {
        match self {
            Self::Num => "f32",
            Self::Vetor2 => "vec2<f32>",
            Self::Vetor3 => "vec3<f32>",
            Self::Vetor4 => "vec4<f32>",
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            Self::Num => "número",
            Self::Vetor2 => "vetor 2",
            Self::Vetor3 => "vetor 3",
            Self::Vetor4 => "cor (4)",
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum No {
    // Entradas
    Uv,
    Posicao,
    Normal,
    Vista,
    Tempo,
    Tela,
    Vento,
    // Valores
    Numero(f32),
    Vetor2(f32, f32),
    Vetor3(f32, f32, f32),
    Cor(u8, u8, u8, u8),
    Parametro {
        nome: String,
        padrao: f32,
        minimo: f32,
        maximo: f32,
    },
    ParametroDeCor {
        nome: String,
        padrao: (u8, u8, u8),
    },
    Textura,
    // Contas
    Somar,
    Subtrair,
    Multiplicar,
    Dividir,
    Misturar,
    Minimo,
    Maximo,
    Potencia,
    Passo,
    DegrauSuave,
    Seno,
    Fracao,
    Piso,
    Saturar,
    UmMenos,
    Comprimento,
    Normalizar,
    Produto,
    ParteX,
    ParteY,
    ParteZ,
    ParteW,
    Juntar2,
    Juntar3,
    Juntar4,
    // Efeitos prontos
    Ruido,
    Xadrez,
    Fresnel,
    Pixelar,
    Quantizar,
    Rolar,
    // Saídas
    SaidaSuperficie,
    SaidaVertice,
}

/// Uma entrada de um nó: o nome na tela e o WGSL usado quando nada está ligado.
pub struct Porta {
    pub nome: &'static str,
    padrao: &'static str,
}

const fn porta(nome: &'static str, padrao: &'static str) -> Porta {
    Porta { nome, padrao }
}

impl No {
    /// O que o menu "Adicionar" mostra, por grupo.
    pub fn catalogo() -> [(&'static str, Vec<No>); 5] {
        [
            (
                "Entradas",
                vec![
                    Self::Uv,
                    Self::Posicao,
                    Self::Normal,
                    Self::Vista,
                    Self::Tempo,
                    Self::Tela,
                    Self::Vento,
                ],
            ),
            (
                "Valores",
                vec![
                    Self::Numero(1.0),
                    Self::Vetor2(1.0, 1.0),
                    Self::Vetor3(0.0, 1.0, 0.0),
                    Self::Cor(255, 255, 255, 255),
                    Self::Parametro {
                        nome: "valor".into(),
                        padrao: 0.5,
                        minimo: 0.0,
                        maximo: 1.0,
                    },
                    Self::ParametroDeCor {
                        nome: "tinta".into(),
                        padrao: (255, 255, 255),
                    },
                    Self::Textura,
                ],
            ),
            (
                "Contas",
                vec![
                    Self::Somar,
                    Self::Subtrair,
                    Self::Multiplicar,
                    Self::Dividir,
                    Self::Misturar,
                    Self::Minimo,
                    Self::Maximo,
                    Self::Potencia,
                    Self::Passo,
                    Self::DegrauSuave,
                    Self::Seno,
                    Self::Fracao,
                    Self::Piso,
                    Self::Saturar,
                    Self::UmMenos,
                    Self::Comprimento,
                    Self::Normalizar,
                    Self::Produto,
                    Self::ParteX,
                    Self::ParteY,
                    Self::ParteZ,
                    Self::ParteW,
                    Self::Juntar2,
                    Self::Juntar3,
                    Self::Juntar4,
                ],
            ),
            (
                "Efeitos",
                vec![
                    Self::Ruido,
                    Self::Xadrez,
                    Self::Fresnel,
                    Self::Pixelar,
                    Self::Quantizar,
                    Self::Rolar,
                ],
            ),
            ("Saídas", vec![Self::SaidaSuperficie, Self::SaidaVertice]),
        ]
    }

    pub fn nome(&self) -> &'static str {
        match self {
            Self::Uv => "UV",
            Self::Posicao => "Posição",
            Self::Normal => "Normal",
            Self::Vista => "Direção da vista",
            Self::Tempo => "Tempo",
            Self::Tela => "Posição na tela",
            Self::Vento => "Vento",
            Self::Numero(_) => "Número",
            Self::Vetor2(..) => "Vetor 2",
            Self::Vetor3(..) => "Vetor 3",
            Self::Cor(..) => "Cor",
            Self::Parametro { .. } => "Parâmetro",
            Self::ParametroDeCor { .. } => "Parâmetro de cor",
            Self::Textura => "Textura do material",
            Self::Somar => "Somar",
            Self::Subtrair => "Subtrair",
            Self::Multiplicar => "Multiplicar",
            Self::Dividir => "Dividir",
            Self::Misturar => "Misturar",
            Self::Minimo => "Mínimo",
            Self::Maximo => "Máximo",
            Self::Potencia => "Potência",
            Self::Passo => "Degrau",
            Self::DegrauSuave => "Degrau suave",
            Self::Seno => "Seno",
            Self::Fracao => "Fração",
            Self::Piso => "Arredondar para baixo",
            Self::Saturar => "Limitar 0 a 1",
            Self::UmMenos => "Um menos",
            Self::Comprimento => "Comprimento",
            Self::Normalizar => "Normalizar",
            Self::Produto => "Produto escalar",
            Self::ParteX => "Parte X (vermelho)",
            Self::ParteY => "Parte Y (verde)",
            Self::ParteZ => "Parte Z (azul)",
            Self::ParteW => "Parte W (alfa)",
            Self::Juntar2 => "Juntar 2",
            Self::Juntar3 => "Juntar 3",
            Self::Juntar4 => "Juntar 4",
            Self::Ruido => "Ruído",
            Self::Xadrez => "Xadrez",
            Self::Fresnel => "Fresnel",
            Self::Pixelar => "Pixelar",
            Self::Quantizar => "Degraus de valor",
            Self::Rolar => "Rolar UV",
            Self::SaidaSuperficie => "Saída: superfície",
            Self::SaidaVertice => "Saída: vértice",
        }
    }

    pub fn eh_saida(&self) -> bool {
        matches!(self, Self::SaidaSuperficie | Self::SaidaVertice)
    }

    pub fn entradas(&self) -> Vec<Porta> {
        match self {
            Self::Textura => vec![porta("uv", "")],
            Self::Somar | Self::Subtrair => vec![porta("a", "0.0"), porta("b", "0.0")],
            Self::Multiplicar | Self::Dividir => vec![porta("a", "1.0"), porta("b", "1.0")],
            Self::Misturar => vec![porta("a", "0.0"), porta("b", "1.0"), porta("t", "0.5")],
            Self::Minimo | Self::Maximo => vec![porta("a", "0.0"), porta("b", "1.0")],
            Self::Potencia => vec![porta("base", "1.0"), porta("expoente", "2.0")],
            Self::Passo => vec![porta("limite", "0.5"), porta("x", "0.0")],
            Self::DegrauSuave => vec![porta("de", "0.0"), porta("até", "1.0"), porta("x", "0.5")],
            Self::Seno
            | Self::Fracao
            | Self::Piso
            | Self::Saturar
            | Self::UmMenos
            | Self::Comprimento
            | Self::ParteX
            | Self::ParteY
            | Self::ParteZ
            | Self::ParteW => vec![porta("x", "0.0")],
            Self::Normalizar => vec![porta("v", "vec3<f32>(0.0, 1.0, 0.0)")],
            Self::Produto => vec![
                porta("a", "vec3<f32>(0.0, 1.0, 0.0)"),
                porta("b", "vec3<f32>(0.0, 1.0, 0.0)"),
            ],
            Self::Juntar2 => vec![porta("x", "0.0"), porta("y", "0.0")],
            Self::Juntar3 => vec![porta("x", "0.0"), porta("y", "0.0"), porta("z", "0.0")],
            Self::Juntar4 => vec![
                porta("x", "0.0"),
                porta("y", "0.0"),
                porta("z", "0.0"),
                porta("w", "1.0"),
            ],
            Self::Ruido | Self::Xadrez => vec![porta("uv", ""), porta("escala", "8.0")],
            Self::Fresnel => vec![porta("força", "3.0")],
            Self::Pixelar => vec![porta("uv", ""), porta("blocos", "32.0")],
            Self::Quantizar => vec![porta("x", "0.0"), porta("degraus", "4.0")],
            Self::Rolar => vec![porta("uv", ""), porta("velocidade", "vec2<f32>(0.1, 0.0)")],
            Self::SaidaSuperficie => vec![
                porta("cor", ""),
                porta("brilho", ""),
                porta("metálico", ""),
                porta("rugosidade", ""),
                porta("alfa", ""),
            ],
            Self::SaidaVertice => vec![porta("deslocamento", "")],
            _ => Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct NoDoGrafo {
    pub id: u32,
    pub no: No,
    /// Lugar no desenho do editor.
    #[serde(default)]
    pub lugar: (f32, f32),
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Ligacao {
    pub de: u32,
    pub para: u32,
    pub entrada: usize,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Grafo {
    #[serde(default)]
    pub nos: Vec<NoDoGrafo>,
    #[serde(default)]
    pub ligacoes: Vec<Ligacao>,
}

impl Grafo {
    /// O começo de um grafo novo (o mesmo texto de `Projeto::criar`).
    #[cfg(test)]
    pub fn novo() -> Self {
        let mut g = Self::default();
        let textura = g.acrescentar(No::Textura, (60.0, 80.0));
        let saida = g.acrescentar(No::SaidaSuperficie, (360.0, 80.0));
        g.ligacoes.push(Ligacao {
            de: textura,
            para: saida,
            entrada: 0,
        });
        g
    }

    pub fn interpretar(texto: &str) -> Result<Self, String> {
        let grafo: Self = ron::from_str(texto).map_err(|e| e.to_string())?;
        let mut ids = HashSet::new();
        if let Some(n) = grafo.nos.iter().find(|n| !ids.insert(n.id)) {
            return Err(format!("dois nós com o número {}", n.id));
        }
        for l in &grafo.ligacoes {
            let destino = grafo.no(l.para);
            if grafo.no(l.de).is_none() || destino.is_none() {
                return Err("ligação a um nó que não existe".into());
            }
            if destino.is_some_and(|d| l.entrada >= d.no.entradas().len()) {
                return Err("ligação a uma entrada que não existe".into());
            }
        }
        Ok(grafo)
    }

    pub fn serializar(&self) -> Result<String, String> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map(|t| t + "\n")
            .map_err(|e| e.to_string())
    }

    pub fn no(&self, id: u32) -> Option<&NoDoGrafo> {
        self.nos.iter().find(|n| n.id == id)
    }

    pub fn acrescentar(&mut self, no: No, lugar: (f32, f32)) -> u32 {
        let id = self.nos.iter().map(|n| n.id).max().map_or(1, |m| m + 1);
        self.nos.push(NoDoGrafo { id, no, lugar });
        id
    }

    pub fn remover(&mut self, id: u32) {
        self.nos.retain(|n| n.id != id);
        self.ligacoes.retain(|l| l.de != id && l.para != id);
    }

    /// Liga a saída de `de` à entrada de `para`, recusando ciclos.
    pub fn ligar(&mut self, de: u32, para: u32, entrada: usize) -> Result<(), String> {
        if self.no(de).is_none_or(|n| n.no.eh_saida()) {
            return Err("essa saída não existe".into());
        }
        if de == para || self.depende(de, para) {
            return Err("a ligação fecharia um ciclo".into());
        }
        self.desligar(para, entrada);
        self.ligacoes.push(Ligacao { de, para, entrada });
        Ok(())
    }

    pub fn desligar(&mut self, para: u32, entrada: usize) {
        self.ligacoes
            .retain(|l| !(l.para == para && l.entrada == entrada));
    }

    /// `no` usa, direta ou indiretamente, o valor de `alvo`.
    fn depende(&self, no: u32, alvo: u32) -> bool {
        let mut fila = vec![no];
        let mut vistos = HashSet::new();
        while let Some(atual) = fila.pop() {
            for l in self.ligacoes.iter().filter(|l| l.para == atual) {
                if l.de == alvo {
                    return true;
                }
                if vistos.insert(l.de) {
                    fila.push(l.de);
                }
            }
        }
        false
    }

    /// Gera o `.wgsl`. O erro diz qual nó tem o problema.
    pub fn compilar(&self) -> Result<String, String> {
        let superficie = self.saida(|n| *n == No::SaidaSuperficie)?;
        let vertice = self.saida(|n| *n == No::SaidaVertice)?;
        if superficie.is_none() && vertice.is_none() {
            return Err("falta um nó de saída (superfície ou vértice)".into());
        }

        let mut parametros = BTreeMap::new();
        for n in &self.nos {
            let (nome, linha) = match &n.no {
                No::Parametro {
                    nome,
                    padrao,
                    minimo,
                    maximo,
                } => (
                    nome,
                    format!(
                        "//@param {nome}: float = {} [{}..{}]",
                        num(*padrao),
                        num(*minimo),
                        num(maximo.max(*minimo))
                    ),
                ),
                No::ParametroDeCor { nome, padrao } => (
                    nome,
                    format!(
                        "//@param {nome}: cor = ({}, {}, {})",
                        padrao.0, padrao.1, padrao.2
                    ),
                ),
                _ => continue,
            };
            if !nome_valido(nome) {
                return Err(format!(
                    "nome de parâmetro inválido: \"{nome}\" (use letras, números e _)"
                ));
            }
            if parametros
                .insert(nome.clone(), linha.clone())
                .is_some_and(|a| a != linha)
            {
                return Err(format!("dois parâmetros diferentes chamados \"{nome}\""));
            }
        }

        let mut auxiliares = String::new();
        let mut corpo = String::new();

        if let Some(saida) = vertice {
            let mut emissor = Emissor::new(self, true);
            let deslocamento = emissor.entrada(saida, 0)?;
            corpo.push_str("fn vertice(e: EntradaVertice, v: Vertice) -> Vertice {\n");
            corpo.push_str("    var saida = v;\n");
            corpo.push_str(&emissor.linhas);
            if let Some(v) = deslocamento {
                let v = converter(&v, Tipo::Vetor3)?;
                let _ = writeln!(corpo, "    saida.posicao_mundo = v.posicao_mundo + {v};");
            }
            corpo.push_str("    return saida;\n}\n\n");
            auxiliares.push_str(&emissor.funcoes());
        }

        if let Some(saida) = superficie {
            let mut emissor = Emissor::new(self, false);
            let cor = emissor.entrada(saida, 0)?;
            let brilho = emissor.entrada(saida, 1)?;
            let metalico = emissor.entrada(saida, 2)?;
            let rugosidade = emissor.entrada(saida, 3)?;
            let alfa = emissor.entrada(saida, 4)?;
            corpo.push_str("fn superficie(e: Entrada, s: Superficie) -> Superficie {\n");
            corpo.push_str("    var saida = s;\n");
            corpo.push_str(&emissor.linhas);
            if let Some(v) = cor {
                if v.tipo == Tipo::Vetor4 {
                    let _ = writeln!(corpo, "    saida.cor = s.cor * {};", v.expr);
                } else {
                    let v = converter(&v, Tipo::Vetor3)?;
                    let _ = writeln!(
                        corpo,
                        "    saida.cor = vec4<f32>(s.cor.rgb * {v}, s.cor.a);"
                    );
                }
            }
            if let Some(v) = brilho {
                let v = converter(&v, Tipo::Vetor3)?;
                let _ = writeln!(corpo, "    saida.brilho = {v};");
            }
            for (valor, campo) in [(metalico, "metalico"), (rugosidade, "rugosidade")] {
                if let Some(v) = valor {
                    let v = converter(&v, Tipo::Num)?;
                    let _ = writeln!(corpo, "    saida.{campo} = clamp({v}, 0.0, 1.0);");
                }
            }
            if let Some(v) = alfa {
                let v = converter(&v, Tipo::Num)?;
                let _ = writeln!(corpo, "    saida.cor.a = clamp({v}, 0.0, 1.0);");
            }
            corpo.push_str("    return saida;\n}\n");
            // O ruído pode ter saído já para o vértice.
            for funcao in [RUIDO] {
                let nova = emissor.funcoes();
                if nova.contains(funcao) && !auxiliares.contains(funcao) {
                    auxiliares.push_str(&nova);
                }
            }
        }

        let mut codigo = format!("{CABECALHO}\n");
        for linha in parametros.values() {
            codigo.push_str(linha);
            codigo.push('\n');
        }
        codigo.push('\n');
        codigo.push_str(&auxiliares);
        codigo.push_str(&corpo);
        super::shader::conferir(&codigo)?;
        Ok(codigo)
    }

    fn saida(&self, qual: impl Fn(&No) -> bool) -> Result<Option<&NoDoGrafo>, String> {
        let mut achados = self.nos.iter().filter(|n| qual(&n.no));
        let primeiro = achados.next();
        if achados.next().is_some() {
            return Err("há duas saídas do mesmo tipo".into());
        }
        Ok(primeiro)
    }
}

pub fn nome_valido(nome: &str) -> bool {
    nome.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn num(v: f32) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    format!("{v:?}")
}

fn canal(v: u8) -> String {
    num(f32::from(v) / 255.0)
}

/// Uma cor digitada (sRGB) para o espaço linear em que o shader calcula.
fn linear(v: u8) -> String {
    let c = f32::from(v) / 255.0;
    num(if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    })
}

#[derive(Clone)]
struct Valor {
    expr: String,
    tipo: Tipo,
}

fn converter(v: &Valor, para: Tipo) -> Result<String, String> {
    let e = &v.expr;
    Ok(match (v.tipo, para) {
        (a, b) if a == b => e.clone(),
        (Tipo::Num, b) => format!("{}({e})", b.wgsl()),
        (Tipo::Vetor3 | Tipo::Vetor4, Tipo::Vetor2) => format!("{e}.xy"),
        (Tipo::Vetor4, Tipo::Vetor3) => format!("{e}.xyz"),
        (Tipo::Vetor3, Tipo::Vetor4) => format!("vec4<f32>({e}, 1.0)"),
        (_, Tipo::Num) => format!("{e}.x"),
        (Tipo::Vetor2, Tipo::Vetor3) => format!("vec3<f32>({e}, 0.0)"),
        // Só resta o vetor 2 para a cor.
        _ => format!("vec4<f32>({e}, 0.0, 1.0)"),
    })
}

const RUIDO: &str = "fn grafo_ruido(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let h = vec4<f32>(dot(i, vec2<f32>(127.1, 311.7))) + vec4<f32>(0.0, 127.1, 311.7, 438.8);
    let r = fract(sin(h) * 43758.5453);
    return mix(mix(r.x, r.y, u.x), mix(r.z, r.w, u.x), u.y);
}

";

struct Emissor<'a> {
    grafo: &'a Grafo,
    no_vertice: bool,
    prontos: BTreeMap<u32, Valor>,
    abertos: HashSet<u32>,
    linhas: String,
    usa_ruido: bool,
}

impl<'a> Emissor<'a> {
    fn new(grafo: &'a Grafo, no_vertice: bool) -> Self {
        Self {
            grafo,
            no_vertice,
            prontos: BTreeMap::new(),
            abertos: HashSet::new(),
            linhas: String::new(),
            usa_ruido: false,
        }
    }

    fn funcoes(&self) -> String {
        if self.usa_ruido {
            RUIDO.to_string()
        } else {
            String::new()
        }
    }

    /// O que está ligado numa entrada, se houver.
    fn entrada(&mut self, no: &NoDoGrafo, indice: usize) -> Result<Option<Valor>, String> {
        let origem = self
            .grafo
            .ligacoes
            .iter()
            .find(|l| l.para == no.id && l.entrada == indice)
            .map(|l| l.de);
        origem.map(|id| self.valor(id)).transpose()
    }

    fn valor(&mut self, id: u32) -> Result<Valor, String> {
        if let Some(v) = self.prontos.get(&id) {
            return Ok(v.clone());
        }
        let grafo = self.grafo;
        let no = grafo.no(id).ok_or("nó que não existe")?;
        if !self.abertos.insert(id) {
            return Err(format!("ciclo passando por \"{}\"", no.no.nome()));
        }
        let portas = no.no.entradas();
        let mut ligadas = Vec::with_capacity(portas.len());
        for i in 0..portas.len() {
            ligadas.push(self.entrada(no, i)?);
        }
        let (expr, tipo) = self
            .expressao(no, &portas, &ligadas)
            .map_err(|e| format!("{} (nó {id}): {e}", no.no.nome()))?;
        let nome = format!("n{id}");
        let _ = writeln!(self.linhas, "    let {nome}: {} = {expr};", tipo.wgsl());
        let valor = Valor { expr: nome, tipo };
        self.prontos.insert(id, valor.clone());
        self.abertos.remove(&id);
        Ok(valor)
    }

    fn expressao(
        &mut self,
        no: &NoDoGrafo,
        portas: &[Porta],
        ligadas: &[Option<Valor>],
    ) -> Result<(String, Tipo), String> {
        use Tipo::*;
        let vertice = self.no_vertice;
        let so_superficie = || -> Result<(), String> {
            if vertice {
                Err("só existe na saída de superfície".into())
            } else {
                Ok(())
            }
        };
        // Entrada ligada ou o padrão da porta, sem converter.
        let cru = |i: usize| -> Valor {
            ligadas[i].clone().unwrap_or_else(|| {
                let padrao = portas[i].padrao;
                let tipo = if padrao.starts_with("vec2") {
                    Vetor2
                } else if padrao.starts_with("vec3") {
                    Vetor3
                } else {
                    Num
                };
                // `f32(..)` porque o naga recusa número abstrato em certas funções.
                let expr = if tipo == Num {
                    format!("f32({padrao})")
                } else {
                    padrao.to_string()
                };
                Valor { expr, tipo }
            })
        };
        let como = |i: usize, t: Tipo| converter(&cru(i), t);
        // A entrada de UV vazia é a UV da malha.
        let uv = |i: usize| match &ligadas[i] {
            Some(v) => converter(v, Vetor2),
            None => Ok("e.uv".to_string()),
        };
        // Contas entre dois valores: o número solto acompanha o outro lado.
        let comum = |indices: &[usize]| -> Result<(Tipo, Vec<String>), String> {
            let tipo = indices
                .iter()
                .map(|&i| cru(i).tipo)
                .filter(|t| *t != Num)
                .min()
                .unwrap_or(Num);
            let exprs = indices
                .iter()
                .map(|&i| como(i, tipo))
                .collect::<Result<Vec<_>, _>>()?;
            Ok((tipo, exprs))
        };
        let par = |op: &str| -> Result<(String, Tipo), String> {
            let (t, v) = comum(&[0, 1])?;
            Ok((format!("{} {op} {}", v[0], v[1]), t))
        };
        let unaria = |f: &str| {
            let v = cru(0);
            (format!("{f}({})", v.expr), v.tipo)
        };
        let parte = |c: char, minimo: Tipo| -> Result<(String, Tipo), String> {
            let v = cru(0);
            if v.tipo == Num {
                return Ok((v.expr, Num));
            }
            if v.tipo < minimo {
                return Err(format!("o {} não tem a parte {c}", v.tipo.nome()));
            }
            Ok((format!("{}.{c}", v.expr), Num))
        };

        Ok(match &no.no {
            No::Uv => ("e.uv".into(), Vetor2),
            No::Posicao if vertice => ("v.posicao_mundo".into(), Vetor3),
            No::Posicao => ("e.posicao".into(), Vetor3),
            No::Normal => ("e.normal".into(), Vetor3),
            No::Vista if vertice => ("normalize(e.camera - e.posicao_mundo)".into(), Vetor3),
            No::Vista => ("e.vista".into(), Vetor3),
            No::Tempo => ("e.tempo".into(), Num),
            No::Tela => {
                so_superficie()?;
                ("e.tela / max(e.resolucao, vec2<f32>(1.0))".into(), Vetor2)
            }
            No::Vento => ("e.vento".into(), Vetor4),
            No::Numero(v) => (num(*v), Num),
            No::Vetor2(x, y) => (format!("vec2<f32>({}, {})", num(*x), num(*y)), Vetor2),
            No::Vetor3(x, y, z) => (
                format!("vec3<f32>({}, {}, {})", num(*x), num(*y), num(*z)),
                Vetor3,
            ),
            No::Cor(r, g, b, a) => (
                format!(
                    "vec4<f32>({}, {}, {}, {})",
                    linear(*r),
                    linear(*g),
                    linear(*b),
                    canal(*a)
                ),
                Vetor4,
            ),
            No::Parametro { nome, .. } => (nome.clone(), Num),
            No::ParametroDeCor { nome, .. } => (nome.clone(), Vetor3),
            No::Textura => {
                if vertice {
                    return Err("a textura não pode ser lida no vértice".into());
                }
                (format!("textura({})", uv(0)?), Vetor4)
            }
            No::Somar => par("+")?,
            No::Subtrair => par("-")?,
            No::Multiplicar => par("*")?,
            No::Dividir => par("/")?,
            No::Misturar => {
                let (t, v) = comum(&[0, 1])?;
                let peso = como(2, Num)?;
                (format!("mix({}, {}, {}({peso}))", v[0], v[1], t.wgsl()), t)
            }
            No::Minimo => {
                let (t, v) = comum(&[0, 1])?;
                (format!("min({}, {})", v[0], v[1]), t)
            }
            No::Maximo => {
                let (t, v) = comum(&[0, 1])?;
                (format!("max({}, {})", v[0], v[1]), t)
            }
            No::Potencia => {
                let (t, v) = comum(&[0, 1])?;
                (
                    format!("pow(max({}, {}(0.0)), {})", v[0], t.wgsl(), v[1]),
                    t,
                )
            }
            No::Passo => {
                let (t, v) = comum(&[0, 1])?;
                (format!("step({}, {})", v[0], v[1]), t)
            }
            No::DegrauSuave => {
                let (t, v) = comum(&[0, 1, 2])?;
                (format!("smoothstep({}, {}, {})", v[0], v[1], v[2]), t)
            }
            No::Seno => unaria("sin"),
            No::Fracao => unaria("fract"),
            No::Piso => unaria("floor"),
            No::Saturar => unaria("saturate"),
            No::UmMenos => {
                let v = cru(0);
                (format!("{}(1.0) - {}", v.tipo.wgsl(), v.expr), v.tipo)
            }
            No::Comprimento => (format!("length({})", cru(0).expr), Num),
            No::Normalizar => {
                let v = cru(0);
                if v.tipo == Num {
                    return Err("precisa de um vetor".into());
                }
                (format!("normalize({})", v.expr), v.tipo)
            }
            No::Produto => {
                let (t, v) = comum(&[0, 1])?;
                if t == Num {
                    (format!("{} * {}", v[0], v[1]), Num)
                } else {
                    (format!("dot({}, {})", v[0], v[1]), Num)
                }
            }
            No::ParteX => parte('x', Vetor2)?,
            No::ParteY => parte('y', Vetor2)?,
            No::ParteZ => parte('z', Vetor3)?,
            No::ParteW => parte('w', Vetor4)?,
            No::Juntar2 => (
                format!("vec2<f32>({}, {})", como(0, Num)?, como(1, Num)?),
                Vetor2,
            ),
            No::Juntar3 => (
                format!(
                    "vec3<f32>({}, {}, {})",
                    como(0, Num)?,
                    como(1, Num)?,
                    como(2, Num)?
                ),
                Vetor3,
            ),
            No::Juntar4 => (
                format!(
                    "vec4<f32>({}, {}, {}, {})",
                    como(0, Num)?,
                    como(1, Num)?,
                    como(2, Num)?,
                    como(3, Num)?
                ),
                Vetor4,
            ),
            No::Ruido => {
                let (uv, escala) = (uv(0)?, como(1, Num)?);
                self.usa_ruido = true;
                (format!("grafo_ruido({uv} * {escala})"), Num)
            }
            No::Xadrez => {
                let (uv, escala) = (uv(0)?, como(1, Num)?);
                (
                    format!("abs((floor(({uv}).x * {escala}) + floor(({uv}).y * {escala})) % 2.0)"),
                    Num,
                )
            }
            No::Fresnel => {
                let forca = como(0, Num)?;
                let vista = if vertice {
                    "normalize(e.camera - e.posicao_mundo)"
                } else {
                    "e.vista"
                };
                (
                    format!("pow(1.0 - saturate(dot(e.normal, {vista})), {forca})"),
                    Num,
                )
            }
            No::Pixelar => {
                let (uv, blocos) = (uv(0)?, como(1, Num)?);
                (
                    format!("floor({uv} * max({blocos}, 1.0)) / max({blocos}, 1.0)"),
                    Vetor2,
                )
            }
            No::Quantizar => {
                let x = cru(0);
                let degraus = como(1, Num)?;
                (
                    format!(
                        "floor({} * max({degraus}, 1.0)) / max({degraus}, 1.0)",
                        x.expr
                    ),
                    x.tipo,
                )
            }
            No::Rolar => (
                format!("{} + {} * e.tempo", uv(0)?, como(1, Vetor2)?),
                Vetor2,
            ),
            No::SaidaSuperficie | No::SaidaVertice => return Err("a saída não se liga".into()),
        })
    }
}

/// `shaders/x.grafo.ron` → `shaders/x.wgsl`.
pub fn wgsl_do_grafo(grafo: &Path) -> Option<PathBuf> {
    let nome = grafo.file_name()?.to_str()?.strip_suffix(SUFIXO)?;
    Some(grafo.with_file_name(format!("{nome}.wgsl")))
}

/// Grava o `.wgsl` de um grafo, sem pisar num arquivo escrito à mão.
/// Devolve `true` se o conteúdo mudou.
pub fn gravar_wgsl(grafo: &Path, codigo: &str) -> Result<bool, String> {
    let destino = wgsl_do_grafo(grafo).ok_or("o grafo precisa terminar em .grafo.ron")?;
    match std::fs::read_to_string(&destino) {
        Ok(atual) if atual == codigo => return Ok(false),
        Ok(atual) if !atual.starts_with(CABECALHO) => {
            return Err(format!(
                "{} foi escrito à mão e não será sobrescrito",
                destino.display()
            ));
        }
        _ => {}
    }
    std::fs::write(&destino, codigo).map_err(|e| e.to_string())?;
    crate::vigia::anotar(&destino);
    Ok(true)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn saida_com(no: No, entrada: usize) -> Grafo {
        let mut g = Grafo::default();
        let de = g.acrescentar(no, (0.0, 0.0));
        let para = g.acrescentar(No::SaidaSuperficie, (1.0, 0.0));
        g.ligar(de, para, entrada).unwrap();
        g
    }

    #[test]
    fn grafo_novo_compila_e_volta_do_arquivo() {
        let g = Grafo::novo();
        let codigo = g.compilar().unwrap();
        assert!(codigo.starts_with(CABECALHO));
        assert!(codigo.contains("textura(e.uv)"), "{codigo}");
        assert_eq!(Grafo::interpretar(&g.serializar().unwrap()).unwrap(), g);
    }

    #[test]
    fn o_grafo_do_painel_projeto_e_o_mesmo() {
        let pasta = std::env::temp_dir().join(format!("chronos-novo-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let projeto = crate::projeto::Projeto {
            raiz: pasta.clone(),
        };
        let caminho = projeto
            .criar(&pasta, crate::projeto::Item::Grafo, "a")
            .unwrap();
        assert!(caminho.ends_with("a.grafo.ron"));
        assert_eq!(
            crate::projeto::Item::de(&caminho),
            Some(crate::projeto::Item::Grafo)
        );
        let texto = std::fs::read_to_string(&caminho).unwrap();
        assert_eq!(Grafo::interpretar(&texto).unwrap(), Grafo::novo());
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn todo_no_compila_sozinho() {
        for (_, nos) in No::catalogo() {
            for no in nos.into_iter().filter(|n| !n.eh_saida()) {
                let nome = no.nome();
                let entrada = if matches!(no, No::Posicao | No::Normal | No::Vista) {
                    1
                } else {
                    0
                };
                let r = saida_com(no, entrada).compilar();
                assert!(r.is_ok(), "{nome}: {r:?}");
            }
        }
    }

    #[test]
    fn parametros_viram_anotacoes() {
        let g = saida_com(
            No::Parametro {
                nome: "forca".into(),
                padrao: 0.25,
                minimo: 0.0,
                maximo: 2.0,
            },
            3,
        );
        let codigo = g.compilar().unwrap();
        assert!(
            codigo.contains("//@param forca: float = 0.25 [0.0..2.0]"),
            "{codigo}"
        );
        let ruim = saida_com(
            No::Parametro {
                nome: "2 x".into(),
                padrao: 0.0,
                minimo: 0.0,
                maximo: 1.0,
            },
            3,
        );
        assert!(ruim.compilar().is_err());
    }

    #[test]
    fn vertice_desloca_e_recusa_textura() {
        let mut g = Grafo::default();
        let ruido = g.acrescentar(No::Ruido, (0.0, 0.0));
        let saida = g.acrescentar(No::SaidaVertice, (1.0, 0.0));
        g.ligar(ruido, saida, 0).unwrap();
        let codigo = g.compilar().unwrap();
        assert!(
            codigo.contains("saida.posicao_mundo = v.posicao_mundo"),
            "{codigo}"
        );
        assert!(codigo.contains("fn grafo_ruido"));

        let textura = g.acrescentar(No::Textura, (0.0, 0.0));
        g.ligar(textura, saida, 0).unwrap();
        assert!(g.compilar().unwrap_err().contains("vértice"));

        // O ruído nas duas saídas declara a função uma vez só.
        g.ligar(ruido, saida, 0).unwrap();
        let superficie = g.acrescentar(No::SaidaSuperficie, (1.0, 1.0));
        g.ligar(ruido, superficie, 0).unwrap();
        let codigo = g.compilar().unwrap();
        assert_eq!(codigo.matches("fn grafo_ruido").count(), 1);
    }

    #[test]
    fn ciclo_e_recusado() {
        let mut g = Grafo::default();
        let a = g.acrescentar(No::Somar, (0.0, 0.0));
        let b = g.acrescentar(No::Somar, (0.0, 0.0));
        g.ligar(a, b, 0).unwrap();
        assert!(g.ligar(b, a, 0).is_err());
        assert!(g.ligar(a, a, 1).is_err());
        g.remover(a);
        assert!(g.ligacoes.is_empty());
    }

    #[test]
    fn nao_sobrescreve_shader_escrito_a_mao() {
        let pasta = std::env::temp_dir().join(format!("chronos-grafo-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let grafo = pasta.join("a.grafo.ron");
        std::fs::write(pasta.join("a.wgsl"), "// meu\n").unwrap();
        assert!(gravar_wgsl(&grafo, "// outro\n").is_err());
        std::fs::remove_file(pasta.join("a.wgsl")).unwrap();
        let codigo = Grafo::novo().compilar().unwrap();
        assert!(gravar_wgsl(&grafo, &codigo).unwrap());
        assert!(!gravar_wgsl(&grafo, &codigo).unwrap());
        std::fs::remove_dir_all(&pasta).unwrap();
    }
}
