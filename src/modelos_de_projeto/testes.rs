//! Cada modelo é criado numa pasta à parte, aberto e jogado até o fim, sem
//! janela.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::Duration,
};

use bevy::{prelude::*, time::TimeUpdateStrategy};

use super::*;
use crate::{
    cena::{self, Instantaneo, NaCena, PedidoDeCena},
    console::Console,
    entrada::{Entradas, Simulada},
    fisica::{FisicaPlugin, Mundo},
    jogo::{Jogo, JogoPlugin},
    mapa::MapaPlugin,
    navegacao::NavegacaoPlugin,
    scripts::{Interacao, Pedido, Scripts},
};

fn pasta(chave: &str, nome: &str) -> PathBuf {
    let pasta = std::env::temp_dir().join(format!(
        "chronos-modelo-{}-{chave}-{nome}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&pasta);
    pasta
}

fn arquivos_em(raiz: &Path, pasta: &Path, achados: &mut BTreeSet<String>) {
    for item in fs::read_dir(pasta).unwrap().flatten() {
        let caminho = item.path();
        if caminho.is_dir() {
            arquivos_em(raiz, &caminho, achados);
        } else {
            let relativo = caminho.strip_prefix(raiz).unwrap().to_string_lossy();
            achados.insert(relativo.replace('\\', "/"));
        }
    }
}

#[test]
fn a_lista_embutida_tem_todos_os_arquivos_das_pastas() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("projetos");
    for modelo in &MODELOS {
        let raiz = base.join(modelo.chave);
        let mut no_disco = BTreeSet::new();
        arquivos_em(&raiz, &raiz, &mut no_disco);
        let embutidos = modelo.arquivos.iter().map(|a| a.0.to_string()).collect();
        assert_eq!(no_disco, embutidos, "{}", modelo.chave);
        assert!(no_disco.contains("LEIA-ME.md"));
    }
    let pastas = fs::read_dir(base).unwrap().count();
    assert_eq!(pastas, MODELOS.len());
}

#[test]
fn cada_modelo_cria_um_projeto_valido_com_o_nome_pedido() {
    for modelo in &MODELOS {
        let pasta = pasta(modelo.chave, "nome");
        criar(&pasta, Some("Meu Jogo"), modelo.chave, None).unwrap();
        let projeto = Projeto {
            raiz: pasta.join("assets"),
        };
        let config = ConfigDoProjeto::tentar_ler(&projeto).unwrap();
        assert_eq!(config.nome, "Meu Jogo");
        assert_eq!(config.modo_2d, modelo.modo_2d);
        cena::ler(&projeto.raiz.join(&config.cena_inicial)).unwrap();
        for (caminho, _) in modelo.arquivos {
            if caminho.ends_with(".rhai") {
                let texto = fs::read_to_string(pasta.join(caminho)).unwrap();
                rhai::Engine::new_raw()
                    .compile(&texto)
                    .unwrap_or_else(|e| panic!("{caminho}: {e}"));
            }
        }
        assert!(
            criar(&pasta, None, modelo.chave, None).is_err(),
            "pasta ocupada"
        );
        fs::remove_dir_all(pasta).unwrap();
    }
    assert!(criar(&pasta("x", "y"), None, "corrida", None).is_err());
    assert_eq!(listar().lines().count(), MODELOS.len());
}

/// Um modelo aberto, em Play e pausado: cada passo é um quadro pedido, como o
/// MCP faz.
struct Partida {
    app: App,
    pasta: PathBuf,
}

impl Partida {
    fn nova(chave: &str, nome: &str) -> Self {
        let pasta = pasta(chave, nome);
        criar(&pasta, None, chave, None).unwrap();
        Self::abrir(pasta)
    }

    fn abrir(pasta: PathBuf) -> Self {
        let projeto = Projeto {
            raiz: pasta.join("assets"),
        };
        let config = ConfigDoProjeto::carregar(&projeto);
        let cena = cena::ler(&projeto.raiz.join(&config.cena_inicial)).unwrap();
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            JogoPlugin,
            FisicaPlugin,
            NavegacaoPlugin,
            MapaPlugin,
        ))
        .init_asset::<Image>()
        .init_resource::<cena::VersaoDosMateriais>()
        .init_asset::<StandardMaterial>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_message::<PedidoDeCena>()
        .insert_resource(projeto)
        .insert_resource(config)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        app.finish();
        app.cleanup();
        for (ordem, objeto) in cena.objetos.iter().enumerate() {
            cena::criar(
                &mut app.world_mut().commands(),
                ordem as u32,
                objeto.clone(),
            );
        }
        app.world_mut().flush();
        app.update();
        let mut jogo = app.world_mut().resource_mut::<Jogo>();
        jogo.iniciar(Instantaneo::default());
        jogo.alternar_pausa();
        let mut partida = Self { app, pasta };
        partida.passos(3, &[]);
        partida
    }

    fn passos(&mut self, quantos: u32, seguradas: &[&str]) {
        for _ in 0..quantos {
            let world = self.app.world_mut();
            world.resource_mut::<Entradas>().simular(Some(Simulada {
                seguradas: seguradas.iter().map(|s| s.to_string()).collect(),
                ..default()
            }));
            world.resource_mut::<Jogo>().avancar(1);
            self.app.update();
        }
    }

    fn entidade(&mut self, nome: &str) -> Entity {
        let world = self.app.world_mut();
        let mut consulta = world.query_filtered::<(Entity, &Name), With<NaCena>>();
        consulta
            .iter(world)
            .find(|o| o.1.as_str() == nome)
            .unwrap_or_else(|| panic!("não há \"{nome}\""))
            .0
    }

    fn existe(&mut self, nome: &str) -> bool {
        let world = self.app.world_mut();
        let mut consulta = world.query_filtered::<&Name, With<NaCena>>();
        consulta.iter(world).any(|n| n.as_str() == nome)
    }

    fn onde(&mut self, nome: &str) -> Vec3 {
        let e = self.entidade(nome);
        self.app.world().get::<Transform>(e).unwrap().translation
    }

    fn visivel(&mut self, nome: &str) -> Option<bool> {
        let e = self.entidade(nome);
        let estado = self.app.world().resource::<Mundo>().estados.get(&e)?;
        estado.variaveis.get("visivel")?.as_bool().ok()
    }

    fn clicar(&mut self, nome: &str) {
        let e = self.entidade(nome);
        let pedido = Pedido::Interface(e, Interacao::Clique);
        self.app.world().resource::<Scripts>().pedir(pedido);
        self.passos(3, &[]);
    }

    fn pausado_pelo_jogo(&self) -> bool {
        self.app.world().resource::<Jogo>().pausa_do_jogo
    }

    fn sem_erros(&self) {
        let texto = self.app.world().resource::<Console>().0.join("\n");
        assert!(!texto.contains("Erro"), "{texto}");
    }

    fn fim(self) {
        self.sem_erros();
        let _ = fs::remove_dir_all(&self.pasta);
    }

    /// A tela inicial segura o jogo até o "Jogar".
    fn comecar(&mut self) {
        assert_eq!(self.visivel("Tela inicial"), Some(true));
        assert!(self.pausado_pelo_jogo());
        self.clicar("Jogar");
        assert!(!self.pausado_pelo_jogo());
        assert_eq!(self.visivel("Tela inicial"), Some(false));
    }
}

