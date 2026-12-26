//! Propriedades do objeto selecionado, separadas em seções.

use bevy::prelude::*;
use bevy_egui::egui::{self, Color32};

use super::{Objetos, hierarquia, inspetor_fisica, inspetor_varios, tema};
use crate::{
    audio::Audio,
    cena::{DoPrefab, Tipo, UsaMaterial, UsaScripts},
    fisica::Fisica,
    parentesco::descende,
    projeto::{Item, Projeto},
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

pub fn desenhar(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    objetos: &mut Objetos,
    selecionados: &[Entity],
    angulos: &mut Angulos,
    projeto: &Projeto,
) -> Option<egui::Rect> {
    if selecionados.len() > 1 {
        return inspetor_varios::desenhar(ui, commands, objetos, selecionados, angulos, projeto);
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
    )) = selecionado.and_then(|e| objetos.get_mut(e).ok())
    else {
        ui.weak("Selecione um objeto na hierarquia.");
        ui.allocate_space(ui.available_size());
        return None;
    };

    let mut desligar = false;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (area, _) =
                    ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                hierarquia::icone(ui.painter(), area.center(), &tipo, tema::DESTAQUE);
                let mut texto = nome.to_string();
                let campo = egui::TextEdit::singleline(&mut texto).desired_width(f32::INFINITY);
                if ui.add(campo).changed() {
                    nome.set(texto);
                }
            });
            ui.weak(nome_do_tipo(&tipo));
            if let Some(pai) = &pai {
                ui.weak(format!("Dentro de {pai}"));
            }
            if let Some(prefab) = prefab {
                ui.horizontal(|ui| {
                    ui.colored_label(tema::PREFAB, format!("Prefab: {}", prefab.arquivo));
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
            });

            // Edita uma cópia: só marca o `Tipo` como alterado se algo mudou.
            let mut novo = tipo.clone();
            editar_tipo(ui, &mut novo, usa_material.is_none());
            if novo != *tipo {
                *tipo = novo;
            }

            if matches!(
                *tipo,
                Tipo::Plano { .. }
                    | Tipo::Capsula { .. }
                    | Tipo::Caixa { .. }
                    | Tipo::Esfera { .. }
            ) {
                let atual = usa_material.map(|m| m.0.clone());
                secao(ui, "Material em arquivo", |ui| {
                    let opcoes = projeto.todos(Item::Material);
                    if let Some(novo) = escolher(ui, "material", atual, opcoes, false) {
                        match novo {
                            Some(a) => commands.entity(entidade).insert(UsaMaterial(a)),
                            None => commands.entity(entidade).remove::<UsaMaterial>(),
                        };
                    }
                });
            }
            let atuais = usa_scripts.map_or_else(Vec::new, |s| s.0.clone());
            secao(ui, "Scripts", |ui| {
                editar_scripts(ui, commands, entidade, atuais, projeto);
            });

            let atuais = usa_scripts.map_or_else(Vec::new, |s| s.0.clone());
            super::inspetor_logica::desenhar(
                ui, commands, entidade, logica, &atuais, projeto, &nomes,
            );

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

            let tem_audio = audio.is_some();
            let mudanca = inspetor_fisica::desenhar(ui, &tipo, fisica, &nomes, tem_audio);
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
    if desligar {
        // Desligar a raiz solta a cópia toda.
        let raiz = prefab.is_some_and(|p| p.parte == 0);
        commands.entity(entidade).remove::<DoPrefab>();
        if raiz {
            for item in objetos.iter_many(dentro).flatten() {
                commands.entity(item.0).remove::<DoPrefab>();
            }
        }
    }
    fonte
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
    for (indice, arquivo) in atuais.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.small_button("✖").on_hover_text("Remover").clicked() {
                novos.remove(indice);
            }
            botao_do_script(ui, arquivo);
        });
    }
    let botao = egui::Button::new("+ Adicionar script")
        .fill(Color32::TRANSPARENT)
        .stroke(egui::Stroke::NONE);
    let (resposta, _) = egui::containers::menu::MenuButton::from_button(botao).ui(ui, |ui| {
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
                novos.push(arquivo);
                ui.close();
            }
        }
    });
    tracejado(ui.painter(), &resposta);
    if novos != atuais {
        if novos.is_empty() {
            commands.entity(entidade).remove::<UsaScripts>();
        } else {
            commands.entity(entidade).insert(UsaScripts(novos));
        }
    }
}

