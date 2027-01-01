//! Propriedades do objeto selecionado, separadas em seções.

use bevy::prelude::*;
use bevy_egui::egui::{self, Color32};

use super::{
    Objetos, hierarquia, inspetor_fisica, inspetor_navegacao, inspetor_particulas, inspetor_rede,
    inspetor_varios, inspetor_visual, pincel::Pintura, tema,
};
use crate::{
    animacao::{Animacao, Clipes, NoOsso, Previa},
    audio::{Audio, Grupo, Queda},
    cena::NaCena,
    cena::{DoPrefab, Tipo, UsaMaterial, UsaScripts},
    fisica::Fisica,
    fisica::{Colisor, Forma, GerarColisor, PedeColisor},
    navegacao::Nav,
    parentesco::Pai,
    parentesco::descende,
    particulas::{Particulas, PreviaDeParticulas},
    projeto::{Item, Projeto},
    rede::comp::NaRede,
    scripts::DoObjeto,
    ui::{
        Ancora,
        elementos::{Alinhamento, Aparencia, Direcao, Opcao},
    },
    visual::Visual,
};

/// Guarda os graus digitados. Converter o quaternion de volta a cada quadro
/// faria os números pularem quando Y passa de 90.
#[derive(Default)]
pub struct Angulos(Option<(Entity, Quat, Vec3)>);

impl Angulos {
    /// Os graus digitados, ou os da rotação se ela mudou por fora.
    pub fn de(&self, entidade: Entity, atual: Quat) -> Vec3 {
        match self.0 {
            Some((e, rotacao, graus)) if e == entidade && rotacao == atual => graus,
            _ => em_graus(atual),
        }
    }

    pub fn guardar(&mut self, entidade: Entity, rotacao: Quat, graus: Vec3) {
        self.0 = Some((entidade, rotacao, graus));
    }
}

/// Ordem YXZ, como nos scripts.
pub fn em_graus(rotacao: Quat) -> Vec3 {
    let (y, x, z) = rotacao.to_euler(EulerRot::YXZ);
    // Somar zero troca `-0` por `0`.
    Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees()) + Vec3::ZERO
}