#[test]
fn os_vazios_pausam_e_continuam() {
    for chave in ["vazio-3d", "vazio-2d"] {
        let mut p = Partida::nova(chave, "pausa");
        p.passos(30, &[]);
        assert!(!p.pausado_pelo_jogo());
        p.passos(3, &["esc"]);
        assert!(p.pausado_pelo_jogo(), "{chave}");
        assert_eq!(p.visivel("Menu de pausa"), Some(true));
        p.clicar("Continuar");
        assert!(!p.pausado_pelo_jogo(), "{chave}");
        p.fim();
    }
}

/// Anda o herói até o ponto, pelo teclado, até `chegou`.
fn andar(p: &mut Partida, quem: &str, alvo: Vec3, chegou: impl Fn(&mut Partida) -> bool) {
    for quadro in 0..900 {
        if chegou(p) {
            return;
        }
        let de = p.onde(quem);
        let mut teclas = Vec::new();
        if alvo.x - de.x > 0.15 {
            teclas.push("d");
        }
        if de.x - alvo.x > 0.15 {
            teclas.push("a");
        }
        if alvo.z - de.z > 0.15 {
            teclas.push("s");
        }
        if de.z - alvo.z > 0.15 {
            teclas.push("w");
        }
        // Perto de um cristal alto, pula.
        if alvo.y > 1.5 && de.distance(alvo) < 3.0 && quadro % 20 < 3 {
            teclas.push("espaco");
        }
        p.passos(1, &teclas);
    }
    panic!("não chegou a {alvo}: parou em {}", p.onde(quem));
}

