//! Arrastar um arquivo do Projeto e soltar na vista ou no Inspetor.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy_egui::egui::{self, Stroke};

use super::{Objetos, tema};
use crate::{
    audio::Audio,
    cena::{UsaMaterial, UsaScripts},
    projeto::{Item, Projeto},
};

/// O que vai junto do mouse durante o arrasto.
struct Arquivo(PathBuf);

/// Um arquivo que foi solto num lugar que o aceita.
pub struct Solto {
    pub item: Item,
    pub caminho: PathBuf,
    /// Os objetos que o recebem. Vazio para o que cria um objeto.
    pub alvos: Vec<Entity>,
    /// Onde o objeto novo foi solto.
    pub ponto: Option<Vec3>,
}

/// Começa o arrasto a partir de um item do Projeto. Pastas não se arrastam.
pub fn iniciar(resposta: &egui::Response, caminho: &Path) {
    if matches!(
        Item::de(caminho),
        Some(
            Item::Material
                | Item::Script
                | Item::Audio
                | Item::Cena
                | Item::Prefab
                | Item::Modelo
                | Item::Imagem
                | Item::Fonte
        )
    ) {
        resposta.dnd_set_drag_payload(Arquivo(caminho.to_path_buf()));
    }
}

/// O arquivo que está sendo arrastado agora.
pub fn arrastado(ctx: &egui::Context) -> Option<(Item, PathBuf)> {
    let arquivo = egui::DragAndDrop::payload::<Arquivo>(ctx)?;
    Some((Item::de(&arquivo.0)?, arquivo.0.clone()))
}

/// Marca `area` como um lugar onde dá para soltar. Verdadeiro se soltaram ali.
pub fn zona(ui: &egui::Ui, area: egui::Rect) -> bool {
    zona_de::<Arquivo>(ui, area)
}

/// O mesmo para o objeto arrastado da Hierarquia.
pub fn zona_de<T: Send + Sync + 'static>(ui: &egui::Ui, area: egui::Rect) -> bool {
    let sobre = ui.rect_contains_pointer(area);
    let traco = if sobre {
        Stroke::new(2.0, tema::paleta().destaque)
    } else {
        Stroke::new(1.0, tema::paleta().destaque.gamma_multiply(0.45))
    };
    ui.painter()
        .rect_stroke(area, 6.0, traco, egui::StrokeKind::Inside);
    let soltou = sobre && ui.input(|i| i.pointer.any_released());
    if soltou {
        egui::DragAndDrop::take_payload::<T>(ui.ctx());
    }
    soltou
}

/// O nome do arquivo ao lado do mouse, com o destino quando houver.
pub fn etiqueta(ctx: &egui::Context, destino: Option<&str>) {
    let Some((_, caminho)) = arrastado(ctx) else {
        return;
    };
    let Some(mouse) = ctx.pointer_latest_pos() else {
        return;
    };
    let nome = caminho.file_name().unwrap_or_default().to_string_lossy();
    let texto = match destino {
        Some(destino) => format!("{nome} » {destino}"),
        None => nome.into_owned(),
    };
    egui::Area::new("arrastando".into())
        .order(egui::Order::Tooltip)
        .fixed_pos(mouse + egui::vec2(14.0, 12.0))
        .interactable(false)
        .show(ctx, |ui| {
            tema::cartao().show(ui, |ui| {
                ui.add(egui::Label::new(texto).extend());
            });
        });
}

/// O que se solta para criar um objeto novo.
pub fn cria_objeto(item: Item) -> bool {
    matches!(item, Item::Prefab | Item::Modelo | Item::Imagem)
}

/// Se o objeto aceita o arquivo: material pede malha, áudio pede a fonte.
pub fn aceita(item: Item, objetos: &Objetos, alvo: Entity) -> bool {
    let Ok(objeto) = objetos.get(alvo) else {
        return false;
    };
    match item {
        Item::Material => objeto.4.aceita_material(),
        Item::Script => true,
        Item::Audio => objeto.9.is_some(),
        Item::Imagem => matches!(
            objeto.4,
            crate::cena::Tipo::Sprite { .. } | crate::cena::Tipo::Imagem { .. }
        ),
        Item::Fonte => matches!(
            objeto.4,
            crate::cena::Tipo::Texto { .. }
                | crate::cena::Tipo::Botao { .. }
                | crate::cena::Tipo::Marcacao { .. }
                | crate::cena::Tipo::Lista { .. }
        ),
        _ => false,
    }
}

