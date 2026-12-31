//! A seção Partículas do Inspetor.

use bevy_egui::egui;

use super::{inspetor::secao, inspetor_fisica, tema};
use crate::{
    particulas::{
        Colisao, FormaDaParticula, FormaDeEmissao, ModoMisturaParticula, OrientacaoDaParticula,
        Particulas,
    },
    projeto::{Item, Projeto},
};

#[derive(Default)]
pub struct Mudanca {
    /// `Some(None)` é remover o componente.
    pub particulas: Option<Option<Particulas>>,
    pub repetir: bool,
}

const ROTULO: f32 = 104.0;

fn linha(ui: &mut egui::Ui, nome: &str, conteudo: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(ROTULO, 18.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(ROTULO);
                ui.label(nome);
            },
        );
        conteudo(ui);
    });
}

fn arrastavel(ui: &mut egui::Ui, valor: &mut f32, faixa: std::ops::RangeInclusive<f32>) {
    ui.add(
        egui::DragValue::new(valor)
            .speed(0.02)
            .max_decimals(3)
            .range(faixa),
    );
}

fn numero(ui: &mut egui::Ui, nome: &str, valor: &mut f32, faixa: std::ops::RangeInclusive<f32>) {
    linha(ui, nome, |ui| arrastavel(ui, valor, faixa));
}

fn par(
    ui: &mut egui::Ui,
    nome: &str,
    valor: &mut (f32, f32),
    faixa: std::ops::RangeInclusive<f32>,
) {
    linha(ui, nome, |ui| {
        arrastavel(ui, &mut valor.0, faixa.clone());
        arrastavel(ui, &mut valor.1, faixa);
    });
}

fn trio(ui: &mut egui::Ui, nome: &str, valor: &mut (f32, f32, f32)) {
    linha(ui, nome, |ui| {
        for v in [&mut valor.0, &mut valor.1, &mut valor.2] {
            arrastavel(ui, v, -1000.0..=1000.0);
        }
    });
}

fn cor(ui: &mut egui::Ui, nome: &str, valor: &mut (u8, u8, u8, u8)) {
    linha(ui, nome, |ui| {
        let mut rgba = [valor.0, valor.1, valor.2, valor.3];
        if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
            *valor = (rgba[0], rgba[1], rgba[2], rgba[3]);
        }
    });
}

fn inteiro_faixa(ui: &mut egui::Ui, nome: &str, valor: &mut u32, max: u32) {
    linha(ui, nome, |ui| {
        ui.add(egui::DragValue::new(valor).range(0..=max));
    });
}

fn subtitulo(ui: &mut egui::Ui, texto: &str) {
    ui.add_space(3.0);
    tema::linha(ui);
    ui.add_space(3.0);
    ui.weak(texto);
}

