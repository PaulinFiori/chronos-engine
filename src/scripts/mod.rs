//! Scripts Rhai, executados em cada quadro do Play.

mod api;
mod entrada;
pub mod rede;
#[cfg(test)]
mod testes;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::Path,
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

use bevy::prelude::*;
use rhai::{AST, Dynamic, Engine, Map, Scope};

#[cfg(test)]
pub use api::Instrucao;
pub use api::{Campo, Declaracao, Parada, declaracoes, para_dynamic};
use api::{
    DA_ENGINE, Depuracao, criar_prefab, declaracoes_de, real, registrar_declaracoes,
    registrar_depurador, registrar_jogo, registrar_objetos,
};
pub use entrada::{
    Alvo, CameraDaVista, Comandos, DoObjeto, Entrada, Espera, GLOBAL, Globais, Interacao, Pedido,
    mapa_das_opcoes, mira_da_rede, mira_para_rede,
};
use entrada::{AlvosDoRaio, lancar_raio, registrar_globais, registrar_mapa_leitura};

use crate::{
    acoes::Disparo,
    animacao::Comando,
    logica::{Ligacao, Valor},
    navegacao::Mapa,
    salvar::ProgressoPartilhado,
};

/// Passos guardados depois de um ponto de parada.
const MAXIMO_DE_PASSOS: usize = 2000;

#[derive(Default)]
pub(super) struct Anfitriao {
    pub(super) nome: String,
    pub(super) objeto: Option<Entity>,
    pub(super) arquivo: String,
    pub(super) pedidos: Vec<Pedido>,
    pub(super) esperas: Vec<Espera>,
    pub(super) grupos: HashMap<String, Vec<String>>,
    pub(super) nomes: BTreeSet<String>,
    pub(super) mensagens: Vec<String>,
    /// O cenário onde o `caminho()` procura, durante o Play.
    pub(super) mapa: Option<Arc<Mapa>>,
    /// Mapas de blocos 2D (nome -> (Transform, dados)), para `bloco_em()`.
    pub(super) mapas_2d: HashMap<String, (Transform, crate::mapa::MapaDeBlocos)>,
    /// Traduções efetivas do idioma atual (com fallback para o padrão).
    pub(super) traducoes: std::collections::BTreeMap<String, String>,
    /// O último caminho que cada objeto pediu, para o editor desenhar.
    pub(super) caminhos: HashMap<Entity, Vec<Vec3>>,
    /// `animar()` e companhia, de quem chamou.
    pub(super) animacoes: Vec<(Entity, Comando)>,
    /// Ligações esperando o atraso: (segundos que faltam, o quê).
    pub(super) adiadas: Vec<(f32, Disparo)>,
    /// O jogador de cada objeto que está preso a um.
    pub(super) jogadores: HashMap<Entity, u8>,
    /// Falhas de `salvar_valor` e companhia.
    pub(super) progresso: ProgressoPartilhado,
    /// O que os scripts sabem da rede.
    pub(super) rede: rede::VistaDaRede,
    /// A câmera da cena neste quadro, para `mouse_no_chao()`, `mouse_2d()`, `raio_do_mouse()` e `raio_da_tela()`.
    pub(super) camera: Option<CameraDaVista>,
    /// Num objeto controlado por outra máquina, o raio do mouse dela (`Some(None)`
    /// se ela não aponta para nada). Vale no lugar da câmera daqui.
    pub(super) mira_de_fora: Option<Option<Ray3d>>,
    /// Superfícies de água ativas no quadro (para `altura_da_agua(x, z)`, G23).
    pub(super) aguas: crate::visual::AguasAtivas,
}

impl Anfitriao {
    /// O raio do mouse de quem controla o objeto em execução.
    pub(super) fn raio_do_mouse(&self) -> Option<Ray3d> {
        match self.mira_de_fora {
            Some(mira) => mira,
            None => self.camera.as_ref()?.raio_do_mouse(),
        }
    }
}

/// Os comandos de quem controla um objeto de outra máquina.
pub struct DeFora {
    /// O que troca no `jogo` do objeto.
    pub jogo: Map,
    pub mira: Option<Ray3d>,
}

/// AST compilado e índice de funções `(nome, aridade)` compartilhados por `Arc`.
#[derive(Clone)]
struct Programa {
    ast: Arc<AST>,
    funcoes: Arc<HashSet<(String, usize)>>,
}

