//! Seções de aparência: céu, luz ambiente, neblina, pós-processamento e
//! sombras na câmera; sombra nas luzes.

use bevy_egui::egui;

use super::{
    inspetor::{escolher, secao},
    tema,
};
use crate::{
    cena::Tipo,
    luz::{Luz, PedidoDeLuz},
    projeto::{Item, Projeto},
    visual::{
        Ambiente, Amostragem, Ceu, ClimaDinamico, ConfigAgua, ConfigBloom, ConfigDecal, ConfigLod,
        ConfigVisibilidade, Desfoque, Efeito2d, EfeitoDePos, EstiloDeAgua, EtapaDePos,
        FiltroDeSombra, FiltroDeTextura, FormaDoVolumeDeNeblina, Fundo, Luz2d, ModoComposicaoBloom,
        ModoDeFiltragem, ModoDeResolucao, ModoVolumeVisual, Neblina, NeblinaPorAltura,
        NeblinaVolumetrica, NivelDeLod, Pos, PresetDeClima, Qualidade, QuedaDaNeblina,
        RepeticaoDeTextura, ResolucaoInterna, SelecaoDeBloom, Sombra, SondaDeLuz, Suavizacao,
        SubstituicaoDeMaterial, TipoLuz2d, Tom, VentoGlobal, Visual, VolumeDeNeblina, VolumeVisual,
    },
};

/// O nome antes do controle, para não ser cortado num painel estreito.
pub(super) fn barra(
    ui: &mut egui::Ui,
    rotulo: &str,
    valor: &mut f32,
    faixa: std::ops::RangeInclusive<f32>,
) {
    ui.horizontal(|ui| {
        ui.label(rotulo);
        ui.add(egui::Slider::new(valor, faixa));
    });
}

pub(super) fn cor(ui: &mut egui::Ui, rotulo: &str, valor: &mut (u8, u8, u8)) {
    ui.horizontal(|ui| {
        ui.label(rotulo);
        let mut rgb = [valor.0, valor.1, valor.2];
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            *valor = (rgb[0], rgb[1], rgb[2]);
        }
    });
}

/// Uma seção com a caixa que liga e desliga aquela parte.
fn parte<T: Default>(
    ui: &mut egui::Ui,
    titulo: &str,
    valor: &mut Option<T>,
    conteudo: impl FnOnce(&mut egui::Ui, &mut T),
) {
    secao(ui, titulo, |ui| {
        let mut ligado = valor.is_some();
        if ui.checkbox(&mut ligado, "Ajustar").changed() {
            *valor = ligado.then(T::default);
        }
        if let Some(valor) = valor {
            conteudo(ui, valor);
        }
    });
}

/// Devolve `(Some(visual_novo), pedir_captura_sonda)`.
pub fn desenhar(
    ui: &mut egui::Ui,
    tipo: &Tipo,
    atual: Option<&Visual>,
    usa_material: Option<&str>,
    projeto: &Projeto,
) -> (Option<Visual>, bool) {
    let mut visual = atual.cloned().unwrap_or_default();
    let mut capturar_sonda = false;
    match tipo {
        Tipo::Camera => {
            secao(ui, "Projeção", |ui| {
                let mut e_orto = visual.ortografica.is_some();
                let antes = e_orto;
                ui.horizontal(|ui| {
                    ui.label("Tipo");
                    tema::segmentos(
                        ui,
                        &mut e_orto,
                        &[(false, "Perspectiva (3D)"), (true, "Ortográfica (2D)")],
                        tema::paleta().destaque,
                    );
                });
                if e_orto != antes {
                    visual.ortografica = e_orto.then_some(10.0);
                }
                if let Some(altura) = &mut visual.ortografica {
                    ui.horizontal(|ui| {
                        ui.label("Altura da vista");
                        ui.add(
                            egui::DragValue::new(altura)
                                .speed(0.1)
                                .range(0.5..=200.0)
                                .suffix(" u"),
                        );
                    });
                }
            });
            parte(ui, "Céu", &mut visual.ceu, |ui, c| ceu(ui, c, projeto));
            parte(ui, "Luz ambiente", &mut visual.ambiente, ambiente);
            parte(ui, "Neblina", &mut visual.neblina, neblina);
            parte(ui, "Pós-processamento", &mut visual.pos, pos);
            parte(ui, "Bloom (brilho ao redor)", &mut visual.bloom, bloom_ui);
            secao(ui, "Efeitos de pós-processamento (WGSL)", |ui| {
                efeitos_pos_ui(ui, &mut visual.efeitos_pos, projeto);
            });
            parte(
                ui,
                "Resolução interna",
                &mut visual.resolucao_interna,
                resolucao_ui,
            );
            parte(
                ui,
                "Qualidade das sombras",
                &mut visual.qualidade,
                qualidade,
            );
            parte(ui, "Vento global", &mut visual.vento, vento_ui);
            parte(ui, "Clima e ciclo dia/noite", &mut visual.clima, clima_ui);
            parte(
                ui,
                "Reflexos na tela (SSR)",
                &mut visual.reflexos,
                |ui, r| {
                    ui.checkbox(&mut r.ligado, "Ligado");
                    barra(
                        ui,
                        "Rugosidade máxima",
                        &mut r.rugosidade_maxima,
                        0.05..=1.0,
                    );
                    barra(ui, "Espessura (m)", &mut r.espessura, 0.01..=2.0);
                    ui.horizontal(|ui| {
                        ui.label("Passos");
                        ui.add(egui::DragValue::new(&mut r.passos).range(4..=128));
                    });
                    ui.weak(
                        "Só materiais comuns refletem. Liga o desenho deferred e desliga o MSAA; \
                     não existe no WebGL 2.",
                    );
                },
            );
        }
        Tipo::Sol { .. } | Tipo::LuzPontual { .. } | Tipo::Holofote { .. } => {
            secao(ui, "Sombra", |ui| {
                sombra(ui, &mut visual.sombra, matches!(tipo, Tipo::Sol { .. }));
            });
        }
        Tipo::Modelo { arquivo } => {
            secao(ui, "Materiais do modelo (GLB/GLTF)", |ui| {
                let slots_glb = if arquivo.is_empty() {
                    Vec::new()
                } else {
                    crate::cena::listar_materiais_do_glb(&projeto.raiz.join(arquivo))
                };
                if slots_glb.is_empty() {
                    ui.weak("Nenhum material nomeado encontrado no arquivo.");
                } else {
                    let materiais_proj = projeto.todos(Item::Material);
                    let shaders_proj = projeto.todos(Item::Shader);
                    for (idx, nome) in &slots_glb {
                        let tem_sub = visual.materiais_do_modelo.contains_key(nome);
                        let titulo = if tem_sub {
                            format!("#{idx} {nome} (personalizado)")
                        } else {
                            format!("#{idx} {nome}")
                        };
                        ui.push_id(("slot_glb", *idx, nome), |ui| {
                            egui::CollapsingHeader::new(titulo).show(ui, |ui| {
                                let mut sub = visual
                                    .materiais_do_modelo
                                    .get(nome)
                                    .cloned()
                                    .unwrap_or_default();
                                let antes = sub.clone();
                                ui.horizontal(|ui| {
                                    ui.label("Material");
                                    if let Some(novo) = escolher(
                                        ui,
                                        "mat_slot",
                                        sub.material.clone(),
                                        materiais_proj.clone(),
                                        false,
                                    ) {
                                        sub.material = novo;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Shader");
                                    if let Some(novo) = escolher(
                                        ui,
                                        "shd_slot",
                                        sub.shader.clone(),
                                        shaders_proj.clone(),
                                        false,
                                    ) {
                                        sub.shader = novo;
                                    }
                                });
                                let mut filt = sub.amostragem.is_some();
                                if ui.checkbox(&mut filt, "Filtragem própria").changed() {
                                    sub.amostragem = filt.then(Amostragem::pixelado);
                                }
                                if let Some(a) = &mut sub.amostragem {
                                    editar_amostragem(ui, "am_slot", a);
                                }
                                let shader_efetivo = sub
                                    .shader
                                    .clone()
                                    .or_else(|| {
                                        sub.material.as_deref().and_then(|m| {
                                            crate::projeto::Material::ler_resolvido(
                                                &projeto.raiz,
                                                m,
                                            )
                                            .ok()
                                            .map(|mat| mat.shader)
                                            .filter(|s| !s.is_empty())
                                        })
                                    })
                                    .unwrap_or_default();
                                if !shader_efetivo.is_empty() {
                                    super::arquivos::editar_parametros_shader(
                                        ui,
                                        "param_slot",
                                        &shader_efetivo,
                                        &mut sub.parametros,
                                        None,
                                        projeto,
                                    );
                                }
                                if tem_sub && ui.small_button("Restaurar original").clicked() {
                                    sub = SubstituicaoDeMaterial::default();
                                }
                                if sub != antes {
                                    if sub.vazia() {
                                        visual.materiais_do_modelo.remove(nome);
                                    } else {
                                        visual.materiais_do_modelo.insert(nome.clone(), sub);
                                    }
                                }
                            });
                        });
                    }
                    // Slots salvos que não existem mais após reimportação do GLB.
                    let orfaos: Vec<String> = visual
                        .materiais_do_modelo
                        .keys()
                        .filter(|k| !slots_glb.iter().any(|(_, n)| n == *k))
                        .cloned()
                        .collect();
                    for orfao in orfaos {
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                tema::paleta().parado,
                                format!("Slot \"{orfao}\" não existe mais no GLB."),
                            );
                            if ui.small_button("Remover").clicked() {
                                visual.materiais_do_modelo.remove(&orfao);
                            }
                        });
                    }
                }
            });
            parte(
                ui,
                "Filtragem das texturas",
                &mut visual.amostragem,
                |ui, a| {
                    editar_amostragem(ui, "amostragem_modelo", a);
                    ui.weak("Sobrescreve o filtro das texturas embutidas do GLB/GLTF.");
                },
            );
            opcoes_de_render_do_objeto(ui, &mut visual, usa_material, projeto);
            opcoes_lod_e_culling(ui, &mut visual, projeto);
            parte(
                ui,
                "Rastro contínuo (Trail)",
                &mut visual.rastro,
                |ui, r| {
                    rastro_ui(ui, r, projeto);
                },
            );
            parte(
                ui,
                "Volume de neblina",
                &mut visual.volume_de_neblina,
                volume_neblina_ui,
            );
            extras_espaciais(ui, &mut visual, projeto, &mut capturar_sonda);
        }
        Tipo::Vazio => {
            opcoes_lod_e_culling(ui, &mut visual, projeto);
            parte(
                ui,
                "Rastro contínuo (Trail)",
                &mut visual.rastro,
                |ui, r| {
                    rastro_ui(ui, r, projeto);
                },
            );
            parte(
                ui,
                "Volume de neblina",
                &mut visual.volume_de_neblina,
                volume_neblina_ui,
            );
            extras_espaciais(ui, &mut visual, projeto, &mut capturar_sonda);
        }
        _ if tipo.tem_malha() => {
            opcoes_de_render_do_objeto(ui, &mut visual, usa_material, projeto);
            opcoes_lod_e_culling(ui, &mut visual, projeto);
            parte(
                ui,
                "Rastro contínuo (Trail)",
                &mut visual.rastro,
                |ui, r| {
                    rastro_ui(ui, r, projeto);
                },
            );
            parte(
                ui,
                "Volume de neblina",
                &mut visual.volume_de_neblina,
                volume_neblina_ui,
            );
            extras_espaciais(ui, &mut visual, projeto, &mut capturar_sonda);
        }
        Tipo::Sprite { .. } | Tipo::MapaDeBlocos { .. } => {
            let eh_mapa = matches!(tipo, Tipo::MapaDeBlocos { .. });
            parte(
                ui,
                "Shader e iluminação 2D",
                &mut visual.efeito_2d,
                |ui, e| {
                    efeito_2d_ui(ui, e, eh_mapa, projeto);
                },
            );
            parte(ui, "Luz 2D", &mut visual.luz_2d, luz_2d_ui);
        }
        _ => return (None, false),
    }
    (
        (visual != atual.cloned().unwrap_or_default()).then_some(visual),
        capturar_sonda,
    )
}