fn campos(ui: &mut egui::Ui, p: &mut Particulas, projeto: &Projeto) {
    let imagens = projeto.todos(Item::Imagem);
    let materiais = projeto.todos(Item::Material);
    let shaders = projeto.todos(Item::Shader);
    subtitulo(ui, "Simulação");
    linha(ui, "Modo", |ui| {
        egui::ComboBox::from_id_salt("modo_simulacao_particulas")
            .selected_text(p.modo.nome())
            .show_ui(ui, |ui| {
                for m in crate::particulas::ModoSimulacaoParticulas::TODOS {
                    ui.selectable_value(&mut p.modo, m, m.nome());
                }
            });
    });
    let eh_gpu = p.modo == crate::particulas::ModoSimulacaoParticulas::Gpu;
    if eh_gpu {
        ui.weak(
            "GPU suporta até 65.536 partículas (formas, vento, gravidade, arrasto, rotação, spritesheet e mistura). Colisão, rastro e emissão por malha usam CPU. Fallback automático para CPU em WebGL2/servidor.",
        );
    }

    subtitulo(ui, "Emissão");
    ui.checkbox(&mut p.emitindo, "Emitindo");
    let taxa_max = if eh_gpu { 50_000.0 } else { 2000.0 };
    numero(ui, "Por segundo", &mut p.por_segundo, 0.0..=taxa_max);
    let max_cap = if eh_gpu {
        crate::particulas::MAXIMO_GPU
    } else {
        5000
    };
    inteiro_faixa(ui, "Rajada", &mut p.rajada, max_cap);
    ui.checkbox(&mut p.ao_iniciar, "Rajada ao iniciar");
    inteiro_faixa(ui, "Máximo", &mut p.maximo, max_cap);
    ui.checkbox(&mut p.destruir_ao_acabar, "Destruir ao acabar");

    subtitulo(ui, "Movimento");
    par(ui, "Vida (s)", &mut p.vida, 0.01..=60.0);
    par(ui, "Velocidade", &mut p.velocidade, 0.0..=500.0);
    trio(ui, "Direção", &mut p.direcao);
    numero(ui, "Abertura (°)", &mut p.abertura, 0.0..=180.0);
    forma_de_emissao(ui, p);
    numero(ui, "Raio", &mut p.raio, 0.0..=100.0);
    trio(ui, "Centro", &mut p.centro);
    numero(ui, "Gravidade", &mut p.gravidade, -10.0..=10.0);
    numero(ui, "Arrasto", &mut p.arrasto, 0.0..=100.0);
    numero(ui, "Vento global", &mut p.vento, 0.0..=5.0);

    subtitulo(ui, "Aparência");
    let mut traco = matches!(p.forma, FormaDaParticula::Traco { .. });
    linha(ui, "Forma", |ui| {
        ui.selectable_value(&mut traco, false, "Ponto");
        ui.selectable_value(&mut traco, true, "Traço");
    });
    match (&mut p.forma, traco) {
        (FormaDaParticula::Traco { comprimento }, true) => {
            numero(ui, "Comprimento", comprimento, 0.0..=50.0);
        }
        (forma, true) => *forma = FormaDaParticula::Traco { comprimento: 0.3 },
        (forma, false) => *forma = FormaDaParticula::Ponto,
    }
    if p.curva_de_tamanho.is_empty() {
        par(ui, "Tamanho", &mut p.tamanho, 0.0..=50.0);
    }
    curva_de_tamanho(ui, p);
    if p.curva_de_cor.is_empty() {
        cor(ui, "Cor", &mut p.cor);
        let mut tem_var = p.cor_variacao.is_some();
        if ui
            .checkbox(&mut tem_var, "Variação da cor inicial")
            .changed()
        {
            p.cor_variacao = tem_var.then_some(p.cor);
        }
        if let Some(cv) = &mut p.cor_variacao {
            cor(ui, "Cor variação", cv);
        }
        cor(ui, "Cor no fim", &mut p.cor_final);
    }
    curva_de_cor(ui, p);
    linha(ui, "Orientação", |ui| {
        egui::ComboBox::from_id_salt("orientacao_particula")
            .selected_text(p.orientacao.nome())
            .show_ui(ui, |ui| {
                for o in OrientacaoDaParticula::TODAS {
                    ui.selectable_value(&mut p.orientacao, o, o.nome());
                }
            });
    });
    par(ui, "Rotação (°)", &mut p.rotacao_inicial, -360.0..=360.0);
    par(
        ui,
        "Vel. angular",
        &mut p.velocidade_angular,
        -720.0..=720.0,
    );
    numero(ui, "Alongar vel.", &mut p.alongamento_velocidade, 0.0..=5.0);
    textura(ui, p, &imagens, &materiais, &shaders);
    numero(ui, "Brilho (HDR)", &mut p.brilho, 0.0..=20.0);
    let mut mistura = p.mistura_efetiva();
    let antes_mistura = mistura;
    linha(ui, "Mistura", |ui| {
        egui::ComboBox::from_id_salt("mistura_particula")
            .selected_text(mistura.nome())
            .show_ui(ui, |ui| {
                for m in ModoMisturaParticula::TODOS {
                    ui.selectable_value(&mut mistura, m, m.nome());
                }
            });
    });
    if mistura != antes_mistura {
        p.mistura = Some(mistura);
        p.aditivo = mistura == ModoMisturaParticula::Aditivo;
    }
    numero(ui, "Suavizar borda", &mut p.suavizar_intersecao, 0.0..=5.0);
    ui.checkbox(&mut p.bloom_explicito, "Bloom explícito");

    subtitulo(ui, "Tempo e espaço");
    ui.checkbox(&mut p.no_mundo, "Ficam no mundo");
    ui.checkbox(&mut p.tempo_real, "Ignoram a câmera lenta");

    subtitulo(ui, "Rastro e colisão");
    numero(ui, "Rastro (s)", &mut p.rastro, 0.0..=2.0);
    let mut colide = p.colisao.is_some();
    if ui
        .checkbox(&mut colide, "Bater no cenário")
        .on_hover_text("Só no Play, contra os colisores, e nas que ficam no mundo")
        .changed()
    {
        p.colisao = colide.then(Colisao::default);
    }
    if let Some(colisao) = &mut p.colisao {
        numero(ui, "Quique", &mut colisao.quique, 0.0..=1.0);
        numero(ui, "Desgaste", &mut colisao.desgaste, 0.0..=1.0);
    }
}

