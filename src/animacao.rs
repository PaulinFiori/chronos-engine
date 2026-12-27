//! Animações dos modelos. No Play a engine conta o tempo de cada uma no passo de
//! 60 Hz e só posiciona o modelo nesse ponto: a escala do tempo, a pausa e o
//! "Quadro" valem sozinhos, e um evento cai sempre no mesmo quadro.

mod maquina;
mod posar;
mod propria;
mod raiz;

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    cena::{NaCena, Tipo},
    console::Console,
    fisica::Mundo,
    jogo::{FimDoPasso, Jogo, Passo},
    scripts::{Entrada, Pedido, Scripts},
};

pub use maquina::{CamadaDeOsso, Condicao, DA_ENGINE, Mistura, Operador, Parametros, Transicao};
use posar::{Grafos, posar, seguir_ossos};
pub use posar::{MAXIMO_DE_CAMADAS, NoLugar, NoOsso, ossos_de};
pub use propria::{Chave, Propria, Valores};
pub use raiz::Trilho;

/// Quadros por segundo em que os eventos são marcados.
pub const QUADROS: f64 = 60.0;
/// Folga para o acúmulo de `1/60` não perder um quadro.
const FOLGA: f64 = 1e-3;
/// Uma velocidade absurda não pode travar o jogo processando quadros.
const MAXIMO_POR_PASSO: i64 = 600;

/// Como o objeto usa as animações do modelo.
#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Animacao {
    /// A que toca quando o Play começa.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inicial: Option<String>,
    /// Segundos de mistura entre uma animação e outra.
    pub transicao: f32,
    /// Ignora a escala do tempo (o jogador durante a câmera lenta).
    pub tempo_real: bool,
    /// Ajustes por animação, pelo nome.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub clipes: BTreeMap<String, Clipe>,
    /// Animações do editor (quadros-chave), pelo nome.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub proprias: BTreeMap<String, Propria>,
    /// Animações de folha de sprites (quadros da imagem), pelo nome.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub quadros: BTreeMap<String, FolhaDeQuadros>,
    /// Misturas por valor, pelo nome: valem como animações.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub misturas: BTreeMap<String, Mistura>,
    /// Quando trocar de uma animação para outra, sem script.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub transicoes: Vec<Transicao>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub camadas: Vec<CamadaDeOsso>,
    /// O quanto a raiz anda na animação move o objeto.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub movimento_da_raiz: bool,
    /// Onde cada estado foi posto no painel Animador.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub posicoes: BTreeMap<String, (f32, f32)>,
}

impl Default for Animacao {
    fn default() -> Self {
        Self {
            inicial: None,
            transicao: 0.15,
            tempo_real: false,
            clipes: BTreeMap::new(),
            proprias: BTreeMap::new(),
            quadros: BTreeMap::new(),
            misturas: BTreeMap::new(),
            transicoes: Vec::new(),
            camadas: Vec::new(),
            movimento_da_raiz: false,
            posicoes: BTreeMap::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Clipe {
    pub repetir: bool,
    pub velocidade: f32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub eventos: Vec<Marca>,
}

impl Default for Clipe {
    fn default() -> Self {
        Self {
            repetir: true,
            velocidade: 1.0,
            eventos: Vec::new(),
        }
    }
}

/// Um evento num ponto da animação. Com `ate`, é uma janela: avisa ao abrir e
/// ao fechar (`nome:fim`), mesmo que a animação seja interrompida.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Marca {
    pub nome: String,
    pub quadro: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ate: Option<u32>,
}

/// Uma animação de folha de sprites: percorre quadros da imagem no ritmo dado.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct FolhaDeQuadros {
    /// Primeiro quadro na folha (começando em 0).
    pub inicio: u32,
    /// Último quadro na folha (inclusive).
    pub fim: u32,
    /// Sequência explícita de quadros; se preenchida, substitui `inicio..=fim`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lista: Vec<u32>,
    /// Quadros por segundo.
    pub fps: f32,
}

impl Default for FolhaDeQuadros {
    fn default() -> Self {
        Self {
            inicio: 0,
            fim: 3,
            lista: Vec::new(),
            fps: 8.0,
        }
    }
}

impl FolhaDeQuadros {
    pub fn sequencia(&self) -> Vec<u32> {
        if !self.lista.is_empty() {
            return self.lista.clone();
        }
        if self.inicio <= self.fim {
            (self.inicio..=self.fim).collect()
        } else {
            (self.fim..=self.inicio).rev().collect()
        }
    }

    pub fn duracao(&self) -> f32 {
        let qtd = self.sequencia().len().max(1) as f32;
        (qtd / self.fps.max(0.1)).max(1.0 / QUADROS as f32)
    }