#[test]
fn a_aventura_se_vence_pegando_os_cristais() {
    let mut p = Partida::nova("aventura-3d", "vence");
    p.comecar();
    // O guarda fica de fora: a derrota é o outro teste.
    let guarda = p.entidade("Inimigo");
    p.app.world_mut().despawn(guarda);
    for n in [2, 1, 3, 4, 5] {
        let nome = format!("Cristal {n}");
        let alvo = p.onde(&nome);
        andar(&mut p, "Heroi", alvo, |p| p.visivel(&nome) == Some(false));
    }
    p.passos(10, &[]);
    assert_eq!(p.visivel("Vitoria"), Some(true));
    assert!(p.pausado_pelo_jogo());
    p.clicar("De novo (Vitoria)");
    p.passos(5, &[]);
    assert!(!p.pausado_pelo_jogo());
    assert_eq!(p.visivel("Vitoria"), None);
    assert_eq!(p.visivel("Cristal 1"), None);
    p.fim();
}

#[test]
fn na_aventura_o_guarda_tira_as_vidas() {
    let mut p = Partida::nova("aventura-3d", "perde");
    p.comecar();
    let inicio = p.onde("Heroi");
    for _ in 0..3600 {
        if p.visivel("Derrota") == Some(true) {
            break;
        }
        let guarda = p.onde("Inimigo");
        let de = p.onde("Heroi");
        let mut teclas = Vec::new();
        teclas.push(if guarda.x > de.x { "d" } else { "a" });
        teclas.push(if guarda.z > de.z { "s" } else { "w" });
        p.passos(1, &teclas);
    }
    assert_eq!(
        p.visivel("Derrota"),
        Some(true),
        "herói em {}",
        p.onde("Heroi")
    );
    assert!(p.onde("Heroi").distance(inicio) < 1.0);
    p.fim();
}

#[test]
fn a_plataforma_se_vence_chegando_na_bandeira() {
    let mut p = Partida::nova("plataforma-2d", "vence");
    p.comecar();
    // De onde o herói pula para passar espinhos e buracos; a gosma anda, e o
    // pulo dela é pela distância.
    let pulos = [-11.8, 1.6];
    let mut quedas = Vec::new();
    for quadro in 0..1800 {
        if p.visivel("Vitoria") == Some(true) {
            break;
        }
        let x = p.onde("Heroi").x;
        let ate_a_gosma = p.onde("Gosma").x - x;
        let mut teclas = vec!["d"];
        let ponto = pulos.iter().any(|&de| x > de && x < de + 0.6);
        if (ponto || (1.0..3.0).contains(&ate_a_gosma)) && quadro % 4 < 2 {
            teclas.push("espaco");
        }
        p.passos(1, &teclas);
        if p.onde("Heroi").x < x - 3.0 {
            quedas.push(x);
        }
    }
    assert_eq!(
        p.visivel("Vitoria"),
        Some(true),
        "parou em {}, voltou de {quedas:?}",
        p.onde("Heroi")
    );
    assert!(p.pausado_pelo_jogo());
    p.fim();
}

#[test]
fn na_plataforma_os_espinhos_tiram_as_vidas() {
    let mut p = Partida::nova("plataforma-2d", "perde");
    p.comecar();
    for _ in 0..900 {
        if p.visivel("Derrota") == Some(true) {
            break;
        }
        p.passos(1, &["d"]);
    }
    assert_eq!(p.visivel("Derrota"), Some(true), "em {}", p.onde("Heroi"));
    assert!(p.visivel("Moeda 1") == Some(false), "a moeda do caminho");
    p.fim();
}

/// Os blocos de código do tutorial, pelo arquivo citado antes de cada um.
fn scripts_do_tutorial() -> Vec<(String, String)> {
    let texto = include_str!("../../docs/tutorial.md").replace('\r', "");
    let mut achados = Vec::new();
    for pedaco in texto.split("O arquivo é `").skip(1) {
        let (arquivo, resto) = pedaco.split_once('`').unwrap();
        let (_, codigo) = resto.split_once("```rhai\n").unwrap();
        let (codigo, _) = codigo.split_once("```").unwrap();
        achados.push((arquivo.to_string(), codigo.to_string()));
    }
    achados
}

