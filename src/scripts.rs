//! Scripts Rhai, executados em cada quadro do Play.

use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, RwLock},
};

use avian3d::prelude::Collider;
use bevy::prelude::*;
use rhai::{AST, Dynamic, Engine, Map, Scope};

/// Teclas que os scripts enxergam, em `jogo.tecla`.
const TECLAS: [(&str, KeyCode); 14] = [
    ("q", KeyCode::KeyQ),
    ("e", KeyCode::KeyE),
    ("r", KeyCode::KeyR),
    ("f", KeyCode::KeyF),
    ("w", KeyCode::KeyW),
    ("a", KeyCode::KeyA),
    ("s", KeyCode::KeyS),
    ("d", KeyCode::KeyD),
    ("espaco", KeyCode::Space),
    ("shift", KeyCode::ShiftLeft),
    ("cima", KeyCode::ArrowUp),
    ("baixo", KeyCode::ArrowDown),
    ("esquerda", KeyCode::ArrowLeft),
    ("direita", KeyCode::ArrowRight),
];

/// O argumento `jogo` de um quadro: tempo real, teclas e posições por nome.
pub struct Entrada(Map);

impl Entrada {
    pub fn nova(
        dt_real: f32,
        escala: f32,
        teclado: Option<&ButtonInput<KeyCode>>,
        objetos: &[(String, Vec3)],
    ) -> Self {
        let mut teclas = Map::new();
        let mut apertadas_agora = Map::new();
        for (nome, codigo) in TECLAS {
            let apertada = teclado.is_some_and(|t| t.pressed(codigo));
            teclas.insert(nome.into(), apertada.into());
            let agora = teclado.is_some_and(|t| t.just_pressed(codigo));
            apertadas_agora.insert(nome.into(), agora.into());
        }
        let mut posicoes = Map::new();
        for (nome, p) in objetos {
            let mut ponto = Map::new();
            for (eixo, valor) in [("x", p.x), ("y", p.y), ("z", p.z)] {
                ponto.insert(eixo.into(), Dynamic::from_float(valor as f64));
            }
            posicoes.insert(nome.as_str().into(), ponto.into());
        }
        let mut jogo = Map::new();
        jogo.insert("dt_real".into(), Dynamic::from_float(dt_real as f64));
        jogo.insert("tecla".into(), teclas.into());
        jogo.insert("apertou".into(), apertadas_agora.into());
        jogo.insert("escala".into(), Dynamic::from_float(escala as f64));
        jogo.insert("objetos".into(), posicoes.into());
        Self(jogo)
    }
}

/// O que os scripts leem e pedem à física sobre um objeto.
#[derive(Default, Clone, Copy)]
pub struct DoObjeto {
    pub velocidade: Vec3,
    pub no_chao: bool,
    pub pedido: PedidoAFisica,
    /// `obj.tocar_som` (verdadeiro) ou `obj.parar_som`, até o som atender.
    pub som: Option<bool>,
}

/// Vale só para o quadro em que foi feito.
#[derive(Default, Clone, Copy)]
pub struct PedidoAFisica {
    pub velocidade_mudou: bool,
    pub forca: Vec3,
    pub impulso: Vec3,
    pub torque: Vec3,
    pub teleportar: bool,
}

/// Um colisor que o `raio()` pode acertar.
pub struct Alvo {
    pub nome: String,
    pub forma: Collider,
    pub posicao: Vec3,
    pub rotacao: Quat,
}