    pub fn quadro_em(&self, segundos: f32, repetir: bool) -> u32 {
        let seq = self.sequencia();
        if seq.is_empty() {
            return 0;
        }
        let passo = (segundos.max(0.0) * self.fps.max(0.1)).floor() as usize;
        let idx = if repetir {
            passo % seq.len()
        } else {
            passo.min(seq.len() - 1)
        };
        seq[idx]
    }
}

impl Animacao {
    /// As do arquivo do modelo (nenhuma sem modelo), as do editor e as de folha de sprites.
    pub fn lista(&self, do_modelo: &[DoModelo]) -> Vec<DoModelo> {
        let proprias = self.proprias.iter().map(|(nome, p)| DoModelo {
            nome: nome.clone(),
            duracao: p.duracao.max(1.0 / QUADROS as f32),
        });
        let quadros = self.quadros.iter().map(|(nome, q)| DoModelo {
            nome: nome.clone(),
            duracao: q.duracao(),
        });
        do_modelo
            .iter()
            .cloned()
            .chain(proprias)
            .chain(quadros)
            .collect()
    }

    /// Os nomes que se podem tocar: animações e misturas.
    pub fn estados(&self, do_modelo: &[DoModelo]) -> Vec<String> {
        let lista = self.lista(do_modelo).into_iter().map(|c| c.nome);
        lista.chain(self.misturas.keys().cloned()).collect()
    }

    /// Com o que começa quem ganha o componente sem ter modelo.
    pub fn com_primeira() -> Self {
        let nome = "animação".to_string();
        Self {
            inicial: Some(nome.clone()),
            proprias: [(nome, Propria::pulando())].into(),
            ..Default::default()
        }
    }

    /// Com o que começa um Sprite que ganha o componente Animação.
    pub fn com_folha() -> Self {
        let nome = "parado".to_string();
        Self {
            inicial: Some(nome.clone()),
            quadros: [(nome, FolhaDeQuadros::default())].into(),
            ..Default::default()
        }
    }

    /// Troca o nome de uma animação do editor ou mistura, e quem a usa.
    pub fn renomear(&mut self, de: &str, para: &str) {
        let trocar = |nome: &mut String| {
            if nome == de {
                *nome = para.to_string();
            }
        };
        if let Some(p) = self.proprias.remove(de) {
            self.proprias.insert(para.to_string(), p);
        }
        if let Some(q) = self.quadros.remove(de) {
            self.quadros.insert(para.to_string(), q);
        }
        if let Some(m) = self.misturas.remove(de) {
            self.misturas.insert(para.to_string(), m);
        }
        if let Some(c) = self.clipes.remove(de) {
            self.clipes.insert(para.to_string(), c);
        }
        if let Some(p) = self.posicoes.remove(de) {
            self.posicoes.insert(para.to_string(), p);
        }
        self.inicial.iter_mut().for_each(&trocar);
        for (_, clipe) in self.misturas.values_mut().flat_map(|m| &mut m.pontos) {
            trocar(clipe);
        }
        let das_camadas = self.camadas.iter_mut().flat_map(|c| &mut c.transicoes);
        for t in self.transicoes.iter_mut().chain(das_camadas) {
            trocar(&mut t.de);
            trocar(&mut t.para);
        }
    }

    /// Um nome que nenhuma animação nem mistura usa.
    pub fn nome_livre(&self, do_modelo: &[DoModelo], base: &str) -> String {
        let usados = self.estados(do_modelo);
        (1..)
            .map(|n| match n {
                1 => base.to_string(),
                n => format!("{base} {n}"),
            })
            .find(|nome| !usados.contains(nome))
            .unwrap_or_default()
    }