impl Programa {
    fn novo(ast: AST) -> Self {
        let funcoes = ast
            .iter_functions()
            .map(|f| (f.name.to_string(), f.params.len()))
            .collect();
        Self {
            ast: Arc::new(ast),
            funcoes: Arc::new(funcoes),
        }
    }

    fn tem(&self, nome: &str, params: usize) -> bool {
        self.funcoes.iter().any(|(n, p)| *p == params && n == nome)
    }
}

#[derive(Resource)]
pub struct Scripts {
    pub(super) alvos: Arc<RwLock<AlvosDoRaio>>,
    escala_pedida: Arc<RwLock<Option<f32>>>,
    trava_pedida: Arc<RwLock<Option<bool>>>,
    anfitriao: Arc<RwLock<Anfitriao>>,
    depuracao: Arc<RwLock<Depuracao>>,
    /// Verdadeiro só quando há ao menos um ponto de parada ativo no editor.
    tem_pontos: Arc<AtomicBool>,
    /// Motor rápido (otimizado e sem gancho de depuração), usado no jogo e sem breakpoints.
    motor: Engine,
    /// Motor com depurador e sem otimização, usado apenas quando há pontos de parada.
    motor_depurador: Engine,
    /// Teto atual de operações Rhai por chamada (contra laço infinito).
    limite_operacoes: u64,
    /// `None` marca um script com erro, para avisar uma vez só.
    prontos: HashMap<String, Option<Programa>>,
    prontos_depuracao: HashMap<String, Option<Programa>>,
    /// O `jogo` do quadro atual.
    pub entrada: Entrada,
    /// Ligações de eventos valendo neste Play: (nome de quem emite, ligação).
    pub ligacoes: Vec<(String, Ligacao)>,
    /// Próximo número `NaCena` de um objeto criado no Play.
    pub proximo_numero: u32,
    /// O último conteúdo bom de cada prefab criado.
    pub prefabs_bons: crate::cena::PrefabsBons,
    /// Valores dos scripts globais, que sobrevivem à troca de cena.
    pub globais: Globais,
    /// Scripts globais que já passaram pelo `ao_iniciar` neste Play.
    pub globais_iniciados: Vec<String>,
    /// O salvamento, também lido pelas funções dos scripts.
    pub progresso: ProgressoPartilhado,
    /// No cliente, os objetos sincronizados: o valor diz se o `mover` roda.
    pub restritos: HashMap<Entity, bool>,
    /// O `jogo` de quem é controlado por outra máquina (ou por um bot).
    pub de_fora: HashMap<Entity, DeFora>,
}

/// O que roda num objeto sincronizado de quem não tem autoridade.
const NO_CLIENTE: [&str; 21] = [
    "ao_iniciar",
    "apresentar",
    "ao_destruir",
    "ao_receber",
    "ao_mudar_estado",
    "ao_mudar_privado",
    "ao_jogador_entrar",
    "ao_jogador_sair",
    "ao_jogador_cair",
    "ao_jogador_voltar",
    "ao_conectar",
    "ao_desconectar",
    "ao_iniciar_partida",
    "ao_clicar",
    "ao_mudar",
    "ao_pressionar",
    "ao_arrastar",
    "ao_soltar",
    "ao_cancelar_arrasto",
    "ao_animacao",
    "ao_terminar_animacao",
];

/// Longe dos números da cena, para o Parar nunca confundir um com o outro.
const PRIMEIRO_CRIADO: u32 = 1_000_000;