fn opcoes_lod_e_culling(ui: &mut egui::Ui, visual: &mut Visual, projeto: &Projeto) {
    secao(ui, "Visibilidade, LOD e Culling", |ui| {
        ui.checkbox(
            &mut visual.ignorar_culling,
            "Ignorar frustum culling (sempre renderizar)",
        );
        barra(
            ui,
            "Expansão de limites (m)",
            &mut visual.expansao_limites,
            0.0..=50.0,
        );
        let mut tem_vis = visual.visibilidade.is_some();
        if ui
            .checkbox(&mut tem_vis, "Alcance de visibilidade (distância)")
            .changed()
        {
            visual.visibilidade = tem_vis.then(ConfigVisibilidade::default);
        }
        if let Some(v) = &mut visual.visibilidade {
            ui.indent("vis_range", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Início / margem");
                    ui.add(
                        egui::DragValue::new(&mut v.inicio)
                            .speed(0.5)
                            .range(0.0..=10_000.0)
                            .suffix(" m"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut v.inicio_margem)
                            .speed(0.2)
                            .range(0.0..=1_000.0)
                            .suffix(" m"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Fim / margem");
                    ui.add(
                        egui::DragValue::new(&mut v.fim)
                            .speed(1.0)
                            .range(0.0..=10_000.0)
                            .suffix(" m"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut v.fim_margem)
                            .speed(0.2)
                            .range(0.0..=1_000.0)
                            .suffix(" m"),
                    );
                });
                ui.checkbox(&mut v.usar_aabb, "Medir pelo centro do AABB");
            });
        }
        let mut tem_lod = visual.lod.is_some();
        if ui
            .checkbox(&mut tem_lod, "Níveis de detalhe (LOD0 / LOD1 / LOD2)")
            .changed()
        {
            visual.lod = tem_lod.then(ConfigLod::default);
        }
        if let Some(lod) = &mut visual.lod {
            let modelos = projeto.todos(Item::Modelo);
            ui.indent("lod_niveis", |ui| {
                ui.checkbox(&mut lod.usar_aabb, "Medir pelo centro do AABB");
                let mut remover = None;
                let total_niveis = lod.niveis.len();
                for (i, n) in lod.niveis.iter_mut().enumerate() {
                    ui.push_id(("lod_n", i), |ui| {
                        ui.horizontal(|ui| {
                            ui.strong(format!("LOD{i}"));
                            if i > 0 {
                                ui.checkbox(&mut n.ocultar, "Ocultar");
                            }
                            if total_niveis > 1 && ui.small_button("×").clicked() {
                                remover = Some(i);
                            }
                        });
                        if !n.ocultar {
                            ui.horizontal(|ui| {
                                ui.label("Até / margem");
                                ui.add(
                                    egui::DragValue::new(&mut n.distancia_maxima)
                                        .speed(1.0)
                                        .range(0.0..=10_000.0)
                                        .suffix(" m"),
                                );
                                ui.add(
                                    egui::DragValue::new(&mut n.margem)
                                        .speed(0.2)
                                        .range(0.0..=500.0)
                                        .suffix(" m"),
                                );
                            });
                            if i > 0 {
                                ui.horizontal(|ui| {
                                    ui.label("Modelo");
                                    let atual = (!n.modelo.is_empty()).then(|| n.modelo.clone());
                                    if let Some(novo) =
                                        escolher(ui, "lod_mod", atual, modelos.clone(), false)
                                    {
                                        n.modelo = novo.unwrap_or_default();
                                    }
                                });
                            }
                        }
                    });
                }
                if let Some(i) = remover {
                    lod.niveis.remove(i);
                }
                if lod.niveis.len() < 8 && ui.small_button("+ Adicionar nível").clicked() {
                    let prox = lod
                        .niveis
                        .last()
                        .map_or(30.0, |u| (u.distancia_maxima * 2.0).max(20.0));
                    lod.niveis.push(NivelDeLod {
                        distancia_maxima: prox,
                        margem: 4.0,
                        modelo: String::new(),
                        ocultar: false,
                    });
                }
            });
        }
    });
}

