//! Componentes de física no inspetor, com o menu "Adicionar componente".

use bevy::prelude::*;
use bevy_egui::egui;

use super::inspetor::secao;
use crate::{
    cena::Tipo,
    fisica::{
        Colisor, Corpo, Fisica, ForcaConstante, Forma, Junta, Personagem, TipoDeCorpo, TipoDeJunta,
    },
};

/// O que se pediu para mudar; quem aplica é quem chamou.
pub struct Mudanca {
    /// A física nova, se mudou (vazia é para remover).
    pub fisica: Option<Fisica>,
    pub audio: bool,
}

pub fn desenhar(
    ui: &mut egui::Ui,
    tipo: &Tipo,
    atual: Option<&Fisica>,
    nomes: &[String],
    tem_audio: bool,
) -> Mudanca {
    let mut adicionar_audio = false;
    let atual = atual.cloned().unwrap_or_default();
    let mut f = atual.clone();

    if let Some(corpo) = &mut f.corpo {
        let mut remover = false;
        secao(ui, "Rigidbody", |ui| {
            editar_corpo(ui, corpo);
            remover = botao_remover(ui);
        });
        if remover {
            f.corpo = None;
        }
    }

    let mut removido = None;
    for (i, colisor) in f.colisores.iter_mut().enumerate() {
        ui.push_id(("colisor", i), |ui| {
            secao(ui, nome_da_forma(colisor.forma), |ui| {
                editar_colisor(ui, colisor);
                if botao_remover(ui) {
                    removido = Some(i);
                }
            });
        });
    }
    if let Some(i) = removido {
        f.colisores.remove(i);
    }

    if let Some(p) = &mut f.personagem {
        let mut remover = false;
        secao(ui, "Character Controller", |ui| {
            numero(ui, "Raio", &mut p.raio, 0.05..=100.0);
            numero(ui, "Altura", &mut p.altura, 0.1..=100.0);
            numero(
                ui,
                "Inclinação máxima",
                &mut p.inclinacao_maxima,
                0.0..=89.0,
            );
            numero(ui, "Força de empurrão", &mut p.empurrao, 0.0..=100.0);
            ui.checkbox(&mut p.gravidade, "Usa gravidade");
            ui.checkbox(&mut p.ignora_camera_lenta, "Ignora a câmera lenta");
            remover = botao_remover(ui);
        });
        if remover {
            f.personagem = None;
        }
    }

    let mut removida = None;
    for (i, junta) in f.juntas.iter_mut().enumerate() {
        ui.push_id(("junta", i), |ui| {
            secao(ui, nome_da_junta(junta.tipo), |ui| {
                editar_junta(ui, junta, nomes);
                if botao_remover(ui) {
                    removida = Some(i);
                }
            });
        });
    }
    if let Some(i) = removida {
        f.juntas.remove(i);
    }

    if let Some(forca) = &mut f.forca {
        let mut remover = false;
        secao(ui, "Força constante", |ui| {
            vetor(ui, "Força", &mut forca.forca);
            vetor(ui, "Torque", &mut forca.torque);
            remover = botao_remover(ui);
        });
        if remover {
            f.forca = None;
        }
    }

    ui.separator();
    ui.vertical_centered(|ui| {
        ui.menu_button("Adicionar componente", |ui| {
            menu(ui, &mut f, tipo);
            ui.separator();
            let botao = egui::Button::new("Fonte de áudio");
            if ui.add_enabled(!tem_audio, botao).clicked() {
                adicionar_audio = true;
                ui.close();
            }
        });
    });

    Mudanca {
        fisica: (f != atual).then_some(f),
        audio: adicionar_audio,
    }
}