    /// Os eventos que as marcas emitem, para a aba Eventos.
    pub fn eventos(&self) -> Vec<String> {
        let mut nomes = Vec::new();
        for marca in self.clipes.values().flat_map(|c| &c.eventos) {
            let fim = marca.ate.map(|_| format!("{}:fim", marca.nome));
            for nome in std::iter::once(marca.nome.clone()).chain(fim) {
                if !nomes.contains(&nome) {
                    nomes.push(nome);
                }
            }
        }
        nomes
    }
}

/// Uma animação do arquivo do modelo.
#[derive(Debug, Clone, PartialEq)]
pub struct DoModelo {
    pub nome: String,
    /// Em segundos.
    pub duracao: f32,
}

/// Quantos quadros a animação tem.
pub fn quadros_de(duracao: f32) -> i64 {
    ((f64::from(duracao) * QUADROS).round() as i64).max(1)
}

/// As animações de cada modelo já carregado, pelo arquivo.
#[derive(Resource, Default)]
pub struct Clipes(pub HashMap<String, Arc<Vec<DoModelo>>>);

/// O que um script pediu.
#[derive(Debug, Clone, PartialEq)]
pub enum Comando {
    /// `animar` e, com `reiniciar`, `reiniciar_animacao`.
    Animar {
        nome: String,
        reiniciar: bool,
        transicao: Option<f32>,
        velocidade: Option<f32>,
        repetir: Option<bool>,
    },
    Parar,
    /// O mesmo numa camada, pelo nome dela.
    Camada(String, Box<Comando>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Aviso {
    /// Uma marca; o fim de uma janela vem como `nome:fim`.
    Marca(String),
    /// Uma animação que não repete chegou ao fim.
    Terminou(String),
}

/// Uma animação em andamento.
#[derive(Debug, Clone)]
struct Camada {
    nome: String,
    /// Posição na lista; na mistura, a do primeiro ponto (marca a duração).
    indice: usize,
    /// (valor, posição na lista) de cada ponto, se é uma mistura.
    mistura: Vec<(f32, usize)>,
    /// O valor de agora do parâmetro da mistura.
    valor: f32,
    /// Segundos desde o começo, sem dar a volta.
    tempo: f64,
    /// O último quadro cujos eventos já saíram.
    feito: i64,
    /// Pedidos do script; sem eles vale o do Inspetor.
    velocidade: Option<f32>,
    repetir: Option<bool>,
    /// Quanto ainda pesa na mistura, depois de substituída.
    peso: f32,
    queda: f32,
    abertas: Vec<String>,
}

impl Camada {
    fn ajustes(&self, animacao: &Animacao) -> (bool, f32) {
        let clipe = animacao.clipes.get(&self.nome);
        (
            self.repetir
                .unwrap_or_else(|| clipe.is_none_or(|c| c.repetir)),
            self.velocidade
                .unwrap_or_else(|| clipe.map_or(1.0, |c| c.velocidade))
                .max(0.0),
        )
    }

    /// As animações que esta camada mostra: (posição, peso).
    fn membros(&self) -> Vec<(usize, f32)> {
        if self.mistura.is_empty() {
            return vec![(self.indice, 1.0)];
        }
        let valores: Vec<f32> = self.mistura.iter().map(|p| p.0).collect();
        maquina::pesos(&valores, self.valor)
            .into_iter()
            .map(|(i, peso)| (self.mistura[i].1, peso))
            .collect()
    }

    /// Quanto o relógio anda por segundo. Na mistura as animações seguem juntas:
    /// a volta dura a média das que aparecem.
    fn ritmo(&self, clipes: &[DoModelo]) -> f32 {
        if self.mistura.is_empty() {
            return 1.0;
        }
        let media: f32 = self
            .membros()
            .iter()
            .filter_map(|(i, peso)| clipes.get(*i).map(|c| c.duracao * peso))
            .sum();
        match clipes.get(self.indice) {
            Some(c) if media > 0.0 => c.duracao / media,
            _ => 1.0,
        }
    }

    /// O ponto do clipe a mostrar, em segundos.
    fn ponto(&self, animacao: &Animacao, duracao: f32) -> f32 {
        if self.ajustes(animacao).0 {
            let volta = quadros_de(duracao) as f64 / QUADROS;
            (self.tempo % volta).min(f64::from(duracao)) as f32
        } else {
            self.tempo.min(f64::from(duracao)) as f32
        }
    }

    fn fechar_tudo(&mut self, avisos: &mut Vec<Aviso>) {
        for nome in self.abertas.drain(..) {
            avisos.push(Aviso::Marca(format!("{nome}:fim")));
        }
    }

    /// Emite o que há nos quadros que o tempo alcançou.
    fn emitir(&mut self, animacao: &Animacao, duracao: f32, avisos: &mut Vec<Aviso>) {
        let (repete, _) = self.ajustes(animacao);
        let total = quadros_de(duracao);
        let mut alvo = (self.tempo * QUADROS + FOLGA).floor() as i64;
        if !repete {
            alvo = alvo.min(total);
        }
        let primeiro = (self.feito + 1).max(alvo - MAXIMO_POR_PASSO);
        let marcas = animacao
            .clipes
            .get(&self.nome)
            .map_or(&[][..], |c| &c.eventos);
        for quadro in primeiro..=alvo {
            let local = if repete { quadro % total } else { quadro };
            let ultimo = if repete { total - 1 } else { total };
            let limites = |m: &Marca| {
                let abre = i64::from(m.quadro).min(ultimo);
                let fecha = m.ate.map(|a| i64::from(a).min(total).max(abre + 1));
                (abre, fecha)
            };
            // Fecha antes de abrir, para uma janela que encosta na outra.
            for marca in marcas {
                let fecha = limites(marca).1;
                let na_volta = repete && quadro > 0 && local == 0 && fecha == Some(total);
                if (fecha == Some(local) || na_volta)
                    && let Some(i) = self.abertas.iter().position(|n| *n == marca.nome)
                {
                    self.abertas.remove(i);
                    avisos.push(Aviso::Marca(format!("{}:fim", marca.nome)));
                }
            }
            for marca in marcas {
                let (abre, fecha) = limites(marca);
                if local == abre {
                    avisos.push(Aviso::Marca(marca.nome.clone()));
                    if fecha.is_some() {
                        self.abertas.push(marca.nome.clone());
                    }
                }
            }
            if !repete && quadro == total {
                self.fechar_tudo(avisos);
                avisos.push(Aviso::Terminou(self.nome.clone()));
            }
        }
        self.feito = self.feito.max(alvo);
    }
}

/// Um pedaço da pose: que animação, onde nela e com que peso.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parte {
    /// `None` é a base.
    pub camada: Option<usize>,
    pub indice: usize,
    pub segundos: f32,
    /// Segundos sem dar a volta.
    pub total: f32,
    pub repete: bool,
    pub peso: f32,
}

/// O que um objeto está tocando no Play.
#[derive(Debug, Default)]
pub struct Tocador {
    atual: Option<Camada>,
    saindo: Vec<Camada>,
    /// Pedidos que esperam o modelo carregar.
    fila: Vec<Comando>,
    iniciado: bool,
    parado: bool,
    /// Um tocador por camada de osso, na ordem do componente.
    camadas: Vec<Tocador>,
    /// Quanto a camada aparece, de 0 a 1.
    nivel: f32,
    desligando: bool,
    /// Segundos para a camada sumir.
    queda: f32,
}

impl Tocador {
    fn comecar(
        &mut self,
        comando: Comando,
        animacao: &Animacao,
        clipes: &[DoModelo],
        avisos: &mut Vec<Aviso>,
    ) -> Result<(), String> {
        let (nome, reiniciar, transicao, velocidade, repetir) = match comando {
            Comando::Animar {
                nome,
                reiniciar,
                transicao,
                velocidade,
                repetir,
            } => (nome, reiniciar, transicao, velocidade, repetir),
            Comando::Parar => {
                if let Some(atual) = &mut self.atual {
                    atual.fechar_tudo(avisos);
                    self.parado = true;
                }
                return Ok(());
            }
            Comando::Camada(camada, comando) => {
                let i = animacao
                    .camadas
                    .iter()
                    .position(|c| c.nome == camada)
                    .ok_or_else(|| format!("não há a camada \"{camada}\""))?;
                self.camadas.resize_with(animacao.camadas.len(), default);
                let dela = &mut self.camadas[i];
                if *comando == Comando::Parar {
                    dela.desligar(animacao.transicao, avisos);
                    return Ok(());
                }
                if dela.atual.is_none() || dela.desligando {
                    // Uma camada que estava apagada começa do zero.
                    if dela.nivel <= 0.0 {
                        *dela = Tocador::default();
                    }
                    dela.desligando = false;
                    dela.queda = animacao.transicao;
                    if animacao.transicao <= 0.0 {
                        dela.nivel = 1.0;
                    }
                }
                return dela.comecar(*comando, animacao, clipes, avisos);
            }
        };
        let posicao = |nome: &str| clipes.iter().position(|c| c.nome == nome);
        let mut mistura = Vec::new();
        let indice = match posicao(&nome) {
            Some(indice) => indice,
            None => {
                let definida = animacao
                    .misturas
                    .get(&nome)
                    .ok_or_else(|| format!("não há a animação \"{nome}\""))?;
                for (valor, clipe) in &definida.pontos {
                    let i = posicao(clipe).ok_or_else(|| {
                        format!("a mistura \"{nome}\" usa \"{clipe}\", que não existe")
                    })?;
                    mistura.push((*valor, i));
                }
                mistura
                    .first()
                    .ok_or_else(|| format!("a mistura \"{nome}\" está vazia"))?
                    .1
            }
        };
        let duracao = clipes[indice].duracao;
        // Pedir de novo a que já toca só ajusta, sem recomeçar.
        if let Some(atual) = self
            .atual
            .as_mut()
            .filter(|a| a.nome == nome && !reiniciar && !self.parado)
        {
            let repetia = atual.ajustes(animacao).0;
            atual.velocidade = velocidade.or(atual.velocidade);
            atual.repetir = repetir.or(atual.repetir);
            if repetia && !atual.ajustes(animacao).0 {
                // Deixou de repetir: termina a volta em que está.
                atual.tempo %= quadros_de(duracao) as f64 / QUADROS;
                atual.feito = (atual.tempo * QUADROS + FOLGA).floor() as i64;
            }
            return Ok(());
        }
        let segundos = transicao.unwrap_or(animacao.transicao);
        if let Some(mut anterior) = self.atual.take() {
            anterior.fechar_tudo(avisos);
            // Um modelo não mistura uma animação com ela mesma.
            if segundos > 0.0 && anterior.nome != nome {
                anterior.peso = 1.0;
                anterior.queda = 1.0 / segundos;
                self.saindo.push(anterior);
            } else if segundos <= 0.0 {
                self.saindo.clear();
            }
        }
        self.saindo.retain(|c| c.nome != nome);
        self.parado = false;
        let mut camada = Camada {
            nome,
            indice,
            mistura,
            valor: 0.0,
            tempo: 0.0,
            feito: -1,
            velocidade,
            repetir,
            peso: 1.0,
            queda: 0.0,
            abertas: Vec::new(),
        };
        camada.emitir(animacao, duracao, avisos);
        self.atual = Some(camada);
        Ok(())
    }

