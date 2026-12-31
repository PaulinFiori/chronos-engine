//! O que fazer com os arquivos que outro programa mudou (`vigia.rs`). Um
//! arquivo pela metade ou inválido nunca troca o que está na tela.

use std::path::Path;

use crate::{
    cena::{self, ArquivoDaCena, Cena, Instantaneo, Tipo, UsaMaterial, VersaoDosMateriais},
    config::{ARQUIVO_DO_PROJETO, ConfigDoProjeto},
    console::Console,
    jogo::Jogo,
    projeto::{Material, Projeto, conferir_modelo},
    scripts::Scripts,
    vigia::{Mudanca, MudouFora},
};
use bevy::{ecs::system::SystemParam, prelude::*};

#[derive(SystemParam)]
pub struct Alvos<'w, 's> {
    projeto: Res<'w, Projeto>,
    console: ResMut<'w, Console>,
    scripts: ResMut<'w, Scripts>,
    versao: ResMut<'w, VersaoDosMateriais>,
    config: ResMut<'w, ConfigDoProjeto>,
    arquivo: ResMut<'w, ArquivoDaCena>,
    jogo: Res<'w, Jogo>,
    materiais: Query<'w, 's, &'static UsaMaterial>,
    tipos: Query<'w, 's, &'static Tipo>,
    // Sem ele (nos testes), os modelos não carregam.
    servidor: Option<Res<'w, AssetServer>>,
}

/// Atende tudo menos a cena aberta, que o editor resolve ao desenhar, e os
/// áudios, que são do `audio.rs`.
pub fn arquivos(mut mudancas: MessageReader<MudouFora>, mut alvos: Alvos) {
    for mudanca in mudancas.read() {
        atender(mudanca, &mut alvos);
    }
}

fn atender(mudanca: &MudouFora, alvos: &mut Alvos) {
    let caminho = &mudanca.caminho;
    let nome = alvos.projeto.relativo(caminho);
    let como = mudanca.mudanca.nome();
    let excluido = mudanca.mudanca == Mudanca::Excluido;
    let extensao = caminho.extension().and_then(|e| e.to_str()).unwrap_or("");
    let mantido = |console: &mut Console, erro: String| {
        console.escrever(format!(
            "Aviso: {nome} está incompleto ou inválido; mantive o que estava. {erro}"
        ));
    };

    if *caminho == alvos.arquivo.caminho {
        alvos.arquivo.mudou_fora = true;
        if alvos.jogo.rodando() {
            alvos.console.escrever(format!(
                "A cena aberta foi mudada no disco: recarrega depois do Parar ({nome})."
            ));
        }
    } else if nome == ARQUIVO_DO_PROJETO {
        match ConfigDoProjeto::tentar_ler(&alvos.projeto) {
            Ok(nova) => {
                if *alvos.config != nova {
                    *alvos.config = nova;
                    alvos.console.escrever("projeto.ron relido do disco");
                }
            }
            Err(erro) => mantido(&mut alvos.console, erro),
        }
    } else if extensao == "rhai" {
        match alvos.scripts.reler(&alvos.projeto.raiz, &nome) {
            Ok(()) => alvos
                .console
                .escrever(format!("Script {como} no disco: {nome}")),
            Err(erro) => mantido(&mut alvos.console, erro),
        }
    } else if extensao == "ron"
        && (nome.starts_with("materiais/") || alvos.materiais.iter().any(|m| m.0 == nome))
    {
        match Material::ler_resolvido(&alvos.projeto.raiz, &nome) {
            Err(erro) if !excluido => mantido(&mut alvos.console, erro),
            _ => {
                alvos.versao.0 += 1;
                alvos
                    .console
                    .escrever(format!("Material {como} no disco: {nome}"));
            }
        }
    } else if nome.starts_with("prefabs/") && extensao == "ron" {
        match cena::ler_objetos(caminho) {
            Err(erro) if !excluido => mantido(&mut alvos.console, erro),
            // Como ao reabrir o editor: as cópias da cena guardam o que têm.
            _ => alvos.console.escrever(format!(
                "Prefab {como} no disco: {nome}. Vale para cópias novas; as da cena não mudam."
            )),
        }
    } else if nome.starts_with("idiomas/") && extensao == "ron" {
        alvos.versao.0 += 1;
        alvos
            .console
            .escrever(format!("Idioma {como} no disco: {nome}"));
    } else if nome.starts_with("extensoes/") && extensao == "rhai" {
        alvos.versao.0 += 1;
        alvos
            .console
            .escrever(format!("Extensão {como} no disco: {nome}"));
    } else if nome.starts_with("modelos/") {
        recarregar_modelos(mudanca, &nome, alvos);
    } else if matches!(
        extensao,
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tga" | "hdr" | "ktx2"
    ) {
        if let Some(servidor) = &alvos.servidor
            && !excluido
        {
            servidor.reload(nome.clone());
        }
        // Materiais e céu leem a imagem por conta própria.
        alvos.versao.0 += 1;
        alvos
            .console
            .escrever(format!("Imagem {como} no disco: {nome}"));
    } else if extensao == "wgsl" {
        alvos.versao.0 += 1;
        alvos
            .console
            .escrever(format!("Shader {como} no disco: {nome}"));
    } else if !matches!(extensao, "ogg" | "oga" | "wav" | "mp3" | "flac") {
        alvos
            .console
            .escrever(format!("Arquivo {como} no disco: {nome}"));
    }
}