fn extras_espaciais(
    ui: &mut egui::Ui,
    visual: &mut Visual,
    projeto: &Projeto,
    capturar_sonda: &mut bool,
) {
    parte(ui, "Decal 3D", &mut visual.decal, |ui, d| {
        decal_ui(ui, d, projeto);
    });
    parte(
        ui,
        "Volume visual (área)",
        &mut visual.volume_visual,
        volume_visual_ui,
    );
    parte(ui, "Sonda de luz / reflexo", &mut visual.sonda, |ui, s| {
        sonda_ui(ui, s, projeto, capturar_sonda);
    });
    parte(ui, "HLOD (juntar ao longe)", &mut visual.hlod, |ui, h| {
        barra(ui, "Distância (m)", &mut h.distancia, 1.0..=500.0);
        barra(ui, "Folga (m)", &mut h.folga, 0.0..=50.0);
        ui.weak("No Play, este objeto e os filhos parados viram uma malha só, sem texturas.");
    });
    parte(ui, "Superfície de água", &mut visual.agua, agua_ui);
    parte(ui, "Luz 2D", &mut visual.luz_2d, luz_2d_ui);
}

fn vento_ui(ui: &mut egui::Ui, v: &mut VentoGlobal) {
    ui.horizontal(|ui| {
        ui.label("Direção (X, Z)");
        ui.add(
            egui::DragValue::new(&mut v.direcao.0)
                .speed(0.05)
                .range(-10.0..=10.0),
        );
        ui.add(
            egui::DragValue::new(&mut v.direcao.1)
                .speed(0.05)
                .range(-10.0..=10.0),
        );
    });
    barra(ui, "Força (m/s)", &mut v.forca, 0.0..=40.0);
    barra(ui, "Rajadas", &mut v.rajadas, 0.0..=2.0);
    barra(ui, "Turbulência", &mut v.turbulencia, 0.0..=10.0);
    ui.weak("Enviado para shaders WGSL (e.vento), vegetação, água e partículas.");
}

fn clima_ui(ui: &mut egui::Ui, c: &mut ClimaDinamico) {
    ui.checkbox(&mut c.ativo, "Ativo");
    barra(ui, "Hora do dia", &mut c.hora, 0.0..=24.0);
    ui.horizontal(|ui| {
        ui.label("Velocidade (h/min)");
        ui.add(
            egui::DragValue::new(&mut c.velocidade_tempo)
                .speed(0.1)
                .range(0.0..=240.0),
        );
    });
    ui.checkbox(&mut c.rotacionar_sol, "Girar Sol automaticamente");
    ui.horizontal(|ui| {
        ui.label("Clima");
        egui::ComboBox::from_id_salt("preset_clima")
            .selected_text(c.preset.nome())
            .show_ui(ui, |ui| {
                for p in PresetDeClima::TODOS {
                    ui.selectable_value(&mut c.preset, p, p.nome());
                }
            });
    });
    barra(ui, "Intensidade", &mut c.intensidade_clima, 0.0..=1.0);
    ui.checkbox(&mut c.precipitacao, "Precipitação (chuva/tempestade)");
    barra(
        ui,
        "Sol máx. (lux)",
        &mut c.intensidade_sol_max,
        100.0..=50_000.0,
    );
    barra(ui, "Exposição noite", &mut c.exposicao_noite, -4.0..=2.0);
    barra(ui, "Neblina base", &mut c.neblina_base, 0.0..=0.2);
}