fn forma_de_emissao(ui: &mut egui::Ui, p: &mut Particulas) {
    let opcoes = [
        (FormaDeEmissao::Esfera, "Esfera"),
        (FormaDeEmissao::Cone, "Cone"),
        (
            FormaDeEmissao::Caixa {
                tamanho: (1.0, 1.0, 1.0),
            },
            "Caixa",
        ),
        (FormaDeEmissao::Anel, "Anel"),
        (FormaDeEmissao::Malha, "Superfície do objeto"),
    ];
    let mesma = |a: &FormaDeEmissao, b: &FormaDeEmissao| {
        std::mem::discriminant(a) == std::mem::discriminant(b)
    };
    linha(ui, "Nascem em", |ui| {
        let atual = opcoes.iter().find(|o| mesma(&o.0, &p.emissao));
        egui::ComboBox::from_id_salt("forma_de_emissao")
            .selected_text(atual.map_or("", |o| o.1))
            .show_ui(ui, |ui| {
                for (forma, nome) in opcoes {
                    let marcada = mesma(&forma, &p.emissao);
                    if ui.selectable_label(marcada, nome).clicked() && !marcada {
                        p.emissao = forma;
                        if matches!(forma, FormaDeEmissao::Cone | FormaDeEmissao::Anel)
                            && p.raio == 0.0
                        {
                            p.raio = 0.5;
                        }
                    }
                }
            });
    });
    if let FormaDeEmissao::Caixa { tamanho } = &mut p.emissao {
        trio(ui, "Tamanho da caixa", tamanho);
    }
}

/// Pontos ao longo da vida: (0 a 1, valor).
fn curva_de_tamanho(ui: &mut egui::Ui, p: &mut Particulas) {
    let mut tem = !p.curva_de_tamanho.is_empty();
    if ui.checkbox(&mut tem, "Curva de tamanho").changed() {
        p.curva_de_tamanho = if tem {
            vec![(0.0, p.tamanho.0), (1.0, p.tamanho.1)]
        } else {
            Vec::new()
        };
    }
    let mut remover = None;
    for (i, (t, valor)) in p.curva_de_tamanho.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label("Em");
            arrastavel(ui, t, 0.0..=1.0);
            arrastavel(ui, valor, 0.0..=50.0);
            if ui.small_button("✖").clicked() {
                remover = Some(i);
            }
        });
    }
    if let Some(i) = remover {
        p.curva_de_tamanho.remove(i);
    }
    if tem && ui.small_button("+ Ponto de tamanho").clicked() {
        p.curva_de_tamanho.push((0.5, p.tamanho.0));
    }
}

fn curva_de_cor(ui: &mut egui::Ui, p: &mut Particulas) {
    let mut tem = !p.curva_de_cor.is_empty();
    if ui.checkbox(&mut tem, "Curva de cor").changed() {
        p.curva_de_cor = if tem {
            vec![(0.0, p.cor), (1.0, p.cor_final)]
        } else {
            Vec::new()
        };
    }
    let mut remover = None;
    for (i, (t, valor)) in p.curva_de_cor.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label("Em");
            arrastavel(ui, t, 0.0..=1.0);
            let mut rgba = [valor.0, valor.1, valor.2, valor.3];
            if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
                *valor = (rgba[0], rgba[1], rgba[2], rgba[3]);
            }
            if ui.small_button("✖").clicked() {
                remover = Some(i);
            }
        });
    }
    if let Some(i) = remover {
        p.curva_de_cor.remove(i);
    }
    if tem && ui.small_button("+ Ponto de cor").clicked() {
        p.curva_de_cor.push((0.5, p.cor));
    }
}