    /// Apaga a camada aos poucos.
    fn desligar(&mut self, segundos: f32, avisos: &mut Vec<Aviso>) {
        if let Some(atual) = &mut self.atual {
            atual.fechar_tudo(avisos);
            self.desligando = true;
            self.queda = segundos;
        }
    }

    /// Toca a inicial, na primeira vez que o modelo está carregado.
    fn iniciar(&mut self, animacao: &Animacao, clipes: &[DoModelo], avisos: &mut Vec<Aviso>) {
        self.iniciado = true;
        self.camadas.resize_with(animacao.camadas.len(), default);
        if let Some(nome) = &animacao.inicial {
            let comando = Comando::Animar {
                nome: nome.clone(),
                reiniciar: true,
                transicao: Some(0.0),
                velocidade: None,
                repetir: None,
            };
            // Um modelo trocado pode não ter mais a animação escolhida.
            let _ = self.comecar(comando, animacao, clipes, avisos);
        }
    }

    /// Passa o tempo de um quadro do jogo.
    fn avancar(
        &mut self,
        dt: f32,
        animacao: &Animacao,
        clipes: &[DoModelo],
        avisos: &mut Vec<Aviso>,
    ) {
        for camada in &mut self.saindo {
            camada.tempo += f64::from(dt * camada.ajustes(animacao).1 * camada.ritmo(clipes));
            camada.peso -= camada.queda * dt;
        }
        self.saindo.retain(|c| c.peso > 1e-4);
        for camada in &mut self.camadas {
            if camada.atual.is_none() {
                continue;
            }
            camada.avancar(dt, animacao, clipes, avisos);
            let passo = if camada.queda > 0.0 {
                dt / camada.queda
            } else {
                1.0
            };
            if camada.desligando {
                camada.nivel -= passo;
                if camada.nivel <= 1e-4 {
                    *camada = Tocador::default();
                }
            } else {
                camada.nivel = (camada.nivel + passo).min(1.0);
                // Numa camada, o que não repete some ao acabar.
                if camada.terminou(clipes)
                    && camada
                        .atual
                        .as_ref()
                        .is_some_and(|a| !a.ajustes(animacao).0)
                {
                    camada.desligar(animacao.transicao, avisos);
                }
            }
        }
        let Some(atual) = self.atual.as_mut().filter(|_| !self.parado) else {
            return;
        };
        let Some(clipe) = clipes.get(atual.indice) else {
            return;
        };
        atual.tempo += f64::from(dt * atual.ajustes(animacao).1 * atual.ritmo(clipes));
        atual.emitir(animacao, clipe.duracao, avisos);
    }