fn agua_ui(ui: &mut egui::Ui, a: &mut ConfigAgua) {
    ui.checkbox(&mut a.ativo, "Ativa");
    ui.horizontal(|ui| {
        ui.label("Estilo");
        egui::ComboBox::from_id_salt("estilo_agua")
            .selected_text(a.estilo.nome())
            .show_ui(ui, |ui| {
                for e in EstiloDeAgua::TODOS {
                    ui.selectable_value(&mut a.estilo, e, e.nome());
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label("Tamanho (X, Z)");
        ui.add(
            egui::DragValue::new(&mut a.tamanho.0)
                .speed(0.5)
                .range(0.5..=2000.0)
                .suffix(" m"),
        );
        ui.add(
            egui::DragValue::new(&mut a.tamanho.1)
                .speed(0.5)
                .range(0.5..=2000.0)
                .suffix(" m"),
        );
    });
    ui.horizontal(|ui| {
        ui.label("Subdivisões");
        ui.add(egui::DragValue::new(&mut a.subdivisoes).range(4..=128));
    });
    cor(ui, "Cor rasa", &mut a.cor_rasa);
    cor(ui, "Cor profunda", &mut a.cor_profunda);
    cor(ui, "Cor da espuma", &mut a.cor_espuma);
    barra(ui, "Opacidade", &mut a.opacidade, 0.05..=1.0);
    barra(
        ui,
        "Absorção prof. (m)",
        &mut a.profundidade_absorcao,
        0.2..=60.0,
    );
    barra(ui, "Espuma borda", &mut a.espuma_borda, 0.0..=10.0);
    barra(ui, "Altura ondas", &mut a.altura_ondas, 0.0..=5.0);
    barra(ui, "Freq. ondas", &mut a.frequencia_ondas, 0.05..=10.0);
    barra(ui, "Vel. ondas", &mut a.velocidade_ondas, 0.0..=10.0);
    ui.checkbox(&mut a.seguir_vento, "Seguir vento global");
    if !a.seguir_vento {
        ui.horizontal(|ui| {
            ui.label("Direção ondas");
            ui.add(
                egui::DragValue::new(&mut a.direcao_ondas.0)
                    .speed(0.05)
                    .range(-10.0..=10.0),
            );
            ui.add(
                egui::DragValue::new(&mut a.direcao_ondas.1)
                    .speed(0.05)
                    .range(-10.0..=10.0),
            );
        });
    }
    barra(ui, "Reflexo", &mut a.reflexo, 0.0..=1.0);
    barra(ui, "Distorção", &mut a.distorcao, 0.0..=1.0);
    barra(ui, "Rugosidade", &mut a.rugosidade, 0.02..=1.0);
    if a.estilo == EstiloDeAgua::RetroPsx {
        barra(ui, "Pixelização", &mut a.pixelizacao, 0.0..=256.0);
    }
}

fn luz_2d_ui(ui: &mut egui::Ui, l: &mut Luz2d) {
    ui.checkbox(&mut l.ligada, "Ligada");
    ui.horizontal(|ui| {
        ui.label("Tipo");
        egui::ComboBox::from_id_salt("tipo_luz_2d")
            .selected_text(l.tipo.nome())
            .show_ui(ui, |ui| {
                for t in TipoLuz2d::TODOS {
                    ui.selectable_value(&mut l.tipo, t, t.nome());
                }
            });
    });
    cor(ui, "Cor", &mut l.cor);
    barra(ui, "Intensidade", &mut l.intensidade, 0.0..=10.0);
    if l.tipo != TipoLuz2d::Ambiente {
        barra(ui, "Alcance", &mut l.alcance, 0.1..=100.0);
        barra(ui, "Suavidade", &mut l.suavidade, 0.1..=6.0);
        barra(ui, "Altura Z (normal)", &mut l.altura_z, 0.1..=20.0);
        if l.tipo == TipoLuz2d::Holofote {
            barra(ui, "Ângulo (°)", &mut l.angulo, 5.0..=180.0);
        }
        ui.checkbox(&mut l.projetar_sombras, "Projetar sombras 2D");
        if l.projetar_sombras {
            barra(ui, "Suavidade sombra", &mut l.suavidade_sombra, 0.0..=1.0);
        }
    }
    ui.horizontal(|ui| {
        ui.label("Camadas");
        ui.add(egui::DragValue::new(&mut l.camada_min).range(-1000..=1000));
        ui.label("até");
        ui.add(egui::DragValue::new(&mut l.camada_max).range(l.camada_min..=1000));
    });
}

fn efeito_2d_ui(ui: &mut egui::Ui, e: &mut Efeito2d, eh_mapa: bool, projeto: &Projeto) {
    let shaders = projeto.todos(Item::Shader);
    let imagens = projeto.todos(Item::Imagem);
    ui.horizontal(|ui| {
        ui.label("Shader 2D");
        let atual = (!e.shader.is_empty()).then(|| e.shader.clone());
        if let Some(novo) = escolher(ui, "shd_2d", atual, shaders, false) {
            e.shader = novo.unwrap_or_default();
        }
    });
    if !e.shader.is_empty() {
        super::arquivos::editar_parametros_shader(
            ui,
            "param_2d",
            &e.shader,
            &mut e.parametros_nomeados,
            None,
            projeto,
        );
    }
    ui.horizontal(|ui| {
        ui.label("Normal map");
        let atual = (!e.normal_map.is_empty()).then(|| e.normal_map.clone());
        if let Some(novo) = escolher(ui, "norm_2d", atual, imagens, false) {
            e.normal_map = novo.unwrap_or_default();
        }
    });
    if !e.normal_map.is_empty() {
        barra(ui, "Força normal", &mut e.intensidade_normal, 0.0..=4.0);
    }
    ui.checkbox(&mut e.receber_luz_2d, "Receber luzes 2D");
    ui.checkbox(&mut e.oclusor_2d, "Oclusor de sombras 2D");
    if eh_mapa {
        ui.checkbox(
            &mut e.sombras_dos_blocos,
            "Blocos sólidos projetam sombra 2D",
        );
    }
}

fn decal_ui(ui: &mut egui::Ui, d: &mut ConfigDecal, projeto: &Projeto) {
    let imagens = projeto.todos(Item::Imagem);
    ui.checkbox(&mut d.ativo, "Ativo (projeta no eixo -Y local)");
    for (rotulo, id, campo) in [
        ("Textura (albedo)", "dec_tex", &mut d.textura),
        ("Normal map", "dec_norm", &mut d.normal),
        ("Emissivo", "dec_emi", &mut d.emissivo),
    ] {
        ui.horizontal(|ui| {
            ui.label(rotulo);
            let atual = (!campo.is_empty()).then(|| campo.clone());
            if let Some(novo) = escolher(ui, id, atual, imagens.clone(), false) {
                *campo = novo.unwrap_or_default();
            }
        });
    }
    cor(ui, "Cor (tint)", &mut d.cor);
    barra(ui, "Opacidade", &mut d.opacidade, 0.0..=1.0);
    cor(ui, "Cor emissiva", &mut d.cor_emissiva);
    barra(ui, "Brilho emissivo", &mut d.brilho, 0.0..=20.0);
    barra(
        ui,
        "Fade profundidade",
        &mut d.fade_profundidade,
        0.1..=30.0,
    );
    barra(ui, "Fade ângulo", &mut d.fade_angulo, 0.0..=1.0);
    ui.horizontal(|ui| {
        ui.label("Prioridade");
        ui.add(egui::DragValue::new(&mut d.prioridade).range(-1000..=1000));
    });
    ui.horizontal(|ui| {
        ui.label("Tempo de vida");
        ui.add(
            egui::DragValue::new(&mut d.tempo_de_vida)
                .speed(0.1)
                .range(0.0..=3600.0)
                .suffix(" s"),
        );
    });
    ui.collapsing("Filtragem do decal", |ui| {
        editar_amostragem(ui, "decal_amostragem", &mut d.amostragem);
    });
}

fn opt_f32(
    ui: &mut egui::Ui,
    rotulo: &str,
    valor: &mut Option<f32>,
    padrao: f32,
    faixa: std::ops::RangeInclusive<f32>,
) {
    ui.horizontal(|ui| {
        let mut on = valor.is_some();
        if ui.checkbox(&mut on, rotulo).changed() {
            *valor = on.then_some(padrao);
        }
        if let Some(v) = valor {
            ui.add(egui::Slider::new(v, faixa));
        }
    });
}

fn opt_cor(
    ui: &mut egui::Ui,
    rotulo: &str,
    valor: &mut Option<(u8, u8, u8)>,
    padrao: (u8, u8, u8),
) {
    ui.horizontal(|ui| {
        let mut on = valor.is_some();
        if ui.checkbox(&mut on, rotulo).changed() {
            *valor = on.then_some(padrao);
        }
        if let Some(c) = valor {
            let mut rgb = [c.0, c.1, c.2];
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                *c = (rgb[0], rgb[1], rgb[2]);
            }
        }
    });
}

fn volume_visual_ui(ui: &mut egui::Ui, v: &mut VolumeVisual) {
    ui.checkbox(&mut v.ativo, "Ativo");
    ui.horizontal(|ui| {
        ui.label("Modo");
        egui::ComboBox::from_id_salt("vol_vis_modo")
            .selected_text(v.modo.nome())
            .show_ui(ui, |ui| {
                for m in ModoVolumeVisual::TODOS {
                    ui.selectable_value(&mut v.modo, m, m.nome());
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label("Prioridade");
        ui.add(egui::DragValue::new(&mut v.prioridade).range(-10_000..=10_000));
    });
    barra(ui, "Peso", &mut v.peso, 0.0..=1.0);
    if v.modo != ModoVolumeVisual::Global {
        barra(ui, "Transição (m)", &mut v.distancia_transicao, 0.0..=100.0);
    }
    ui.collapsing("Ambiente e neblina", |ui| {
        opt_cor(ui, "Cor ambiente", &mut v.ambiente_cor, (180, 195, 220));
        opt_f32(
            ui,
            "Intensidade amb.",
            &mut v.ambiente_intensidade,
            1.0,
            0.0..=10.0,
        );
        opt_cor(ui, "Cor neblina", &mut v.neblina_cor, (140, 155, 175));
        opt_f32(
            ui,
            "Neblina início",
            &mut v.neblina_inicio,
            8.0,
            0.0..=500.0,
        );
        opt_f32(ui, "Neblina fim", &mut v.neblina_fim, 45.0, 1.0..=1000.0);
        opt_f32(
            ui,
            "Neblina densidade",
            &mut v.neblina_densidade,
            0.03,
            0.0..=1.0,
        );
        opt_cor(ui, "Cor altura", &mut v.neblina_altura_cor, (150, 165, 185));
        opt_f32(
            ui,
            "Densidade altura",
            &mut v.neblina_altura_densidade,
            0.25,
            0.0..=2.0,
        );
    });
    ui.collapsing("Pós-processamento e Bloom", |ui| {
        let mut p = v.pos.clone().unwrap_or_default();
        let antes = p.clone();
        opt_f32(ui, "Exposição", &mut p.exposicao, 0.0, -4.0..=4.0);
        opt_f32(ui, "Saturação", &mut p.saturacao, 1.0, 0.0..=2.5);
        opt_f32(ui, "Contraste", &mut p.contraste, 1.0, 0.2..=2.5);
        opt_f32(ui, "Temperatura", &mut p.temperatura, 0.0, -1.0..=1.0);
        opt_f32(ui, "Matiz", &mut p.matiz, 0.0, -1.0..=1.0);
        opt_f32(ui, "Vinheta", &mut p.vinheta, 0.25, 0.0..=1.0);
        opt_f32(ui, "Aberração", &mut p.aberracao, 0.01, 0.0..=0.1);
        if p != antes {
            v.pos = (!p.vazio()).then_some(p);
        }
        opt_f32(
            ui,
            "Bloom intensidade",
            &mut v.bloom_intensidade,
            0.25,
            0.0..=2.0,
        );
        opt_f32(ui, "Bloom limiar", &mut v.bloom_limiar, 1.0, 0.0..=10.0);
    });
    ui.collapsing("Parâmetros WGSL de pós-efeito", |ui| {
        let mut remover = None;
        for (chave, val) in &mut v.parametros_pos {
            ui.horizontal(|ui| {
                ui.label(chave.as_str());
                ui.add(egui::DragValue::new(val).speed(0.02));
                if ui.small_button("×").clicked() {
                    remover = Some(chave.clone());
                }
            });
        }
        if let Some(k) = remover {
            v.parametros_pos.remove(&k);
        }
        let id_nova = ui.id().with("vol_novo_param");
        let mut nome_novo = ui
            .ctx()
            .data_mut(|d| d.get_temp::<String>(id_nova).unwrap_or_default());
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut nome_novo)
                    .hint_text("param ou shader.wgsl:param")
                    .desired_width(140.0),
            );
            if ui.small_button("+").clicked() && !nome_novo.trim().is_empty() {
                v.parametros_pos
                    .entry(nome_novo.trim().into())
                    .or_insert(0.0);
                nome_novo.clear();
            }
        });
        ui.ctx().data_mut(|d| d.insert_temp(id_nova, nome_novo));
    });
}

fn sonda_ui(ui: &mut egui::Ui, s: &mut SondaDeLuz, projeto: &Projeto, capturar_sonda: &mut bool) {
    ui.checkbox(&mut s.ativa, "Ativa");
    barra(ui, "Intensidade", &mut s.intensidade, 0.0..=10.0);
    ui.checkbox(
        &mut s.correcao_paralaxe,
        "Correção de paralaxe (interiores)",
    );
    ui.checkbox(&mut s.afeta_lightmap, "Afetar malhas com lightmap");
    ui.horizontal(|ui| {
        ui.label("Suavização (XYZ)");
        ui.add(
            egui::DragValue::new(&mut s.suavizacao_borda.0)
                .speed(0.02)
                .range(0.0..=1.0),
        );
        ui.add(
            egui::DragValue::new(&mut s.suavizacao_borda.1)
                .speed(0.02)
                .range(0.0..=1.0),
        );
        ui.add(
            egui::DragValue::new(&mut s.suavizacao_borda.2)
                .speed(0.02)
                .range(0.0..=1.0),
        );
    });
    ui.horizontal(|ui| {
        ui.label("Cubemap / HDR");
        let atual = (!s.cubemap.is_empty()).then(|| s.cubemap.clone());
        let imagens = projeto.todos(Item::Imagem);
        if let Some(novo) = escolher(ui, "sonda_cubemap", atual, imagens, false) {
            s.cubemap = novo.unwrap_or_default();
        }
    });
    if s.cubemap.is_empty() {
        cor(ui, "Fallback topo", &mut s.cor_topo);
        cor(ui, "Fallback horizonte", &mut s.cor_horizonte);
        cor(ui, "Fallback chão", &mut s.cor_chao);
    }
    ui.horizontal(|ui| {
        ui.label("Resolução captura");
        egui::ComboBox::from_id_salt("sonda_res")
            .selected_text(format!(
                "{}×{}",
                s.resolucao_captura,
                s.resolucao_captura / 2
            ))
            .show_ui(ui, |ui| {
                for r in [128u32, 256, 512] {
                    ui.selectable_value(&mut s.resolucao_captura, r, format!("{r}×{}", r / 2));
                }
            });
    });
    if ui
        .button("Capturar sonda da cena (.hdr)")
        .on_hover_text("Captura céu, luzes e geometria estática ao redor desta sonda e salva em assets/sondas/")
        .clicked()
    {
        *capturar_sonda = true;
    }
}

fn rastro_ui(ui: &mut egui::Ui, r: &mut crate::particulas::Rastro, projeto: &Projeto) {
    ui.checkbox(&mut r.ativo, "Ativo (Rhai: obj.rastro_ativo)");
    ui.horizontal(|ui| {
        ui.label("Início (osso/obj)");
        ui.text_edit_singleline(&mut r.inicio);
    });
    ui.horizontal(|ui| {
        ui.label("Fim (osso/obj)");
        ui.text_edit_singleline(&mut r.fim);
    });
    ui.weak("Deixe Fim vazio para fita centrada por largura; preencha dois ossos/objetos para rastro de espada.");
    barra(ui, "Vida (s)", &mut r.tempo_de_vida, 0.02..=5.0);
    barra(ui, "Largura", &mut r.largura, 0.01..=5.0);
    barra(ui, "Emissão (HDR)", &mut r.emissao, 0.0..=20.0);
    let mut cor_rgba = |rotulo: &str, v: &mut (u8, u8, u8, u8)| {
        ui.horizontal(|ui| {
            ui.label(rotulo);
            let mut rgba = [v.0, v.1, v.2, v.3];
            if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
                *v = (rgba[0], rgba[1], rgba[2], rgba[3]);
            }
        });
    };
    cor_rgba("Cor inicial", &mut r.cor);
    cor_rgba("Cor final", &mut r.cor_final);
    let imagens = projeto.todos(Item::Imagem);
    ui.horizontal(|ui| {
        ui.label("Textura");
        if let Some(nova) = escolher(ui, "tex_rastro", r.textura.clone(), imagens, false) {
            r.textura = nova;
        }
    });
    if r.textura.is_some() {
        editar_amostragem(ui, "rastro_amostragem", &mut r.amostragem);
    }
    ui.horizontal(|ui| {
        ui.label("Máx. segmentos");
        ui.add(egui::DragValue::new(&mut r.maximo_segmentos).range(2..=512));
    });
    barra(ui, "Dist. mínima", &mut r.distancia_minima, 0.0..=1.0);
    ui.checkbox(&mut r.aditivo, "Mistura aditiva");
    ui.checkbox(&mut r.bloom_explicito, "Bloom explícito");
    ui.checkbox(&mut r.tempo_real, "Ignora câmera lenta");
}

