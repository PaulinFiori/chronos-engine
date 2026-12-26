//! Lista de objetos da cena: busca, criação, duplicação e exclusão.

use bevy::prelude::*;
use bevy_egui::egui::{self, Color32};

use super::{Objetos, Selecionado};
use crate::{
    cena::{NaCena, Tipo, UsaMaterial, UsaScripts},
    fisica::{Colisor, Fisica},
};

#[derive(Resource, Default)]
pub struct Busca(String);

pub enum Acao {
    Criar(&'static str, Tipo),
    Duplicar(Entity),
    Excluir(Entity),
}

pub fn desenhar(
    ui: &mut egui::Ui,
    objetos: &Objetos,
    selecionado: &mut Selecionado,
    busca: &mut Busca,
    cena: &str,
) -> Option<Acao> {
    let mut acao = None;

    ui.horizontal(|ui| {
        ui.menu_button("+ Criar", |ui| {
            for (nome, tipo) in modelos() {
                if ui.button(nome).clicked() {
                    acao = Some(Acao::Criar(nome, tipo));
                    ui.close();
                }
            }
        });
        ui.add(
            egui::TextEdit::singleline(&mut busca.0)
                .hint_text("Buscar...")
                .desired_width(f32::INFINITY),
        );
    });
    ui.separator();

    let filtro = busca.0.to_lowercase();
    let mut lista: Vec<_> = objetos
        .iter()
        .filter(|item| item.2.to_lowercase().contains(&filtro))
        .collect();
    lista.sort_by_key(|item| item.1.0);

    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            if lista.is_empty() {
                ui.weak("Nenhum objeto encontrado.");
            }
            let raiz =
                egui::CollapsingHeader::new(egui::RichText::new(cena).strong()).default_open(true);
            raiz.show(ui, |ui| {
                for (entidade, _, nome, _, tipo, ..) in lista {
                    let marcado = selecionado.0 == Some(entidade);
                    let linha = linha(ui, nome, tipo, marcado);
                    if linha.clicked() || linha.secondary_clicked() {
                        selecionado.0 = Some(entidade);
                    }
                    if *tipo != Tipo::Camera {
                        linha.context_menu(|ui| {
                            if ui.button("Duplicar (Ctrl+D)").clicked() {
                                acao = Some(Acao::Duplicar(entidade));
                                ui.close();
                            }
                            if ui.button("Excluir (Del)").clicked() {
                                acao = Some(Acao::Excluir(entidade));
                                ui.close();
                            }
                        });
                    }
                }
            });
        });
    acao
}

/// Uma linha inteira clicável, com o ícone do tipo antes do nome.
fn linha(ui: &mut egui::Ui, nome: &str, tipo: &Tipo, marcado: bool) -> egui::Response {
    let tamanho = egui::vec2(ui.available_width(), 20.0);
    let (area, resposta) = ui.allocate_exact_size(tamanho, egui::Sense::click());
    let visual = ui.visuals();
    let fundo = if marcado {
        visual.selection.bg_fill
    } else if resposta.hovered() {
        visual.widgets.hovered.weak_bg_fill
    } else {
        Color32::TRANSPARENT
    };
    let cor_texto = if marcado {
        Color32::WHITE
    } else {
        visual.text_color()
    };
    let fonte = egui::TextStyle::Body.resolve(ui.style());
    let pintor = ui.painter_at(area);
    pintor.rect_filled(area, 4.0, fundo);
    icone(&pintor, area.left_center() + egui::vec2(14.0, 0.0), tipo);
    pintor.text(
        area.left_center() + egui::vec2(30.0, 0.0),
        egui::Align2::LEFT_CENTER,
        nome,
        fonte,
        cor_texto,
    );
    resposta
}

/// Ícones desenhados à mão, para não depender de símbolos da fonte.
pub fn icone(pintor: &egui::Painter, centro: egui::Pos2, tipo: &Tipo) {
    let cor_de = |(r, g, b): (u8, u8, u8)| Color32::from_rgb(r, g, b);
    let caixa = |largura: f32, altura: f32| {
        egui::Rect::from_center_size(centro, egui::vec2(largura, altura))
    };
    match *tipo {
        Tipo::Plano { cor, .. } => {
            pintor.rect_filled(caixa(14.0, 5.0), 1.0, cor_de(cor));
        }
        Tipo::Capsula { cor, .. } => {
            pintor.rect_filled(caixa(8.0, 14.0), 4.0, cor_de(cor));
        }
        Tipo::Caixa { cor, .. } => {
            pintor.rect_filled(caixa(12.0, 12.0), 1.0, cor_de(cor));
        }
        Tipo::Esfera { cor, .. } => {
            pintor.circle_filled(centro, 6.0, cor_de(cor));
        }
        Tipo::Sol { .. } => {
            let amarelo = Color32::from_rgb(255, 204, 64);
            pintor.circle_filled(centro, 4.0, amarelo);
            pintor.circle_stroke(centro, 7.0, egui::Stroke::new(1.0, amarelo));
        }
        Tipo::Camera => {
            let cinza = Color32::from_gray(180);
            pintor.rect_filled(
                caixa(10.0, 8.0).translate(egui::vec2(-2.0, 0.0)),
                1.0,
                cinza,
            );
            pintor.add(egui::Shape::convex_polygon(
                vec![
                    centro + egui::vec2(3.0, 0.0),
                    centro + egui::vec2(8.0, -4.0),
                    centro + egui::vec2(8.0, 4.0),
                ],
                cinza,
                egui::Stroke::NONE,
            ));
        }
    }
}

