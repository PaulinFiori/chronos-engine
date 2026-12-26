//! Scripts Rhai, executados em cada quadro do Play.

use std::{collections::HashMap, path::Path};

use bevy::prelude::*;
use rhai::{AST, Dynamic, Engine, Map, Scope};

/// Teclas que os scripts enxergam, em `jogo.tecla`.
const TECLAS: [(&str, KeyCode); 10] = [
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

/// O argumento `jogo` de um quadro: tempo sem Chronos, teclas e posições por nome.
pub struct Entrada(Map);

impl Entrada {
    pub fn nova(
        dt_real: f32,
        teclado: Option<&ButtonInput<KeyCode>>,
        objetos: &[(String, Vec3)],
    ) -> Self {
        let mut teclas = Map::new();
        for (nome, codigo) in TECLAS {
            let apertada = teclado.is_some_and(|t| t.pressed(codigo));
            teclas.insert(nome.into(), apertada.into());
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
        jogo.insert("objetos".into(), posicoes.into());
        Self(jogo)
    }
}

#[derive(Resource)]
pub struct Scripts {
    motor: Engine,
    /// `None` marca um script com erro, para avisar uma vez só.
    prontos: HashMap<String, Option<AST>>,
}

impl Default for Scripts {
    fn default() -> Self {
        let mut motor = Engine::new();
        // Um laço infinito no script não pode travar o editor.
        motor.set_max_operations(100_000);
        Self {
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

    /// Chama `atualizar(obj, dt)` ou `atualizar(obj, dt, jogo)`. Devolve o erro na primeira vez que ele acontece.
    pub fn executar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        transform: &mut Transform,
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
        match rodar(motor, programa, transform, dt, entrada) {
            Ok(()) => Ok(()),
            Err(erro) => {
                *pronto = None;
                Err(format!("{arquivo}: {erro}"))
            }
        }
    }
}

fn rodar(
    motor: &Engine,
    programa: &AST,
    transform: &mut Transform,
    dt: f32,
    entrada: &Entrada,
) -> Result<(), String> {
    let (giro_y, giro_x, giro_z) = transform.rotation.to_euler(EulerRot::YXZ);
    let antes = [
        ("x", transform.translation.x),
        ("y", transform.translation.y),
        ("z", transform.translation.z),
        ("rot_x", giro_x.to_degrees()),
        ("rot_y", giro_y.to_degrees()),
        ("rot_z", giro_z.to_degrees()),
    ];
    let mut obj = Map::new();
    for (chave, valor) in antes {
        obj.insert(chave.into(), Dynamic::from_float(valor as f64));
    }
    let com_jogo = programa
        .iter_functions()
        .any(|f| f.name == "atualizar" && f.params.len() == 3);
    let (escopo, dt) = (&mut Scope::new(), dt as f64);
    let depois: Result<Map, _> = if com_jogo {
        let jogo = entrada.0.clone();
        motor.call_fn(escopo, programa, "atualizar", (obj, dt, jogo))
    } else {
        motor.call_fn(escopo, programa, "atualizar", (obj, dt))
    };
    let depois = depois.map_err(|e| e.to_string())?;

    let mut valores = [0.0f32; 6];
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
    let [x, y, z, rx, ry, rz] = valores;
    transform.translation = Vec3::new(x, y, z);
    // Só recalcula o giro se o script mexeu nele, para não acumular arredondamento.
    if [rx, ry, rz] != [antes[3].1, antes[4].1, antes[5].1] {
        transform.rotation = Quat::from_euler(
            EulerRot::YXZ,
            ry.to_radians(),
            rx.to_radians(),
            rz.to_radians(),
        );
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
        let entrada = Entrada::nova(1.0 / 60.0, None, &[]);
        let erros = (0..quadros)
            .filter_map(|_| {
                scripts
                    .executar(&pasta, &nome, &mut transform, 1.0 / 60.0, &entrada)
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

    /// Roda um script de exemplo por `quadros`, com o mundo na `escala` do Chronos.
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
        let entrada = Entrada::nova(dt_real, Some(&teclado), objetos);
        let mut scripts = Scripts::default();
        let mut transform = Transform::from_translation(inicio);
        for _ in 0..quadros {
            scripts
                .executar(&raiz, arquivo, &mut transform, dt_real * escala, &entrada)
                .unwrap();
        }
        transform.translation
    }

    #[test]
    fn jogador_anda_a_5_por_segundo_mesmo_no_chronos() {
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
}