pub fn de_graus(graus: Vec3) -> Quat {
    Quat::from_euler(
        EulerRot::YXZ,
        graus.y.to_radians(),
        graus.x.to_radians(),
        graus.z.to_radians(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn desenhar(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    objetos: &mut Objetos,
    selecionados: &[Entity],
    angulos: &mut Angulos,
    projeto: &Projeto,
    mut play: Option<&mut DoObjeto>,
    clipes: &Clipes,
    previa: &mut Previa,
    previa_de_particulas: &mut PreviaDeParticulas,
    ossos_do_pai: Option<&[String]>,
    ossos: &[String],
    pintura: &mut Pintura,
    modo_2d: bool,
) -> Option<egui::Rect> {
    if play.is_some() {
        ui.colored_label(tema::paleta().parado, "No Play: o que mudar some ao Parar.");
    }
    if selecionados.len() > 1 {
        return inspetor_varios::desenhar(
            ui,
            commands,
            objetos,
            selecionados,
            angulos,
            projeto,
            clipes,
            modo_2d,
        );
    }
    let selecionado = selecionados.first().copied();
    // Onde dá para soltar um áudio.
    let mut fonte = None;
    let mut nomes: Vec<String> = objetos.iter().map(|o| o.2.to_string()).collect();
    nomes.sort();
    let pai = selecionado
        .and_then(|e| objetos.get(e).ok())
        .and_then(|o| o.8)
        .and_then(|pai| objetos.iter().find(|o| o.1.0 == pai.numero))
        .map(|o| o.2.to_string());
    // Para criar um objeto dentro do selecionado (caixa de dano).
    let ordem_livre = objetos.iter().map(|o| o.1.0 + 1).max().unwrap_or(0);
    let numero = selecionado.and_then(|e| objetos.get(e).ok().map(|o| o.1.0));
    // O que está dentro do selecionado, para desligar a cópia inteira.
    let dentro: Vec<Entity> = selecionado.map_or_else(Vec::new, |e| {
        let pai_de = objetos
            .iter()
            .filter_map(|o| Some((o.1.0, o.8?.numero)))
            .collect();
        let numero = objetos.get(e).map(|o| o.1.0);
        objetos
            .iter()
            .filter(|o| numero.is_ok_and(|n| descende(&pai_de, o.1.0, n)))
            .map(|o| o.0)
            .collect()
    });
    let Some((
        entidade,
        _,
        mut nome,
        mut transform,
        mut tipo,
        usa_material,
        usa_scripts,
        fisica,
        _,
        audio,
        prefab,
        logica,
        animacao,
        particulas,
        (no_osso, nav, visual, no_rede),
    )) = selecionado.and_then(|e| objetos.get_mut(e).ok())
    else {
        tema::estado_vazio(
            ui,
            "Nenhum objeto selecionado",
            "Clique em um objeto na Hierarquia ou na vista para editar suas propriedades.",
        );
        ui.allocate_space(ui.available_size());
        return None;
    };

    let mut desligar = false;
    // O osso da caixa de dano pedida.
    let mut nova_caixa: Option<String> = None;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (area, _) =
                    ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                hierarquia::icone(ui.painter(), area.center(), &tipo, tema::paleta().destaque);
                let mut texto = nome.to_string();
                let campo = egui::TextEdit::singleline(&mut texto).desired_width(f32::INFINITY);
                // No Play, ligações e scripts já usam o nome.
                if ui.add_enabled(play.is_none(), campo).changed() {
                    nome.set(texto);
                }
            });
            ui.weak(nome_do_tipo(&tipo));
            if let Some(pai) = &pai {
                ui.weak(format!("Dentro de {pai}"));
            }
            if let Some(prefab) = prefab {
                ui.horizontal(|ui| {
                    let rotulo = if prefab.no_pai.is_some() {
                        format!("Prefab (aninhado): {}", prefab.arquivo)
                    } else {
                        format!("Prefab: {}", prefab.arquivo)
                    };
                    ui.colored_label(tema::paleta().prefab, rotulo);
                    if ui
                        .small_button("Desligar")
                        .on_hover_text("Este objeto deixa de acompanhar o prefab")
                        .clicked()
                    {
                        desligar = true;
                    }
                });
            }

            secao(ui, "Transform", |ui| {
                editar_transform(ui, entidade, &mut transform, angulos);
                if tipo.e_interface() {
                    ui.weak("X e Y: pixels a partir da âncora. Z: ordem.");
                }
            });

            if let Some(estado) = play.as_deref_mut() {
                movimento(ui, fisica, estado);
            }

            // Edita uma cópia: só marca o `Tipo` como alterado se algo mudou.
            let mut novo = tipo.clone();
            editar_tipo(ui, &mut novo, usa_material.is_none(), projeto);
            if novo != *tipo {
                *tipo = novo;
            }
            if play.is_none() {
                pintura.inspetor(ui, &tipo, projeto);
            }

            if tipo.aceita_material() {
                let atual = usa_material.map(|m| m.0.clone());
                secao(ui, "Material em arquivo", |ui| {
                    let opcoes = projeto.todos(Item::Material);
                    if let Some(novo) = escolher(ui, "material", atual.clone(), opcoes, false) {
                        match novo {
                            Some(a) => commands.entity(entidade).insert(UsaMaterial(a)),
                            None => commands.entity(entidade).remove::<UsaMaterial>(),
                        };
                    }
                    if matches!(*tipo, Tipo::Modelo { .. }) && atual.is_none() {
                        ui.weak("Sem material escolhido, valem os materiais do próprio modelo.");
                    }
                });
            }
            let (novo_visual, capturar_sonda) = inspetor_visual::desenhar(
                ui,
                &tipo,
                visual,
                usa_material.map(|m| m.0.as_str()),
                projeto,
            );
            if let Some(novo) = novo_visual {
                if novo.vazio() {
                    commands.entity(entidade).remove::<Visual>();
                } else {
                    commands.entity(entidade).insert(novo);
                }
            }
            if capturar_sonda {
                commands.insert_resource(crate::visual::PedidoDeCapturaSonda {
                    entidade: Some(entidade),
                });
            }
            let atuais = usa_scripts.map_or_else(Vec::new, |s| s.0.clone());
            secao(ui, "Scripts", |ui| {
                editar_scripts(ui, commands, entidade, atuais, projeto);
            });

            let atuais = usa_scripts.map_or_else(Vec::new, |s| s.0.clone());
            if let Some(estado) = play.as_deref_mut() {
                super::inspetor_logica::do_play(ui, estado, &atuais, projeto, &nomes);
            }
            let jogando = play.is_some();
            super::inspetor_logica::desenhar(
                ui,
                commands,
                projeto,
                super::inspetor_logica::Contexto {
                    entidade,
                    atual: logica,
                    scripts: &atuais,
                    nomes: &nomes,
                    jogando,
                    elemento: tipo.e_elemento(),
                },
            );

            let modelo = match &*tipo {
                Tipo::Modelo { arquivo } => Some(clipes.0.get(arquivo).map(|m| m.as_slice())),
                _ => None,
            };
            let e_sprite = matches!(*tipo, Tipo::Sprite { .. });
            let folha_sprite = match *tipo {
                Tipo::Sprite { folha, .. } => Some(folha),
                _ => None,
            };
            if (modelo.is_some()
                || animacao.is_some()
                || folha_sprite.is_some_and(|(c, l)| c > 1 || l > 1))
                && let Some(nova) = super::inspetor_animacao::desenhar(
                    ui, entidade, animacao, modelo, previa, jogando, e_sprite,
                )
            {
                if nova == Animacao::default() {
                    commands.entity(entidade).remove::<Animacao>();
                } else {
                    commands.entity(entidade).insert(nova);
                }
            }
            let caixa_de_dano = if matches!(*tipo, Tipo::Modelo { .. }) && !jogando {
                colisores_do_modelo(ui, commands, entidade, ossos)
            } else {
                None
            };
            if caixa_de_dano.is_some() {
                nova_caixa = caixa_de_dano;
            }
            if let Some(preso) = no_osso {
                preso_ao_osso(ui, commands, entidade, preso, ossos_do_pai);
            }

            if let Some(audio) = audio {
                let mut novo = audio.clone();
                let mut remover = false;
                fonte = Some(secao(ui, "Fonte de áudio", |ui| {
                    remover = editar_audio(ui, &mut novo, projeto);
                }));
                if remover {
                    commands.entity(entidade).remove::<Audio>();
                } else if novo != *audio {
                    commands.entity(entidade).insert(novo);
                }
            }

            if let Some(particulas) = particulas {
                let mudanca = inspetor_particulas::desenhar(ui, particulas, !jogando, projeto);
                previa_de_particulas.repetir |= mudanca.repetir;
                match mudanca.particulas {
                    Some(Some(nova)) => {
                        commands.entity(entidade).insert(nova);
                    }
                    Some(None) => {
                        commands.entity(entidade).remove::<Particulas>();
                    }
                    None => {}
                }
            }

            if let Some(nav) = nav
                && let Some(nova) = inspetor_navegacao::desenhar(ui, nav, &nomes)
            {
                match nova {
                    Some(nova) => commands.entity(entidade).insert(nova),
                    None => commands.entity(entidade).remove::<Nav>(),
                };
            }

            if let Some(rede) = no_rede
                && let Some(nova) = inspetor_rede::desenhar(ui, rede)
            {
                match nova {
                    Some(nova) => commands.entity(entidade).insert(nova),
                    None => commands.entity(entidade).remove::<NaRede>(),
                };
            }

            let tem_audio = audio.is_some();
            let componentes = inspetor_fisica::Componentes {
                audio: tem_audio,
                particulas: particulas.is_some(),
                animacao: animacao.is_some() || matches!(*tipo, Tipo::Modelo { .. }),
                navegacao: nav.is_some(),
                rede: no_rede.is_some(),
                pode_prender: ossos_do_pai.is_some() && no_osso.is_none(),
            };
            let mudanca =
                inspetor_fisica::desenhar(ui, &tipo, fisica, &nomes, componentes, modo_2d);
            if mudanca.animacao {
                let nova = if matches!(*tipo, Tipo::Sprite { .. }) {
                    Animacao::com_folha()
                } else {
                    Animacao::com_primeira()
                };
                commands.entity(entidade).insert(nova);
            }
            if mudanca.navegacao {
                commands.entity(entidade).insert(Nav::default());
            }
            if mudanca.rede {
                commands.entity(entidade).insert(NaRede::default());
            }
            if mudanca.preso {
                let osso = ossos_do_pai.and_then(|o| o.first()).cloned();
                commands.entity(entidade).insert(NoOsso {
                    osso: osso.unwrap_or_default(),
                    ..Default::default()
                });
            }
            if let Some(nova) = mudanca.particulas {
                commands.entity(entidade).insert(nova);
            }
            match mudanca.fisica {
                Some(f) if f.vazia() => {
                    commands.entity(entidade).remove::<Fisica>();
                }
                Some(f) => {
                    commands.entity(entidade).insert(f);
                }
                None => {}
            }
            if mudanca.audio {
                commands.entity(entidade).insert(Audio::default());
            }
        });
    if let Some(osso) = nova_caixa {
        let base = format!("Caixa de dano {osso}");
        let nome = (1..)
            .map(|n| match n {
                1 => base.clone(),
                n => format!("{base} {n}"),
            })
            .find(|n| !nomes.contains(n))
            .unwrap_or_default();
        let mut colisor = Colisor::novo(Forma::Caixa {
            tamanho: (0.3, 0.3, 0.3),
        });
        colisor.gatilho = true;
        commands.spawn((
            NaCena(ordem_livre),
            Name::new(nome.clone()),
            Transform::default(),
            Tipo::Vazio,
            Pai::novo(numero.unwrap_or_default()),
            NoOsso {
                osso,
                ..Default::default()
            },
            Fisica {
                colisores: vec![colisor],
                ..Default::default()
            },
        ));
    }
    let desligar_arquivo = prefab.map(|p| (p.parte == 0, p.arquivo.clone()));
    if desligar {
        // Desligar a raiz solta as partes deste prefab; prefabs aninhados
        // dentro continuam ligados aos próprios arquivos, só perdem `no_pai`.
        let raiz = desligar_arquivo.as_ref().is_some_and(|(r, _)| *r);
        let arquivo_pai = desligar_arquivo.map(|(_, a)| a);
        commands.entity(entidade).remove::<DoPrefab>();
        if raiz && let Some(arquivo_pai) = arquivo_pai {
            for item in objetos.iter_many(dentro).flatten() {
                if let Some(p) = item.10 {
                    if p.arquivo == arquivo_pai {
                        commands.entity(item.0).remove::<DoPrefab>();
                    } else if p.parte == 0 && p.no_pai.is_some() {
                        let mut solto = p.clone();
                        solto.no_pai = None;
                        commands.entity(item.0).insert(solto);
                    }
                }
            }
        }
    }
    fonte
}

