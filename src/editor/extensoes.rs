//! Extensões do editor: scripts Rhai em `assets/extensoes/*.rhai` que
//! acrescentam ações ao menu Extensões e podem ler e alterar a cena aberta
//! (com suporte a Ctrl+Z e execução pelo MCP).

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

use rhai::{Array, Dynamic, Engine, Map, Scope};

use super::prefab::Lista;
use crate::cena::{Objeto, Tipo};

#[derive(Debug, Clone, PartialEq)]
pub struct AcaoDeExtensao {
    pub id: String,
    pub titulo: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Extensao {
    /// Caminho relativo a `assets/` (ex.: `extensoes/grade.rhai`).
    pub arquivo: String,
    pub nome: String,
    pub descricao: String,
    pub acoes: Vec<AcaoDeExtensao>,
    pub erro: Option<String>,
}

/// Estado guardado pelo editor para evitar reler o disco a cada quadro.
#[derive(Default)]
pub struct Gerenciador {
    pub lista: Vec<Extensao>,
    versao: u32,
    carregado: bool,
}

impl Gerenciador {
    pub fn atualizar_se_preciso(&mut self, raiz: &Path, versao: u32) {
        if !self.carregado || self.versao != versao {
            self.recarregar(raiz, versao);
        }
    }

    pub fn recarregar(&mut self, raiz: &Path, versao: u32) {
        self.lista = listar(raiz);
        self.versao = versao;
        self.carregado = true;
    }
}

/// Resultado de executar uma ação de extensão.
#[derive(Debug, Clone, Default)]
pub struct Resultado {
    pub mudou: bool,
    pub mensagens: Vec<String>,
}

pub const EXEMPLO: &str = r#"// Extensão do editor (assets/extensoes/).
// As ações declaradas em `extensao()` aparecem no menu Extensões.
// Funções disponíveis em `executar(acao, cena)`:
//   mover(id, x, y, z) · girar(id, rx, ry, rz) · escalar(id, sx, sy, sz)
//   renomear(id, nome) · excluir(id) · avisar(texto)
//   criar_vazio(nome, x, y, z) · criar_caixa(nome, x, y, z)
//   criar_esfera(nome, x, y, z) · criar_sprite(nome, x, y)

fn extensao() {
    #{
        nome: "Organizar seleção",
        descricao: "Alinha ou distribui os objetos selecionados.",
        acoes: [
            #{ id: "alinhar", titulo: "Alinhar selecionados na grade (inteiros)" },
            #{ id: "distribuir_x", titulo: "Distribuir selecionados em X (+2)" },
        ],
    }
}

fn executar(acao, cena) {
    if cena.selecionados.is_empty() {
        avisar("Selecione um ou mais objetos primeiro.");
        return;
    }
    if acao == "alinhar" {
        for obj in cena.selecionados {
            mover(obj.id, obj.x.round(), obj.y.round(), obj.z.round());
        }
        avisar("Alinhado " + cena.selecionados.len() + " objeto(s) na grade.");
    } else if acao == "distribuir_x" {
        let i = 0;
        for obj in cena.selecionados {
            mover(obj.id, i * 2.0, obj.y, obj.z);
            i += 1;
        }
        avisar("Distribuído " + cena.selecionados.len() + " objeto(s) em X.");
    }
}
"#;

/// Cria uma extensão de exemplo em `assets/extensoes/` sem sobrescrever.
pub fn criar_exemplo(raiz: &Path) -> Result<PathBuf, String> {
    let pasta = raiz.join("extensoes");
    fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
    let destino = (1..)
        .map(|n| match n {
            1 => pasta.join("ferramenta.rhai"),
            n => pasta.join(format!("ferramenta_{n}.rhai")),
        })
        .find(|p| !p.exists())
        .ok_or("sem nome livre")?;
    fs::write(&destino, EXEMPLO).map_err(|e| e.to_string())?;
    crate::vigia::anotar(&destino);
    Ok(destino)
}

