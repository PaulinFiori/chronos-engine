//! Aba Eventos: liga o que acontece num objeto a uma função de outro, como os
//! sinais do Godot.

use bevy::prelude::*;
use bevy_egui::egui;

use super::{Objetos, tema};
use crate::{
    acoes::{self, AcaoPronta},
    animacao::{Animacao, Clipes},
    audio::Grupo,
    cena::Tipo,
    config::ConfigDoProjeto,
    logica::{Ligacao, Logica, Valor},
    projeto::{Item, Projeto},
};

/// Os que a engine emite sozinha.
const DA_ENGINE: [(&str, &str); 8] = [
    ("ao_iniciar", "Ao iniciar"),
    ("ao_colidir", "Colidiu"),
    ("ao_continuar_colisao", "Continua colidindo"),
    ("ao_sair_colisao", "Parou de colidir"),
    ("ao_entrar_gatilho", "Entrou no gatilho"),
    ("ao_ficar_gatilho", "Dentro do gatilho"),
    ("ao_sair_gatilho", "Saiu do gatilho"),
    ("ao_destruir", "Ao ser destruído"),
];

const DA_REDE: [(&str, &str); 9] = [
    ("ao_jogador_entrar", "Rede: jogador entrou"),
    ("ao_jogador_sair", "Rede: jogador saiu"),
    ("ao_jogador_cair", "Rede: jogador caiu"),
    ("ao_jogador_voltar", "Rede: jogador voltou"),
    ("ao_conectar", "Rede: conectado"),
    ("ao_desconectar", "Rede: desconectado"),
    ("ao_iniciar_partida", "Rede: partida começou"),
    ("ao_mudar_estado", "Rede: estado mudou"),
    ("ao_mudar_privado", "Rede: segredo mudou"),
];

/// O script abre, procura ou pergunta por uma sala.
fn usa_rede(codigo: &str) -> bool {
    ["hospedar(", "entrar(", "quem_sou(", "tem_autoridade("]
        .iter()
        .any(|chamada| codigo.contains(chamada))
}

/// A janela "Ligar evento".
struct Rascunho {
    entidade: Entity,
    /// A ligação que se está editando; `None` é uma nova.
    indice: Option<usize>,
    evento: String,
    /// `true` deixa escolher o evento (um próprio).
    proprio: bool,
    alvo: String,
    /// `None` chama uma função de script.
    acao: Option<AcaoPronta>,
    funcao: String,
    args: String,
    atraso: f32,
    /// O nome que se digita para declarar um evento.
    novo: String,
}

/// O que a janela oferece nas listas.
struct Listas {
    objetos: Vec<String>,
    eventos: Vec<String>,
    /// Funções dos scripts do alvo.
    funcoes: Vec<String>,
    animacoes: Vec<String>,
    prefabs: Vec<String>,
    cenas: Vec<String>,
}

#[derive(Default)]
pub struct Painel {
    rascunho: Option<Rascunho>,
    conferido: bool,
}

pub enum Pedido {
    /// Garante que a função existe no alvo e abre o editor nela.
    Funcao {
        alvo: String,
        funcao: String,
        /// Parâmetros depois do `obj`; `None` só abre.
        parametros: Option<Vec<String>>,
    },
    /// Acrescenta um evento à lista do projeto.
    Declarar(String),
}

/// Os nomes das funções de um script que um evento pode chamar.
fn funcoes(codigo: &str) -> Vec<String> {
    codigo
        .lines()
        .filter_map(|linha| linha.trim_start().strip_prefix("fn "))
        .filter_map(|resto| resto.split_once('('))
        .map(|(nome, _)| nome.trim().to_string())
        .filter(|n| !matches!(n.as_str(), "atualizar" | "variaveis"))
        .collect()
}

/// `emitir("morreu")` num script faz o evento aparecer na lista.
pub fn emitidos(codigo: &str) -> Vec<String> {
    codigo
        .split("emitir(\"")
        .skip(1)
        .filter_map(|resto| resto.split_once('"'))
        .map(|(nome, _)| nome.to_string())
        .collect()
}

/// O que, num objeto, dá origem a eventos.
pub struct Fontes<'a> {
    pub tipo: &'a Tipo,
    pub scripts: &'a [String],
    pub animacao: Option<&'a Animacao>,
    pub agente: bool,
    pub som: bool,
    pub logica: Option<&'a Logica>,
    /// Tem o componente Rede.
    pub rede: bool,
}

