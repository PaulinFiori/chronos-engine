//! Despacho de comandos, menus, janelas, MCP, scripts e saída do editor.

use bevy::prelude::*;

use super::{
    Estado, Objetos, Painel, extensoes, hierarquia, historico, janelas, menu, prefab, tema,
    vista::Aba,
};
use crate::{
    audio::Audio,
    cena::{Cena, Instantaneo, PedidoDeCena, UsaScripts},
    config::ConfigDoProjeto,
    exportar,
    fisica::Fisica,
    projeto::Projeto,
};

/// O que a barra de cima e os atalhos podem pedir.
#[derive(Clone, Copy)]
pub(super) enum Comando {
    Salvar,
    Recarregar,
    Desfazer,
    Refazer,
    Jogar,
    Pausar,
    Passo,
}

pub(super) struct ResultadoMenu {
    pub comando: Option<Comando>,
    pub acao: Option<hierarquia::Acao>,
}

pub(super) struct ContextoMenu<'a> {
    pub retrato: &'a Instantaneo,
    pub alterada: bool,
    pub selecionados: Vec<Entity>,
}

/// Executa o item escolhido na barra de menus (ou `Pedido::Sair` vindo do sistema).
pub(super) fn executar_pedido_do_menu(
    pedido: menu::Pedido,
    estado: &mut Estado,
    commands: &mut Commands,
    cena: &mut ParamSet<(crate::cena::DadosDaCena, Objetos)>,
    janela_app: &mut Window,
    ctx: ContextoMenu<'_>,
) -> ResultadoMenu {
    let ContextoMenu {
        retrato,
        alterada,
        selecionados,
    } = ctx;
    use menu::Pedido;
    let mut comando = None;
    let mut acao = None;
    match pedido {
        Pedido::NovoProjeto => {
            *estado.janela = janelas::Janela::NovoProjeto {
                nome: String::new(),
                onde: "~/Jogos".into(),
                // O vazio do mesmo tipo do projeto aberto.
                modelo: usize::from(estado.config.modo_2d),
                versionamento: None,
            };
        }
        Pedido::NovaCena if alterada => salve_antes(estado),
        Pedido::NovaCena => *estado.janela = janelas::Janela::NovaCena(String::new()),
        Pedido::AbrirCena => *estado.janela = janelas::Janela::AbrirCena,
        Pedido::Salvar => comando = Some(Comando::Salvar),
        Pedido::SalvarComo => {
            *estado.janela = janelas::Janela::SalvarComo(String::new());
        }
        Pedido::Sair => {
            solicitar_saida(
                alterada || estado.codigo.alterado(),
                &mut estado.janela,
                &mut estado.sair,
            );
        }
        Pedido::MinimizarJanela => janela_app.set_minimized(true),
        Pedido::AlternarTelaCheia => {
            janela_app.mode = match janela_app.mode {
                bevy::window::WindowMode::Windowed => {
                    bevy::window::WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                }
                _ => bevy::window::WindowMode::Windowed,
            };
        }
        Pedido::ArrastarJanela => janela_app.start_drag_move(),
        Pedido::Desfazer => comando = Some(Comando::Desfazer),
        Pedido::Refazer => comando = Some(Comando::Refazer),
        Pedido::Jogar => comando = Some(Comando::Jogar),
        Pedido::Copiar | Pedido::Recortar => {
            *estado.copiados = hierarquia::copiar(&cena.p1(), &selecionados);
            if matches!(pedido, Pedido::Recortar) {
                acao = Some(hierarquia::Acao::Excluir(selecionados));
            }
        }
        Pedido::Colar => {
            acao = Some(hierarquia::Acao::Colar(estado.copiados.clone()));
        }
        Pedido::Duplicar => acao = Some(hierarquia::Acao::Duplicar(selecionados)),
        Pedido::Excluir => acao = Some(hierarquia::Acao::Excluir(selecionados)),
        Pedido::NovoObjeto(nome, tipo) => {
            acao = Some(hierarquia::Acao::Criar(nome, tipo));
        }
        Pedido::Criar(item) => {
            estado.painel.criar(item, &estado.projeto);
        }
        Pedido::Importar => *estado.janela = janelas::Janela::Importar(String::new()),
        Pedido::Atualizar => {
            estado.versao.0 += 1;
            estado.scripts.limpar();
            estado.console.escrever("Arquivos relidos");
        }
        Pedido::Fisica(fisica) => {
            for &alvo in &selecionados {
                if fisica.vazia() {
                    commands.entity(alvo).remove::<Fisica>();
                } else {
                    commands.entity(alvo).insert(fisica.clone());
                }
            }
        }
        Pedido::Script(arquivo) => {
            for item in cena.p1().iter_many(&selecionados).flatten() {
                let mut scripts = item.6.map_or_else(Vec::new, |s| s.0.clone());
                if !scripts.contains(&arquivo) {
                    scripts.push(arquivo.clone());
                    commands.entity(item.0).insert(UsaScripts(scripts));
                }
            }
        }
        Pedido::MostrarProjeto => {
            estado.layout.mostrar(Painel::Projeto);
        }
        Pedido::MostrarConsole => {
            estado.layout.mostrar(Painel::Console);
        }
        Pedido::RestaurarLayout => estado.layout.restaurar(),
        Pedido::Tutorial => estado.layout.mostrar(Painel::Tutorial),
        Pedido::Documentacao => *estado.janela = janelas::Janela::Documentacao,
        Pedido::ApiDosScripts => *estado.janela = janelas::Janela::ApiDosScripts,
        Pedido::Sobre => *estado.janela = janelas::Janela::Sobre,
        Pedido::Mcp => *estado.janela = janelas::Janela::Mcp,
        Pedido::Preferencias => {
            let mut rascunho = estado.preferencias.clone();
            rascunho.tema = tema::atual();
            *estado.janela = janelas::Janela::Preferencias(rascunho);
        }
        Pedido::Tema(novo) => {
            *estado.tema = novo;
            estado.preferencias.tema = novo;
            if let Err(erro) = estado.preferencias.gravar() {
                estado.console.escrever(format!("Erro: {erro}"));
            }
        }
        Pedido::AreaNavegavel(mostrar) => {
            estado.preferencias.area_navegavel = mostrar;
            if let Err(erro) = estado.preferencias.gravar() {
                estado.console.escrever(format!("Erro: {erro}"));
            }
        }
        Pedido::ExecutarExtensao(arq, id_acao) => {
            let mut lista = retrato.0.clone();
            let ids: Vec<u32> = {
                let objs = cena.p1();
                selecionados
                    .iter()
                    .filter_map(|&e| objs.get(e).ok().map(|o| o.1.0))
                    .collect()
            };
            match extensoes::executar(&estado.projeto.raiz, &arq, &id_acao, &mut lista, &ids) {
                Ok(res) => {
                    for msg in res.mensagens {
                        estado.console.escrever(msg);
                    }
                    if res.mudou {
                        estado
                            .pedidos
                            .write(PedidoDeCena::Restaurar(Instantaneo(lista)));
                    }
                }
                Err(erro) => {
                    estado
                        .console
                        .escrever(format!("Erro na extensão {arq}: {erro}"));
                    estado.layout.mostrar(Painel::Console);
                }
            }
        }
        Pedido::NovaExtensao => match extensoes::criar_exemplo(&estado.projeto.raiz) {
            Ok(caminho) => {
                estado.versao.0 += 1;
                estado.console.escrever(format!(
                    "Extensão criada: {}",
                    estado.projeto.relativo(&caminho)
                ));
                abrir_script(estado, &caminho);
            }
            Err(erro) => {
                estado
                    .console
                    .escrever(format!("Erro ao criar extensão: {erro}"));
                estado.layout.mostrar(Painel::Console);
            }
        },
        Pedido::RecarregarExtensoes => {
            estado.versao.0 += 1;
            estado
                .extensoes
                .recarregar(&estado.projeto.raiz, estado.versao.0);
            estado.console.escrever(format!(
                "{} extensão(ões) carregada(s)",
                estado.extensoes.lista.len()
            ));
        }
        Pedido::ColisoresNoPlay(mostrar) => {
            estado.preferencias.colisores_no_play = mostrar;
            if let Err(erro) = estado.preferencias.gravar() {
                estado.console.escrever(format!("Erro: {erro}"));
            }
        }
        Pedido::Configuracoes => {
            *estado.base_da_config = Some(estado.config.clone());
            let rascunho = estado.config.clone();
            *estado.janela = janelas::Janela::Configuracoes(Box::new(rascunho));
        }
        Pedido::Build if alterada => {
            estado
                .console
                .escrever("Salve a cena antes de fazer o build.");
            estado.layout.mostrar(Painel::Console);
        }
        Pedido::Build => {
            // Ao lado de `assets/`, na pasta do projeto.
            let plataforma = exportar::Plataforma::EsteSistema;
            let pasta =
                exportar::pasta_sugerida(&estado.projeto.raiz, &estado.config.nome, plataforma);
            *estado.janela = janelas::Janela::Build {
                pasta: pasta.to_string_lossy().into_owned(),
                plataforma,
                nome: estado.config.nome.clone(),
                modelo: String::new(),
                servidor: false,
            };
        }
        Pedido::Particulas(particulas) => {
            for item in cena.p1().iter_many(&selecionados).flatten() {
                if item.13.is_none() {
                    commands.entity(item.0).insert(particulas.clone());
                }
            }
        }
        Pedido::FonteDeAudio => {
            for item in cena.p1().iter_many(&selecionados).flatten() {
                if item.9.is_none() {
                    commands.entity(item.0).insert(Audio::default());
                }
            }
        }
    }
    ResultadoMenu { comando, acao }
}