/// Recarrega os modelos da cena que são o arquivo mudado ou o usam.
fn recarregar_modelos(mudanca: &MudouFora, nome: &str, alvos: &mut Alvos) {
    let como = mudanca.mudanca.nome();
    alvos
        .console
        .escrever(format!("Modelo {como} no disco: {nome}"));
    if mudanca.mudanca == Mudanca::Excluido {
        return;
    }
    let mut modelos: Vec<&str> = alvos
        .tipos
        .iter()
        .filter_map(|t| match t {
            // Com dependências, o modelo tem uma pasta só dele em `modelos/`.
            Tipo::Modelo { arquivo } => {
                let pasta = Path::new(arquivo).parent()?;
                let usa = arquivo == nome
                    || pasta != Path::new("modelos") && Path::new(nome).starts_with(pasta);
                usa.then_some(arquivo.as_str())
            }
            _ => None,
        })
        .collect();
    modelos.sort_unstable();
    modelos.dedup();
    for modelo in modelos {
        if let Err(erro) = conferir_modelo(&alvos.projeto.raiz.join(modelo)) {
            alvos.console.escrever(format!(
                "Aviso: {modelo} está incompleto; mantive o que estava. {erro}"
            ));
            continue;
        }
        if let Some(servidor) = &alvos.servidor {
            if modelo != nome {
                servidor.reload(nome.to_string());
            }
            servidor.reload(modelo.to_string());
        }
    }
}

/// O que sobrou para o editor fazer com a cena aberta.
#[derive(Default)]
pub struct DaCena {
    /// A janela da pergunta está na tela.
    pub perguntando: bool,
    /// Trocar a cena por esta (e o texto de onde ela veio).
    pub recarregar: Option<(Cena, String)>,
}

/// A cena no formato da memória, com os números que `Substituir` vai usar.
pub fn retrato(cena: &Cena) -> Instantaneo {
    Instantaneo((0..).zip(cena.objetos.iter().cloned()).collect())
}