/// Os eventos que se podem ligar num objeto: (nome, como aparece na lista).
pub fn disponiveis(
    fontes: &Fontes,
    raiz: &std::path::Path,
    config: &ConfigDoProjeto,
) -> Vec<(String, String)> {
    let mut eventos: Vec<(String, String)> = Vec::new();
    for script in fontes.scripts {
        let codigo = std::fs::read_to_string(raiz.join(script)).unwrap_or_default();
        for evento in emitidos(&codigo) {
            eventos.push((evento.clone(), evento));
        }
    }
    eventos.extend(config.eventos.iter().map(|e| (e.clone(), e.clone())));
    eventos.extend(DA_ENGINE.map(|(e, n)| (e.to_string(), n.to_string())));
    match fontes.tipo {
        Tipo::Botao { .. } => eventos.push(("ao_clicar".into(), "Clicado".into())),
        Tipo::Barra { .. } | Tipo::Marcacao { .. } | Tipo::Lista { .. } => {
            eventos.push(("ao_mudar".into(), "Valor mudou".into()));
        }
        _ => {}
    }
    if fontes.tipo.e_elemento() {
        for (evento, nome) in [
            ("ao_pressionar", "Pressionado"),
            ("ao_soltar", "Ponteiro solto"),
            ("ao_cancelar_arrasto", "Arrasto cancelado"),
        ] {
            eventos.push((evento.into(), nome.into()));
        }
    }
    if matches!(fontes.tipo, Tipo::Modelo { .. }) || fontes.animacao.is_some() {
        for evento in fontes.animacao.iter().flat_map(|a| a.eventos()) {
            eventos.push((evento.clone(), format!("Animação: {evento}")));
        }
        eventos.push(("ao_terminar_animacao".into(), "Animação terminou".into()));
    }
    if fontes.agente {
        eventos.push(("ao_chegar".into(), "Chegou ao destino".into()));
    }
    if fontes.som {
        eventos.push(("ao_terminar_som".into(), "Som terminou".into()));
    }
    // Os de rede só em quem tem a ver com o multiplayer.
    if config.rede != Default::default()
        || fontes.rede
        || eventos.iter().any(|(e, _)| e.starts_with("ao_jogador"))
        || fontes
            .scripts
            .iter()
            .any(|s| std::fs::read_to_string(raiz.join(s)).is_ok_and(|c| usa_rede(&c)))
    {
        eventos.extend(DA_REDE.map(|(e, n)| (e.to_string(), n.to_string())));
    }
    for acao in &config.acoes {
        eventos.push((
            format!("ao_apertar:{}", acao.nome),
            format!("Apertou {}", acao.nome),
        ));
    }
    // Os ligados por nome, que nenhum script do objeto emite.
    for ligacao in fontes.logica.iter().flat_map(|l| &l.eventos) {
        eventos.push((ligacao.evento.clone(), ligacao.evento.clone()));
    }
    let mut vistos = std::collections::HashSet::new();
    eventos.retain(|e| vistos.insert(e.0.clone()));
    eventos
}

/// `ao_porta_entrou_gatilho`, um nome que não repete entre ligações.
fn nome_de_funcao(objeto: &str, evento: &str) -> String {
    let limpo = |texto: &str| {
        texto
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect::<String>()
    };
    let evento = evento.strip_prefix("ao_").unwrap_or(evento);
    format!("ao_{}_{}", limpo(objeto), limpo(evento))
}