fn montar_motor(
    alvos: &Arc<RwLock<AlvosDoRaio>>,
    escala_pedida: &Arc<RwLock<Option<f32>>>,
    trava_pedida: &Arc<RwLock<Option<bool>>>,
    anfitriao: &Arc<RwLock<Anfitriao>>,
    progresso: &ProgressoPartilhado,
) -> Engine {
    let mut motor = Engine::new();
    // Um laço infinito no script não pode travar o editor.
    motor.set_max_operations(crate::config::LIMITE_DE_OPERACOES_PADRAO);
    motor.set_max_expr_depths(128, 128);
    let lidos = alvos.clone();
    motor.register_fn(
        "raio",
        move |x: f64, y: f64, z: f64, dx: f64, dy: f64, dz: f64, alcance: f64| {
            let origem = Vec3::new(x as f32, y as f32, z as f32);
            let direcao = Vec3::new(dx as f32, dy as f32, dz as f32);
            lidos.read().map_or(Dynamic::UNIT, |alvos| {
                lancar_raio(&alvos, origem, direcao, alcance as f32)
            })
        },
    );
    let lidos_2d = alvos.clone();
    motor.register_fn(
        "raio_2d",
        move |x: Dynamic, y: Dynamic, dx: Dynamic, dy: Dynamic, alcance: Dynamic| {
            let origem = Vec3::new(real(&x) as f32, real(&y) as f32, 0.0);
            let direcao = Vec3::new(real(&dx) as f32, real(&dy) as f32, 0.0);
            lidos_2d.read().map_or(Dynamic::UNIT, |alvos| {
                lancar_raio(&alvos, origem, direcao, real(&alcance) as f32)
            })
        },
    );
    let pedida = escala_pedida.clone();
    motor.register_fn("escala_do_tempo", move |escala: f64| {
        // Nunca zero: parar o jogo é papel da pausa.
        if let Ok(mut pedida) = pedida.write()
            && escala.is_finite()
        {
            *pedida = Some((escala as f32).clamp(0.05, 5.0));
        }
    });
    let pedida = trava_pedida.clone();
    motor.register_fn("travar_mouse", move |travar: bool| {
        if let Ok(mut pedida) = pedida.write() {
            *pedida = Some(travar);
        }
    });
    registrar_objetos(&mut motor, anfitriao);
    registrar_jogo(&mut motor, anfitriao, progresso);
    registrar_declaracoes(&mut motor);
    registrar_globais(&mut motor);
    registrar_mapa_leitura(&mut motor);
    rede::registrar_rede(&mut motor, anfitriao);
    motor
}

impl Default for Scripts {
    fn default() -> Self {
        let alvos = Arc::new(RwLock::new(AlvosDoRaio::default()));
        let escala_pedida = Arc::new(RwLock::new(None));
        let trava_pedida = Arc::new(RwLock::new(None));
        let progresso = ProgressoPartilhado::default();
        let anfitriao = Arc::new(RwLock::new(Anfitriao {
            progresso: progresso.clone(),
            ..Anfitriao::default()
        }));
        let depuracao = Arc::new(RwLock::new(Depuracao::default()));
        let mut motor = montar_motor(
            &alvos,
            &escala_pedida,
            &trava_pedida,
            &anfitriao,
            &progresso,
        );
        motor.set_optimization_level(rhai::OptimizationLevel::Simple);
        let mut motor_depurador = montar_motor(
            &alvos,
            &escala_pedida,
            &trava_pedida,
            &anfitriao,
            &progresso,
        );
        registrar_depurador(&mut motor_depurador, &depuracao);
        Self {
            escala_pedida,
            trava_pedida,
            alvos,
            anfitriao,
            depuracao,
            tem_pontos: Arc::new(AtomicBool::new(false)),
            motor,
            motor_depurador,
            limite_operacoes: crate::config::LIMITE_DE_OPERACOES_PADRAO,
            prontos: HashMap::new(),
            prontos_depuracao: HashMap::new(),
            entrada: Entrada::default(),
            ligacoes: Vec::new(),
            proximo_numero: PRIMEIRO_CRIADO,
            prefabs_bons: Default::default(),
            globais: Globais::default(),
            globais_iniciados: Vec::new(),
            progresso,
            restritos: HashMap::new(),
            de_fora: HashMap::new(),
        }
    }
}

/// Quem está rodando: o que `emitir`, `depois` e o depurador precisam saber.
pub struct Dono<'a> {
    pub objeto: Entity,
    pub nome: &'a str,
}

/// Uma função a chamar. Os `extras` vêm depois do `obj`, e o `jogo` por último,
/// se a função o declarar.
pub struct Chamada<'a> {
    pub funcao: &'a str,
    pub extras: Vec<Dynamic>,
}

impl Scripts {
    /// Ajusta o teto de operações Rhai por chamada (nunca permite desligar totalmente).
    pub fn definir_limite_de_operacoes(&mut self, limite: u64) {
        let limitado = limite.clamp(
            crate::config::LIMITE_DE_OPERACOES_MIN,
            crate::config::LIMITE_DE_OPERACOES_MAX,
        );
        if self.limite_operacoes != limitado {
            self.limite_operacoes = limitado;
            self.motor.set_max_operations(limitado);
            self.motor_depurador.set_max_operations(limitado);
        }
    }

    /// Relê os arquivos na próxima execução.
    pub fn limpar(&mut self) {
        self.prontos.clear();
        self.prontos_depuracao.clear();
    }

