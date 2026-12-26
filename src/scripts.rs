//! Scripts Rhai, executados em cada quadro do Play.

use std::{collections::HashMap, path::Path};

use bevy::prelude::*;
use rhai::{AST, Dynamic, Engine, Map, Scope};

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

    /// Chama `atualizar(obj, dt)`. Devolve o erro na primeira vez que ele acontece.
    pub fn executar(
        &mut self,
        raiz: &Path,
        arquivo: &str,
        transform: &mut Transform,
        dt: f32,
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
        match rodar(motor, programa, transform, dt) {
            Ok(()) => Ok(()),
            Err(erro) => {
                *pronto = None;
                Err(format!("{arquivo}: {erro}"))
            }
        }
    }
}

fn rodar(motor: &Engine, programa: &AST, transform: &mut Transform, dt: f32) -> Result<(), String> {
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
    let depois: Map = motor
        .call_fn(&mut Scope::new(), programa, "atualizar", (obj, dt as f64))
        .map_err(|e| e.to_string())?;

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
        let erros = (0..quadros)
            .filter_map(|_| {
                scripts
                    .executar(&pasta, &nome, &mut transform, 1.0 / 60.0)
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

    #[test]
    fn laco_infinito_vira_um_erro_so() {
        let (_, erros) = executar("fn atualizar(obj, dt) { loop {} }", 5);
        assert_eq!(erros.len(), 1);
    }
}