/// O jogo dos passos 1 a 9, com os scripts copiados do texto.
#[test]
fn o_jogo_do_tutorial_se_vence_e_recomeca() {
    let pasta = pasta("vazio-3d", "tutorial");
    criar(&pasta, None, "vazio-3d", None).unwrap();
    let scripts = scripts_do_tutorial();
    let nomes: Vec<&str> = scripts.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(
        nomes,
        ["jogador", "camera", "moeda", "placar", "vitoria"].map(|n| format!("scripts/{n}.rhai"))
    );
    for (arquivo, codigo) in &scripts {
        fs::write(pasta.join("assets").join(arquivo), codigo).unwrap();
    }

    let caminho = pasta.join("assets/cenas/principal.ron");
    let mut cena = fs::read_to_string(&caminho).unwrap().replace('\r', "");
    cena = cena.replace(
        "tipo: Camera",
        "tipo: Camera, scripts: [\"scripts/camera.rhai\"]",
    );
    let tela = cena::ler(&caminho)
        .unwrap()
        .objetos
        .iter()
        .position(|o| o.nome == "Tela")
        .unwrap();
    let total = cena::ler(&caminho).unwrap().objetos.len();
    let mut novos = String::from(
        "(nome: \"Jogador\", posicao: (0.0, 1.0, 3.0), \
         tipo: Capsula(raio: 0.5, comprimento: 1.0, cor: (200, 200, 200)), \
         fisica: Some((personagem: Some((raio: 0.5, altura: 2.0)))), \
         scripts: [\"scripts/jogador.rhai\"]),\n",
    );
    for (i, (x, z)) in [(4.0, 0.0), (-4.0, 0.0), (0.0, -4.0)].iter().enumerate() {
        novos += &format!(
            "(nome: \"Moeda {}\", posicao: ({x:.1}, 1.0, {z:.1}), \
             tipo: Caixa(tamanho: (0.5, 0.5, 0.5), cor: (200, 200, 200)), \
             fisica: Some((colisores: [(forma: Caixa(tamanho: (0.5, 0.5, 0.5)), gatilho: true)])), \
             scripts: [\"scripts/moeda.rhai\"], logica: Some((grupos: [\"moedas\"]))),\n",
            i + 1
        );
    }
    novos += &format!(
        "(nome: \"Placar\", pai: Some({tela}), posicao: (0.0, 300.0, 0.0), \
         tipo: Texto(texto: \"Texto\", tamanho: 24.0, cor: (255, 255, 255)), \
         scripts: [\"scripts/placar.rhai\"]),\n"
    );
    // O grupo vem depois das três moedas e do placar.
    let vitoria = total + 5;
    novos += &format!(
        "(nome: \"Vitoria\", pai: Some({tela}), \
         tipo: Grupo(direcao: Coluna, tela_inteira: true), \
         scripts: [\"scripts/vitoria.rhai\"], logica: Some((grupos: [\"fim\"], oculto: true))),\n\
         (nome: \"De novo\", pai: Some({vitoria}), \
         tipo: Botao(texto: \"De novo\", tamanho: (200.0, 48.0)), \
         logica: Some((eventos: [(evento: \"ao_clicar\", acao: Some(Continuar)), \
         (evento: \"ao_clicar\", acao: Some(TrocarCena(\"cenas/principal.ron\")))]))),\n"
    );
    let fim = cena.rfind("    ],").unwrap();
    cena.insert_str(fim, &novos);
    fs::write(&caminho, cena).unwrap();

    let mut p = Partida::abrir(pasta);
    p.passos(30, &[]);
    let inicio = p.onde("Jogador");
    assert!(inicio.y > 0.8, "em pé no chão: {inicio}");
    for n in 1..=3 {
        let nome = format!("Moeda {n}");
        let alvo = p.onde(&nome);
        andar(&mut p, "Jogador", alvo, |p| !p.existe(&nome));
    }
    p.passos(10, &[]);
    assert_eq!(p.visivel("Vitoria"), Some(true));
    assert!(p.pausado_pelo_jogo());
    p.clicar("De novo");
    p.passos(5, &[]);
    assert!(!p.pausado_pelo_jogo());
    assert!(p.existe("Moeda 1"));
    p.fim();
}