/// "Gerar colisores" e a criação de caixas de dano nos ossos. Devolve o osso
/// escolhido para uma caixa nova.
fn colisores_do_modelo(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    entidade: Entity,
    ossos: &[String],
) -> Option<String> {
    let mut caixa = None;
    secao(ui, "Colisores do modelo", |ui| {
        ui.menu_button("Gerar colisores", |ui| {
            for escolha in GerarColisor::TODOS {
                if ui.button(escolha.nome()).clicked() {
                    commands.entity(entidade).insert(PedeColisor(escolha));
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text("Troca os colisores sólidos pelos do modelo; os gatilhos ficam");
        if !ossos.is_empty() {
            ui.menu_button("+ Caixa de dano num osso", |ui| {
                for osso in ossos {
                    if ui.button(osso).clicked() {
                        caixa = Some(osso.clone());
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text("Um gatilho dentro do modelo, que segue o osso");
        }
    });
    caixa
}

/// O objeto acompanha um osso do modelo em que está dentro.
fn preso_ao_osso(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    entidade: Entity,
    atual: &NoOsso,
    ossos: Option<&[String]>,
) {
    let mut preso = atual.clone();
    let mut remover = false;
    secao(ui, "Preso a um osso", |ui| {
        let Some(ossos) = ossos else {
            ui.weak("Ponha este objeto dentro de um Modelo 3D, na Hierarquia.");
            remover = inspetor_fisica::botao_remover(ui);
            return;
        };
        ui.horizontal(|ui| {
            ui.label("Osso");
            egui::ComboBox::from_id_salt(("osso", entidade))
                .selected_text(&preso.osso)
                .show_ui(ui, |ui| {
                    for osso in ossos {
                        ui.selectable_value(&mut preso.osso, osso.clone(), osso);
                    }
                });
        });
        if ossos.is_empty() {
            ui.weak("O modelo ainda não carregou, ou não tem ossos.");
        }
        let igual = [false; 3];
        let mut posicao = Vec3::from(preso.posicao);
        linha_vetor(ui, "Desloc.", &mut posicao, 0.01, Vec3::ZERO, igual);
        preso.posicao = posicao.into();
        let mut giro = Vec3::from(preso.giro);
        linha_vetor(ui, "Giro", &mut giro, 1.0, Vec3::ZERO, igual);
        preso.giro = giro.into();
        remover = inspetor_fisica::botao_remover(ui);
    });
    if remover {
        commands.entity(entidade).remove::<NoOsso>();
    } else if preso != *atual {
        commands.entity(entidade).insert(preso);
    }
}

/// A velocidade que a física está usando, para ver e mudar no Play.
fn movimento(ui: &mut egui::Ui, fisica: Option<&Fisica>, estado: &mut DoObjeto) {
    let Some(fisica) = fisica.filter(|f| f.corpo.is_some() || f.personagem.is_some()) else {
        return;
    };
    secao(ui, "Movimento", |ui| {
        let mut velocidade = estado.velocidade;
        let igual = [false; 3];
        if linha_vetor(ui, "Veloc.", &mut velocidade, 0.05, Vec3::ZERO, igual).contains(&true) {
            estado.velocidade = velocidade;
            estado.pedido.velocidade_mudou = true;
        }
        if fisica.personagem.is_some() {
            let no_chao = if estado.no_chao { "sim" } else { "não" };
            ui.weak(format!("No chão: {no_chao}"));
        }
    });
}

/// Um objeto pode ter vários scripts; eles rodam na ordem da lista.
fn editar_scripts(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    entidade: Entity,
    atuais: Vec<String>,
    projeto: &Projeto,
) {
    let mut novos = atuais.clone();
    let mut remover = None;
    for (indice, arquivo) in atuais.iter().enumerate() {
        if item_script(ui, arquivo, "Remover script") {
            remover = Some(indice);
        }
    }
    if let Some(indice) = remover {
        novos.remove(indice);
    }
    if let Some(novo) = botao_adicionar_script(ui, &atuais, projeto) {
        novos.push(novo);
    }
    if novos != atuais {
        if novos.is_empty() {
            commands.entity(entidade).remove::<UsaScripts>();
        } else {
            commands.entity(entidade).insert(UsaScripts(novos));
        }
    }
}

/// Linha de um script no Inspetor: ícone, nome clicável para abrir e botão × à direita.
/// Devolve verdadeiro se o usuário clicou para remover.
pub fn item_script(ui: &mut egui::Ui, arquivo: &str, dica_remover: &str) -> bool {
    let mut remover = false;
    let nome = std::path::Path::new(arquivo)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(arquivo);
    let pasta = arquivo.strip_suffix(nome).unwrap_or("");
    egui::Frame::new()
        .fill(tema::paleta().campo)
        .stroke(egui::Stroke::new(1.0, tema::paleta().borda))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (area_icone, _) =
                    ui.allocate_exact_size(egui::vec2(14.0, 18.0), egui::Sense::hover());
                icone_script(ui.painter(), area_icone.center());

                let largura_texto = (ui.available_width() - 26.0).max(40.0);
                let (area_texto, resposta) =
                    ui.allocate_exact_size(egui::vec2(largura_texto, 20.0), egui::Sense::click());
                let sobre = resposta.hovered() || resposta.has_focus();
                let pintor = ui.painter_at(area_texto);
                let fonte = egui::TextStyle::Body.resolve(ui.style());
                let cor_nome = if sobre {
                    tema::paleta().destaque
                } else {
                    tema::paleta().texto
                };
                let x = area_texto.left();
                let y = area_texto.center().y;
                let texto_nome = pintor.layout_no_wrap(nome.to_string(), fonte.clone(), cor_nome);
                let larg_nome = texto_nome.size().x;
                pintor.galley(
                    egui::pos2(x, y - texto_nome.size().y / 2.0),
                    texto_nome,
                    cor_nome,
                );
                if !pasta.is_empty() && larg_nome + 14.0 < area_texto.width() {
                    let fonte_menor = egui::FontId::proportional(11.0);
                    let texto_pasta =
                        pintor.layout_no_wrap(pasta.to_string(), fonte_menor, tema::paleta().fraco);
                    pintor.galley(
                        egui::pos2(x + larg_nome + 6.0, y - texto_pasta.size().y / 2.0),
                        texto_pasta,
                        tema::paleta().fraco,
                    );
                }
                if resposta
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(format!("Abrir {arquivo} no editor"))
                    .clicked()
                {
                    pedir_script(ui.ctx(), arquivo.to_string());
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if tema::botao_fechar(ui, 20.0, dica_remover).clicked() {
                        remover = true;
                    }
                });
            });
        });
    remover
}

/// Botão tracejado em toda a largura do cartão para anexar um novo script.
pub fn botao_adicionar_script(
    ui: &mut egui::Ui,
    atuais: &[String],
    projeto: &Projeto,
) -> Option<String> {
    let mut escolhido = None;
    ui.add_space(2.0);
    let largura = ui.available_width();
    let botao =
        egui::Button::new(egui::RichText::new("+ Adicionar script").color(tema::paleta().texto))
            .fill(Color32::TRANSPARENT)
            .stroke(egui::Stroke::NONE)
            .min_size(egui::vec2(largura, 26.0));
    let (resposta, _) = ui
        .with_layout(
            egui::Layout::top_down_justified(egui::Align::Center),
            |ui| {
                egui::containers::menu::MenuButton::from_button(botao).ui(ui, |ui| {
                    let livres: Vec<_> = projeto
                        .todos(Item::Script)
                        .into_iter()
                        .filter(|s| !atuais.contains(s))
                        .collect();
                    if livres.is_empty() {
                        ui.weak("Crie um script no painel Projeto.");
                    }
                    for arquivo in livres {
                        if ui.button(&arquivo).clicked() {
                            escolhido = Some(arquivo);
                            ui.close();
                        }
                    }
                })
            },
        )
        .inner;
    if resposta.hovered() {
        ui.painter().rect_filled(
            resposta.rect,
            5.0,
            tema::paleta().selecao.gamma_multiply(0.45),
        );
    }
    tema::tracejado(
        ui.painter(),
        resposta.rect,
        resposta.hovered() || resposta.has_focus(),
    );
    escolhido
}

pub fn icone_script(pintor: &egui::Painter, c: egui::Pos2) {
    let cor = tema::paleta().sucesso;
    let p = |x: f32, y: f32| c + egui::vec2(x, y);
    let traco = egui::Stroke::new(1.3, cor);
    pintor.add(egui::Shape::line(
        vec![
            p(-5.0, -6.0),
            p(2.0, -6.0),
            p(5.0, -3.0),
            p(5.0, 6.0),
            p(-5.0, 6.0),
            p(-5.0, -6.0),
        ],
        traco,
    ));
    let linha = egui::Stroke::new(1.1, cor.gamma_multiply(0.8));
    pintor.line_segment([p(-2.5, -1.0), p(2.5, -1.0)], linha);
    pintor.line_segment([p(-2.5, 2.0), p(1.5, 2.0)], linha);
}

const PEDIDO_DE_SCRIPT: &str = "editar_script";

/// Pede ao editor que abra o script no painel Script.
pub fn pedir_script(ctx: &egui::Context, arquivo: String) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(PEDIDO_DE_SCRIPT), arquivo));
}