fn modelos() -> [(&'static str, Tipo); 5] {
    let cinza = (180, 180, 180);
    [
        (
            "Caixa",
            Tipo::Caixa {
                tamanho: (1.0, 1.0, 1.0),
                cor: cinza,
            },
        ),
        (
            "Capsula",
            Tipo::Capsula {
                raio: 0.4,
                comprimento: 1.0,
                cor: cinza,
            },
        ),
        (
            "Plano",
            Tipo::Plano {
                tamanho: 5.0,
                cor: cinza,
            },
        ),
        (
            "Esfera",
            Tipo::Esfera {
                raio: 0.5,
                cor: cinza,
            },
        ),
        ("Sol", Tipo::Sol { lux: 10_000.0 }),
    ]
}

pub fn executar(
    acao: Acao,
    commands: &mut Commands,
    objetos: &Objetos,
    selecionado: &mut Selecionado,
) {
    let ordem = NaCena(objetos.iter().map(|item| item.1.0 + 1).max().unwrap_or(0));
    match acao {
        Acao::Criar(nome, tipo) => {
            let nome = nome_livre(objetos, nome);
            let posicao = Transform::from_xyz(0.0, 1.0, 0.0);
            // Como na Unity, as formas já nascem com colisor.
            let fisica = (!matches!(tipo, Tipo::Sol { .. })).then(|| Fisica {
                colisores: vec![Colisor::do_tipo(&tipo)],
                ..default()
            });
            let mut novo = commands.spawn((ordem, Name::new(nome), posicao, tipo));
            if let Some(fisica) = fisica {
                novo.insert(fisica);
            }
            selecionado.0 = Some(novo.id());
        }
        Acao::Duplicar(alvo) => {
            let Ok((_, _, nome, transform, tipo, material, scripts, fisica)) = objetos.get(alvo)
            else {
                return;
            };
            // A cena só aceita uma câmera.
            if *tipo == Tipo::Camera {
                return;
            }
            let mut transform = *transform;
            transform.translation.x += 1.0;
            let nome = nome_livre(objetos, nome);
            let mut copia = commands.spawn((ordem, Name::new(nome), transform, tipo.clone()));
            if let Some(material) = material {
                copia.insert(UsaMaterial(material.0.clone()));
            }
            if let Some(scripts) = scripts {
                copia.insert(UsaScripts(scripts.0.clone()));
            }
            if let Some(fisica) = fisica {
                copia.insert(fisica.clone());
            }
            selecionado.0 = Some(copia.id());
        }
        Acao::Excluir(alvo) => {
            if objetos.get(alvo).is_ok_and(|item| *item.4 != Tipo::Camera) {
                commands.entity(alvo).despawn();
                selecionado.0 = None;
            }
        }
    }
}

/// "Caixa", "Caixa 2", "Caixa 3"...
fn nome_livre(objetos: &Objetos, base: &str) -> String {
    let base = base
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .trim_end();
    let existe = |nome: &str| objetos.iter().any(|item| item.2.as_str() == nome);
    if !existe(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|nome| !existe(nome))
        .expect("sempre há um número livre")
}

#[cfg(test)]
mod testes {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn rodar(mundo: &mut World, acao: Acao) -> Option<Entity> {
        mundo
            .run_system_once_with(
                |In(acao): In<Acao>, mut commands: Commands, objetos: Objetos| {
                    let mut selecionado = Selecionado::default();
                    executar(acao, &mut commands, &objetos, &mut selecionado);
                    selecionado.0
                },
                acao,
            )
            .unwrap()
    }

    #[test]
    fn criar_duplicar_e_excluir() {
        let mut mundo = World::new();
        let caixa = modelos()[0].1.clone();
        let primeira = rodar(&mut mundo, Acao::Criar("Caixa", caixa.clone())).unwrap();
        let segunda = rodar(&mut mundo, Acao::Criar("Caixa", caixa)).unwrap();
        let copia = rodar(&mut mundo, Acao::Duplicar(segunda)).unwrap();

        let nome = |mundo: &World, e| mundo.get::<Name>(e).unwrap().to_string();
        assert_eq!(nome(&mundo, primeira), "Caixa");
        assert_eq!(nome(&mundo, segunda), "Caixa 2");
        assert_eq!(nome(&mundo, copia), "Caixa 3");

        rodar(&mut mundo, Acao::Excluir(primeira));
        assert!(mundo.get_entity(primeira).is_err());
    }

    #[test]
    fn a_camera_nao_pode_ser_excluida_nem_duplicada() {
        let mut mundo = World::new();
        let camera = mundo
            .spawn((
                NaCena(0),
                Name::new("Camera"),
                Transform::default(),
                Tipo::Camera,
            ))
            .id();

        assert_eq!(rodar(&mut mundo, Acao::Duplicar(camera)), None);
        rodar(&mut mundo, Acao::Excluir(camera));
        assert!(mundo.get_entity(camera).is_ok());
    }
}