/// Os componentes que dá para adicionar; também usado no menu Componente.
pub fn menu(ui: &mut egui::Ui, f: &mut Fisica, tipo: &Tipo) {
    let mut fechar = false;
    let mut item = |ui: &mut egui::Ui, ligado: bool, nome: &str| {
        let clicou = ui.add_enabled(ligado, egui::Button::new(nome)).clicked();
        fechar |= clicou;
        clicou
    };
    // O personagem tem movimento próprio: não combina com Rigidbody.
    let sem_movimento = f.corpo.is_none() && f.personagem.is_none();
    if item(ui, sem_movimento, "Rigidbody") {
        f.corpo = Some(Corpo::default());
    }
    if item(ui, sem_movimento, "Character Controller") {
        let mut p = Personagem::default();
        if let Tipo::Capsula {
            raio, comprimento, ..
        } = *tipo
        {
            p.raio = raio;
            p.altura = comprimento + 2.0 * raio;
        }
        f.personagem = Some(p);
        // A cápsula dele substitui os colisores sólidos.
        f.colisores.retain(|c| c.gatilho);
    }
    ui.separator();
    let formas = [
        Forma::Caixa {
            tamanho: (1.0, 1.0, 1.0),
        },
        Forma::Esfera { raio: 0.5 },
        Forma::Capsula {
            raio: 0.5,
            altura: 2.0,
        },
        Forma::Cilindro {
            raio: 0.5,
            altura: 2.0,
        },
        Forma::Malha { convexa: true },
    ];
    for forma in formas {
        let pode = tipo.tem_malha() || !matches!(forma, Forma::Malha { .. });
        if item(ui, pode, nome_da_forma(forma)) {
            f.colisores.push(Colisor::ajustado(forma, tipo));
        }
    }
    ui.separator();
    let juntas = [
        TipoDeJunta::Fixa,
        TipoDeJunta::Dobradica {
            eixo: (0.0, 0.0, 1.0),
            limites: None,
        },
        TipoDeJunta::Esferica,
        TipoDeJunta::Mola {
            distancia: 1.0,
            rigidez: 100.0,
        },
        TipoDeJunta::Distancia {
            minima: 0.0,
            maxima: 2.0,
        },
        TipoDeJunta::Deslizante {
            eixo: (1.0, 0.0, 0.0),
            limites: None,
        },
    ];
    for junta in juntas {
        if item(ui, f.personagem.is_none(), nome_da_junta(junta)) {
            // Junta só faz sentido em um corpo.
            f.corpo.get_or_insert_default();
            f.juntas.push(Junta {
                tipo: junta,
                com: None,
                ancora: (0.0, 0.0, 0.0),
            });
        }
    }
    ui.separator();
    if item(ui, f.forca.is_none(), "Força constante") {
        f.corpo.get_or_insert_default();
        f.forca = Some(ForcaConstante::default());
    }
    if fechar {
        ui.close();
    }
}

fn nome_da_forma(forma: Forma) -> &'static str {
    match forma {
        Forma::Caixa { .. } => "Box Collider",
        Forma::Esfera { .. } => "Sphere Collider",
        Forma::Capsula { .. } => "Capsule Collider",
        Forma::Cilindro { .. } => "Cylinder Collider",
        Forma::Malha { .. } => "Mesh Collider",
    }
}

fn nome_da_junta(tipo: TipoDeJunta) -> &'static str {
    match tipo {
        TipoDeJunta::Fixa => "Fixed Joint",
        TipoDeJunta::Dobradica { .. } => "Hinge Joint",
        TipoDeJunta::Esferica => "Ball Joint",
        TipoDeJunta::Mola { .. } => "Spring Joint",
        TipoDeJunta::Distancia { .. } => "Distance Joint",
        TipoDeJunta::Deslizante { .. } => "Slider Joint",
    }
}

fn botao_remover(ui: &mut egui::Ui) -> bool {
    ui.small_button("✖ Remover componente").clicked()
}

fn numero(ui: &mut egui::Ui, rotulo: &str, valor: &mut f32, faixa: std::ops::RangeInclusive<f32>) {
    ui.horizontal(|ui| {
        ui.label(rotulo);
        let campo = egui::DragValue::new(valor).speed(0.05).max_decimals(3);
        ui.add(campo.range(faixa));
    });
}

fn vetor(ui: &mut egui::Ui, rotulo: &str, v: &mut (f32, f32, f32)) {
    ui.horizontal(|ui| {
        ui.label(rotulo);
        for valor in [&mut v.0, &mut v.1, &mut v.2] {
            ui.add(egui::DragValue::new(valor).speed(0.05).max_decimals(2));
        }
    });
}

fn eixos(ui: &mut egui::Ui, rotulo: &str, v: &mut (bool, bool, bool)) {
    ui.horizontal(|ui| {
        ui.label(rotulo);
        ui.checkbox(&mut v.0, "X");
        ui.checkbox(&mut v.1, "Y");
        ui.checkbox(&mut v.2, "Z");
    });
}