/// O script clicado neste quadro, se houve um.
pub fn script_pedido(ctx: &egui::Context) -> Option<String> {
    ctx.data_mut(|d| d.remove_temp(egui::Id::new(PEDIDO_DE_SCRIPT)))
}

/// Bloco de componente, num cartão que ocupa toda a largura.
pub fn secao(ui: &mut egui::Ui, titulo: &str, conteudo: impl FnOnce(&mut egui::Ui)) -> egui::Rect {
    ui.add_space(4.0);
    tema::cartao()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::CollapsingHeader::new(tema::titulo(titulo))
                .default_open(true)
                .show(ui, conteudo);
        })
        .response
        .rect
}

pub fn nome_do_tipo(tipo: &Tipo) -> &'static str {
    match tipo {
        Tipo::Plano { .. } => "Plano",
        Tipo::Capsula { .. } => "Capsula",
        Tipo::Caixa { .. } => "Caixa",
        Tipo::Esfera { .. } => "Esfera",
        Tipo::Sol { .. } => "Luz direcional",
        Tipo::Camera => "Camera",
        Tipo::Vazio => "Objeto vazio",
        Tipo::Terreno { .. } => "Terreno",
        Tipo::Vegetacao { .. } => "Vegetação",
        Tipo::Trecho { .. } => "Trecho",
        Tipo::LuzPontual { .. } => "Luz pontual",
        Tipo::Holofote { .. } => "Holofote",
        Tipo::Modelo { .. } => "Modelo 3D",
        Tipo::Sprite { .. } => "Sprite",
        Tipo::MapaDeBlocos { .. } => "Mapa de blocos",
        Tipo::Canvas { .. } => "Canvas",
        Tipo::Imagem { .. } => "Imagem",
        Tipo::Texto { .. } => "Texto",
        Tipo::Botao { .. } => "Botão",
        Tipo::Barra { .. } => "Barra deslizante",
        Tipo::Marcacao { .. } => "Caixa de marcar",
        Tipo::Lista { .. } => "Lista de opções",
        Tipo::Grupo { .. } => "Grupo",
    }
}