/// Processa o retorno do modal aberto.
pub(super) fn executar_resposta_da_janela(
    resposta: janelas::Resposta,
    estado: &mut Estado,
    retrato: &Instantaneo,
    abrir: &mut Option<std::path::PathBuf>,
    comando: &mut Option<Comando>,
) {
    match resposta {
        janelas::Resposta::Abrir(caminho) => *abrir = Some(caminho),
        janelas::Resposta::SalvarComo(caminho) => {
            let salvo = estado.arquivo.salvo.clone();
            perguntar(estado, retrato, salvo.as_ref());
            estado.pedidos.write(PedidoDeCena::SalvarComo(caminho));
        }
        janelas::Resposta::SalvarESair => {
            *estado.sair_depois = true;
            *comando = Some(Comando::Salvar);
        }
        janelas::Resposta::ImportouModelo(modelo, colisor) => {
            let antes = estado.config.colisores_de_modelos.clone();
            match colisor {
                Some(c) => estado.config.colisores_de_modelos.insert(modelo, c),
                None => estado.config.colisores_de_modelos.remove(&modelo),
            };
            if antes != estado.config.colisores_de_modelos
                && let Err(erro) = estado.config.gravar(&estado.projeto)
            {
                estado.console.escrever(format!("Erro: {erro}"));
            }
        }
        janelas::Resposta::Sair => {
            estado.sair.write(AppExit::Success);
        }
        janelas::Resposta::Preferencias(novas) => {
            if let Err(erro) = novas.gravar() {
                estado.console.escrever(format!("Erro: {erro}"));
            }
            *estado.tema = novas.tema;
            *estado.preferencias = novas;
        }
        // Outro programa mexeu enquanto a janela estava aberta: a pessoa decide.
        janelas::Resposta::Configuracoes(nova)
            if ConfigDoProjeto::tentar_ler(&estado.projeto)
                .ok()
                .is_some_and(|no_disco| Some(&no_disco) != estado.base_da_config.as_ref()) =>
        {
            estado.console.escrever(
                "O projeto.ron mudou no disco: Salvar de novo grava o seu; Cancelar fica com o de fora.",
            );
            estado.layout.mostrar(Painel::Console);
            *estado.base_da_config = ConfigDoProjeto::tentar_ler(&estado.projeto).ok();
            *estado.janela = janelas::Janela::Configuracoes(nova);
        }
        janelas::Resposta::Configuracoes(nova) => {
            match nova.gravar(&estado.projeto) {
                Ok(()) => estado.console.escrever("Configurações do projeto salvas"),
                Err(erro) => estado.console.escrever(format!("Erro: {erro}")),
            }
            *estado.config = *nova;
        }
        janelas::Resposta::Build {
            destino,
            plataforma,
            modelo,
            servidor,
        } => {
            let inicial = estado.projeto.raiz.join(&estado.config.cena_inicial);
            if inicial.is_file() {
                let exibicao = destino.display().to_string();
                match estado.build.iniciar(
                    estado.projeto.raiz.clone(),
                    destino,
                    exibicao,
                    estado.config.nome.clone(),
                    estado.config.icone.clone(),
                    estado.config.orientacao_android,
                    plataforma,
                    modelo,
                    servidor,
                ) {
                    Ok(()) => {
                        estado.console.escrever(format!(
                            "Build ({}) iniciado. A primeira vez pode demorar alguns minutos.",
                            plataforma.rotulo()
                        ));
                    }
                    Err(erro) => estado.console.escrever(format!("Erro: {erro}")),
                }
            } else {
                estado
                    .console
                    .escrever("Erro: a cena inicial não existe. Veja as configurações do projeto.");
            }
            estado.layout.mostrar(Painel::Console);
        }
    }
}