    /// Relê um arquivo mudado por fora. Com erro, fica a versão que já rodava.
    pub fn reler(&mut self, raiz: &Path, arquivo: &str) -> Result<(), String> {
        let caminho = raiz.join(arquivo);
        if !crate::arquivos::existe_arquivo(&caminho) {
            self.prontos.remove(arquivo);
            self.prontos_depuracao.remove(arquivo);
            return Ok(());
        }
        let texto = crate::arquivos::ler_texto(&caminho).map_err(|e| e.to_string())?;
        let mut programa = self.motor.compile(&texto).map_err(|e| e.to_string())?;
        programa.set_source(arquivo);
        let pronto_novo = Programa::novo(programa);
        if let Some(pronto) = self.prontos.get_mut(arquivo) {
            *pronto = Some(pronto_novo);
        }
        if let Some(pronto) = self.prontos_depuracao.get_mut(arquivo) {
            let mut dep = self
                .motor_depurador
                .compile(&texto)
                .map_err(|e| e.to_string())?;
            dep.set_source(arquivo);
            *pronto = Some(Programa::novo(dep));
        }
        Ok(())
    }

    /// Esquece o que era do Play anterior.
    pub fn reiniciar(&mut self) {
        self.limpar();
        self.ligacoes.clear();
        self.proximo_numero = PRIMEIRO_CRIADO;
        self.globais = Globais::default();
        self.globais_iniciados.clear();
        self.restritos.clear();
        self.de_fora.clear();
        self.pedido_de_trava();
        if let Ok(mut h) = self.anfitriao.write() {
            // O mapa é do cenário, não do que os scripts fizeram. As traduções
            // são do projeto, e só são reenviadas quando mudam.
            let mapa = h.mapa.take();
            let progresso = h.progresso.clone();
            let traducoes = std::mem::take(&mut h.traducoes);
            *h = Anfitriao {
                mapa,
                progresso,
                traducoes,
                ..Anfitriao::default()
            };
        }
        if let Ok(mut d) = self.depuracao.write() {
            d.gravando.clear();
            d.parada = None;
        }
    }

    /// Esquece o que era dos objetos da cena que saiu. Os globais ficam.
    pub fn trocar_de_cena(&mut self) {
        self.ligacoes.clear();
        self.restritos.clear();
        self.de_fora.clear();
        self.definir_alvos(Vec::new());
        if let Ok(mut h) = self.anfitriao.write() {
            h.pedidos.clear();
            h.adiadas.clear();
            h.animacoes.clear();
            h.esperas.retain(|e| e.objeto == GLOBAL);
        }
    }

    /// Chama a função de um script global, cujo `obj` são os valores globais.
    pub fn chamar_global(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        funcao: &str,
        extras: &[Dynamic],
    ) -> Result<bool, String> {
        let depurando = self.tem_pontos.load(Ordering::Relaxed);
        let Some(programa) = self.programa(raiz, arquivo, depurando)? else {
            return Ok(false);
        };
        let com_jogo = programa.tem(funcao, extras.len() + 2);
        if !com_jogo && !programa.tem(funcao, extras.len() + 1) {
            return Ok(false);
        }
        let nome = Path::new(arquivo)
            .file_stem()
            .map_or_else(String::new, |n| format!("[{}]", n.to_string_lossy()));
        self.entrar(&nome, GLOBAL, arquivo);
        let mut argumentos = Vec::with_capacity(extras.len() + 2);
        argumentos.push(Dynamic::from(self.globais.clone()));
        argumentos.extend_from_slice(extras);
        if com_jogo {
            argumentos.push(jogo_com_globais(&self.entrada, &self.globais, 0));
        }
        let motor = if depurando {
            &self.motor_depurador
        } else {
            &self.motor
        };
        let limite = self.limite_operacoes;
        let resultado = motor
            .call_fn::<Dynamic>(&mut Scope::new(), &programa.ast, funcao, argumentos)
            .map(|_| true)
            .map_err(|e| formatar_erro_execucao(&e, limite));
        self.sair(arquivo, &nome, depurando, resultado)
    }

    /// O valor global como texto.
    #[cfg(test)]
    pub fn global(&self, nome: &str) -> String {
        self.globais
            .ler()
            .get(nome)
            .map_or_else(String::new, |v| v.to_string())
    }