/// `raio(x, y, z, dx, dy, dz, alcance)`: o mais perto, ou `()`. Ignora o que
/// contém a origem, para o objeto não acertar a si mesmo.
fn lancar_raio(alvos: &[Alvo], origem: Vec3, direcao: Vec3, alcance: f32) -> Dynamic {
    let Some(direcao) = direcao.try_normalize() else {
        return Dynamic::UNIT;
    };
    let mais_perto = alvos
        .iter()
        .filter_map(|alvo| {
            alvo.forma
                .cast_ray(alvo.posicao, alvo.rotacao, origem, direcao, alcance, true)
                .filter(|(distancia, _)| *distancia > 1e-4)
                .map(|(distancia, normal)| (distancia, normal, &alvo.nome))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((distancia, normal, nome)) = mais_perto else {
        return Dynamic::UNIT;
    };
    let ponto = origem + direcao * distancia;
    let mut toque = Map::new();
    toque.insert("nome".into(), nome.clone().into());
    let numeros = [
        ("distancia", distancia),
        ("x", ponto.x),
        ("y", ponto.y),
        ("z", ponto.z),
        ("nx", normal.x),
        ("ny", normal.y),
        ("nz", normal.z),
    ];
    for (chave, valor) in numeros {
        toque.insert(chave.into(), Dynamic::from_float(valor as f64));
    }
    toque.into()
}

#[derive(Resource)]
pub struct Scripts {
    alvos: Arc<RwLock<Vec<Alvo>>>,
    escala_pedida: Arc<RwLock<Option<f32>>>,
    motor: Engine,
    /// `None` marca um script com erro, para avisar uma vez só.
    prontos: HashMap<String, Option<AST>>,
}

impl Default for Scripts {
    fn default() -> Self {
        let mut motor = Engine::new();
        // Um laço infinito no script não pode travar o editor.
        motor.set_max_operations(100_000);
        let alvos = Arc::new(RwLock::new(Vec::<Alvo>::new()));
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
        let escala_pedida = Arc::new(RwLock::new(None));
        let pedida = escala_pedida.clone();
        motor.register_fn("escala_do_tempo", move |escala: f64| {
            // Nunca zero: parar o jogo é papel da pausa.
            if let Ok(mut pedida) = pedida.write()
                && escala.is_finite()
            {
                *pedida = Some((escala as f32).clamp(0.05, 5.0));
            }
        });
        Self {
            escala_pedida,
            alvos,
            motor,
            prontos: HashMap::new(),
        }
    }
}

impl Scripts {
    /// Relê os arquivos na próxima execução.
    pub fn limpar(&mut self) {
        self.prontos.clear();
    }

    /// O último `escala_do_tempo()` chamado pelos scripts, se houve algum.
    pub fn pedido_de_escala(&self) -> Option<f32> {
        self.escala_pedida.write().ok()?.take()
    }

    pub fn definir_alvos(&self, novos: Vec<Alvo>) {
        if let Ok(mut alvos) = self.alvos.write() {
            *alvos = novos;
        }
    }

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
            outro: None,
        };
        self.chamar(raiz, arquivo, chamada, transform, fisica, dt, entrada)
    }

    /// Chama um aviso de colisão (`ao_colidir`, ...), se o script tiver um.
    #[allow(clippy::too_many_arguments)]
    pub fn avisar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        funcao: &str,
        outro: &str,
        transform: &mut Transform,
        fisica: &mut DoObjeto,
        dt: f32,
        entrada: &Entrada,
    ) -> Result<(), String> {
        let chamada = Chamada {
            funcao,
            outro: Some(outro),
        };
        self.chamar(raiz, arquivo, chamada, transform, fisica, dt, entrada)
    }

    #[allow(clippy::too_many_arguments)]
    fn chamar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        chamada: Chamada,
        transform: &mut Transform,
        fisica: &mut DoObjeto,
        dt: f32,
        entrada: &Entrada,
    ) -> Result<(), String> {
        let motor = &self.motor;
        let mut falha = None;
        let pronto = self.prontos.entry(arquivo.to_string()).or_insert_with(|| {
            std::fs::read_to_string(raiz.join(arquivo))
                .map_err(|e| e.to_string())
                .and_then(|texto| motor.compile(texto).map_err(|e| e.to_string()))
                .map_err(|e| falha = Some(e))
                .ok()
        });
        if let Some(erro) = falha {
            return Err(format!("{arquivo}: {erro}"));
        }
        let Some(programa) = pronto else {
            return Ok(());
        };
        match rodar(motor, programa, chamada, transform, fisica, dt, entrada) {
            Ok(()) => Ok(()),
            Err(erro) => {
                *pronto = None;
                Err(format!("{arquivo}: {erro}"))
            }
        }
    }
}

struct Chamada<'a> {
    funcao: &'a str,
    /// Nome do outro objeto, nos avisos de colisão.
    outro: Option<&'a str>,
}