/// Executa o comando pendente da barra superior ou dos atalhos.
pub(super) fn executar_comando(
    comando: Option<Comando>,
    estado: &mut Estado,
    retrato: &Instantaneo,
    editando: bool,
    alterada: bool,
) {
    if matches!(comando, Some(Comando::Salvar)) {
        salvar_scripts(estado);
    }
    match comando {
        Some(Comando::Salvar) if editando && estado.perguntas.is_empty() => {
            if estado.arquivo.pode_salvar && !estado.arquivo.mudou_no_disco() {
                let salvo = estado.arquivo.salvo.clone();
                perguntar(estado, retrato, salvo.as_ref());
            }
            estado.pedidos.write(PedidoDeCena::Salvar);
        }
        Some(Comando::Recarregar) if editando => {
            estado.pedidos.write(PedidoDeCena::Carregar);
        }
        Some(Comando::Desfazer) if editando => {
            if let Some(volta) = estado.historico.desfazer() {
                voltar(estado, volta, true, alterada);
            }
        }
        Some(Comando::Refazer) if editando => {
            if let Some(volta) = estado.historico.refazer() {
                voltar(estado, volta, false, alterada);
            }
        }
        Some(Comando::Jogar) => {
            if editando {
                salvar_scripts(estado);
                estado.layout.mostrar(Painel::Vista);
                estado.scripts.limpar();
                estado.jogo.iniciar(retrato.clone());
                *estado.aba = Aba::Jogo;
            } else {
                estado.jogo.parar(&mut estado.pedidos);
                *estado.aba = Aba::Cena;
            }
        }
        Some(Comando::Pausar) => estado.jogo.alternar_pausa(),
        Some(Comando::Passo) => estado.jogo.avancar_um_quadro(),
        _ => {}
    }
}