    /// Cria os valores que o `variaveis()` de um script global declara.
    pub fn declarar_global(&mut self, raiz: &Path, arquivo: &str) -> Result<(), String> {
        let mut estado = DoObjeto {
            variaveis: self.globais.ler(),
            ..Default::default()
        };
        self.declarar(raiz, arquivo, &BTreeMap::new(), &mut estado)?;
        for (chave, valor) in estado.variaveis {
            self.globais.definir(&chave, valor);
        }
        Ok(())
    }

    /// Diz às funções registradas quem vai rodar.
    fn entrar(&self, nome: &str, objeto: Entity, arquivo: &str) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.mira_de_fora = self.de_fora.get(&objeto).map(|d| d.mira);
            h.nome = nome.to_string();
            h.objeto = Some(objeto);
            h.arquivo = arquivo.to_string();
        }
    }

    /// Fecha o que o depurador gravou e marca o script que deu erro.
    fn sair(
        &mut self,
        arquivo: &str,
        objeto: &str,
        depurando: bool,
        resultado: Result<bool, String>,
    ) -> Result<bool, String> {
        if depurando
            && let Ok(mut d) = self.depuracao.write()
            && !d.gravando.is_empty()
        {
            let passos = std::mem::take(&mut d.gravando);
            d.parada = Some(Parada {
                arquivo: arquivo.to_string(),
                objeto: objeto.to_string(),
                passos,
            });
        }
        resultado.map_err(|erro| {
            self.prontos.insert(arquivo.to_string(), None);
            self.prontos_depuracao.insert(arquivo.to_string(), None);
            format!("{arquivo}: {erro}")
        })
    }

    /// O último `escala_do_tempo()` chamado pelos scripts, se houve algum.
    pub fn pedido_de_escala(&self) -> Option<f32> {
        self.escala_pedida.write().ok()?.take()
    }

    /// O último `travar_mouse()` chamado pelos scripts, se houve algum.
    pub fn pedido_de_trava(&self) -> Option<bool> {
        self.trava_pedida.write().ok()?.take()
    }

    pub fn definir_mapa(&mut self, mapa: Arc<Mapa>) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.mapa = Some(mapa);
            h.caminhos.clear();
        }
    }

    /// Os pontos do último `caminho()` do objeto.
    pub fn caminho_de(&self, objeto: Entity) -> Option<Vec<Vec3>> {
        self.anfitriao.read().ok()?.caminhos.get(&objeto).cloned()
    }

    /// Onde o trecho de `de` a `ate` bate num colisor: (ponto, normal).
    pub fn primeiro_toque(&self, de: Vec3, ate: Vec3) -> Option<(Vec3, Vec3)> {
        let alvos = self.alvos.read().ok()?;
        let distancia = de.distance(ate);
        let direcao = Dir3::new(ate - de).ok()?;
        alvos
            .primeiro_toque(de, *direcao, distancia)
            .map(|(d, normal, _)| (de + *direcao * d, normal))
    }

    pub fn definir_alvos(&self, novos: Vec<Alvo>) {
        if let Ok(mut alvos) = self.alvos.write() {
            *alvos = AlvosDoRaio::de(novos);
        }
    }

    pub fn definir_camera(&self, camera: Option<CameraDaVista>) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.camera = camera;
        }
    }

    pub fn definir_mapas(&self, novos: HashMap<String, (Transform, crate::mapa::MapaDeBlocos)>) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.mapas_2d = novos;
        }
    }

    pub fn definir_aguas(&self, aguas: crate::visual::AguasAtivas) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.aguas = aguas;
        }
    }

    pub fn definir_traducoes(&self, mapa: std::collections::BTreeMap<String, String>) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.traducoes = mapa;
        }
    }

    /// Os nomes e grupos dos objetos que existem agora.
    /// Os objetos presos a um jogador (1 a 4).
    pub fn definir_jogadores(&self, jogadores: HashMap<Entity, u8>) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.jogadores = jogadores;
        }
    }

    /// `criar()` pedido pela engine (uma ação de evento).
    pub fn criar(&self, arquivo: &str, posicao: Vec3) {
        if let Ok(mut h) = self.anfitriao.write() {
            criar_prefab(&mut h, arquivo, posicao);
        }
    }

    pub fn animar(&self, objeto: Entity, comando: Comando) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.animacoes.push((objeto, comando));
        }
    }

    /// Guarda uma ligação para depois do atraso dela.
    pub fn adiar(&self, disparo: Disparo) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.adiadas.push((disparo.ligacao.atraso, disparo));
        }
    }

    /// Passa o tempo dos atrasos; os que acabam viram pedidos.
    pub fn vencer_adiadas(&self, dt: impl Fn(&str) -> f32) {
        let Ok(mut h) = self.anfitriao.write() else {
            return;
        };
        let mut prontas = Vec::new();
        h.adiadas.retain_mut(|(falta, disparo)| {
            *falta -= dt(&disparo.origem);
            let espera = *falta > 1e-4;
            if !espera {
                prontas.push(Pedido::Disparar(Box::new(disparo.clone())));
            }
            espera
        });
        h.pedidos.extend(prontas);
    }

    pub fn jogador_de(&self, objeto: Entity) -> u8 {
        self.anfitriao
            .read()
            .map_or(0, |h| h.jogadores.get(&objeto).copied().unwrap_or(0))
    }

    /// A vista da rede que as funções dos scripts leem e escrevem.
    pub fn rede<T>(&self, f: impl FnOnce(&mut rede::VistaDaRede) -> T) -> T {
        let mut h = self.anfitriao.write().unwrap_or_else(|e| e.into_inner());
        f(&mut h.rede)
    }

    pub fn definir_objetos(&self, nomes: BTreeSet<String>, grupos: HashMap<String, Vec<String>>) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.nomes = nomes;
            h.grupos = grupos;
        }
    }

    pub fn do_grupo(&self, grupo: &str) -> Vec<String> {
        self.anfitriao
            .read()
            .ok()
            .and_then(|h| h.grupos.get(grupo).cloned())
            .unwrap_or_default()
    }

    pub fn tirar_pedidos(&self) -> Vec<Pedido> {
        self.anfitriao
            .write()
            .map_or_else(|_| Vec::new(), |mut h| std::mem::take(&mut h.pedidos))
    }

    pub fn tirar_animacoes(&self) -> Vec<(Entity, Comando)> {
        self.anfitriao
            .write()
            .map_or_else(|_| Vec::new(), |mut h| std::mem::take(&mut h.animacoes))
    }

    pub fn pedir(&self, pedido: Pedido) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.pedidos.push(pedido);
        }
    }

    pub fn tirar_mensagens(&self) -> Vec<String> {
        self.anfitriao
            .write()
            .map_or_else(|_| Vec::new(), |mut h| std::mem::take(&mut h.mensagens))
    }

    /// Passa o tempo e devolve o que venceu: (objeto, arquivo, função).
    pub fn vencidas(&self, dt: impl Fn(Entity) -> f32) -> Vec<(Entity, String, String)> {
        let Ok(mut h) = self.anfitriao.write() else {
            return Vec::new();
        };
        let mut vencidas = Vec::new();
        h.esperas.retain_mut(|e| {
            e.falta -= dt(e.objeto);
            if e.falta > 1e-4 {
                return true;
            }
            vencidas.push((e.objeto, e.arquivo.clone(), e.funcao.clone()));
            match e.intervalo {
                Some(intervalo) => {
                    e.falta += intervalo;
                    true
                }
                None => false,
            }
        });
        vencidas
    }

    pub fn esquecer(&self, objeto: Entity) {
        if let Ok(mut h) = self.anfitriao.write() {
            h.esperas.retain(|e| e.objeto != objeto);
        }
    }

    pub fn definir_pontos(&self, pontos: HashMap<String, BTreeSet<usize>>) {
        if let Ok(mut d) = self.depuracao.write() {
            d.pontos = pontos;
            d.pontos.retain(|_, linhas| !linhas.is_empty());
            self.tem_pontos
                .store(!d.pontos.is_empty(), Ordering::Relaxed);
        }
    }

    pub fn parada(&self) -> Option<Parada> {
        self.depuracao.read().ok()?.parada.clone()
    }

    pub fn parou(&self) -> bool {
        self.depuracao.read().is_ok_and(|d| d.parada.is_some())
    }

    pub fn continuar(&self) {
        if let Ok(mut d) = self.depuracao.write() {
            d.parada = None;
        }
    }

    #[cfg(test)]
    /// Chama `atualizar(obj, dt)` ou `atualizar(obj, dt, jogo)`. Devolve o erro na primeira vez que ele acontece.
    pub fn executar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        transform: &mut Transform,
        fisica: &mut DoObjeto,
        dt: f32,
        entrada: &Entrada,
    ) -> Result<(), String> {
        let chamada = Chamada {
            funcao: "atualizar",
            extras: vec![Dynamic::from_float(dt as f64)],
        };
        let dono = Dono {
            objeto: Entity::PLACEHOLDER,
            nome: "",
        };
        self.chamar(raiz, arquivo, &dono, chamada, transform, fisica, entrada)
            .map(|_| ())
    }

    fn programa(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        depurando: bool,
    ) -> Result<Option<Programa>, String> {
        let (motor, cache) = if depurando {
            (&self.motor_depurador, &mut self.prontos_depuracao)
        } else {
            (&self.motor, &mut self.prontos)
        };
        if let Some(pronto) = cache.get(arquivo) {
            return Ok(pronto.clone());
        }
        let mut falha = None;
        let pronto = cache.entry(arquivo.to_string()).or_insert_with(|| {
            crate::arquivos::ler_texto(&raiz.join(arquivo))
                .map_err(|e| e.to_string())
                .and_then(|texto| motor.compile(texto).map_err(|e| e.to_string()))
                .map(|mut programa| {
                    programa.set_source(arquivo);
                    Programa::novo(programa)
                })
                .map_err(|e| falha = Some(e))
                .ok()
        });
        match falha {
            Some(erro) => Err(format!("{arquivo}: {erro}")),
            None => Ok(pronto.clone()),
        }
    }

    /// Dá às variáveis declaradas o valor do Inspetor, ou o padrão.
    pub fn declarar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        do_inspetor: &BTreeMap<String, Valor>,
        estado: &mut DoObjeto,
    ) -> Result<(), String> {
        let Some(programa) = self.programa(raiz, arquivo, false)? else {
            return Ok(());
        };
        let declaradas =
            declaracoes_de(&self.motor, &programa.ast).map_err(|e| format!("{arquivo}: {e}"))?;
        for declarada in declaradas {
            let valor = do_inspetor
                .get(&declarada.nome)
                .unwrap_or(&declarada.padrao);
            estado
                .variaveis
                .entry(declarada.nome.as_str().into())
                .or_insert_with(|| para_dynamic(valor));
        }
        Ok(())
    }

    /// Chama a função, se o script a tiver. Devolve se tinha.
    #[allow(clippy::too_many_arguments)]
    pub fn chamar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        dono: &Dono,
        chamada: Chamada,
        transform: &mut Transform,
        fisica: &mut DoObjeto,
        entrada: &Entrada,
    ) -> Result<bool, String> {
        if let Some(pode_mover) = self.restritos.get(&dono.objeto)
            && !NO_CLIENTE.contains(&chamada.funcao)
            && !(*pode_mover && chamada.funcao == "mover")
        {
            return Ok(false);
        }
        let depurando = self.tem_pontos.load(Ordering::Relaxed);
        let Some(programa) = self.programa(raiz, arquivo, depurando)? else {
            return Ok(false);
        };
        let com_jogo = programa.tem(chamada.funcao, chamada.extras.len() + 2);
        if !com_jogo && !programa.tem(chamada.funcao, chamada.extras.len() + 1) {
            return Ok(false);
        }
        self.entrar(dono.nome, dono.objeto, arquivo);
        let jogo = com_jogo.then(|| {
            let jogador = self.jogador_de(dono.objeto);
            let jogo = jogo_com_globais(entrada, &self.globais, jogador);
            match self.de_fora.get(&dono.objeto) {
                Some(troca) => {
                    let mut mapa = jogo.cast::<Map>();
                    mapa.extend(troca.jogo.iter().map(|(k, v)| (k.clone(), v.clone())));
                    mapa.into()
                }
                None => jogo,
            }
        });
        let motor = if depurando {
            &self.motor_depurador
        } else {
            &self.motor
        };
        let limite = self.limite_operacoes;
        let resultado = rodar(
            motor,
            &programa.ast,
            dono,
            chamada,
            transform,
            fisica,
            jogo,
            limite,
        );
        self.sair(arquivo, dono.nome, depurando, resultado)
    }
}