/// Descobre todas as extensões `.rhai` em `assets/extensoes/`.
pub fn listar(raiz: &Path) -> Vec<Extensao> {
    let pasta = raiz.join("extensoes");
    let Ok(itens) = fs::read_dir(&pasta) else {
        return Vec::new();
    };
    let mut caminhos: Vec<PathBuf> = itens
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("rhai"))
        .collect();
    caminhos.sort();
    caminhos
        .into_iter()
        .map(|caminho| carregar_metadados(raiz, &caminho))
        .collect()
}

fn carregar_metadados(raiz: &Path, caminho: &Path) -> Extensao {
    let arquivo = caminho
        .strip_prefix(raiz)
        .unwrap_or(caminho)
        .to_string_lossy()
        .replace('\\', "/");
    let padrao_nome = caminho
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Extensão")
        .to_string();

    let codigo = match fs::read_to_string(caminho) {
        Ok(c) => c,
        Err(e) => {
            return Extensao {
                arquivo,
                nome: padrao_nome,
                descricao: String::new(),
                acoes: Vec::new(),
                erro: Some(e.to_string()),
            };
        }
    };

    let mut motor = Engine::new();
    motor.set_max_operations(50_000);
    let ast = match motor.compile(&codigo) {
        Ok(a) => a,
        Err(e) => {
            return Extensao {
                arquivo,
                nome: padrao_nome,
                descricao: String::new(),
                acoes: Vec::new(),
                erro: Some(e.to_string()),
            };
        }
    };

    let mut escopo = Scope::new();
    let mapa: Map = match motor.call_fn(&mut escopo, &ast, "extensao", ()) {
        Ok(m) => m,
        Err(e) => {
            return Extensao {
                arquivo,
                nome: padrao_nome,
                descricao: String::new(),
                acoes: Vec::new(),
                erro: Some(format!("função extensao(): {e}")),
            };
        }
    };

    let nome = mapa
        .get("nome")
        .map(|v| v.to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(padrao_nome);
    let descricao = mapa
        .get("descricao")
        .map(|v| v.to_string())
        .unwrap_or_default();
    let mut acoes = Vec::new();
    if let Some(lista) = mapa
        .get("acoes")
        .and_then(|v| v.clone().try_cast::<Array>())
    {
        for item in lista {
            if let Some(m) = item.try_cast::<Map>() {
                let id = m.get("id").map(|v| v.to_string()).unwrap_or_default();
                let titulo = m
                    .get("titulo")
                    .map(|v| v.to_string())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| id.clone());
                if !id.trim().is_empty() {
                    acoes.push(AcaoDeExtensao { id, titulo });
                }
            }
        }
    }

    Extensao {
        arquivo,
        nome,
        descricao,
        acoes,
        erro: None,
    }
}

enum Comando {
    Mover(u32, (f32, f32, f32)),
    Girar(u32, (f32, f32, f32)),
    Escalar(u32, (f32, f32, f32)),
    Renomear(u32, String),
    Criar(u32, String, Tipo, (f32, f32, f32)),
    Excluir(u32),
}

#[derive(Default)]
struct Fila {
    comandos: Vec<Comando>,
    mensagens: Vec<String>,
    proximo_id: u32,
}

fn num(d: &Dynamic) -> f32 {
    d.as_float()
        .map(|v| v as f32)
        .or_else(|_| d.as_int().map(|v| v as f32))
        .unwrap_or(0.0)
}

fn retrato_objeto(id: u32, o: &Objeto) -> Dynamic {
    let mut m = Map::new();
    m.insert("id".into(), i64::from(id).into());
    m.insert("nome".into(), o.nome.clone().into());
    m.insert(
        "tipo".into(),
        format!("{:?}", o.tipo)
            .split('(')
            .next()
            .unwrap_or("")
            .into(),
    );
    m.insert("x".into(), Dynamic::from_float(f64::from(o.posicao.0)));
    m.insert("y".into(), Dynamic::from_float(f64::from(o.posicao.1)));
    m.insert("z".into(), Dynamic::from_float(f64::from(o.posicao.2)));
    m.insert("rot_x".into(), Dynamic::from_float(f64::from(o.rotacao.0)));
    m.insert("rot_y".into(), Dynamic::from_float(f64::from(o.rotacao.1)));
    m.insert("rot_z".into(), Dynamic::from_float(f64::from(o.rotacao.2)));
    m.insert("sx".into(), Dynamic::from_float(f64::from(o.escala.0)));
    m.insert("sy".into(), Dynamic::from_float(f64::from(o.escala.1)));
    m.insert("sz".into(), Dynamic::from_float(f64::from(o.escala.2)));
    if let Some(pai) = o.pai {
        m.insert("pai".into(), i64::from(pai).into());
    } else {
        m.insert("pai".into(), Dynamic::UNIT);
    }
    m.into()
}