impl Painel {
    #[allow(clippy::too_many_arguments)]
    pub fn desenhar(
        &mut self,
        ui: &mut egui::Ui,
        commands: &mut Commands,
        objetos: &Objetos,
        selecionados: &[Entity],
        projeto: &Projeto,
        config: &ConfigDoProjeto,
        clipes: &Clipes,
    ) -> Option<Pedido> {
        let mut pedido = None;
        let [entidade] = selecionados else {
            ui.weak("Selecione um objeto para ver os eventos dele.");
            return None;
        };
        let Ok(objeto) = objetos.get(*entidade) else {
            return None;
        };
        let nome = objeto.2.to_string();
        let atual = objeto.11.cloned().unwrap_or_default();
        let mut logica = atual.clone();
        let raiz = &projeto.raiz;

        let eventos = disponiveis(
            &Fontes {
                tipo: objeto.4,
                scripts: objeto.6.map_or(&[], |s| s.0.as_slice()),
                animacao: objeto.12,
                agente: objeto.14.1.is_some_and(|n| n.agente.is_some()),
                som: objeto.9.is_some(),
                logica: Some(&logica),
                rede: objeto.14.3.is_some(),
            },
            raiz,
            config,
        );

        // `CHRONOS_LIGAR=ao_iniciar` abre a janela, para as capturas.
        if !std::mem::replace(&mut self.conferido, true)
            && let Ok(evento) = std::env::var("CHRONOS_LIGAR")
        {
            self.abrir(*entidade, &nome, &evento, false);
        }
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.label(tema::titulo(format!("Eventos de {nome}")));
                ui.weak("Dois cliques num evento para ligar.");
                ui.add_space(4.0);
                let mut remover = None;
                for (evento, titulo) in &eventos {
                    let linha = ui
                        .add(egui::Button::selectable(false, titulo))
                        .on_hover_text(evento);
                    if linha.double_clicked() {
                        self.abrir(*entidade, &nome, evento, false);
                    }
                    linha.context_menu(|ui| {
                        if ui.button("Ligar…").clicked() {
                            self.abrir(*entidade, &nome, evento, false);
                            ui.close();
                        }
                    });
                    for (i, ligacao) in logica.eventos.iter().enumerate() {
                        if ligacao.evento != *evento {
                            continue;
                        }
                        let alvo = if ligacao.alvo.is_empty() {
                            &nome
                        } else {
                            &ligacao.alvo
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(14.0);
                            if ui.small_button("✖").on_hover_text("Desligar").clicked() {
                                remover = Some(i);
                            }
                            if ui.small_button("✏").on_hover_text("Editar").clicked() {
                                self.editar(*entidade, i, ligacao);
                            }
                            let atraso = if ligacao.atraso > 0.0 {
                                format!(" após {:.1} s", ligacao.atraso)
                            } else {
                                String::new()
                            };
                            if let Some(acao) = &ligacao.acao {
                                ui.label(format!("» {alvo}: {}{atraso}", acao.descricao()));
                                return;
                            }
                            let args: Vec<String> =
                                ligacao.args.iter().map(Valor::como_texto).collect();
                            let texto =
                                format!("» {alvo}.{}({}){atraso}", ligacao.funcao, args.join(", "));
                            if ui.link(texto).clicked() {
                                pedido = Some(Pedido::Funcao {
                                    alvo: alvo.clone(),
                                    funcao: ligacao.funcao.clone(),
                                    parametros: None,
                                });
                            }
                        });
                    }
                }
                if let Some(i) = remover {
                    logica.eventos.remove(i);
                }
                ui.add_space(6.0);
                if ui.button("+ Evento próprio…").clicked() {
                    self.abrir(*entidade, &nome, "", true);
                }
            });

        if self.rascunho.is_some() {
            let listas = self.listas(&nome, objetos, projeto, config, clipes);
            let (novo, declarar) = self.janela(ui.ctx(), *entidade, &nome, &listas);
            if let Some(declarar) = declarar {
                pedido = Some(Pedido::Declarar(declarar));
            }
            if let Some((indice, novo)) = novo {
                // Uma função nova é criada no script de quem recebe.
                if novo.acao.is_none() {
                    let alvo = if novo.alvo.is_empty() {
                        nome.clone()
                    } else {
                        novo.alvo.clone()
                    };
                    let mut parametros = vec!["outro".to_string()];
                    parametros.extend((1..=novo.args.len()).map(|n| format!("arg{n}")));
                    pedido = Some(Pedido::Funcao {
                        alvo,
                        funcao: novo.funcao.clone(),
                        parametros: Some(parametros),
                    });
                }
                match indice.and_then(|i| logica.eventos.get_mut(i)) {
                    Some(antiga) => *antiga = novo,
                    None => logica.eventos.push(novo),
                }
            }
        }
        if logica != atual {
            if logica.vazia() {
                commands.entity(*entidade).remove::<Logica>();
            } else {
                commands.entity(*entidade).insert(logica);
            }
        }
        pedido
    }

    fn abrir(&mut self, entidade: Entity, nome: &str, evento: &str, proprio: bool) {
        self.rascunho = Some(Rascunho {
            entidade,
            indice: None,
            evento: evento.to_string(),
            proprio,
            alvo: String::new(),
            acao: Some(AcaoPronta::TocarSom),
            funcao: nome_de_funcao(nome, evento),
            args: String::new(),
            atraso: 0.0,
            novo: String::new(),
        });
    }

    fn editar(&mut self, entidade: Entity, indice: usize, l: &Ligacao) {
        self.rascunho = Some(Rascunho {
            entidade,
            indice: Some(indice),
            evento: l.evento.clone(),
            proprio: false,
            alvo: l.alvo.clone(),
            acao: l.acao.clone(),
            funcao: l.funcao.clone(),
            args: l
                .args
                .iter()
                .map(Valor::como_texto)
                .collect::<Vec<_>>()
                .join(", "),
            atraso: l.atraso,
            novo: String::new(),
        });
    }

    fn listas(
        &self,
        nome: &str,
        objetos: &Objetos,
        projeto: &Projeto,
        config: &ConfigDoProjeto,
        clipes: &Clipes,
    ) -> Listas {
        let alvo = self
            .rascunho
            .as_ref()
            .map(|r| r.alvo.as_str())
            .filter(|a| !a.is_empty())
            .unwrap_or(nome);
        let mut nomes: Vec<String> = objetos.iter().map(|o| o.2.to_string()).collect();
        nomes.sort();
        let ler = |arquivo: &String| {
            std::fs::read_to_string(projeto.raiz.join(arquivo)).unwrap_or_default()
        };
        let mut eventos = config.eventos.clone();
        for script in projeto.todos(Item::Script) {
            eventos.extend(emitidos(&ler(&script)));
        }
        eventos.sort();
        eventos.dedup();
        let do_alvo = objetos.iter().find(|o| o.2.as_str() == alvo);
        let funcoes = do_alvo
            .and_then(|o| o.6)
            .map(|scripts| scripts.0.iter().flat_map(|a| funcoes(&ler(a))).collect())
            .unwrap_or_default();
        let animacoes = do_alvo.map_or_else(Vec::new, |o| {
            let do_modelo = match o.4 {
                Tipo::Modelo { arquivo } => clipes.0.get(arquivo.as_str()),
                _ => None,
            };
            let do_modelo = do_modelo.map_or(&[][..], |c| c.as_slice());
            o.12.cloned().unwrap_or_default().estados(do_modelo)
        });
        Listas {
            objetos: nomes,
            eventos,
            funcoes,
            animacoes,
            prefabs: projeto.todos(Item::Prefab),
            cenas: projeto.todos(Item::Cena),
        }
    }

    /// Devolve a ligação quando a pessoa confirma, e um evento a declarar.
    fn janela(
        &mut self,
        ctx: &egui::Context,
        entidade: Entity,
        nome: &str,
        listas: &Listas,
    ) -> (Option<(Option<usize>, Ligacao)>, Option<String>) {
        // Trocar de objeto descarta a janela.
        let Some(mut r) = self.rascunho.take().filter(|r| r.entidade == entidade) else {
            return (None, None);
        };
        let (mut ligar, mut fechar, mut declarar) = (false, false, None);
        let modal = tema::modal("ligar_evento").show(ctx, |ui| {
            ui.set_width(tema::largura_modal(ctx, 460.0));
            let titulo = if r.indice.is_some() {
                "Editar ligação"
            } else {
                "Ligar evento"
            };
            let subtitulo = format!("Objeto: {nome}");
            fechar |= tema::cabecalho_modal(ui, titulo, Some(&subtitulo), true);
            let altura = tema::altura_corpo_modal(ctx, 420.0, 190.0);
            egui::ScrollArea::vertical()
                .id_salt("ligar_evento_scroll")
                .min_scrolled_height(0.0)
                .max_height(altura)
                .show(ui, |ui| {
                    egui::Grid::new("ligacao")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Evento");
                            if r.proprio {
                                lista(ui, "evento", &mut r.evento, &listas.eventos);
                                ui.end_row();
                                ui.label("Declarar outro");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut r.novo)
                                            .hint_text("abriu")
                                            .desired_width(160.0),
                                    );
                                    let limpo = r.novo.trim().to_string();
                                    if ui
                                        .add_enabled(
                                            !limpo.is_empty(),
                                            egui::Button::new("Declarar"),
                                        )
                                        .clicked()
                                    {
                                        declarar = Some(limpo.clone());
                                        r.evento = limpo;
                                        r.novo.clear();
                                    }
                                });
                            } else {
                                ui.monospace(&r.evento);
                            }
                            ui.end_row();

                            ui.label("Quem recebe");
                            let mostrado = if r.alvo.is_empty() {
                                format!("{nome} (o próprio)")
                            } else {
                                r.alvo.clone()
                            };
                            egui::ComboBox::from_id_salt("alvo_do_evento")
                                .selected_text(mostrado)
                                .show_ui(ui, |ui| {
                                    for outro in &listas.objetos {
                                        let valor = if outro == nome {
                                            String::new()
                                        } else {
                                            outro.clone()
                                        };
                                        ui.selectable_value(&mut r.alvo, valor, outro);
                                    }
                                });
                            ui.end_row();

                            ui.label("O que fazer");
                            let mostrado =
                                r.acao.as_ref().map_or("Chamar função", AcaoPronta::nome);
                            egui::ComboBox::from_id_salt("acao_do_evento")
                                .selected_text(mostrado)
                                .height(360.0)
                                .show_ui(ui, |ui| {
                                    for modelo in acoes::modelos() {
                                        let escolhida = r
                                            .acao
                                            .as_ref()
                                            .is_some_and(|a| a.nome() == modelo.nome());
                                        if ui.selectable_label(escolhida, modelo.nome()).clicked()
                                            && !escolhida
                                        {
                                            r.acao = Some(modelo);
                                        }
                                    }
                                    // Desligar a emissão é o outro valor de "Ligar".
                                    let desligar = AcaoPronta::Emissao(false);
                                    let escolhida = r.acao.as_ref() == Some(&desligar);
                                    if ui.selectable_label(escolhida, desligar.nome()).clicked() {
                                        r.acao = Some(desligar);
                                    }
                                    if ui
                                        .selectable_label(r.acao.is_none(), "Chamar função")
                                        .clicked()
                                    {
                                        r.acao = None;
                                    }
                                });
                            ui.end_row();

                            parametros(ui, &mut r, listas);

                            ui.label("Atraso (s)");
                            ui.add(
                                egui::DragValue::new(&mut r.atraso)
                                    .speed(0.05)
                                    .range(0.0..=3600.0),
                            );
                            ui.end_row();
                        });
                });
            let valida = !r.evento.trim().is_empty()
                && match &r.acao {
                    Some(acao) => !acao.incompleta(),
                    None => {
                        r.funcao
                            .starts_with(|c: char| c.is_alphabetic() || c == '_')
                            && r.funcao.chars().all(|c| c.is_alphanumeric() || c == '_')
                    }
                };
            tema::rodape_modal(ui, |ui| {
                let texto = if r.indice.is_some() {
                    "Salvar"
                } else {
                    "Ligar"
                };
                ligar = tema::botao_destaque(ui, texto, valida).clicked();
                fechar |= tema::botao_secundario(ui, "Cancelar").clicked();
            });
        });
        if ligar {
            let args = r
                .args
                .split(',')
                .filter(|a| r.acao.is_none() && !a.trim().is_empty())
                .map(Valor::de_texto)
                .collect();
            let funcao = if r.acao.is_none() {
                r.funcao
            } else {
                String::new()
            };
            let ligacao = Ligacao {
                evento: r.evento.trim().to_string(),
                alvo: r.alvo,
                funcao,
                args,
                acao: r.acao,
                atraso: r.atraso,
            };
            return (Some((r.indice, ligacao)), declarar);
        }
        if !fechar && !modal.should_close() {
            self.rascunho = Some(r);
        }
        (None, declarar)
    }
}