fn jogo_com_globais(entrada: &Entrada, globais: &Globais, jogador: u8) -> Dynamic {
    let mut mapa = (*entrada.mapa).clone();
    let dele = usize::from(jogador)
        .checked_sub(1)
        .and_then(|i| entrada.jogadores.get(i));
    for (chave, valor) in dele.iter().flat_map(|d| &d.0) {
        mapa.insert(chave.clone(), valor.clone());
    }
    mapa.insert("global".into(), Dynamic::from(globais.clone()));
    mapa.into()
}

fn formatar_erro_execucao(erro: &rhai::EvalAltResult, limite: u64) -> String {
    if matches!(erro, rhai::EvalAltResult::ErrorTooManyOperations(_)) {
        format!(
            "limite de operações atingido ({limite}). Confira se há um laço infinito ou aumente \
             \"Limite de operações (scripts)\" em Editar > Configurações do projeto."
        )
    } else {
        erro.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
fn rodar(
    motor: &Engine,
    programa: &AST,
    dono: &Dono,
    chamada: Chamada,
    transform: &mut Transform,
    fisica: &mut DoObjeto,
    jogo: Option<Dynamic>,
    limite_operacoes: u64,
) -> Result<bool, String> {
    let funcao = chamada.funcao;

    let (giro_y, giro_x, giro_z) = transform.rotation.to_euler(EulerRot::YXZ);
    let v = fisica.velocidade;
    let antes = [
        ("x", transform.translation.x),
        ("y", transform.translation.y),
        ("z", transform.translation.z),
        ("rot_x", giro_x.to_degrees()),
        ("rot_y", giro_y.to_degrees()),
        ("rot_z", giro_z.to_degrees()),
        ("vx", v.x),
        ("vy", v.y),
        ("vz", v.z),
        ("forca_x", 0.0),
        ("forca_y", 0.0),
        ("forca_z", 0.0),
        ("impulso_x", 0.0),
        ("impulso_y", 0.0),
        ("impulso_z", 0.0),
        ("torque_x", 0.0),
        ("torque_y", 0.0),
        ("torque_z", 0.0),
    ];
    let mut obj = fisica.variaveis.clone();
    for (chave, valor) in antes {
        obj.insert(chave.into(), Dynamic::from_float(valor as f64));
    }
    obj.insert("nome".into(), dono.nome.to_string().into());
    obj.insert("no_chao".into(), fisica.no_chao.into());
    obj.insert("animacao".into(), fisica.animacao.clone().into());
    obj.insert(
        "quadro_da_animacao".into(),
        fisica.quadro_da_animacao.into(),
    );
    for pedido in ["teleportar", "tocar_som", "parar_som", "destruir"] {
        obj.insert(pedido.into(), false.into());
    }

    let mut argumentos: Vec<Dynamic> = Vec::with_capacity(chamada.extras.len() + 2);
    argumentos.push(obj.into());
    argumentos.extend(chamada.extras);
    if let Some(jogo) = jogo {
        argumentos.push(jogo);
    }
    let depois: Dynamic = motor
        .call_fn(&mut Scope::new(), programa, funcao, argumentos)
        .map_err(|e| formatar_erro_execucao(&e, limite_operacoes))?;
    let mut depois = depois
        .try_cast::<Map>()
        .ok_or_else(|| format!("`{funcao}` precisa devolver o obj"))?;

    let mut valores = [0.0f32; 18];
    for (i, (chave, _)) in antes.iter().enumerate() {
        let valor = depois.get(*chave).ok_or(format!("faltou `{chave}`"))?;
        valores[i] = valor
            .as_float()
            .or_else(|_| valor.as_int().map(|n| n as f64))
            .map_err(|_| format!("`{chave}` não é número"))? as f32;
        if !valores[i].is_finite() {
            return Err(format!("`{chave}` virou um valor inválido"));
        }
    }
    let trio = |i: usize| Vec3::new(valores[i], valores[i + 1], valores[i + 2]);
    // Comparado em f32, para quem não mexeu não sujar o `Transform`.
    transform.translation = trio(0);
    // Só recalcula o giro se o script mexeu nele, para não acumular arredondamento.
    if trio(3) != Vec3::new(antes[3].1, antes[4].1, antes[5].1) {
        let [rx, ry, rz] = trio(3).to_array().map(f32::to_radians);
        transform.rotation = Quat::from_euler(EulerRot::YXZ, ry, rx, rz);
    }
    if trio(6) != v {
        fisica.velocidade = trio(6);
        fisica.pedido.velocidade_mudou = true;
    }
    fisica.pedido.forca += trio(9);
    fisica.pedido.impulso += trio(12);
    fisica.pedido.torque += trio(15);
    let marcado = |chave: &str| depois.get(chave).and_then(|v| v.as_bool().ok()) == Some(true);
    fisica.pedido.teleportar |= marcado("teleportar");
    fisica.destruir |= marcado("destruir");
    if marcado("parar_som") {
        fisica.som = Some(false);
    }
    if marcado("tocar_som") {
        fisica.som = Some(true);
    }
    for chave in DA_ENGINE {
        depois.remove(chave);
    }
    fisica.variaveis = depois;
    Ok(true)
}