/// O que uma ferramenta do MCP deixou para o editor terminar.
pub(super) fn atender_o_mcp(estado: &mut Estado) {
    let pedido = std::mem::take(&mut estado.mcp.para_o_editor);
    if pedido.cena_trocada {
        estado.selecionado.limpar();
        hierarquia::soltar_da_cena(&mut estado.copiados);
    }
    if pedido.salvar_scripts {
        salvar_scripts(estado);
    }
    // Como o botão de Play, menos salvar os scripts.
    match pedido.play {
        Some(true) => {
            estado.layout.mostrar(Painel::Vista);
            *estado.aba = Aba::Jogo;
        }
        Some(false) => *estado.aba = Aba::Cena,
        None => {}
    }
    if let Some(perguntas) = pedido.perguntas {
        *estado.perguntas = perguntas;
    }
}

/// Aplica um Ctrl+Z ou Ctrl+Y: a cena e os arquivos que a IA mudou.
fn voltar(estado: &mut Estado, volta: historico::Volta, desfazendo: bool, alterada: bool) {
    if let Some(cena) = volta.cena {
        estado.pedidos.write(PedidoDeCena::Restaurar(cena));
    }
    if volta.arquivos.is_empty() {
        return;
    }
    let aberta = estado.projeto.relativo(&estado.arquivo.caminho);
    let (mudados, avisos) = historico::trocar_arquivos(
        &estado.projeto,
        &volta.arquivos,
        desfazendo,
        historico::proteger_a_aberta(&aberta, alterada, &volta.arquivos, desfazendo),
    );
    for aviso in avisos {
        estado.console.escrever(format!("Aviso: {aviso}"));
        estado.layout.mostrar(Painel::Console);
    }
    if mudados.is_empty() {
        return;
    }
    estado.scripts.limpar();
    estado.versao.0 += 1;
    if mudados
        .iter()
        .any(|c| c == crate::config::ARQUIVO_DO_PROJETO)
    {
        *estado.config = ConfigDoProjeto::carregar(&estado.projeto);
    }
    if mudados.contains(&aberta) {
        estado.pedidos.write(PedidoDeCena::Carregar);
        estado.historico.reler();
    }
}