fn textura(
    ui: &mut egui::Ui,
    p: &mut Particulas,
    imagens: &[String],
    materiais: &[String],
    shaders: &[String],
) {
    let nome = |a: &str| a.rsplit('/').next().unwrap_or(a).to_string();
    linha(ui, "Textura", |ui| {
        egui::ComboBox::from_id_salt("textura_da_particula")
            .selected_text(p.textura.as_deref().map_or("Ponto macio".into(), nome))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut p.textura, None, "Ponto macio");
                for arquivo in imagens {
                    let valor = Some(arquivo.clone());
                    ui.selectable_value(&mut p.textura, valor, nome(arquivo));
                }
            });
    });
    if p.textura.is_some() {
        super::inspetor_visual::editar_amostragem(ui, "particula_amostragem", &mut p.amostragem);
        linha(ui, "Folha (col, lin)", |ui| {
            for v in [&mut p.folha.0, &mut p.folha.1] {
                ui.add(egui::DragValue::new(v).range(1..=64));
            }
        });
        numero(ui, "Quadros/s", &mut p.quadros_por_segundo, 0.0..=120.0);
        ui.checkbox(&mut p.quadro_inicial_aleatorio, "Quadro inicial aleatório");
    }
    linha(ui, "Material", |ui| {
        egui::ComboBox::from_id_salt("material_da_particula")
            .selected_text(p.material.as_deref().map_or("Padrão".into(), nome))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut p.material, None, "Padrão");
                for arquivo in materiais {
                    let valor = Some(arquivo.clone());
                    ui.selectable_value(&mut p.material, valor, nome(arquivo));
                }
            });
    });
    linha(ui, "Shader", |ui| {
        egui::ComboBox::from_id_salt("shader_da_particula")
            .selected_text(p.shader.as_deref().map_or("Nenhum".into(), nome))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut p.shader, None, "Nenhum");
                for arquivo in shaders {
                    let valor = Some(arquivo.clone());
                    ui.selectable_value(&mut p.shader, valor, nome(arquivo));
                }
            });
    });
}

/// Qual emissor o Inspetor mostra, e os botões de criar e remover.
fn escolher_emissor(ui: &mut egui::Ui, p: &mut Particulas) -> usize {
    let id = egui::Id::new("emissor_mostrado");
    let mut atual: usize = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0);
    atual = atual.min(p.outros.len());
    ui.horizontal_wrapped(|ui| {
        let total = p.outros.len() + 1;
        for i in 0..total {
            let definido = if i == 0 { &*p } else { &p.outros[i - 1] };
            let nome = match definido.nome.as_str() {
                "" => format!("{}", i + 1),
                nome => nome.to_string(),
            };
            if total > 1 && ui.selectable_label(atual == i, nome).clicked() {
                atual = i;
            }
        }
        ui.menu_button("+ Emissor", |ui| {
            let mut novo = None;
            if ui.button("Em branco").clicked() {
                novo = Some(Particulas::default());
            }
            for (nome, modelo) in Particulas::modelos() {
                if ui.button(nome).clicked() {
                    novo = Some(modelo);
                }
            }
            if let Some(novo) = novo {
                p.outros.push(novo);
                atual = p.outros.len();
                ui.close();
            }
        });
        if atual > 0 && ui.button("Remover este").clicked() {
            p.outros.remove(atual - 1);
            atual -= 1;
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(id, atual));
    atual
}

/// `previa`: fora do Play, o botão que repete a rajada.
pub fn desenhar(ui: &mut egui::Ui, atual: &Particulas, previa: bool, projeto: &Projeto) -> Mudanca {
    let mut saida = Mudanca::default();
    let mut p = atual.clone();
    let mut remover = false;
    secao(ui, "Partículas", |ui| {
        if previa {
            saida.repetir = ui.button("Repetir rajada").clicked();
        }
        let indice = escolher_emissor(ui, &mut p);
        let escolhido = match indice.checked_sub(1) {
            None => &mut p,
            Some(i) => &mut p.outros[i],
        };
        ui.push_id(indice, |ui| {
            linha(ui, "Nome", |ui| {
                ui.add(egui::TextEdit::singleline(&mut escolhido.nome).desired_width(110.0))
                    .on_hover_text("Para o rajada_de() dos scripts");
            });
            campos(ui, escolhido, projeto);
        });
        remover = inspetor_fisica::botao_remover(ui);
    });
    if remover {
        saida.particulas = Some(None);
    } else if p != *atual {
        saida.particulas = Some(Some(p));
    }
    saida
}

/// O submenu que acrescenta o componente, em branco ou de um modelo pronto.
pub fn menu(ui: &mut egui::Ui, livre: bool) -> Option<Particulas> {
    let mut escolhida = None;
    ui.add_enabled_ui(livre, |ui| {
        ui.menu_button("Partículas", |ui| {
            if ui.button("Em branco").clicked() {
                escolhida = Some(Particulas::default());
            }
            for (nome, modelo) in Particulas::modelos() {
                if ui.button(nome).clicked() {
                    escolhida = Some(modelo);
                }
            }
            if escolhida.is_some() {
                ui.close();
            }
        });
    });
    escolhida
}