    /// A animação atual chegou ao fim (a que repete, ao fim da primeira volta).
    fn terminou(&self, clipes: &[DoModelo]) -> bool {
        let Some(atual) = &self.atual else {
            return true;
        };
        let Some(clipe) = clipes.get(atual.indice) else {
            return false;
        };
        atual.tempo * QUADROS + FOLGA >= quadros_de(clipe.duracao) as f64
    }

    /// Dá às misturas o valor de agora e segue as transições do Animador.
    fn decidir(
        &mut self,
        animacao: &Animacao,
        clipes: &[DoModelo],
        valores: &Parametros,
        avisos: &mut Vec<Aviso>,
    ) -> Result<(), String> {
        self.valorar(animacao, valores);
        for camada in &mut self.camadas {
            camada.valorar(animacao, valores);
        }
        if let Some(t) = self.proxima(&animacao.transicoes, clipes, valores)
            && !t.para.is_empty()
        {
            let comando = comando_da(t);
            self.comecar(comando, animacao, clipes, avisos)?;
            self.valorar(animacao, valores);
        }
        self.camadas.resize_with(animacao.camadas.len(), default);
        for (i, camada) in animacao.camadas.iter().enumerate() {
            let dela = &self.camadas[i];
            let Some(t) = dela.proxima(&camada.transicoes, clipes, valores) else {
                continue;
            };
            let comando = if t.para.is_empty() {
                Comando::Parar
            } else {
                comando_da(t)
            };
            let comando = Comando::Camada(camada.nome.clone(), Box::new(comando));
            self.comecar(comando, animacao, clipes, avisos)?;
            self.camadas[i].valorar(animacao, valores);
        }
        Ok(())
    }

    fn proxima<'a>(
        &self,
        transicoes: &'a [Transicao],
        clipes: &[DoModelo],
        valores: &Parametros,
    ) -> Option<&'a Transicao> {
        let ligada = !self.desligando;
        let atual = self.atual.as_ref().filter(|_| ligada);
        let nome = atual.map_or("", |a| a.nome.as_str());
        let terminou = atual.is_none() || self.terminou(clipes);
        transicoes.iter().find(|t| {
            // Desligar o que já está desligado não é uma troca.
            !(t.para.is_empty() && atual.is_none()) && t.vale(nome, terminou, valores)
        })
    }

    fn valorar(&mut self, animacao: &Animacao, valores: &Parametros) {
        for camada in self.atual.iter_mut().chain(&mut self.saindo) {
            if let Some(mistura) = animacao.misturas.get(&camada.nome) {
                camada.valor = valores.valor(&mistura.parametro);
            }
        }
    }