/// A cena aberta mudou (ou um salvamento foi recusado): recarrega, pergunta,
/// ou espera. Sem `mudou_fora` não há o que fazer.
pub fn cena(
    // Mostra a janela: recebe o nome e se o arquivo novo abre.
    perguntar: impl FnOnce(&str, bool) -> Option<bool>,
    arquivo: &mut ArquivoDaCena,
    atual: &Instantaneo,
    jogando: bool,
    console: &mut Console,
) -> DaCena {
    let nada = DaCena::default();
    let texto = match std::fs::read_to_string(&arquivo.caminho) {
        Ok(texto) => texto,
        Err(erro) => {
            if erro.kind() == std::io::ErrorKind::NotFound {
                console.escrever("A cena aberta foi excluída do disco. Ctrl+S a grava de novo.");
                arquivo.salvo = None;
                arquivo.no_disco = None;
            } else {
                console.escrever(format!("Aviso: a cena aberta não pôde ser lida: {erro}"));
            }
            arquivo.mudou_fora = false;
            arquivo.recusou = false;
            return nada;
        }
    };
    if arquivo.no_disco.as_ref() == Some(&texto) {
        arquivo.mudou_fora = false;
        arquivo.recusou = false;
        return nada;
    }
    // Durante o Play a cena não muda; depois do Parar, resolve.
    if jogando {
        return nada;
    }
    let nova = cena::interpretar(&texto).and_then(cena::conferir);
    let pendente = arquivo.pode_salvar && arquivo.salvo.as_ref() != Some(&atual.cena());
    match nova {
        // Sem uma recusa de salvamento, um arquivo ruim só espera mudar.
        Err(erro) if !arquivo.recusou => {
            console.escrever(format!(
                "Aviso: a cena no disco está incompleta ou inválida; mantive a da tela. {erro}"
            ));
            arquivo.mudou_fora = false;
            nada
        }
        Ok(nova) if arquivo.salvo.as_ref() == Some(&nova) && arquivo.pode_salvar => {
            arquivo.no_disco = Some(texto);
            arquivo.mudou_fora = false;
            arquivo.recusou = false;
            nada
        }
        Ok(nova) if !pendente => DaCena {
            perguntando: false,
            recarregar: Some((nova, texto)),
        },
        nova => {
            let nome = arquivo
                .caminho
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            match perguntar(&nome, nova.is_ok()) {
                Some(true) => DaCena {
                    perguntando: false,
                    recarregar: nova.ok().map(|n| (n, texto)),
                },
                Some(false) => {
                    // A da pessoa fica, marcada como não salva.
                    arquivo.salvo = nova.ok();
                    arquivo.no_disco = Some(texto);
                    arquivo.pode_salvar = true;
                    arquivo.mudou_fora = false;
                    arquivo.recusou = false;
                    console.escrever("Mantida a cena da tela; Ctrl+S grava por cima do arquivo.");
                    nada
                }
                None => DaCena {
                    perguntando: true,
                    recarregar: None,
                },
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use std::path::PathBuf;

    use super::*;
    use crate::cena::{CenaPlugin, DadosDaCena, NaCena, PedidoDeCena, capturar};

    struct Mesa {
        app: App,
        caminho: PathBuf,
    }

    impl Mesa {
        fn nova(nome: &str) -> Self {
            let caminho = std::env::temp_dir()
                .join(format!("chronos-fora-{}-{nome}.ron", std::process::id()));
            let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
            std::fs::copy(original, &caminho).unwrap();
            let mut app = App::new();
            app.init_resource::<Assets<Mesh>>()
                .init_resource::<Assets<StandardMaterial>>()
                .add_plugins(CenaPlugin);
            app.world_mut().resource_mut::<ArquivoDaCena>().caminho = caminho.clone();
            app.update();
            let mut mesa = Self { app, caminho };
            // Como o editor faz no primeiro desenho depois de ler.
            let atual = mesa.retrato();
            let mut arquivo = mesa.app.world_mut().resource_mut::<ArquivoDaCena>();
            arquivo.salvo = Some(atual.cena());
            mesa
        }

        fn retrato(&mut self) -> Instantaneo {
            use bevy::ecs::system::RunSystemOnce;
            self.app
                .world_mut()
                .run_system_once(|objetos: DadosDaCena| capturar(&objetos))
                .unwrap()
        }

        fn pedir(&mut self, pedido: PedidoDeCena) {
            self.app.world_mut().write_message(pedido);
            self.app.update();
        }

        fn mover_o_jogador(&mut self) {
            let mundo = self.app.world_mut();
            let mut consulta = mundo.query_filtered::<(&Name, &mut Transform), With<NaCena>>();
            for (nome, mut transform) in consulta.iter_mut(mundo) {
                if nome.as_str() == "Jogador" {
                    transform.translation.x += 1.0;
                }
            }
        }

        /// Outro programa muda o nome do chão.
        fn escrever_por_fora(&mut self, chao: &str) -> String {
            let mut cena = cena::ler(&self.caminho).unwrap();
            cena.objetos[0].nome = chao.into();
            let texto = cena::texto(&cena).unwrap();
            std::fs::write(&self.caminho, &texto).unwrap();
            self.app
                .world_mut()
                .resource_mut::<ArquivoDaCena>()
                .mudou_fora = true;
            texto
        }

        fn resolver(&mut self, jogando: bool) -> (DaCena, Vec<String>) {
            let atual = self.retrato();
            let mut console = Console::default();
            let mundo = self.app.world_mut();
            let mut arquivo = mundo.resource_mut::<ArquivoDaCena>();
            // A pergunta fica sem resposta, como a janela aberta.
            let saida = cena(|_, _| None, &mut arquivo, &atual, jogando, &mut console);
            (saida, console.0)
        }

        fn disco(&self) -> String {
            std::fs::read_to_string(&self.caminho).unwrap()
        }
    }

    impl Drop for Mesa {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.caminho);
        }
    }

    #[test]
    fn sem_mudancas_minhas_recarrega_mas_nao_durante_o_play() {
        let mut mesa = Mesa::nova("recarrega");
        let texto = mesa.escrever_por_fora("Piso");
        let (no_play, _) = mesa.resolver(true);
        assert!(no_play.recarregar.is_none() && !no_play.perguntando);

        let (depois, _) = mesa.resolver(false);
        let (nova, lido) = depois.recarregar.expect("recarrega sozinho");
        assert_eq!(lido, texto);
        mesa.pedir(PedidoDeCena::Substituir(nova, lido));
        assert_eq!(mesa.retrato().0[0].1.nome, "Piso");
        let arquivo = mesa.app.world().resource::<ArquivoDaCena>();
        assert!(!arquivo.mudou_fora && arquivo.pode_salvar);
    }

    #[test]
    fn salvar_nao_apaga_o_de_fora_e_com_pendencias_pergunta() {
        let mut mesa = Mesa::nova("pergunta");
        mesa.mover_o_jogador();
        let texto = mesa.escrever_por_fora("Piso");
        // O Ctrl+S antes mesmo de a vigia perceber.
        mesa.app
            .world_mut()
            .resource_mut::<ArquivoDaCena>()
            .mudou_fora = false;
        mesa.pedir(PedidoDeCena::Salvar);
        assert_eq!(mesa.disco(), texto);
        let arquivo = mesa.app.world().resource::<ArquivoDaCena>();
        assert!(arquivo.mudou_fora && arquivo.recusou);

        let (pergunta, _) = mesa.resolver(false);
        assert!(pergunta.perguntando && pergunta.recarregar.is_none());
    }

    #[test]
    fn arquivo_pela_metade_nao_troca_a_tela_e_um_bom_depois_vale() {
        let mut mesa = Mesa::nova("metade");
        let antes = mesa.retrato();
        let inteiro = mesa.disco();
        std::fs::write(&mesa.caminho, &inteiro[..inteiro.len() / 2]).unwrap();
        mesa.app
            .world_mut()
            .resource_mut::<ArquivoDaCena>()
            .mudou_fora = true;
        let (metade, avisos) = mesa.resolver(false);
        assert!(metade.recarregar.is_none() && !metade.perguntando);
        assert!(avisos[0].contains("incompleta"), "{avisos:?}");
        assert_eq!(mesa.retrato(), antes);
        // Nem o Ctrl+S passa por cima sem perguntar.
        mesa.pedir(PedidoDeCena::Salvar);
        assert_eq!(mesa.disco().len(), inteiro.len() / 2);
        assert!(mesa.resolver(false).0.perguntando);

        std::fs::write(&mesa.caminho, &inteiro).unwrap();
        mesa.escrever_por_fora("Piso");
        assert!(mesa.resolver(false).0.recarregar.is_some());
    }

    #[test]
    fn material_e_projeto_invalidos_nao_apagam_o_que_vale() {
        let raiz = std::env::temp_dir().join(format!("chronos-fora-{}-mat", std::process::id()));
        std::fs::create_dir_all(raiz.join("materiais")).unwrap();
        let material = raiz.join("materiais/a.ron");
        let projeto = raiz.join(ARQUIVO_DO_PROJETO);
        std::fs::write(&material, "(cor: (1,").unwrap();
        std::fs::write(&projeto, "(nome:").unwrap();

        let mut app = App::new();
        app.insert_resource(Projeto { raiz: raiz.clone() })
            .insert_resource(ConfigDoProjeto {
                nome: "Meu".into(),
                ..default()
            })
            .insert_resource(ArquivoDaCena::novo(raiz.join("cenas/x.ron")))
            .init_resource::<Console>()
            .init_resource::<Scripts>()
            .init_resource::<VersaoDosMateriais>()
            .init_resource::<Jogo>()
            .add_message::<MudouFora>()
            .add_systems(Update, arquivos);
        let mudar = |app: &mut App, caminho: &Path| {
            app.world_mut().write_message(MudouFora {
                caminho: caminho.to_path_buf(),
                mudanca: Mudanca::Mudado,
            });
            app.update();
        };
        mudar(&mut app, &material);
        mudar(&mut app, &projeto);
        assert_eq!(app.world().resource::<VersaoDosMateriais>().0, 0);
        assert_eq!(app.world().resource::<ConfigDoProjeto>().nome, "Meu");

        std::fs::write(
            &material,
            "(cor: (1, 2, 3), metalico: 0.0, rugosidade: 0.5)",
        )
        .unwrap();
        std::fs::write(&projeto, "(nome: \"Outro\")").unwrap();
        mudar(&mut app, &material);
        mudar(&mut app, &projeto);
        assert_eq!(app.world().resource::<VersaoDosMateriais>().0, 1);
        assert_eq!(app.world().resource::<ConfigDoProjeto>().nome, "Outro");
        std::fs::remove_dir_all(raiz).unwrap();
    }
}