/// Tira o objeto e o que está dentro dele, como na Hierarquia. A câmera
/// nunca é excluída: se estava dentro, fica solta.
fn excluir_com_filhos(lista: &mut Lista, id: u32) {
    let mut fora = vec![id];
    let mut i = 0;
    while i < fora.len() {
        let pai = fora[i];
        let filhos: Vec<u32> = lista
            .iter()
            .filter(|(n, o)| o.pai == Some(pai) && !fora.contains(n))
            .map(|(n, _)| *n)
            .collect();
        fora.extend(filhos);
        i += 1;
    }
    lista.retain_mut(|(n, o)| {
        if !fora.contains(n) {
            return true;
        }
        let camera = o.tipo == Tipo::Camera;
        if camera {
            o.pai = None;
        }
        camera
    });
}

/// Executa `executar(acao, cena)` da extensão `arquivo` (relativo a `assets/`)
/// sobre a cena `lista`.
pub fn executar(
    raiz: &Path,
    arquivo: &str,
    acao: &str,
    lista: &mut Lista,
    selecionados: &[u32],
) -> Result<Resultado, String> {
    let caminho = raiz.join(arquivo);
    if !caminho.is_file() {
        return Err(format!("extensão não encontrada: {arquivo}"));
    }
    let codigo = fs::read_to_string(&caminho).map_err(|e| e.to_string())?;
    let mut motor = Engine::new();
    motor.set_max_operations(200_000);

    let proximo_id = lista.iter().map(|(n, _)| n + 1).max().unwrap_or(0);
    let fila = Arc::new(RwLock::new(Fila {
        proximo_id,
        ..Default::default()
    }));

    let f = fila.clone();
    motor.register_fn(
        "mover",
        move |id: i64, x: Dynamic, y: Dynamic, z: Dynamic| {
            if id >= 0
                && let Ok(mut q) = f.write()
            {
                q.comandos
                    .push(Comando::Mover(id as u32, (num(&x), num(&y), num(&z))));
            }
        },
    );
    let f = fila.clone();
    motor.register_fn(
        "girar",
        move |id: i64, rx: Dynamic, ry: Dynamic, rz: Dynamic| {
            if id >= 0
                && let Ok(mut q) = f.write()
            {
                q.comandos
                    .push(Comando::Girar(id as u32, (num(&rx), num(&ry), num(&rz))));
            }
        },
    );
    let f = fila.clone();
    motor.register_fn(
        "escalar",
        move |id: i64, sx: Dynamic, sy: Dynamic, sz: Dynamic| {
            if id >= 0
                && let Ok(mut q) = f.write()
            {
                q.comandos.push(Comando::Escalar(
                    id as u32,
                    (
                        num(&sx).max(0.001),
                        num(&sy).max(0.001),
                        num(&sz).max(0.001),
                    ),
                ));
            }
        },
    );
    let f = fila.clone();
    motor.register_fn("renomear", move |id: i64, nome: &str| {
        if id >= 0
            && !nome.trim().is_empty()
            && let Ok(mut q) = f.write()
        {
            q.comandos
                .push(Comando::Renomear(id as u32, nome.trim().to_string()));
        }
    });
    let f = fila.clone();
    motor.register_fn("excluir", move |id: i64| {
        if id >= 0
            && let Ok(mut q) = f.write()
        {
            q.comandos.push(Comando::Excluir(id as u32));
        }
    });
    let f = fila.clone();
    motor.register_fn("avisar", move |msg: &str| {
        if let Ok(mut q) = f.write() {
            q.mensagens.push(msg.to_string());
        }
    });
    let f = fila.clone();
    motor.register_fn(
        "criar_vazio",
        move |nome: &str, x: Dynamic, y: Dynamic, z: Dynamic| -> i64 {
            let Ok(mut q) = f.write() else { return -1 };
            let id = q.proximo_id;
            q.proximo_id += 1;
            q.comandos.push(Comando::Criar(
                id,
                nome.to_string(),
                Tipo::Vazio,
                (num(&x), num(&y), num(&z)),
            ));
            i64::from(id)
        },
    );
    let f = fila.clone();
    motor.register_fn(
        "criar_caixa",
        move |nome: &str, x: Dynamic, y: Dynamic, z: Dynamic| -> i64 {
            let Ok(mut q) = f.write() else { return -1 };
            let id = q.proximo_id;
            q.proximo_id += 1;
            q.comandos.push(Comando::Criar(
                id,
                nome.to_string(),
                Tipo::Caixa {
                    tamanho: (1.0, 1.0, 1.0),
                    cor: (180, 180, 190),
                },
                (num(&x), num(&y), num(&z)),
            ));
            i64::from(id)
        },
    );
    let f = fila.clone();
    motor.register_fn(
        "criar_esfera",
        move |nome: &str, x: Dynamic, y: Dynamic, z: Dynamic| -> i64 {
            let Ok(mut q) = f.write() else { return -1 };
            let id = q.proximo_id;
            q.proximo_id += 1;
            q.comandos.push(Comando::Criar(
                id,
                nome.to_string(),
                Tipo::Esfera {
                    raio: 0.5,
                    cor: (180, 180, 190),
                },
                (num(&x), num(&y), num(&z)),
            ));
            i64::from(id)
        },
    );
    let f = fila.clone();
    motor.register_fn(
        "criar_sprite",
        move |nome: &str, x: Dynamic, y: Dynamic| -> i64 {
            let Ok(mut q) = f.write() else { return -1 };
            let id = q.proximo_id;
            q.proximo_id += 1;
            q.comandos.push(Comando::Criar(
                id,
                nome.to_string(),
                Tipo::Sprite {
                    arquivo: String::new(),
                    cor: (255, 255, 255),
                    opacidade: 1.0,
                    tamanho: (1.0, 1.0),
                    camada: 0,
                    ordem: 0,
                    espelhar_x: false,
                    espelhar_y: false,
                    pixelado: true,
                    folha: (1, 1),
                    quadro: 0,
                },
                (num(&x), num(&y), 0.0),
            ));
            i64::from(id)
        },
    );

    let ast = motor.compile(&codigo).map_err(|e| e.to_string())?;
    let mut cena = Map::new();
    let todos: Array = lista.iter().map(|(id, o)| retrato_objeto(*id, o)).collect();
    let sels: Array = lista
        .iter()
        .filter(|(id, _)| selecionados.contains(id))
        .map(|(id, o)| retrato_objeto(*id, o))
        .collect();
    cena.insert("total".into(), (lista.len() as i64).into());
    cena.insert("objetos".into(), todos.into());
    cena.insert("selecionados".into(), sels.into());

    let mut escopo = Scope::new();
    let _ = motor
        .call_fn::<Dynamic>(&mut escopo, &ast, "executar", (acao.to_string(), cena))
        .map_err(|e| e.to_string())?;

    let antes = lista.clone();
    let mut q = fila.write().map_err(|e| e.to_string())?;
    for cmd in q.comandos.drain(..) {
        match cmd {
            Comando::Mover(id, pos) => {
                if let Some((_, o)) = lista.iter_mut().find(|(n, _)| *n == id) {
                    o.posicao = pos;
                }
            }
            Comando::Girar(id, rot) => {
                if let Some((_, o)) = lista.iter_mut().find(|(n, _)| *n == id) {
                    o.rotacao = rot;
                }
            }
            Comando::Escalar(id, esc) => {
                if let Some((_, o)) = lista.iter_mut().find(|(n, _)| *n == id) {
                    o.escala = esc;
                }
            }
            Comando::Renomear(id, nome) => {
                if let Some((_, o)) = lista.iter_mut().find(|(n, _)| *n == id) {
                    o.nome = nome;
                }
            }
            Comando::Criar(id, nome, tipo, posicao) => {
                let nome = if nome.trim().is_empty() {
                    format!("Objeto {id}")
                } else {
                    nome
                };
                lista.push((
                    id,
                    Objeto {
                        nome,
                        pai: None,
                        material: None,
                        scripts: Vec::new(),
                        script: None,
                        papel: None,
                        posicao,
                        rotacao: (0.0, 0.0, 0.0),
                        escala: (1.0, 1.0, 1.0),
                        tipo,
                        fisica: None,
                        audio: None,
                        animacao: None,
                        particulas: None,
                        visual: None,
                        no_osso: None,
                        navegacao: None,
                        rede: None,
                        prefab: None,
                        logica: None,
                    },
                ));
            }
            Comando::Excluir(id) => {
                excluir_com_filhos(lista, id);
            }
        }
    }

    Ok(Resultado {
        mudou: *lista != antes,
        mensagens: std::mem::take(&mut q.mensagens),
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn objeto(nome: &str, tipo: Tipo, x: f32) -> Objeto {
        Objeto {
            nome: nome.into(),
            pai: None,
            material: None,
            scripts: Vec::new(),
            script: None,
            papel: None,
            posicao: (x, 0.0, 0.0),
            rotacao: (0.0, 0.0, 0.0),
            escala: (1.0, 1.0, 1.0),
            tipo,
            fisica: None,
            audio: None,
            animacao: None,
            particulas: None,
            visual: None,
            no_osso: None,
            navegacao: None,
            rede: None,
            prefab: None,
            logica: None,
        }
    }

    #[test]
    fn cria_lista_e_executa_extensao_preservando_camera() {
        let raiz = std::env::temp_dir().join(format!("chronos-ext-{}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        let arq = criar_exemplo(&raiz).unwrap();
        assert!(arq.is_file());

        let exts = listar(&raiz);
        assert_eq!(exts.len(), 1);
        assert_eq!(exts[0].nome, "Organizar seleção");
        assert_eq!(exts[0].acoes.len(), 2);
        assert!(exts[0].erro.is_none());

        let mut lista = vec![
            (0, objeto("Camera", Tipo::Camera, 0.0)),
            (1, objeto("Cubo", Tipo::Vazio, 1.4)),
        ];
        let res = executar(&raiz, &exts[0].arquivo, "alinhar", &mut lista, &[1]).unwrap();
        assert!(res.mudou);
        assert_eq!(lista[1].1.posicao, (1.0, 0.0, 0.0));
        assert!(!res.mensagens.is_empty());

        // Extensão que tenta excluir a câmera e cria uma caixa nova.
        fs::write(
            raiz.join("extensoes/teste.rhai"),
            "fn extensao() { #{ nome: \"T\", acoes: [#{ id: \"go\", titulo: \"Go\" }] } }\n\
             fn executar(acao, cena) { excluir(0); criar_caixa(\"Nova\", 3.0, 2.0, 1.0); }\n",
        )
        .unwrap();
        let res2 = executar(&raiz, "extensoes/teste.rhai", "go", &mut lista, &[]).unwrap();
        assert!(res2.mudou);
        assert!(lista.iter().any(|(_, o)| o.tipo == Tipo::Camera));
        assert!(
            lista
                .iter()
                .any(|(_, o)| o.nome == "Nova" && o.posicao == (3.0, 2.0, 1.0))
        );

        // O que está dentro vai junto; a câmera fica.
        let dentro = |nome: &str, tipo: Tipo, pai: u32| {
            let mut o = objeto(nome, tipo, 0.0);
            o.pai = Some(pai);
            o
        };
        let mut arvore = vec![
            (0, objeto("Carro", Tipo::Vazio, 0.0)),
            (1, dentro("Roda", Tipo::Vazio, 0)),
            (2, dentro("Calota", Tipo::Vazio, 1)),
            (3, dentro("Camera", Tipo::Camera, 0)),
        ];
        excluir_com_filhos(&mut arvore, 0);
        assert_eq!(arvore.len(), 1);
        assert_eq!((arvore[0].0, arvore[0].1.pai), (3, None));

        fs::remove_dir_all(raiz).unwrap();
    }
}