fn opcoes_de_render_do_objeto(
    ui: &mut egui::Ui,
    visual: &mut Visual,
    usa_material: Option<&str>,
    projeto: &Projeto,
) {
    let mat_lido = usa_material
        .and_then(|arq| crate::projeto::Material::ler_resolvido(&projeto.raiz, arq).ok());
    let tem_shader_params = mat_lido.as_ref().is_some_and(|m| !m.shader.is_empty());
    secao(ui, "Renderização do objeto", |ui| {
        let mut tri = |rotulo: &str, campo: &mut Option<bool>| {
            ui.horizontal(|ui| {
                ui.label(rotulo);
                egui::ComboBox::from_id_salt(("render_obj", rotulo))
                    .selected_text(match *campo {
                        None => "Do material",
                        Some(true) => "Sim",
                        Some(false) => "Não",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(campo, None, "Do material");
                        ui.selectable_value(campo, Some(true), "Sim");
                        ui.selectable_value(campo, Some(false), "Não");
                    });
            });
        };
        tri("Projetar sombras", &mut visual.projetar_sombras);
        tri("Receber sombras", &mut visual.receber_sombras);
        tri("Bloom explícito", &mut visual.bloom_explicito);
        if tem_shader_params && let Some(mat) = &mat_lido {
            super::arquivos::editar_parametros_shader(
                ui,
                "param_obj",
                &mat.shader,
                &mut visual.parametros_material,
                Some(&mat.parametros_nomeados),
                projeto,
            );
        }
    });
}

/// Calcular a luz indireta dos objetos parados.
pub fn luz_assada(ui: &mut egui::Ui, luz: &mut Luz) {
    secao(ui, "Luz pré-calculada", |ui| {
        ui.weak(
            "A luz do céu e a rebatida ficam gravadas nos objetos parados. \
             O Sol e as lâmpadas continuam em tempo real.",
        );
        if let Some(andamento) = luz.andamento() {
            ui.add(egui::ProgressBar::new(andamento).show_percentage());
            ui.ctx().request_repaint();
            return;
        }
        let q = &mut luz.qualidade;
        ui.add(
            egui::Slider::new(&mut q.pontos_por_metro, 0.25..=32.0)
                .logarithmic(true)
                .text("Pontos por metro"),
        );
        ui.add(
            egui::Slider::new(&mut q.amostras, 1..=1024)
                .logarithmic(true)
                .text("Raios por ponto"),
        );
        ui.add(egui::Slider::new(&mut q.rebotes, 0..=6).text("Rebotes"));
        ui.horizontal(|ui| {
            if ui.button("Calcular").clicked() {
                luz.pedido = Some(PedidoDeLuz::Calcular);
            }
            if luz.tem_atlas() && ui.button("Apagar").clicked() {
                luz.pedido = Some(PedidoDeLuz::Apagar);
            }
        });
        if luz.velhos > 0 {
            ui.label(format!(
                "{} objeto(s) mudaram desde o cálculo: calcule de novo.",
                luz.velhos
            ));
        }
        if !luz.avisos.is_empty() {
            ui.add_space(4.0);
            for aviso in &luz.avisos {
                ui.colored_label(tema::paleta().parado, aviso);
            }
            ui.weak(
                "Blender: crie um 2º UV Map (Lightmap Pack) antes de exportar .glb para modelos estáticos receberem lightmap.",
            );
        }
    });
}

/// Sem ajuste, a luz faz sombra com os valores padrão.
pub fn sombra(ui: &mut egui::Ui, atual: &mut Option<Sombra>, do_sol: bool) {
    let mut s = atual.clone().unwrap_or_default();
    let antes = s.clone();
    ui.checkbox(&mut s.ligada, "Faz sombra");
    if s.ligada {
        if do_sol {
            barra(ui, "Alcance (m)", &mut s.distancia, 5.0..=1000.0);
        }
        barra(ui, "Viés (fator)", &mut s.vies, 0.0..=5.0);
        let mut avancado = s.vies_profundidade.is_some() || s.vies_normal.is_some();
        if ui.checkbox(&mut avancado, "Ajuste fino de bias").changed() {
            if avancado {
                s.vies_profundidade = Some(0.02);
                s.vies_normal = Some(1.8);
            } else {
                s.vies_profundidade = None;
                s.vies_normal = None;
            }
        }
        if let Some(v) = &mut s.vies_profundidade {
            barra(ui, "Depth bias", v, 0.0..=1.0);
        }
        if let Some(v) = &mut s.vies_normal {
            barra(ui, "Normal bias", v, 0.0..=5.0);
        }
    }
    if s != antes {
        *atual = (s != Sombra::default()).then_some(s);
    }
}