fn editar_transform(
    ui: &mut egui::Ui,
    entidade: Entity,
    transform: &mut Mut<Transform>,
    angulos: &mut Angulos,
) {
    let igual = [false; 3];
    let mut posicao = transform.translation;
    if linha_vetor(ui, "Posição", &mut posicao, 0.05, Vec3::ZERO, igual).contains(&true) {
        transform.translation = posicao;
    }

    let mut graus = angulos.de(entidade, transform.rotation);
    if linha_vetor(ui, "Rotação", &mut graus, 1.0, Vec3::ZERO, igual).contains(&true) {
        transform.rotation = de_graus(graus);
    }
    angulos.guardar(entidade, transform.rotation, graus);

    let mut escala = transform.scale;
    if linha_vetor(ui, "Escala", &mut escala, 0.05, Vec3::ONE, igual).contains(&true) {
        transform.scale = escala;
    }
}

/// Uma linha por vetor: rótulo, X, Y e Z. Botão direito no rótulo volta ao
/// padrão. `misto` mostra "—" no eixo em que os objetos diferem. Devolve os
/// eixos que mudaram.
pub fn linha_vetor(
    ui: &mut egui::Ui,
    rotulo: &str,
    vetor: &mut Vec3,
    passo: f64,
    padrao: Vec3,
    misto: [bool; 3],
) -> [bool; 3] {
    let mut mudou = [false; 3];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let texto = egui::Label::new(rotulo).sense(egui::Sense::click());
        ui.add_sized([52.0, 22.0], texto)
            .on_hover_text("Botão direito para resetar")
            .context_menu(|ui| {
                if ui.button("Resetar").clicked() {
                    *vetor = padrao;
                    mudou = [true; 3];
                    ui.close();
                }
            });
        let largura = ((ui.available_width() - 60.0) / 3.0).max(34.0);
        let eixos = [
            ("X", &mut vetor.x, tema::paleta().eixo_x),
            ("Y", &mut vetor.y, tema::paleta().eixo_y),
            ("Z", &mut vetor.z, tema::paleta().eixo_z),
        ];
        for (i, (eixo, valor, cor)) in eixos.into_iter().enumerate() {
            let (tag, _) = ui.allocate_exact_size(egui::vec2(16.0, 22.0), egui::Sense::hover());
            ui.painter().rect_filled(tag, 3.0, cor.gamma_multiply(0.20));
            ui.painter().text(
                tag.center(),
                egui::Align2::CENTER_CENTER,
                eixo,
                tema::fonte_forte(11.5),
                cor,
            );
            let mut campo = egui::DragValue::new(valor).speed(passo).max_decimals(2);
            if misto[i] {
                campo = campo.custom_formatter(|_, _| "—".to_string());
            }
            let resposta = ui.add_sized([largura, 22.0], campo);
            mudou[i] |= resposta.changed();
            let faixa = egui::Rect::from_min_size(
                resposta.rect.min,
                egui::vec2(2.5, resposta.rect.height()),
            );
            ui.painter().rect_filled(faixa, 1.0, cor);
        }
    });
    mudou
}