    /// As partes da base. Os pesos somam 1.
    fn base(&self, animacao: &Animacao, clipes: &[DoModelo]) -> Vec<Parte> {
        let mut resta = 1.0;
        let mut partes: Vec<Parte> = Vec::new();
        let mut juntar = |camada: &Camada, peso: f32| {
            let Some(referencia) = clipes.get(camada.indice) else {
                return;
            };
            let repete = camada.ajustes(animacao).0;
            for (indice, parte) in camada.membros() {
                let Some(clipe) = clipes.get(indice) else {
                    continue;
                };
                let (segundos, total) = if camada.mistura.is_empty() {
                    (camada.ponto(animacao, clipe.duracao), camada.tempo as f32)
                } else {
                    let fase = camada.ponto(animacao, referencia.duracao) / referencia.duracao;
                    let total = camada.tempo as f32 / referencia.duracao * clipe.duracao;
                    (fase * clipe.duracao, total)
                };
                let nova = Parte {
                    camada: None,
                    indice,
                    segundos,
                    total,
                    repete,
                    peso: peso * parte,
                };
                // Um modelo toca cada animação uma vez: os pesos se somam.
                match partes.iter_mut().find(|p| p.indice == indice) {
                    Some(p) => p.peso += nova.peso,
                    None => partes.push(nova),
                }
            }
        };
        for camada in self.saindo.iter().rev() {
            let peso = camada.peso * resta;
            resta -= peso;
            juntar(camada, peso);
        }
        if let Some(atual) = &self.atual {
            juntar(atual, resta);
        }
        partes
    }

    /// Tudo o que aparece agora, a base e as camadas.
    pub fn partes(&self, animacao: &Animacao, clipes: &[DoModelo]) -> Vec<Parte> {
        let mut partes = self.base(animacao, clipes);
        for (i, (camada, definida)) in self.camadas.iter().zip(&animacao.camadas).enumerate() {
            // A camada é a fração `f` do resultado nos ossos dela: o peso que dá
            // isso contra a base, que soma 1, é f / (1 - f).
            let f = (camada.nivel * definida.peso).clamp(0.0, 0.999);
            if f <= 0.0 {
                continue;
            }
            for mut parte in camada.base(animacao, clipes) {
                parte.camada = Some(i);
                parte.peso *= f / (1.0 - f);
                partes.push(parte);
            }
        }
        partes
    }

    /// (animação, segundos, peso) da base.
    #[cfg(test)]
    pub fn pose(&self, animacao: &Animacao, clipes: &[DoModelo]) -> Vec<(usize, f32, f32)> {
        let base = self.base(animacao, clipes).into_iter();
        base.map(|p| (p.indice, p.segundos, p.peso)).collect()
    }

    /// O nome e o quadro da que está tocando, para `obj.animacao`.
    pub fn tocando(&self, clipes: &[DoModelo]) -> (String, i64) {
        let Some(atual) = self.atual.as_ref().filter(|_| !self.parado) else {
            return Default::default();
        };
        let total = clipes
            .get(atual.indice)
            .map_or(1, |c| quadros_de(c.duracao));
        let quadro = atual.feito.max(0);
        // Quem repete conta de novo a cada volta.
        let quadro = if quadro > total {
            quadro % total
        } else {
            quadro
        };
        (atual.nome.clone(), quadro)
    }
}

fn comando_da(t: &Transicao) -> Comando {
    Comando::Animar {
        nome: t.para.clone(),
        reiniciar: true,
        transicao: t.duracao,
        velocidade: None,
        repetir: None,
    }
}

/// O que o Play guarda de cada objeto além do que toca.
#[derive(Debug, Default)]
struct Antes {
    /// Onde estava no passo anterior, para medir a velocidade.
    posicao: Option<Vec3>,
    velocidade: f32,
    vertical: f32,
    /// O que as quadros-chave já aplicaram.
    aplicado: Valores,
}

/// Os tocadores dos objetos, durante o Play.
#[derive(Resource, Default)]
pub struct Tocadores(HashMap<Entity, Tocador>, HashMap<Entity, Antes>);

impl Tocadores {
    /// Quadro da folha de sprites pedido pela animação em andamento, se houver.
    pub fn quadro_do_sprite(&self, entidade: Entity, animacao: &Animacao) -> Option<u32> {
        let tocador = self.0.get(&entidade)?;
        let atual = tocador.atual.as_ref().filter(|_| !tocador.parado)?;
        let folha = animacao.quadros.get(&atual.nome)?;
        let (repetir, _) = atual.ajustes(animacao);
        let duracao = folha.duracao();
        let segundos = atual.ponto(animacao, duracao);
        Some(folha.quadro_em(segundos, repetir))
    }
}

/// Os caminhos da raiz de cada modelo, por animação do arquivo.
#[derive(Resource, Default)]
pub struct Raizes(pub HashMap<String, Arc<Vec<Option<Trilho>>>>);

pub type Animados<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static NaCena,
        &'static Name,
        &'static Tipo,
        Option<&'static Animacao>,
    ),
>;