/// (script, função) que recebem algum evento da cena.
pub(super) fn funcoes_ligadas(
    objetos: &Objetos,
    projeto: &Projeto,
) -> std::collections::HashSet<(std::path::PathBuf, String)> {
    let mut ligadas = std::collections::HashSet::new();
    for origem in objetos.iter() {
        for ligacao in origem.11.iter().flat_map(|l| &l.eventos) {
            let alvo = if ligacao.alvo.is_empty() {
                Some(origem)
            } else {
                objetos.iter().find(|o| o.2.as_str() == ligacao.alvo)
            };
            for script in alvo.iter().filter_map(|a| a.6).flat_map(|s| &s.0) {
                ligadas.insert((projeto.raiz.join(script), ligacao.funcao.clone()));
            }
        }
    }
    ligadas
}

/// Abre a função no script do alvo. Ligando um evento, cria o que faltar:
/// a função e, se o objeto não tem script, o arquivo.
pub(super) fn abrir_funcao(
    estado: &mut Estado,
    commands: &mut Commands,
    objetos: &Objetos,
    alvo: &str,
    funcao: &str,
    parametros: Option<&[String]>,
) {
    let Some(objeto) = objetos.iter().find(|o| o.2.as_str() == alvo) else {
        estado.console.escrever(format!("Não há objeto \"{alvo}\""));
        return;
    };
    let scripts = objeto.6.map_or_else(Vec::new, |s| s.0.clone());
    let tem = |arquivo: &&String| {
        std::fs::read_to_string(estado.projeto.raiz.join(arquivo))
            .is_ok_and(|t| t.contains(&format!("fn {funcao}(")))
    };
    let arquivo = match scripts.iter().find(tem).or(scripts.first()) {
        Some(arquivo) => arquivo.clone(),
        None if parametros.is_none() => return,
        None => {
            let nome = format!(
                "scripts/{}.rhai",
                alvo.to_lowercase().replace(['/', '\\', ' '], "_")
            );
            let caminho = estado.projeto.raiz.join(&nome);
            // Um arquivo que já existe é aproveitado, nunca apagado.
            if !caminho.exists() {
                let pasta = estado.projeto.raiz.join("scripts");
                if let Err(erro) = std::fs::create_dir_all(pasta)
                    .and_then(|()| std::fs::write(&caminho, ""))
                    .inspect(|()| crate::vigia::anotar(&caminho))
                {
                    estado.console.escrever(format!("Erro: {erro}"));
                    return;
                }
            }
            commands
                .entity(objeto.0)
                .insert(UsaScripts(vec![nome.clone()]));
            nome
        }
    };
    let caminho = estado.projeto.raiz.join(arquivo);
    match estado.codigo.ir_para_funcao(&caminho, funcao, parametros) {
        Ok(()) => estado.layout.mostrar(Painel::Script),
        Err(erro) => estado.console.escrever(format!("Erro: {erro}")),
    }
}