fn ceu(ui: &mut egui::Ui, c: &mut Ceu, projeto: &Projeto) {
    let nome = match c.fundo {
        Fundo::Cor(_) => "Uma cor",
        Fundo::Degrade { .. } => "Degradê",
        Fundo::Imagem(_) => "Panorama",
    };
    egui::ComboBox::from_id_salt("fundo_do_ceu")
        .selected_text(nome)
        .show_ui(ui, |ui| {
            let opcoes = [
                ("Uma cor", Fundo::Cor((120, 170, 230))),
                ("Degradê", Fundo::default()),
                ("Panorama", Fundo::Imagem(String::new())),
            ];
            for (rotulo, novo) in opcoes {
                if ui.selectable_label(rotulo == nome, rotulo).clicked() && rotulo != nome {
                    c.fundo = novo;
                }
            }
        });
    match &mut c.fundo {
        Fundo::Cor(valor) => cor(ui, "Cor", valor),
        Fundo::Degrade {
            alto,
            horizonte,
            chao,
        } => {
            cor(ui, "Alto", alto);
            cor(ui, "Horizonte", horizonte);
            cor(ui, "Chão", chao);
        }
        Fundo::Imagem(arquivo) => {
            let atual = (!arquivo.is_empty()).then(|| arquivo.clone());
            let opcoes = projeto.todos(Item::Imagem);
            if let Some(novo) = escolher(ui, "panorama", atual, opcoes, false) {
                *arquivo = novo.unwrap_or_default();
            }
            ui.weak("360°, com o dobro da largura da altura (.png ou .hdr).");
        }
    }
    barra(ui, "Brilho", &mut c.brilho, 0.0..=3.0);
    if matches!(c.fundo, Fundo::Imagem(_)) {
        barra(ui, "Giro", &mut c.giro, -180.0..=180.0);
    }
    barra(ui, "Ilumina os objetos", &mut c.luz, 0.0..=3.0);
}

fn ambiente(ui: &mut egui::Ui, a: &mut Ambiente) {
    cor(ui, "Cor", &mut a.cor);
    barra(ui, "Intensidade", &mut a.intensidade, 0.0..=10.0);
}

fn volume_neblina_ui(ui: &mut egui::Ui, v: &mut VolumeDeNeblina) {
    ui.checkbox(&mut v.ativo, "Ativo");
    ui.horizontal(|ui| {
        ui.label("Forma");
        egui::ComboBox::from_id_salt("vol_neblina_forma")
            .selected_text(v.forma.nome())
            .show_ui(ui, |ui| {
                for f in FormaDoVolumeDeNeblina::TODAS {
                    ui.selectable_value(&mut v.forma, f, f.nome());
                }
            });
    });
    cor(ui, "Cor", &mut v.cor);
    barra(ui, "Densidade", &mut v.densidade, 0.0..=2.0);
    barra(ui, "Borda suave", &mut v.borda_suave, 0.0..=1.0);
    barra(ui, "Escala do ruído", &mut v.ruido_escala, 0.0..=5.0);
    barra(ui, "Força do ruído", &mut v.ruido_intensidade, 0.0..=1.0);
    ui.horizontal(|ui| {
        ui.label("Movimento");
        ui.add(egui::DragValue::new(&mut v.velocidade.0).speed(0.02));
        ui.add(egui::DragValue::new(&mut v.velocidade.1).speed(0.02));
        ui.add(egui::DragValue::new(&mut v.velocidade.2).speed(0.02));
    });
    ui.weak("Use a posição e escala do objeto para definir o tamanho do volume.");
}