/// Põe o material, o script ou o áudio nos objetos.
pub fn aplicar(commands: &mut Commands, objetos: &Objetos, projeto: &Projeto, solto: &Solto) {
    let arquivo = projeto.relativo(&solto.caminho);
    for &alvo in &solto.alvos {
        if !aceita(solto.item, objetos, alvo) {
            continue;
        }
        let Ok(objeto) = objetos.get(alvo) else {
            continue;
        };
        match solto.item {
            Item::Material => {
                commands.entity(alvo).insert(UsaMaterial(arquivo.clone()));
            }
            Item::Script => {
                let mut scripts = objeto.6.map_or_else(Vec::new, |s| s.0.clone());
                if !scripts.contains(&arquivo) {
                    scripts.push(arquivo.clone());
                    commands.entity(alvo).insert(UsaScripts(scripts));
                }
            }
            Item::Audio => {
                if let Some(audio) = objeto.9 {
                    commands.entity(alvo).insert(Audio {
                        arquivo: arquivo.clone(),
                        ..audio.clone()
                    });
                }
            }
            Item::Imagem => {
                let mut tipo = objeto.4.clone();
                match &mut tipo {
                    crate::cena::Tipo::Sprite { arquivo: a, .. }
                    | crate::cena::Tipo::Imagem { arquivo: a, .. } => {
                        *a = arquivo.clone();
                        commands.entity(alvo).insert(tipo);
                    }
                    _ => {}
                }
            }
            Item::Fonte => {
                let mut tipo = objeto.4.clone();
                if let crate::cena::Tipo::Texto { tipografia, .. }
                | crate::cena::Tipo::Botao { tipografia, .. }
                | crate::cena::Tipo::Marcacao { tipografia, .. }
                | crate::cena::Tipo::Lista { tipografia, .. } = &mut tipo
                {
                    tipografia.clone_from(&arquivo);
                    commands.entity(alvo).insert(tipo);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::{NaCena, Tipo};
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn so_entra_no_objeto_o_que_combina_com_ele() {
        let mut mundo = World::new();
        let caixa = mundo
            .spawn((
                NaCena(0),
                Name::new("Caixa"),
                Transform::default(),
                Tipo::Caixa {
                    tamanho: (1.0, 1.0, 1.0),
                    cor: (0, 0, 0),
                },
            ))
            .id();
        let vazio = mundo
            .spawn((
                NaCena(1),
                Name::new("Vazio"),
                Transform::default(),
                Tipo::Vazio,
                Audio::default(),
            ))
            .id();
        let modelo = mundo
            .spawn((
                NaCena(2),
                Name::new("Heroi"),
                Transform::default(),
                Tipo::Modelo {
                    arquivo: "modelos/heroi.glb".into(),
                },
            ))
            .id();
        let projeto = Projeto { raiz: "/p".into() };
        for (item, nome) in [
            (Item::Material, "materiais/a.ron"),
            (Item::Script, "scripts/a.rhai"),
            (Item::Audio, "audios/a.ogg"),
        ] {
            let solto = Solto {
                item,
                caminho: projeto.raiz.join(nome),
                alvos: vec![caixa, vazio, modelo],
                ponto: None,
            };
            let projeto = Projeto { raiz: "/p".into() };
            mundo
                .run_system_once_with(
                    move |In(solto): In<Solto>, mut commands: Commands, objetos: Objetos| {
                        aplicar(&mut commands, &objetos, &projeto, &solto)
                    },
                    solto,
                )
                .unwrap();
        }
        assert_eq!(
            mundo.get::<UsaMaterial>(caixa).unwrap().0,
            "materiais/a.ron"
        );
        assert_eq!(
            mundo.get::<UsaMaterial>(modelo).unwrap().0,
            "materiais/a.ron"
        );
        assert!(mundo.get::<UsaMaterial>(vazio).is_none());
        assert_eq!(
            mundo.get::<UsaScripts>(vazio).unwrap().0,
            ["scripts/a.rhai"]
        );
        assert!(mundo.get::<Audio>(caixa).is_none());
        assert_eq!(mundo.get::<Audio>(vazio).unwrap().arquivo, "audios/a.ogg");
    }

    /// Aperta no arquivo, leva até o destino e solta, num egui sem janela.
    #[test]
    fn arrasto_do_projeto_chega_ao_destino_uma_vez() {
        let ctx = egui::Context::default();
        let origem = egui::pos2(20.0, 20.0);
        let destino = egui::pos2(300.0, 200.0);
        let botao = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let quadros = [
            vec![egui::Event::PointerMoved(origem)],
            vec![botao(origem, true)],
            vec![egui::Event::PointerMoved(egui::pos2(120.0, 90.0))],
            vec![egui::Event::PointerMoved(destino)],
            vec![botao(destino, false)],
            vec![],
        ];
        let mut soltos = 0;
        for eventos in quadros {
            let entrada = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                events: eventos,
                ..Default::default()
            };
            let mut saida = ctx.run_ui(entrada, |ui| {
                let item =
                    egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(60.0, 20.0));
                let resposta = ui.interact(item, "item".into(), egui::Sense::click_and_drag());
                iniciar(&resposta, Path::new("/p/materiais/a.ron"));
                let zona_de_soltar =
                    egui::Rect::from_min_max(egui::pos2(200.0, 100.0), egui::pos2(390.0, 290.0));
                if arrastado(ui.ctx()).is_some() && zona(ui, zona_de_soltar) {
                    soltos += 1;
                }
            });
            // Sem desenhar na tela, as texturas são descartadas.
            saida.textures_delta.clear();
        }
        assert_eq!(soltos, 1);
        assert!(arrastado(&ctx).is_none());
    }
}