pub fn editar_tipo(ui: &mut egui::Ui, tipo: &mut Tipo, cor_propria: bool, projeto: &Projeto) {
    match tipo {
        Tipo::Plano { tamanho, cor } => {
            secao(ui, "Forma", |ui| medida(ui, "Tamanho", tamanho));
            if cor_propria {
                secao(ui, "Material", |ui| editar_cor(ui, cor));
            }
        }
        Tipo::Capsula {
            raio,
            comprimento,
            cor,
        } => {
            secao(ui, "Forma", |ui| {
                medida(ui, "Raio", raio);
                medida(ui, "Comprimento", comprimento);
            });
            if cor_propria {
                secao(ui, "Material", |ui| editar_cor(ui, cor));
            }
        }
        Tipo::Caixa { tamanho, cor } => {
            secao(ui, "Forma", |ui| {
                medida(ui, "Largura", &mut tamanho.0);
                medida(ui, "Altura", &mut tamanho.1);
                medida(ui, "Profundidade", &mut tamanho.2);
            });
            if cor_propria {
                secao(ui, "Material", |ui| editar_cor(ui, cor));
            }
        }
        Tipo::Esfera { raio, cor } => {
            secao(ui, "Forma", |ui| medida(ui, "Raio", raio));
            if cor_propria {
                secao(ui, "Material", |ui| editar_cor(ui, cor));
            }
        }
        Tipo::Sol { lux, cor, ligada } => {
            secao(ui, "Luz", |ui| {
                ui.checkbox(ligada, "Ligada");
                editar_cor(ui, cor);
                ui.horizontal(|ui| {
                    ui.label("Intensidade (lux)");
                    ui.add(
                        egui::DragValue::new(lux)
                            .speed(100.0)
                            .range(0.0..=150_000.0),
                    );
                });
            });
        }
        Tipo::LuzPontual {
            lumens,
            alcance,
            cor,
            raio,
            ligada,
        } => {
            secao(ui, "Luz", |ui| {
                ui.checkbox(ligada, "Ligada");
                editar_cor(ui, cor);
                editar_luz(ui, lumens, alcance);
                ui.horizontal(|ui| {
                    ui.label("Raio (m)");
                    ui.add(egui::DragValue::new(raio).speed(0.02).range(0.0..=50.0));
                });
            });
        }
        Tipo::Holofote {
            lumens,
            alcance,
            angulo,
            angulo_interno,
            cor,
            raio,
            ligada,
        } => {
            secao(ui, "Luz", |ui| {
                ui.checkbox(ligada, "Ligada");
                editar_cor(ui, cor);
                editar_luz(ui, lumens, alcance);
                ui.horizontal(|ui| {
                    ui.label("Raio (m)");
                    ui.add(egui::DragValue::new(raio).speed(0.02).range(0.0..=50.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Ângulo externo (°)");
                    ui.add(egui::DragValue::new(angulo).range(1.0..=89.0));
                });
                let mut interno = angulo_interno.unwrap_or(*angulo * 0.8).clamp(0.0, *angulo);
                let antes = interno;
                ui.horizontal(|ui| {
                    ui.label("Ângulo interno (°)");
                    ui.add(egui::DragValue::new(&mut interno).range(0.0..=*angulo));
                });
                if (interno - antes).abs() > f32::EPSILON {
                    *angulo_interno = Some(interno);
                }
            });
        }
        Tipo::Terreno { arquivo } | Tipo::Vegetacao { arquivo } => {
            secao(ui, "Arquivo", |ui| {
                ui.label(arquivo.as_str());
            });
        }
        Tipo::MapaDeBlocos {
            arquivo,
            camada,
            ordem,
        } => {
            secao(ui, "Mapa de blocos", |ui| {
                ui.label(arquivo.as_str());
                ui.horizontal(|ui| {
                    ui.label("Camada");
                    ui.add(egui::DragValue::new(camada).range(-1000..=1000));
                    ui.label("Ordem");
                    ui.add(egui::DragValue::new(ordem).range(-1000..=1000));
                });
            });
        }
        Tipo::Trecho { cena, raio, alvo } => {
            secao(ui, "Trecho", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Cena");
                    let atual = (!cena.is_empty()).then(|| cena.clone());
                    let cenas = projeto.todos(Item::Cena);
                    if let Some(novo) = escolher(ui, "cena_do_trecho", atual, cenas, false) {
                        *cena = novo.unwrap_or_default();
                    }
                });
                medida(ui, "Raio", raio);
                ui.horizontal(|ui| {
                    ui.label("Segue");
                    let dica = egui::TextEdit::singleline(alvo).hint_text("a câmera");
                    ui.add(dica);
                });
                ui.weak(
                    "A cena entra quando quem é seguido chega a esta distância. \
                     A câmera e o Sol dela são ignorados.",
                );
            });
        }
        Tipo::Modelo { arquivo } => {
            secao(ui, "Modelo", |ui| {
                ui.label(arquivo.as_str());
            });
        }
        Tipo::Sprite {
            arquivo,
            cor,
            opacidade,
            tamanho,
            camada,
            ordem,
            espelhar_x,
            espelhar_y,
            pixelado,
            folha,
            quadro,
        } => {
            secao(ui, "Sprite", |ui| {
                let atual = (!arquivo.is_empty()).then(|| arquivo.clone());
                let imagens = projeto.todos(Item::Imagem);
                if let Some(novo) = escolher(ui, "sprite_imagem", atual, imagens, false) {
                    *arquivo = novo.unwrap_or_default();
                }
                medida(ui, "Largura", &mut tamanho.0);
                medida(ui, "Altura", &mut tamanho.1);
                if !arquivo.is_empty()
                    && ui
                        .button("Ajustar proporção")
                        .on_hover_text(
                            "Ajusta a largura para casar com a proporção do quadro na imagem",
                        )
                        .clicked()
                    && let Ok((w, h)) = image::image_dimensions(projeto.raiz.join(arquivo.as_str()))
                {
                    let qw = (w as f32) / folha.0.max(1) as f32;
                    let qh = (h as f32) / folha.1.max(1) as f32;
                    if qh > 0.0 {
                        tamanho.0 = (tamanho.1 * (qw / qh)).max(0.01);
                    }
                }
                ui.horizontal(|ui| {
                    ui.label("Camada");
                    ui.add(egui::DragValue::new(camada).range(-1000..=1000));
                    ui.label("Ordem");
                    ui.add(egui::DragValue::new(ordem).range(-1000..=1000));
                });
                ui.horizontal(|ui| {
                    ui.checkbox(espelhar_x, "Espelhar X");
                    ui.checkbox(espelhar_y, "Espelhar Y");
                });
                ui.checkbox(pixelado, "Sem borrado (pixel art)");
                ui.horizontal(|ui| {
                    ui.label("Folha");
                    ui.add(
                        egui::DragValue::new(&mut folha.0)
                            .range(1..=256)
                            .prefix("C: "),
                    );
                    ui.add(
                        egui::DragValue::new(&mut folha.1)
                            .range(1..=256)
                            .prefix("L: "),
                    );
                });
                let total = folha.0.max(1).saturating_mul(folha.1.max(1));
                if total > 1 {
                    ui.horizontal(|ui| {
                        ui.label("Quadro");
                        ui.add(egui::DragValue::new(quadro).range(0..=total - 1));
                    });
                }
                fracao(ui, "Opacidade", opacidade);
                editar_cor(ui, cor);
            });
        }
        Tipo::Canvas { largura, altura } => {
            secao(ui, "Canvas", |ui| {
                medida(ui, "Largura", largura);
                medida(ui, "Altura", altura);
                ui.weak("Resolução de referência: a interface escala com a janela.");
            });
        }
        Tipo::Imagem {
            arquivo,
            cor,
            opacidade,
            tamanho,
            preenchimento,
            ancora,
        } => {
            secao(ui, "Imagem", |ui| {
                let atual = (!arquivo.is_empty()).then(|| arquivo.clone());
                let imagens = projeto.todos(Item::Imagem);
                if let Some(novo) = escolher(ui, "imagem", atual, imagens, false) {
                    *arquivo = novo.unwrap_or_default();
                }
                medida(ui, "Largura", &mut tamanho.0);
                medida(ui, "Altura", &mut tamanho.1);
                editar_ancora(ui, ancora);
                fracao(ui, "Preenchimento", preenchimento);
                fracao(ui, "Opacidade", opacidade);
                editar_cor(ui, cor);
            });
        }
        Tipo::Texto {
            texto,
            tamanho,
            cor,
            opacidade,
            ancora,
            tipografia,
        } => {
            secao(ui, "Texto", |ui| {
                ui.add(egui::TextEdit::multiline(texto).desired_rows(2));
                medida(ui, "Tamanho", tamanho);
                editar_ancora(ui, ancora);
                super::tipografia::escolher(ui, "tipografia", projeto, tipografia, "Do projeto");
                fracao(ui, "Opacidade", opacidade);
                editar_cor(ui, cor);
            });
        }
        Tipo::Botao {
            texto,
            tamanho,
            ancora,
            ativo,
            opcao,
            aparencia,
            tipografia,
        } => {
            secao(ui, "Botão", |ui| {
                ui.add(egui::TextEdit::multiline(texto).desired_rows(1));
                medidas(ui, tamanho);
                editar_ancora(ui, ancora);
                super::tipografia::escolher(ui, "tipografia", projeto, tipografia, "Do projeto");
                ui.checkbox(ativo, "Ativo");
                editar_opcao(ui, opcao, Controle::Botao);
            });
            editar_aparencia(ui, aparencia, projeto);
        }
        Tipo::Barra {
            tamanho,
            ancora,
            valor,
            minimo,
            maximo,
            passo,
            ativo,
            opcao,
            aparencia,
        } => {
            secao(ui, "Barra deslizante", |ui| {
                medidas(ui, tamanho);
                editar_ancora(ui, ancora);
                if matches!(opcao, Some(Opcao::Volume | Opcao::VolumeDoGrupo(_))) {
                    ui.weak("Vai de 0 a 1 e mostra o volume do jogador.");
                } else {
                    numero(ui, "Mínimo", minimo);
                    numero(ui, "Máximo", maximo);
                    numero(ui, "Valor inicial", valor);
                }
                numero(ui, "Passo (0 = livre)", passo);
                ui.checkbox(ativo, "Ativa");
                editar_opcao(ui, opcao, Controle::Barra);
            });
            editar_aparencia(ui, aparencia, projeto);
        }
        Tipo::Marcacao {
            texto,
            tamanho,
            ancora,
            marcada,
            ativo,
            opcao,
            aparencia,
            tipografia,
        } => {
            secao(ui, "Caixa de marcar", |ui| {
                ui.add(egui::TextEdit::singleline(texto));
                medidas(ui, tamanho);
                editar_ancora(ui, ancora);
                super::tipografia::escolher(ui, "tipografia", projeto, tipografia, "Do projeto");
                if opcao.is_none() {
                    ui.checkbox(marcada, "Começa marcada");
                }
                ui.checkbox(ativo, "Ativa");
                editar_opcao(ui, opcao, Controle::Marcacao);
            });
            editar_aparencia(ui, aparencia, projeto);
        }
        Tipo::Lista {
            opcoes,
            tamanho,
            ancora,
            escolhida,
            ativo,
            opcao,
            aparencia,
            tipografia,
        } => {
            secao(ui, "Lista de opções", |ui| {
                if *opcao == Some(Opcao::Resolucao) {
                    ui.weak("Mostra as resoluções de tela.");
                } else if *opcao == Some(Opcao::Idioma) {
                    ui.weak("Mostra os idiomas de assets/idiomas/.");
                } else {
                    let mut linhas = opcoes.join("\n");
                    let campo = egui::TextEdit::multiline(&mut linhas).desired_rows(3);
                    if ui.add(campo).on_hover_text("Uma por linha").changed() {
                        *opcoes = linhas.split('\n').map(str::to_string).collect();
                    }
                    ui.horizontal(|ui| {
                        ui.label("Começa na");
                        let ultima = opcoes.len().saturating_sub(1) as u32;
                        let mut n = (*escolhida).min(ultima) + 1;
                        ui.add(egui::DragValue::new(&mut n).range(1..=ultima + 1));
                        *escolhida = n - 1;
                    });
                }
                medidas(ui, tamanho);
                editar_ancora(ui, ancora);
                super::tipografia::escolher(ui, "tipografia", projeto, tipografia, "Do projeto");
                ui.checkbox(ativo, "Ativa");
                editar_opcao(ui, opcao, Controle::Lista);
            });
            editar_aparencia(ui, aparencia, projeto);
        }
        Tipo::Grupo {
            direcao,
            espacamento,
            margem,
            alinhamento,
            tamanho,
            tela_inteira,
            cor,
            opacidade,
            ancora,
        } => {
            secao(ui, "Grupo", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Direção");
                    ui.selectable_value(direcao, Direcao::Coluna, "Coluna");
                    ui.selectable_value(direcao, Direcao::Linha, "Linha");
                });
                ui.horizontal(|ui| {
                    ui.label("Alinhamento");
                    egui::ComboBox::from_id_salt("alinhamento")
                        .selected_text(alinhamento.nome())
                        .show_ui(ui, |ui| {
                            for a in Alinhamento::TODOS {
                                ui.selectable_value(alinhamento, a, a.nome());
                            }
                        });
                });
                numero(ui, "Espaçamento", espacamento);
                numero(ui, "Margem", margem);
                ui.checkbox(tela_inteira, "Tela inteira");
                if !*tela_inteira {
                    medidas(ui, tamanho);
                    editar_ancora(ui, ancora);
                }
                fracao(ui, "Fundo (opacidade)", opacidade);
                editar_cor(ui, cor);
                ui.weak("Os filhos diretos entram em fila, na ordem do Z e da Hierarquia.");
            });
        }
        Tipo::Camera | Tipo::Vazio => {}
    }
}