fn editar_corpo(ui: &mut egui::Ui, corpo: &mut Corpo) {
    ui.horizontal(|ui| {
        ui.label("Tipo");
        ui.selectable_value(&mut corpo.tipo, TipoDeCorpo::Dinamico, "Dinâmico");
        ui.selectable_value(&mut corpo.tipo, TipoDeCorpo::Cinematico, "Cinemático");
        ui.selectable_value(&mut corpo.tipo, TipoDeCorpo::Estatico, "Estático");
    });
    if corpo.tipo != TipoDeCorpo::Dinamico {
        return;
    }
    numero(ui, "Massa (kg)", &mut corpo.massa, 0.001..=100_000.0);
    numero(ui, "Arrasto", &mut corpo.arrasto, 0.0..=100.0);
    numero(
        ui,
        "Arrasto angular",
        &mut corpo.arrasto_angular,
        0.0..=100.0,
    );
    numero(ui, "Gravidade", &mut corpo.gravidade, -10.0..=10.0);
    ui.checkbox(&mut corpo.deteccao_continua, "Detecção contínua");
    eixos(ui, "Travar posição", &mut corpo.travar_posicao);
    eixos(ui, "Travar rotação", &mut corpo.travar_rotacao);
    vetor(ui, "Velocidade inicial", &mut corpo.velocidade_inicial);
}

fn editar_colisor(ui: &mut egui::Ui, colisor: &mut Colisor) {
    ui.checkbox(&mut colisor.gatilho, "É gatilho (Is Trigger)");
    vetor(ui, "Centro", &mut colisor.centro);
    let faixa = 0.01..=1000.0;
    match &mut colisor.forma {
        Forma::Caixa { tamanho } => vetor(ui, "Tamanho", tamanho),
        Forma::Esfera { raio } => numero(ui, "Raio", raio, faixa),
        Forma::Capsula { raio, altura } | Forma::Cilindro { raio, altura } => {
            numero(ui, "Raio", raio, faixa.clone());
            numero(ui, "Altura", altura, faixa);
        }
        Forma::Malha { convexa } => {
            ui.checkbox(convexa, "Convexa");
        }
    }
    numero(ui, "Atrito", &mut colisor.atrito, 0.0..=10.0);
    numero(ui, "Elasticidade", &mut colisor.elasticidade, 0.0..=1.0);
    ui.horizontal(|ui| {
        ui.label("Camada");
        ui.add(egui::DragValue::new(&mut colisor.camada).range(0..=7));
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Colide com");
        for camada in 0..8 {
            let bit = 1u8 << camada;
            let mut ligado = colisor.colide_com & bit != 0;
            if ui.checkbox(&mut ligado, camada.to_string()).changed() {
                colisor.colide_com ^= bit;
            }
        }
    });
}

fn editar_junta(ui: &mut egui::Ui, junta: &mut Junta, nomes: &[String]) {
    ui.horizontal(|ui| {
        ui.label("Ligada a");
        egui::ComboBox::from_id_salt("com")
            .selected_text(junta.com.as_deref().unwrap_or("Mundo"))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut junta.com, None, "Mundo");
                for nome in nomes {
                    ui.selectable_value(&mut junta.com, Some(nome.clone()), nome);
                }
            });
    });
    vetor(ui, "Âncora", &mut junta.ancora);
    match &mut junta.tipo {
        TipoDeJunta::Fixa | TipoDeJunta::Esferica => {}
        TipoDeJunta::Dobradica { eixo, limites } => {
            vetor(ui, "Eixo", eixo);
            editar_limites(ui, "Limites (graus)", limites, (-90.0, 90.0));
        }
        TipoDeJunta::Deslizante { eixo, limites } => {
            vetor(ui, "Eixo", eixo);
            editar_limites(ui, "Limites (m)", limites, (-1.0, 1.0));
        }
        TipoDeJunta::Mola { distancia, rigidez } => {
            numero(ui, "Distância", distancia, 0.0..=1000.0);
            numero(ui, "Rigidez", rigidez, 0.1..=100_000.0);
        }
        TipoDeJunta::Distancia { minima, maxima } => {
            numero(ui, "Mínima", minima, 0.0..=1000.0);
            numero(ui, "Máxima", maxima, 0.0..=1000.0);
        }
    }
}

fn editar_limites(
    ui: &mut egui::Ui,
    rotulo: &str,
    limites: &mut Option<(f32, f32)>,
    padrao: (f32, f32),
) {
    let mut ligado = limites.is_some();
    if ui.checkbox(&mut ligado, rotulo).changed() {
        *limites = ligado.then_some(padrao);
    }
    if let Some((minimo, maximo)) = limites {
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(minimo).speed(0.5).prefix("mín "));
            ui.add(egui::DragValue::new(maximo).speed(0.5).prefix("máx "));
        });
    }
}