fn neblina(ui: &mut egui::Ui, n: &mut Neblina) {
    cor(ui, "Cor", &mut n.cor);
    let mut modo = match n.queda {
        QuedaDaNeblina::Linear { .. } => 0u8,
        QuedaDaNeblina::Densidade(_) => 1,
        QuedaDaNeblina::ExponencialQuadratica(_) => 2,
        QuedaDaNeblina::Atmosferica { .. } => 3,
    };
    let antes = modo;
    ui.horizontal(|ui| {
        ui.label("Curva");
        egui::ComboBox::from_id_salt("queda_neblina")
            .selected_text(match modo {
                0 => "Linear",
                1 => "Exponencial",
                2 => "Exponencial quadrática",
                _ => "Atmosférica",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut modo, 0, "Linear");
                ui.selectable_value(&mut modo, 1, "Exponencial");
                ui.selectable_value(&mut modo, 2, "Exponencial quadrática");
                ui.selectable_value(&mut modo, 3, "Atmosférica");
            });
    });
    if modo != antes {
        n.queda = match modo {
            0 => QuedaDaNeblina::default(),
            1 => QuedaDaNeblina::Densidade(0.03),
            2 => QuedaDaNeblina::ExponencialQuadratica(0.02),
            _ => QuedaDaNeblina::Atmosferica {
                extincao: (0.035, 0.030, 0.025),
                dispersao: (0.020, 0.022, 0.026),
            },
        };
    }
    match &mut n.queda {
        QuedaDaNeblina::Linear { inicio, fim } => {
            barra(ui, "Começa (m)", inicio, 0.0..=500.0);
            barra(ui, "Cobre tudo (m)", fim, 1.0..=1000.0);
            *fim = fim.max(*inicio);
        }
        QuedaDaNeblina::Densidade(d) | QuedaDaNeblina::ExponencialQuadratica(d) => {
            barra(ui, "Densidade", d, 0.0..=0.5);
        }
        QuedaDaNeblina::Atmosferica {
            extincao,
            dispersao,
        } => {
            ui.horizontal(|ui| {
                ui.label("Extinção RGB");
                ui.add(
                    egui::DragValue::new(&mut extincao.0)
                        .speed(0.002)
                        .range(0.0..=1.0),
                );
                ui.add(
                    egui::DragValue::new(&mut extincao.1)
                        .speed(0.002)
                        .range(0.0..=1.0),
                );
                ui.add(
                    egui::DragValue::new(&mut extincao.2)
                        .speed(0.002)
                        .range(0.0..=1.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Dispersão RGB");
                ui.add(
                    egui::DragValue::new(&mut dispersao.0)
                        .speed(0.002)
                        .range(0.0..=1.0),
                );
                ui.add(
                    egui::DragValue::new(&mut dispersao.1)
                        .speed(0.002)
                        .range(0.0..=1.0),
                );
                ui.add(
                    egui::DragValue::new(&mut dispersao.2)
                        .speed(0.002)
                        .range(0.0..=1.0),
                );
            });
        }
    }
    let mut brilho = n.cor_do_sol.is_some();
    if ui.checkbox(&mut brilho, "Brilho do sol").changed() {
        n.cor_do_sol = brilho.then_some((255, 220, 170));
    }
    if let Some(valor) = &mut n.cor_do_sol {
        cor(ui, "Cor do brilho", valor);
        barra(ui, "Foco do sol", &mut n.expoente_do_sol, 1.0..=128.0);
    }

    ui.separator();
    let mut alt_lig = n.altura.is_some();
    if ui
        .checkbox(&mut alt_lig, "Neblina por altura (chão/pântano)")
        .changed()
    {
        n.altura = alt_lig.then(NeblinaPorAltura::default);
    }
    if let Some(a) = &mut n.altura {
        ui.checkbox(&mut a.ligada, "Ativa");
        cor(ui, "Cor da névoa", &mut a.cor);
        barra(
            ui,
            "Altura inicial (m)",
            &mut a.altura_inicial,
            -50.0..=100.0,
        );
        barra(
            ui,
            "Decaimento vert.",
            &mut a.decaimento_vertical,
            0.01..=5.0,
        );
        barra(ui, "Densidade", &mut a.densidade, 0.0..=0.5);
        barra(ui, "Influência no céu", &mut a.influencia_ceu, 0.0..=1.0);
        barra(ui, "Influência do sol", &mut a.influencia_sol, 0.0..=1.0);
        if a.influencia_sol > 0.0 {
            cor(ui, "Cor solar", &mut a.cor_do_sol);
        }
    }

    ui.separator();
    let mut vol_lig = n.volumetrica.is_some();
    if ui
        .checkbox(&mut vol_lig, "Iluminação volumétrica (god-rays)")
        .on_hover_text("Desligada por padrão; maior custo de GPU. Requer Sol com sombras e volumes de neblina.")
        .changed()
    {
        n.volumetrica = vol_lig.then(|| NeblinaVolumetrica {
            ligada: true,
            ..NeblinaVolumetrica::default()
        });
    }
    if let Some(v) = &mut n.volumetrica {
        ui.checkbox(&mut v.ligada, "Ligada");
        ui.horizontal(|ui| {
            ui.label("Qualidade");
            egui::ComboBox::from_id_salt("vol_passos")
                .selected_text(format!("{} passos", v.passos))
                .show_ui(ui, |ui| {
                    for (rot, p) in [
                        ("Baixa (16)", 16u32),
                        ("Média (32)", 32),
                        ("Alta (64)", 64),
                        ("Ultra (96)", 96),
                    ] {
                        ui.selectable_value(&mut v.passos, p, rot);
                    }
                });
        });
        barra(ui, "Jitter", &mut v.jitter, 0.0..=2.0);
        cor(ui, "Cor ambiente", &mut v.ambiente_cor);
        barra(ui, "Int. ambiente", &mut v.ambiente_intensidade, 0.0..=2.0);
    }
}

fn pos(ui: &mut egui::Ui, p: &mut Pos) {
    egui::ComboBox::from_label("Tons")
        .selected_text(p.tom.nome())
        .show_ui(ui, |ui| {
            for tom in Tom::TODOS {
                ui.selectable_value(&mut p.tom, tom, tom.nome());
            }
        });
    barra(ui, "Exposição", &mut p.exposicao, -4.0..=4.0);
    barra(ui, "Saturação", &mut p.saturacao, 0.0..=2.0);
    barra(ui, "Contraste", &mut p.contraste, 0.5..=1.5);
    barra(ui, "Temperatura", &mut p.temperatura, -0.3..=0.3);
    barra(ui, "Matiz", &mut p.matiz, -0.3..=0.3);
    barra(ui, "Vinheta", &mut p.vinheta, 0.0..=1.0);
    barra(ui, "Aberração", &mut p.aberracao, 0.0..=0.05);
    egui::ComboBox::from_label("Bordas")
        .selected_text(p.suavizacao.nome())
        .show_ui(ui, |ui| {
            for s in Suavizacao::TODAS {
                ui.selectable_value(&mut p.suavizacao, s, s.nome());
            }
        });
    ui.checkbox(&mut p.oclusao, "Sombrear cantos (SSAO)")
        .on_hover_text("Desliga o MSAA");
    let mut desfoque = p.desfoque.is_some();
    if ui
        .checkbox(&mut desfoque, "Profundidade de campo")
        .changed()
    {
        p.desfoque = desfoque.then(Desfoque::default);
    }
    if let Some(d) = &mut p.desfoque {
        barra(ui, "Foco (m)", &mut d.distancia, 0.5..=100.0);
        barra(ui, "Abertura f/", &mut d.abertura, 0.1..=16.0);
    }
    ui.weak("O brilho ao redor (bloom) fica nas Configurações do projeto.");
}

fn bloom_ui(ui: &mut egui::Ui, b: &mut ConfigBloom) {
    ui.checkbox(&mut b.ligado, "Ativo");
    if !b.ligado {
        return;
    }
    barra(ui, "Intensidade", &mut b.intensidade, 0.0..=1.5);
    barra(ui, "Limiar (HDR)", &mut b.limiar, 0.0..=10.0);
    barra(
        ui,
        "Suavidade do limiar",
        &mut b.suavidade_limiar,
        0.0..=1.0,
    );
    barra(ui, "Dispersão", &mut b.dispersao, 0.0..=1.0);
    barra(ui, "Curvatura", &mut b.curvatura_dispersao, 0.0..=1.0);
    barra(ui, "Frequência alta", &mut b.frequencia_alta, 0.0..=1.0);
    ui.horizontal(|ui| {
        ui.label("Qualidade (mip)");
        egui::ComboBox::from_id_salt("bloom_mip")
            .selected_text(b.qualidade_mip.to_string())
            .show_ui(ui, |ui| {
                for m in [128u32, 256, 512, 1024] {
                    ui.selectable_value(&mut b.qualidade_mip, m, m.to_string());
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label("Escala X / Y");
        ui.add(
            egui::DragValue::new(&mut b.escala.0)
                .speed(0.05)
                .range(0.1..=4.0),
        );
        ui.add(
            egui::DragValue::new(&mut b.escala.1)
                .speed(0.05)
                .range(0.1..=4.0),
        );
    });
    ui.horizontal(|ui| {
        ui.label("Composição");
        egui::ComboBox::from_id_salt("bloom_comp")
            .selected_text(b.composicao.nome())
            .show_ui(ui, |ui| {
                for m in ModoComposicaoBloom::TODOS {
                    ui.selectable_value(&mut b.composicao, m, m.nome());
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label("Seleção");
        egui::ComboBox::from_id_salt("bloom_sel")
            .selected_text(b.selecao.nome())
            .show_ui(ui, |ui| {
                for s in SelecaoDeBloom::TODOS {
                    ui.selectable_value(&mut b.selecao, s, s.nome());
                }
            });
    });
    if b.selecao == SelecaoDeBloom::Explicito {
        ui.weak("Apenas materiais/objetos marcados com Bloom explícito emitem halo.");
    }
    ui.checkbox(&mut b.so_na_camera_do_jogo, "Apenas na câmera do jogo");
    ui.weak("A interface (UI) permanece nítida e sem bloom por padrão.");
}

fn efeitos_pos_ui(ui: &mut egui::Ui, lista: &mut Vec<EfeitoDePos>, projeto: &Projeto) {
    let shaders = projeto.todos(Item::Shader);
    let mut remover = None;
    let mut subir = None;
    let mut descer = None;
    let total = lista.len();
    for (idx, ef) in lista.iter_mut().enumerate() {
        ui.push_id(("efeito_pos", idx), |ui| {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut ef.ativo, "");
                    let atual = (!ef.arquivo.is_empty()).then(|| ef.arquivo.clone());
                    if let Some(novo) = escolher(ui, "shd_pos", atual, shaders.clone(), false) {
                        ef.arquivo = novo.unwrap_or_default();
                    }
                    if idx > 0 && ui.small_button("↑").on_hover_text("Subir").clicked() {
                        subir = Some(idx);
                    }
                    if idx + 1 < total && ui.small_button("↓").on_hover_text("Descer").clicked() {
                        descer = Some(idx);
                    }
                    if ui.small_button("✕").on_hover_text("Remover").clicked() {
                        remover = Some(idx);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Etapa");
                    egui::ComboBox::from_id_salt("etapa_pos")
                        .selected_text(ef.etapa.nome())
                        .show_ui(ui, |ui| {
                            for et in EtapaDePos::TODAS {
                                ui.selectable_value(&mut ef.etapa, et, et.nome());
                            }
                        });
                });
                if !ef.arquivo.is_empty() {
                    super::arquivos::editar_parametros_shader(
                        ui,
                        "params_pos",
                        &ef.arquivo,
                        &mut ef.parametros_nomeados,
                        None,
                        projeto,
                    );
                }
            });
        });
    }
    if let Some(i) = subir {
        lista.swap(i, i - 1);
    } else if let Some(i) = descer {
        lista.swap(i, i + 1);
    } else if let Some(i) = remover {
        lista.remove(i);
    }
    if ui.small_button("+ Adicionar efeito WGSL").clicked() {
        lista.push(EfeitoDePos::default());
    }
    ui.weak("Use shaders com `fn efeito(e: EntradaPos) -> vec4<f32>`. A UI fica fora dos efeitos.");
}

fn resolucao_ui(ui: &mut egui::Ui, r: &mut ResolucaoInterna) {
    let mut tipo = match r.modo {
        ModoDeResolucao::Nativa => 0u8,
        ModoDeResolucao::Escala(_) => 1,
        ModoDeResolucao::Fixa { .. } => 2,
    };
    let antes = tipo;
    ui.horizontal(|ui| {
        ui.label("Modo");
        egui::ComboBox::from_id_salt("res_modo")
            .selected_text(match tipo {
                0 => "Nativa",
                1 => "Escala percentual",
                _ => "Resolução virtual fixa",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut tipo, 0, "Nativa");
                ui.selectable_value(&mut tipo, 1, "Escala percentual");
                ui.selectable_value(&mut tipo, 2, "Resolução virtual fixa");
            });
    });
    if tipo != antes {
        r.modo = match tipo {
            0 => ModoDeResolucao::Nativa,
            1 => ModoDeResolucao::Escala(0.5),
            _ => ModoDeResolucao::Fixa {
                largura: 640,
                altura: 360,
            },
        };
    }
    match &mut r.modo {
        ModoDeResolucao::Nativa => {}
        ModoDeResolucao::Escala(f) => {
            barra(ui, "Escala", f, 0.2..=2.0);
        }
        ModoDeResolucao::Fixa { largura, altura } => {
            ui.horizontal(|ui| {
                ui.label("Virtual");
                ui.add(egui::DragValue::new(largura).range(64..=4096));
                ui.label("×");
                ui.add(egui::DragValue::new(altura).range(64..=4096));
            });
            ui.horizontal_wrapped(|ui| {
                for (rot, l, a) in [
                    ("320×240", 320, 240),
                    ("640×360", 640, 360),
                    ("960×540", 960, 540),
                    ("1280×720", 1280, 720),
                ] {
                    if ui.small_button(rot).clicked() {
                        *largura = l;
                        *altura = a;
                    }
                }
            });
        }
    }
    if r.ativa() {
        ui.checkbox(&mut r.preservar_proporcao, "Preservar proporção");
        ui.checkbox(&mut r.escala_inteira, "Escala inteira (pixel perfeito)");
        ui.horizontal(|ui| {
            ui.label("Upscaling");
            egui::ComboBox::from_id_salt("res_filtro")
                .selected_text(r.filtro.nome())
                .show_ui(ui, |ui| {
                    for f in FiltroDeTextura::TODOS {
                        ui.selectable_value(&mut r.filtro, f, f.nome());
                    }
                });
        });
        ui.weak("A interface (UI) permanece na resolução nativa da janela.");
    }
}

fn qualidade(ui: &mut egui::Ui, q: &mut Qualidade) {
    ui.horizontal(|ui| {
        ui.label("Pré-ajuste");
        if ui.small_button("Retro / Duro").clicked() {
            *q = Qualidade::retro();
        }
        if ui.small_button("Padrão").clicked() {
            *q = Qualidade::default();
        }
        if ui.small_button("Alto").clicked() {
            *q = Qualidade::alto();
        }
    });
    egui::ComboBox::from_label("Mapa do Sol")
        .selected_text(q.resolucao.to_string())
        .show_ui(ui, |ui| {
            for r in [512, 1024, 2048, 4096, 8192] {
                ui.selectable_value(&mut q.resolucao, r, r.to_string());
            }
        });
    egui::ComboBox::from_label("Mapa pontual/holofote")
        .selected_text(q.resolucao_pontual.to_string())
        .show_ui(ui, |ui| {
            for r in [256, 512, 1024, 2048, 4096] {
                ui.selectable_value(&mut q.resolucao_pontual, r, r.to_string());
            }
        });
    let mut filtro = q.filtro_efetivo();
    let antes_filtro = filtro;
    egui::ComboBox::from_label("Filtragem")
        .selected_text(filtro.nome())
        .show_ui(ui, |ui| {
            for f in FiltroDeSombra::TODOS {
                ui.selectable_value(&mut filtro, f, f.nome());
            }
        });
    if filtro != antes_filtro {
        q.filtro = Some(filtro);
        q.suave = filtro != FiltroDeSombra::Duro;
    }
    ui.add(egui::Slider::new(&mut q.cascatas, 1..=4).text("Cascatas do Sol"));
    barra(ui, "1ª cascata (m)", &mut q.primeira_cascata, 2.0..=100.0);
    barra(ui, "Sobreposição", &mut q.sobreposicao_cascatas, 0.0..=0.8);
    ui.separator();
    barra(ui, "Fator de LOD", &mut q.fator_lod, 0.25..=3.0);
    ui.checkbox(&mut q.occlusion_culling, "Occlusion culling na GPU (experimental)")
        .on_hover_text("Usa DepthPrepass + GPU culling quando suportado; fallback seguro em GPUs/WebGL2 sem suporte.");
}

/// Controles reutilizáveis de filtragem, mipmaps e repetição (Material, Modelo e Partículas).
pub fn editar_amostragem(ui: &mut egui::Ui, id: &str, a: &mut Amostragem) {
    let mut modo = a.modo;
    ui.horizontal(|ui| {
        ui.label("Filtragem");
        egui::ComboBox::from_id_salt((id, "modo"))
            .selected_text(modo.nome())
            .show_ui(ui, |ui| {
                for m in ModoDeFiltragem::TODOS {
                    ui.selectable_value(&mut modo, m, m.nome());
                }
            });
    });
    if modo != a.modo {
        a.aplicar_modo(modo);
    }
    if matches!(
        a.modo,
        ModoDeFiltragem::Pixelado | ModoDeFiltragem::Suave | ModoDeFiltragem::Personalizado
    ) {
        let rep =
            |ui: &mut egui::Ui, rotulo: &str, sufixo: &str, valor: &mut RepeticaoDeTextura| {
                ui.horizontal(|ui| {
                    ui.label(rotulo);
                    egui::ComboBox::from_id_salt((id, sufixo))
                        .selected_text(valor.nome())
                        .show_ui(ui, |ui| {
                            for r in RepeticaoDeTextura::TODOS {
                                ui.selectable_value(valor, r, r.nome());
                            }
                        });
                });
            };
        if a.modo == ModoDeFiltragem::Personalizado {
            let filtro =
                |ui: &mut egui::Ui, rotulo: &str, sufixo: &str, valor: &mut FiltroDeTextura| {
                    ui.horizontal(|ui| {
                        ui.label(rotulo);
                        egui::ComboBox::from_id_salt((id, sufixo))
                            .selected_text(valor.nome())
                            .show_ui(ui, |ui| {
                                for f in FiltroDeTextura::TODOS {
                                    ui.selectable_value(valor, f, f.nome());
                                }
                            });
                    });
                };
            filtro(ui, "Ampliação (Mag)", "mag", &mut a.ampliacao);
            filtro(ui, "Redução (Min)", "min", &mut a.reducao);
            ui.checkbox(&mut a.mipmaps, "Mipmaps");
            if a.mipmaps {
                filtro(ui, "Filtro mipmap", "mip", &mut a.filtro_mipmap);
                ui.horizontal(|ui| {
                    ui.label("LOD mín / máx");
                    ui.add(
                        egui::DragValue::new(&mut a.lod_min)
                            .speed(0.1)
                            .range(0.0..=32.0),
                    );
                    ui.add(
                        egui::DragValue::new(&mut a.lod_max)
                            .speed(0.1)
                            .range(a.lod_min..=32.0),
                    );
                });
            }
            let pode_aniso = a.mipmaps
                && a.ampliacao == FiltroDeTextura::Linear
                && a.reducao == FiltroDeTextura::Linear
                && a.filtro_mipmap == FiltroDeTextura::Linear;
            ui.horizontal(|ui| {
                ui.label("Anisotropia");
                ui.add_enabled_ui(pode_aniso, |ui| {
                    egui::ComboBox::from_id_salt((id, "aniso"))
                        .selected_text(format!("{}x", a.anisotropia.clamp(1, 16)))
                        .show_ui(ui, |ui| {
                            for n in [1u16, 2, 4, 8, 16] {
                                ui.selectable_value(&mut a.anisotropia, n, format!("{n}x"));
                            }
                        });
                });
            });
            if !pode_aniso && a.anisotropia > 1 {
                ui.weak("Anisotropia usa 1x quando algum filtro é Nearest ou sem mipmaps.");
            }
            rep(ui, "Repetição U", "rep_u", &mut a.repeticao_u);
            rep(ui, "Repetição V", "rep_v", &mut a.repeticao_v);
        } else {
            let mut igual = a.repeticao_u;
            rep(ui, "Repetição", "rep_uv", &mut igual);
            if igual != a.repeticao_u {
                a.repeticao_u = igual;
                a.repeticao_v = igual;
            }
        }
    }
}