fn medidas(ui: &mut egui::Ui, tamanho: &mut (f32, f32)) {
    medida(ui, "Largura", &mut tamanho.0);
    medida(ui, "Altura", &mut tamanho.1);
}

fn numero(ui: &mut egui::Ui, rotulo: &str, valor: &mut f32) {
    ui.horizontal(|ui| {
        ui.label(rotulo);
        ui.add(egui::DragValue::new(valor).speed(0.1).max_decimals(2));
    });
}

/// Onde o editor deixa os nomes das ações do projeto para o Inspetor.
pub fn id_das_acoes() -> egui::Id {
    egui::Id::new("acoes_do_projeto")
}

#[derive(Clone, Copy)]
enum Controle {
    Botao,
    Barra,
    Marcacao,
    Lista,
}

/// Liga o controle a uma opção do jogador, sem script.
fn editar_opcao(ui: &mut egui::Ui, opcao: &mut Option<Opcao>, controle: Controle) {
    let possiveis: Vec<Opcao> = match controle {
        Controle::Botao => {
            let acoes: Vec<String> = ui.data(|d| d.get_temp(id_das_acoes())).unwrap_or_default();
            let teclas = acoes.into_iter().map(Opcao::Tecla);
            teclas.chain((1..=3).map(Opcao::Salvamento)).collect()
        }
        Controle::Barra => std::iter::once(Opcao::Volume)
            .chain(Grupo::TODOS.map(Opcao::VolumeDoGrupo))
            .collect(),
        Controle::Marcacao => vec![Opcao::TelaCheia, Opcao::Sincronizacao],
        Controle::Lista => vec![Opcao::Resolucao, Opcao::Idioma],
    };
    let nome = |o: &Option<Opcao>| o.as_ref().map_or("Nenhuma", Opcao::nome);
    ui.horizontal(|ui| {
        ui.label("Opção");
        egui::ComboBox::from_id_salt("opcao")
            .selected_text(nome(opcao))
            .show_ui(ui, |ui| {
                for possivel in std::iter::once(None).chain(possiveis.into_iter().map(Some)) {
                    let texto = nome(&possivel);
                    ui.selectable_value(opcao, possivel, texto);
                }
            })
            .response
            .on_hover_text("O que este controle muda nas opções do jogador");
    });
}

fn editar_aparencia(ui: &mut egui::Ui, a: &mut Aparencia, projeto: &Projeto) {
    secao(ui, "Aparência", |ui| {
        for (rotulo, cor) in [
            ("Normal", &mut a.normal),
            ("Sobre", &mut a.sobre),
            ("Apertado", &mut a.apertado),
            ("Desativado", &mut a.desativado),
            ("Destaque", &mut a.destaque),
            ("Texto", &mut a.cor_do_texto),
        ] {
            ui.horizontal(|ui| {
                ui.add_sized([80.0, 18.0], egui::Label::new(rotulo));
                let mut rgb = [cor.0, cor.1, cor.2];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    *cor = (rgb[0], rgb[1], rgb[2]);
                }
            });
        }
        medida(ui, "Fonte", &mut a.fonte);
        fracao(ui, "Opacidade", &mut a.opacidade);
        ui.label("Imagem de fundo");
        let atual = (!a.imagem.is_empty()).then(|| a.imagem.clone());
        let imagens = projeto.todos(Item::Imagem);
        if let Some(novo) = escolher(ui, "fundo", atual, imagens, false) {
            a.imagem = novo.unwrap_or_default();
        }
    });
}