/// As animações que um objeto pode tocar; `None` enquanto o modelo carrega, ou
/// se ele não tem nenhuma.
fn lista_de(tipo: &Tipo, animacao: &Animacao, clipes: &Clipes) -> Option<(Vec<DoModelo>, usize)> {
    let do_modelo = match modelo_de(tipo) {
        Some(arquivo) => clipes.0.get(arquivo)?.as_slice(),
        None if animacao.proprias.is_empty() && animacao.quadros.is_empty() => return None,
        None => &[],
    };
    Some((animacao.lista(do_modelo), do_modelo.len()))
}

fn modelo_de(tipo: &Tipo) -> Option<&str> {
    match tipo {
        Tipo::Modelo { arquivo } => Some(arquivo),
        _ => None,
    }
}

/// Se o script pediu para este objeto ignorar (ou não) a escala do tempo.
fn em_tempo_real(mundo: &Mundo, entidade: Entity, animacao: &Animacao) -> bool {
    mundo
        .estados
        .get(&entidade)
        .and_then(|e| e.variaveis.get("animacao_tempo_real"))
        .and_then(|v| v.as_bool().ok())
        .unwrap_or(animacao.tempo_real)
}

/// Anda um quadro. Os pedidos dos scripts entram depois, em `atender`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn avancar(
    jogo: Res<Jogo>,
    passo: Res<Passo>,
    clipes: Res<Clipes>,
    raizes: Option<Res<Raizes>>,
    mut mundo: ResMut<Mundo>,
    scripts: Res<Scripts>,
    mut tocadores: ResMut<Tocadores>,
    mut console: ResMut<Console>,
    objetos: Animados,
    mut transforms: Query<&mut Transform, With<NaCena>>,
    jogadores: Query<&crate::logica::Logica>,
) {
    let Some(dt_real) = passo.0.filter(|_| !jogo.pausa_do_jogo) else {
        return;
    };
    let padrao = Animacao::default();
    let entrada: Entrada = scripts.entrada.clone();
    let mut ordem: Vec<_> = objetos.iter().collect();
    ordem.sort_unstable_by_key(|o| o.1.0);
    let Tocadores(tocadores, antes) = &mut *tocadores;
    for (entidade, _, nome, tipo, animacao) in ordem {
        let animacao = animacao.unwrap_or(&padrao);
        let Some((lista, do_arquivo)) = lista_de(tipo, animacao, &clipes) else {
            continue;
        };
        let escala = if em_tempo_real(&mundo, entidade, animacao) {
            1.0
        } else {
            jogo.escala_do_tempo
        };
        let dt = dt_real * escala;
        let memoria = antes.entry(entidade).or_default();
        let mundo_dt = dt_real * jogo.escala_do_tempo;
        if let Ok(transform) = transforms.get(entidade) {
            if let Some(posicao) = memoria.posicao
                && mundo_dt > 0.0
            {
                let d = (transform.translation - posicao) / mundo_dt;
                // Um pouco alisada: a física não anda igual em todo passo.
                memoria.velocidade += (d.xz().length() - memoria.velocidade) * 0.5;
                memoria.vertical += (d.y - memoria.vertical) * 0.5;
            }
            memoria.posicao = Some(transform.translation);
        }
        let tocador = tocadores.entry(entidade).or_default();
        let mut avisos = Vec::new();
        let partes_antes = tocador.partes(animacao, &lista);
        if tocador.iniciado {
            tocador.avancar(dt, animacao, &lista, &mut avisos);
        } else {
            tocador.iniciar(animacao, &lista, &mut avisos);
        }
        let jogador = jogadores.get(entidade).map_or(0, |l| l.jogador);
        let estado = mundo.estados.entry(entidade).or_default();
        let valor_da_acao = |acao: &str| entrada.valor_da_acao(jogador, acao);
        let apertou = |acao: &str| entrada.apertadas_de(jogador).iter().any(|a| a == acao);
        let valores = Parametros {
            velocidade: memoria.velocidade,
            vertical: memoria.vertical,
            no_chao: estado.no_chao,
            variaveis: Some(&estado.variaveis),
            acao: &valor_da_acao,
            apertou: &apertou,
        };
        if let Err(erro) = tocador.decidir(animacao, &lista, &valores, &mut avisos) {
            console.escrever(format!("Animação de {nome}: {erro}"));
        }
        for aviso in avisos {
            scripts.pedir(Pedido::Animacao(entidade, aviso));
        }

        let partes = tocador.partes(animacao, &lista);
        let Ok(mut transform) = transforms.get_mut(entidade) else {
            continue;
        };
        // Movimento vindo da raiz.
        if animacao.movimento_da_raiz
            && let Some(trilhos) =
                modelo_de(tipo).and_then(|m| raizes.as_ref().and_then(|r| r.0.get(m)))
        {
            let mut d = Vec3::ZERO;
            for parte in partes.iter().filter(|p| p.camada.is_none()) {
                let Some(Some(trilho)) = trilhos.get(parte.indice) else {
                    continue;
                };
                let anterior = partes_antes
                    .iter()
                    .find(|p| p.camada.is_none() && p.indice == parte.indice);
                // Uma animação que acabou de entrar conta do começo dela.
                let de = anterior.map_or(0.0, |p| p.total).min(parte.total);
                let duracao = lista[parte.indice].duracao;
                d += trilho.deslocamento(de, parte.total, duracao, parte.repete) * parte.peso;
            }
            if d != Vec3::ZERO {
                let d = transform.rotation * (transform.scale * d);
                transform.translation += d;
            }
        }
        // Quadros-chave: aplica a diferença, para não brigar com quem mais move.
        let mut agora = Valores::default();
        let mut soma = 0.0;
        for parte in &partes {
            if parte.camada.is_some() || parte.indice < do_arquivo {
                continue;
            }
            if let Some(propria) = animacao.proprias.get(&lista[parte.indice].nome) {
                soma += parte.peso;
                agora.misturar(propria.em(parte.segundos), parte.peso / soma);
            }
        }
        if soma <= 0.0 {
            continue;
        }
        let era = memoria.aplicado;
        transform.translation += agora.posicao - era.posicao;
        let giro = era.rotacao().inverse() * agora.rotacao();
        if giro.angle_between(Quat::IDENTITY) > 1e-5 {
            transform.rotation *= giro;
        }
        let minimo = Vec3::splat(1e-3);
        let razao = agora.escala.max(minimo) / era.escala.max(minimo);
        if razao != Vec3::ONE {
            transform.scale *= razao;
        }
        memoria.aplicado = agora;
        if let Some(cor) = agora.cor {
            let cor: rhai::Array = [cor.x, cor.y, cor.z]
                .map(|c| rhai::Dynamic::from_int(c.round() as i64))
                .to_vec();
            estado.variaveis.insert("cor".into(), cor.into());
        }
    }
}