pub(super) fn abrir_script(estado: &mut Estado, caminho: &std::path::Path) {
    match estado.codigo.abrir(caminho) {
        Ok(()) => estado.layout.mostrar(Painel::Script),
        Err(erro) => estado.console.escrever(format!("Erro: {erro}")),
    }
}

pub(super) fn salvar_scripts(estado: &mut Estado) {
    if estado.codigo.salvar_tudo(&mut estado.console) {
        estado.scripts.limpar();
    }
}

/// Guarda as cópias de prefab que este salvamento alterou.
pub(super) fn perguntar(estado: &mut Estado, retrato: &Instantaneo, salvo: Option<&Cena>) {
    let propagadas = &estado.mcp.propagadas;
    *estado.perguntas = prefab::alteradas(&estado.projeto, &retrato.0, salvo, propagadas);
}

pub(super) fn salve_antes(estado: &mut Estado) {
    estado
        .console
        .escrever("Salve a cena atual antes de abrir outra.");
    estado.layout.mostrar(Painel::Console);
}

/// Decide se o editor deve abrir a confirmação de saída ou encerrar na hora.
pub(crate) fn solicitar_saida(
    tem_alteracoes: bool,
    janela: &mut janelas::Janela,
    sair: &mut MessageWriter<AppExit>,
) {
    if tem_alteracoes {
        *janela = janelas::Janela::ConfirmarSaida;
    } else {
        sair.write(AppExit::Success);
    }
}

#[cfg(test)]
mod testes_saida {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[derive(Resource, Default)]
    struct EstadoJanela(janelas::Janela);

    #[test]
    fn saida_com_alteracoes_abre_confirmacao() {
        let mut mundo = World::new();
        mundo.init_resource::<Messages<AppExit>>();
        mundo.init_resource::<EstadoJanela>();

        mundo
            .run_system_once(
                |mut janela: ResMut<EstadoJanela>, mut sair: MessageWriter<AppExit>| {
                    solicitar_saida(true, &mut janela.0, &mut sair);
                },
            )
            .unwrap();

        assert!(matches!(
            mundo.resource::<EstadoJanela>().0,
            janelas::Janela::ConfirmarSaida
        ));
        assert!(mundo.resource::<Messages<AppExit>>().is_empty());
    }

    #[test]
    fn saida_sem_alteracoes_encerra_o_app() {
        let mut mundo = World::new();
        mundo.init_resource::<Messages<AppExit>>();
        mundo.init_resource::<EstadoJanela>();

        mundo
            .run_system_once(
                |mut janela: ResMut<EstadoJanela>, mut sair: MessageWriter<AppExit>| {
                    solicitar_saida(false, &mut janela.0, &mut sair);
                },
            )
            .unwrap();

        assert!(matches!(
            mundo.resource::<EstadoJanela>().0,
            janelas::Janela::Nenhuma
        ));
        assert_eq!(mundo.resource::<Messages<AppExit>>().len(), 1);
    }
}