fn rodar(
    motor: &Engine,
    programa: &AST,
    chamada: Chamada,
    transform: &mut Transform,
    fisica: &mut DoObjeto,
    dt: f32,
    entrada: &Entrada,
) -> Result<(), String> {
    let funcao = chamada.funcao;
    let parametros = |nome: &str, n: usize| {
        programa
            .iter_functions()
            .any(|f| f.name == nome && f.params.len() == n)
    };
    // Avisos são opcionais. Um script só de avisos não precisa de `atualizar`.
    // `(obj, dt ou outro, jogo)`, com o `jogo` opcional.
    let com_jogo = parametros(funcao, 3);
    if !com_jogo && !parametros(funcao, 2) {
        let so_avisos = programa.iter_functions().any(|f| f.name.starts_with("ao_"));
        if chamada.outro.is_some() || so_avisos {
            return Ok(());
        }
    }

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
    let mut obj = Map::new();
    for (chave, valor) in antes {
        obj.insert(chave.into(), Dynamic::from_float(valor as f64));
    }
    obj.insert("no_chao".into(), fisica.no_chao.into());
    obj.insert("teleportar".into(), false.into());
    obj.insert("tocar_som".into(), false.into());
    obj.insert("parar_som".into(), false.into());

    let (escopo, dt) = (&mut Scope::new(), dt as f64);
    let jogo = || entrada.0.clone();
    let depois: Result<Map, _> = match chamada.outro {
        Some(outro) if com_jogo => {
            motor.call_fn(escopo, programa, funcao, (obj, outro.to_string(), jogo()))
        }
        Some(outro) => motor.call_fn(escopo, programa, funcao, (obj, outro.to_string())),
        None if com_jogo => motor.call_fn(escopo, programa, funcao, (obj, dt, jogo())),
        None => motor.call_fn(escopo, programa, funcao, (obj, dt)),
    };
    let depois = depois.map_err(|e| e.to_string())?;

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
    fisica.pedido.teleportar |= depois
        .get("teleportar")
        .and_then(|v| v.as_bool().ok())
        .unwrap_or(false);
    let marcado = |chave: &str| depois.get(chave).and_then(|v| v.as_bool().ok()) == Some(true);
    if marcado("parar_som") {
        fisica.som = Some(false);
    }
    if marcado("tocar_som") {
        fisica.som = Some(true);
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn executar(codigo: &str, quadros: u32) -> (Transform, Vec<String>) {
        let pasta = std::env::temp_dir();
        let nome = format!(
            "chronos-script-{}-{}.rhai",
            std::process::id(),
            codigo.len()
        );
        std::fs::write(pasta.join(&nome), codigo).unwrap();
        let mut scripts = Scripts::default();
        let mut transform = Transform::default();
        let entrada = Entrada::nova(1.0 / 60.0, 1.0, None, &[]);
        let erros = (0..quadros)
            .filter_map(|_| {
                scripts
                    .executar(
                        &pasta,
                        &nome,
                        &mut transform,
                        &mut DoObjeto::default(),
                        1.0 / 60.0,
                        &entrada,
                    )
                    .err()
            })
            .collect();
        std::fs::remove_file(pasta.join(nome)).unwrap();
        (transform, erros)
    }

    #[test]
    fn o_script_de_exemplo_gira_90_graus_por_segundo() {
        let (transform, erros) = executar(include_str!("../assets/scripts/girar.rhai"), 60);
        assert!(erros.is_empty(), "{erros:?}");
        let esperado = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        assert!(transform.rotation.angle_between(esperado) < 0.01);
    }

    /// Roda um script de exemplo por `quadros`, com o mundo na `escala` de tempo.
    fn exemplo(
        arquivo: &str,
        inicio: Vec3,
        quadros: u32,
        escala: f32,
        teclas: &[KeyCode],
        objetos: &[(String, Vec3)],
    ) -> Vec3 {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut teclado = ButtonInput::default();
        teclas.iter().for_each(|t| teclado.press(*t));
        let dt_real = 1.0 / 60.0;
        let entrada = Entrada::nova(dt_real, escala, Some(&teclado), objetos);
        let mut scripts = Scripts::default();
        let mut transform = Transform::from_translation(inicio);
        for _ in 0..quadros {
            scripts
                .executar(
                    &raiz,
                    arquivo,
                    &mut transform,
                    &mut DoObjeto::default(),
                    dt_real * escala,
                    &entrada,
                )
                .unwrap();
        }
        transform.translation
    }

    #[test]
    fn jogador_anda_a_5_por_segundo_mesmo_em_camera_lenta() {
        let w = [KeyCode::KeyW];
        let fim = exemplo("scripts/jogador.rhai", Vec3::ZERO, 60, 0.3, &w, &[]);
        assert!(fim.distance(Vec3::new(0.0, 0.0, -5.0)) < 0.01, "{fim}");
    }

    #[test]
    fn inimigo_persegue_desacelera_e_para_perto() {
        let alvo = [("Jogador".to_string(), Vec3::ZERO)];
        let inicio = Vec3::new(10.0, 0.0, 0.0);
        let script = "scripts/inimigo.rhai";
        let normal = exemplo(script, inicio, 60, 1.0, &[], &alvo);
        let lento = exemplo(script, inicio, 60, 0.3, &[], &alvo);
        assert!((normal.x - 7.5).abs() < 0.01, "{normal}");
        assert!((lento.x - 9.25).abs() < 0.01, "{lento}");
        let perto = Vec3::new(1.5, 0.0, 0.0);
        let parado = exemplo(script, perto, 60, 1.0, &[], &alvo);
        assert!((parado.x - 1.5).abs() < 0.2, "{parado}");
    }

    #[test]
    fn laco_infinito_vira_um_erro_so() {
        let (_, erros) = executar("fn atualizar(obj, dt) { loop {} }", 5);
        assert_eq!(erros.len(), 1);
    }

    #[test]
    fn o_script_pede_para_tocar_e_parar_o_som() {
        let pasta = std::env::temp_dir();
        let pedido = |codigo: &str, nome: &str| {
            let nome = format!("chronos-som-{}-{nome}.rhai", std::process::id());
            std::fs::write(pasta.join(&nome), codigo).unwrap();
            let mut objeto = DoObjeto::default();
            Scripts::default()
                .executar(
                    &pasta,
                    &nome,
                    &mut Transform::default(),
                    &mut objeto,
                    0.1,
                    &Entrada::nova(0.1, 1.0, None, &[]),
                )
                .unwrap();
            std::fs::remove_file(pasta.join(nome)).unwrap();
            objeto.som
        };
        let tocar = "fn atualizar(obj, dt) { obj.tocar_som = true; obj }";
        assert_eq!(pedido(tocar, "tocar"), Some(true));
        let parar = "fn atualizar(obj, dt) { obj.parar_som = true; obj }";
        assert_eq!(pedido(parar, "parar"), Some(false));
        assert_eq!(pedido("fn atualizar(obj, dt) { obj }", "nada"), None);
    }
}