/// Uma lista suspensa de nomes.
fn lista(ui: &mut egui::Ui, id: &str, valor: &mut String, nomes: &[String]) {
    let mostrado = if valor.is_empty() {
        "Escolher…"
    } else {
        valor.as_str()
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(mostrado.to_string())
        .width(220.0)
        .show_ui(ui, |ui| {
            if nomes.is_empty() {
                ui.weak("Nada para escolher.");
            }
            for nome in nomes {
                ui.selectable_value(valor, nome.clone(), nome);
            }
        });
}

/// As linhas de cada ação.
fn parametros(ui: &mut egui::Ui, r: &mut Rascunho, listas: &Listas) {
    let Some(acao) = &mut r.acao else {
        ui.label("Função");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut r.funcao).desired_width(180.0));
            ui.menu_button("Existentes", |ui| {
                if listas.funcoes.is_empty() {
                    ui.weak("O alvo não tem funções.");
                }
                for nome in &listas.funcoes {
                    if ui.button(nome).clicked() {
                        r.funcao = nome.clone();
                        ui.close();
                    }
                }
            });
        });
        ui.end_row();
        ui.label("Argumentos");
        ui.add(egui::TextEdit::singleline(&mut r.args).hint_text("10, abrir"));
        ui.end_row();
        return;
    };
    match acao {
        AcaoPronta::Animar(x) => {
            ui.label("Animação");
            lista(ui, "animacao", x, &listas.animacoes);
            ui.end_row();
        }
        AcaoPronta::EntrarNaSala(x) => {
            ui.label("Endereço ou código");
            ui.add(egui::TextEdit::singleline(x).hint_text("192.168.0.10"));
            ui.end_row();
        }
        AcaoPronta::AndarAte(x) => {
            ui.label("Objeto");
            lista(ui, "andar", x, &listas.objetos);
            ui.end_row();
        }
        AcaoPronta::Criar(x) => {
            ui.label("Prefab");
            lista(ui, "prefab", x, &listas.prefabs);
            ui.end_row();
        }
        AcaoPronta::TrocarCena(x) => {
            ui.label("Cena");
            lista(ui, "cena", x, &listas.cenas);
            ui.end_row();
        }
        AcaoPronta::Emitir(x) => {
            ui.label("Evento a emitir");
            lista(ui, "emitir", x, &listas.eventos);
            ui.end_row();
        }
        AcaoPronta::Rajada(quantas) => {
            ui.label("Quantidade");
            ui.horizontal(|ui| {
                let mut propria = quantas.is_some();
                if ui.checkbox(&mut propria, "Outra").changed() {
                    *quantas = propria.then_some(20);
                }
                if let Some(n) = quantas {
                    ui.add(egui::DragValue::new(n).range(1..=1000));
                }
            });
            ui.end_row();
        }
        AcaoPronta::EntrarSom(segundos) | AcaoPronta::SairSom(segundos) => {
            duracao(ui, segundos);
        }
        AcaoPronta::VolumeDoSom { volume, segundos } => {
            ui.label("Volume");
            ui.add(egui::Slider::new(volume, 0.0..=2.0));
            ui.end_row();
            duracao(ui, segundos);
        }
        AcaoPronta::TomDoSom { tom, segundos } => {
            ui.label("Tom");
            ui.add(egui::Slider::new(tom, crate::audio::TOM));
            ui.end_row();
            duracao(ui, segundos);
        }
        AcaoPronta::VolumeDoGrupo {
            grupo,
            volume,
            segundos,
        } => {
            ui.label("Grupo");
            egui::ComboBox::from_id_salt("grupo_da_acao")
                .selected_text(grupo.nome())
                .show_ui(ui, |ui| {
                    for opcao in Grupo::TODOS {
                        ui.selectable_value(grupo, opcao, opcao.nome());
                    }
                });
            ui.end_row();
            ui.label("Volume");
            ui.add(egui::Slider::new(volume, 0.0..=1.0));
            ui.end_row();
            duracao(ui, segundos);
        }
        AcaoPronta::Vibrar { forca, segundos } => {
            ui.label("Força");
            ui.add(egui::Slider::new(forca, 0.0..=1.0));
            ui.end_row();
            ui.label("Duração (s)");
            ui.add(
                egui::DragValue::new(segundos)
                    .speed(0.02)
                    .range(0.05..=10.0),
            );
            ui.end_row();
        }
        _ => {}
    }
}

/// Em quanto tempo a mudança de som acontece.
fn duracao(ui: &mut egui::Ui, segundos: &mut f32) {
    ui.label("Transição (s)");
    ui.add(egui::DragValue::new(segundos).speed(0.05).range(0.0..=60.0));
    ui.end_row();
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_os_eventos_emitidos_e_monta_o_nome_da_funcao() {
        let codigo = "emitir(\"morreu\"); x; emitir(\"dano\", 3)";
        assert_eq!(emitidos(codigo), ["morreu", "dano"]);
        assert_eq!(
            nome_de_funcao("Porta 2", "ao_entrar_gatilho"),
            "ao_porta_2_entrar_gatilho"
        );
    }
}