/// Aplica o que os scripts pediram. Chamada entre as rodadas de eventos, para a
/// animação pedida num quadro começar nele.
pub fn atender(
    tocadores: &mut Tocadores,
    clipes: &Clipes,
    scripts: &Scripts,
    console: &mut Console,
    mundo: &mut Mundo,
    objetos: &Animados,
) {
    let padrao = Animacao::default();
    for (entidade, comando) in scripts.tirar_animacoes() {
        let pode = objetos.get(entidade).is_ok_and(|o| {
            modelo_de(o.3).is_some()
                || o.4
                    .is_some_and(|a| !a.proprias.is_empty() || !a.quadros.is_empty())
        });
        if pode {
            tocadores.0.entry(entidade).or_default().fila.push(comando);
        } else {
            console.escrever("Animação: o objeto não tem modelo 3D nem animações próprias.");
        }
    }
    let mut ordem: Vec<_> = objetos.iter().collect();
    ordem.sort_unstable_by_key(|o| o.1.0);
    for (entidade, _, nome, tipo, animacao) in ordem {
        let Some(tocador) = tocadores.0.get_mut(&entidade) else {
            continue;
        };
        let animacao = animacao.unwrap_or(&padrao);
        let Some((lista, _)) = lista_de(tipo, animacao, clipes) else {
            continue;
        };
        let mut avisos = Vec::new();
        if !tocador.iniciado {
            tocador.iniciar(animacao, &lista, &mut avisos);
        }
        for comando in std::mem::take(&mut tocador.fila) {
            if let Err(erro) = tocador.comecar(comando, animacao, &lista, &mut avisos) {
                console.escrever(format!("Animação de {nome}: {erro}"));
            }
        }
        for aviso in avisos {
            scripts.pedir(Pedido::Animacao(entidade, aviso));
        }
        let (animacao, quadro) = tocador.tocando(&lista);
        let estado = mundo.estados.entry(entidade).or_default();
        estado.animacao = animacao;
        estado.quadro_da_animacao = quadro;
    }
}

/// A prévia do Inspetor, fora do Play.
#[derive(Resource, Default)]
pub struct Previa {
    pub entidade: Option<Entity>,
    pub clipe: String,
    /// Em quadros de 60 Hz.
    pub quadro: f32,
    pub tocando: bool,
}

fn limpar(jogo: Res<Jogo>, mut tocadores: ResMut<Tocadores>) {
    if !jogo.rodando() && (!tocadores.0.is_empty() || !tocadores.1.is_empty()) {
        tocadores.0.clear();
        tocadores.1.clear();
    }
}

pub struct AnimacaoPlugin;

impl Plugin for AnimacaoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Clipes>()
            .init_resource::<Tocadores>()
            .init_resource::<Previa>()
            .init_resource::<Grafos>()
            .init_resource::<Raizes>()
            .add_systems(Update, (posar::carregar, limpar))
            .add_systems(
                FixedUpdate,
                (
                    avancar.in_set(FimDoPasso).before(crate::jogo::despachar),
                    seguir_ossos
                        .in_set(FimDoPasso)
                        .after(crate::jogo::despachar),
                ),
            )
            .add_systems(
                PostUpdate,
                (
                    posar.before(bevy::app::AnimationSystems),
                    (posar::prender_raiz, seguir_ossos)
                        .chain()
                        .after(bevy::app::AnimationSystems)
                        .before(TransformSystems::Propagate),
                ),
            );
    }
}

#[cfg(test)]
mod testes;