/// Um valor de 0 a 1, estreito o bastante para o painel pequeno.
fn fracao(ui: &mut egui::Ui, rotulo: &str, valor: &mut f32) {
    ui.horizontal(|ui| {
        ui.label(rotulo);
        ui.add(egui::DragValue::new(valor).speed(0.01).range(0.0..=1.0));
    });
}

fn editar_ancora(ui: &mut egui::Ui, ancora: &mut Ancora) {
    ui.horizontal(|ui| {
        ui.label("Âncora");
        egui::ComboBox::from_id_salt("ancora")
            .selected_text(ancora.nome())
            .show_ui(ui, |ui| {
                for opcao in Ancora::TODAS {
                    ui.selectable_value(ancora, opcao, opcao.nome());
                }
            });
    });
}

/// Devolve verdadeiro quando pedem para remover o componente.
pub fn editar_audio(ui: &mut egui::Ui, audio: &mut Audio, projeto: &Projeto) -> bool {
    let atual = (!audio.arquivo.is_empty()).then(|| audio.arquivo.clone());
    if let Some(novo) = escolher(ui, "audio", atual, projeto.todos(Item::Audio), false) {
        audio.arquivo = novo.unwrap_or_default();
    }
    ui.horizontal(|ui| {
        ui.label("Grupo do mixer");
        egui::ComboBox::from_id_salt("grupo_do_som")
            .selected_text(audio.grupo.nome())
            .show_ui(ui, |ui| {
                for grupo in Grupo::TODOS {
                    ui.selectable_value(&mut audio.grupo, grupo, grupo.nome());
                }
            });
    });
    ui.add(egui::Slider::new(&mut audio.volume, 0.0..=2.0).text("Volume"));
    ui.add(egui::Slider::new(&mut audio.tom, crate::audio::TOM).text("Tom"))
        .on_hover_text("Velocidade e altura do som: 1 é o do arquivo");
    ui.checkbox(&mut audio.ao_iniciar, "Tocar ao iniciar");
    ui.checkbox(&mut audio.repetir, "Repetir");
    segundos(ui, "Entrada (s)", &mut audio.entrada)
        .on_hover_text("Tempo para chegar ao volume ao começar");
    segundos(ui, "Saída (s)", &mut audio.saida).on_hover_text("Tempo para sumir ao parar");
    ui.checkbox(&mut audio.espacial, "Som 3D")
        .on_hover_text("Muda com a distância e a direção a partir da câmera");
    if audio.espacial {
        distancia(ui, "Distância mínima (m)", &mut audio.distancia_minima)
            .on_hover_text("Até aqui o volume é o inteiro");
        distancia(ui, "Distância máxima (m)", &mut audio.distancia_maxima)
            .on_hover_text("Daqui em diante não se ouve");
        audio.distancia_maxima = audio.distancia_maxima.max(audio.distancia_minima + 0.01);
        ui.horizontal(|ui| {
            ui.label("Queda");
            ui.selectable_value(&mut audio.queda, Queda::Natural, "Natural");
            ui.selectable_value(&mut audio.queda, Queda::Linear, "Linear");
        });
    }
    inspetor_fisica::botao_remover(ui)
}

fn segundos(ui: &mut egui::Ui, rotulo: &str, valor: &mut f32) -> egui::Response {
    ui.horizontal(|ui| {
        ui.label(rotulo);
        ui.add(egui::DragValue::new(valor).speed(0.05).range(0.0..=60.0))
    })
    .inner
}

fn distancia(ui: &mut egui::Ui, rotulo: &str, valor: &mut f32) -> egui::Response {
    ui.horizontal(|ui| {
        ui.label(rotulo);
        ui.add(
            egui::DragValue::new(valor)
                .speed(0.1)
                .range(0.01..=10_000.0),
        )
    })
    .inner
}

fn editar_luz(ui: &mut egui::Ui, lumens: &mut f32, alcance: &mut f32) {
    ui.horizontal(|ui| {
        ui.label("Intensidade (lúmens)");
        let campo = egui::DragValue::new(lumens).speed(10_000.0);
        ui.add(campo.range(0.0..=100_000_000.0));
    });
    ui.horizontal(|ui| {
        ui.label("Alcance (m)");
        ui.add(egui::DragValue::new(alcance).speed(0.1).range(0.1..=1000.0));
    });
}

/// Lista de arquivos com a opção "Nenhum". Devolve a escolha quando ela muda.
/// `misto` é quando vários objetos usam arquivos diferentes.
pub fn escolher(
    ui: &mut egui::Ui,
    id: &str,
    atual: Option<String>,
    opcoes: Vec<String>,
    misto: bool,
) -> Option<Option<String>> {
    let mut escolha = None;
    let texto = match &atual {
        _ if misto => "— (vários)",
        Some(arquivo) => arquivo,
        None => "Nenhum",
    };
    egui::ComboBox::from_id_salt(id)
        .width(ui.available_width() - 8.0)
        .selected_text(texto)
        .show_ui(ui, |ui| {
            let opcoes = opcoes.into_iter().map(Some);
            for opcao in std::iter::once(None).chain(opcoes) {
                let nome = opcao.as_deref().unwrap_or("Nenhum");
                if ui
                    .selectable_label(!misto && atual == opcao, nome)
                    .clicked()
                {
                    escolha = Some(opcao);
                }
            }
        });
    escolha.filter(|novo| misto || *novo != atual)
}

fn medida(ui: &mut egui::Ui, rotulo: &str, valor: &mut f32) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(92.0, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(92.0);
                ui.label(egui::RichText::new(rotulo).color(tema::paleta().fraco));
            },
        );
        let largura = ui.available_width().max(50.0);
        ui.add_sized(
            [largura, 22.0],
            egui::DragValue::new(valor)
                .speed(0.05)
                .max_decimals(2)
                .range(0.05..=1000.0),
        );
    });
}

pub fn editar_cor(ui: &mut egui::Ui, cor: &mut (u8, u8, u8)) {
    ui.horizontal(|ui| {
        ui.label("Cor");
        let mut rgb = [cor.0, cor.1, cor.2];
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            *cor = (rgb[0], rgb[1], rgb[2]);
        }
        ui.weak(format!("#{:02X}{:02X}{:02X}", cor.0, cor.1, cor.2));
    });
}