/// O nome do script, que abre o editor ao ser clicado.
pub fn botao_do_script(ui: &mut egui::Ui, arquivo: &str) {
    if ui.link(arquivo).on_hover_text("Editar").clicked() {
        let id = egui::Id::new(PEDIDO_DE_SCRIPT);
        ui.data_mut(|d| d.insert_temp(id, arquivo.to_string()));
    }
}

const PEDIDO_DE_SCRIPT: &str = "editar_script";

/// O script clicado neste quadro, se houve um.
pub fn script_pedido(ctx: &egui::Context) -> Option<String> {
    ctx.data_mut(|d| d.remove_temp(egui::Id::new(PEDIDO_DE_SCRIPT)))
}

/// Borda tracejada, para o que acrescenta um item à lista.
fn tracejado(pintor: &egui::Painter, resposta: &egui::Response) {
    let area = resposta.rect;
    let cor = if resposta.hovered() || resposta.has_focus() {
        tema::DESTAQUE
    } else {
        tema::FRACO
    };
    let cantos = vec![
        area.left_top(),
        area.right_top(),
        area.right_bottom(),
        area.left_bottom(),
        area.left_top(),
    ];
    let traco = egui::Stroke::new(1.0, cor);
    pintor.extend(egui::Shape::dashed_line(&cantos, traco, 4.0, 3.0));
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
        Tipo::LuzPontual { .. } => "Luz pontual",
        Tipo::Holofote { .. } => "Holofote",
        Tipo::Modelo { .. } => "Modelo 3D",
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
        let largura = ((ui.available_width() - 48.0) / 3.0).max(36.0);
        let eixos = [
            ("X", &mut vetor.x, Color32::from_rgb(235, 90, 90)),
            ("Y", &mut vetor.y, Color32::from_rgb(110, 200, 100)),
            ("Z", &mut vetor.z, Color32::from_rgb(95, 150, 240)),
        ];
        for (i, (eixo, valor, cor)) in eixos.into_iter().enumerate() {
            ui.colored_label(cor, eixo);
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

pub fn editar_tipo(ui: &mut egui::Ui, tipo: &mut Tipo, cor_propria: bool) {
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
        Tipo::Sol { lux } => {
            secao(ui, "Luz", |ui| {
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
        Tipo::LuzPontual { lumens, alcance } => {
            secao(ui, "Luz", |ui| editar_luz(ui, lumens, alcance));
        }
        Tipo::Holofote {
            lumens,
            alcance,
            angulo,
        } => {
            secao(ui, "Luz", |ui| {
                editar_luz(ui, lumens, alcance);
                ui.horizontal(|ui| {
                    ui.label("Ângulo (graus)");
                    ui.add(egui::DragValue::new(angulo).range(1.0..=89.0));
                });
            });
        }
        Tipo::Modelo { arquivo } => {
            secao(ui, "Modelo", |ui| {
                ui.label(arquivo.as_str());
            });
        }
        Tipo::Camera | Tipo::Vazio => {}
    }
}

/// Devolve verdadeiro quando pedem para remover o componente.
pub fn editar_audio(ui: &mut egui::Ui, audio: &mut Audio, projeto: &Projeto) -> bool {
    let atual = (!audio.arquivo.is_empty()).then(|| audio.arquivo.clone());
    if let Some(novo) = escolher(ui, "audio", atual, projeto.todos(Item::Audio), false) {
        audio.arquivo = novo.unwrap_or_default();
    }
    ui.add(egui::Slider::new(&mut audio.volume, 0.0..=2.0).text("Volume"));
    ui.checkbox(&mut audio.ao_iniciar, "Tocar ao iniciar");
    ui.checkbox(&mut audio.repetir, "Repetir");
    ui.small_button("✖ Remover componente").clicked()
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
        ui.label(rotulo);
        ui.add(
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
