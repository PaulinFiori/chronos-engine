//! Painel Desempenho (medidor/profiler): mostra FPS, tempo de quadro em
//! gráfico de barras ao vivo, tempo dos scripts, contagens da cena e memória.

use bevy_egui::egui::{self, Color32, Stroke, pos2, vec2};

use super::{
    diagnostico::{DiagnosticoVisual, ModoDiagnosticoVisual},
    tema,
};
use crate::{console::Console, projeto::Projeto, registro::Desempenho};

pub fn desenhar(
    ui: &mut egui::Ui,
    desempenho: &mut Desempenho,
    diagnostico: Option<&mut DiagnosticoVisual>,
    projeto: &Projeto,
    console: &mut Console,
) {
    let paleta = tema::paleta();

    ui.horizontal_wrapped(|ui| {
        ui.label(tema::titulo("Medidor de desempenho"));
        ui.add_space(6.0);
        let rotulo_pausa = if desempenho.pausado {
            "▶ Retomar"
        } else {
            "⏸ Pausar"
        };
        if ui.button(rotulo_pausa).clicked() {
            desempenho.pausado = !desempenho.pausado;
        }
        if ui.button("Limpar picos").clicked() {
            desempenho.limpar_picos();
        }
        if ui
            .button("Exportar CSV")
            .on_hover_text("Grava o histórico atual em desempenho.csv na pasta do projeto")
            .clicked()
        {
            let pasta = projeto.raiz.parent().unwrap_or(&projeto.raiz);
            let destino = pasta.join("desempenho.csv");
            match desempenho.exportar_csv(&destino) {
                Ok(()) => console.escrever(format!("Desempenho exportado: {}", destino.display())),
                Err(e) => console.escrever(format!("Erro ao exportar CSV: {e}")),
            }
        }
        if let Some(diag) = diagnostico {
            ui.add_space(8.0);
            ui.label("Diagnóstico visual:");
            egui::ComboBox::from_id_salt("modo_diagnostico_visual")
                .selected_text(diag.modo.nome())
                .show_ui(ui, |ui| {
                    for modo in ModoDiagnosticoVisual::TODOS {
                        ui.selectable_value(&mut diag.modo, modo, modo.nome());
                    }
                });
        }
    });

    ui.add_space(4.0);

    // Cartões com as métricas principais (diferenciando medido, GPU e estimativa).
    ui.horizontal_wrapped(|ui| {
        cartao(
            ui,
            "FPS (média)",
            &format!("{:.0}", desempenho.fps),
            cor_ms(desempenho.media_ms),
        );
        cartao(
            ui,
            "1% low FPS",
            &format!("{:.0}", desempenho.fps_1_low),
            cor_ms(desempenho.p99_ms),
        );
        cartao(
            ui,
            "Quadro (média)",
            &format!("{:.2} ms", desempenho.media_ms),
            cor_ms(desempenho.media_ms),
        );
        cartao(
            ui,
            "P95 / P99 / Pico",
            &format!(
                "{:.1} / {:.1} / {:.1} ms",
                desempenho.p95_ms, desempenho.p99_ms, desempenho.pior_ms
            ),
            cor_ms(desempenho.p99_ms),
        );
        cartao(
            ui,
            "GPU [timestamp]",
            &desempenho
                .gpu_ms
                .map_or_else(|| "N/D".into(), |v| format!("{v:.2} ms")),
            paleta.texto,
        );
        if let Some(s) = desempenho.sombras_gpu_ms {
            cartao(ui, "Sombras [GPU]", &format!("{s:.2} ms"), paleta.texto);
        }
        if let Some(p) = desempenho.pos_gpu_ms {
            cartao(ui, "Pós [GPU]", &format!("{p:.2} ms"), paleta.texto);
        }
        cartao(
            ui,
            "Scripts [CPU]",
            &format!("{:.2} ms", desempenho.scripts_ms),
            paleta.texto,
        );
        cartao(
            ui,
            "Visíveis / Culled",
            &format!(
                "{} / {}",
                desempenho.objetos_visiveis, desempenho.objetos_descartados
            ),
            paleta.texto,
        );
        cartao(
            ui,
            "Draw calls [est.]",
            &desempenho.draw_calls_estimados.to_string(),
            paleta.texto,
        );
        cartao(
            ui,
            "Triângulos / Vért.",
            &format!(
                "{} / {}",
                desempenho.triangulos_visiveis, desempenho.vertices_visiveis
            ),
            paleta.texto,
        );
        cartao(
            ui,
            "Luzes (c/ sombra)",
            &format!(
                "{} ({})",
                desempenho.luzes_ativas, desempenho.luzes_com_sombra
            ),
            paleta.texto,
        );
        cartao(
            ui,
            "Partíc. CPU / GPU",
            &format!(
                "{} / {} ({})",
                desempenho.particulas_cpu, desempenho.particulas_gpu, desempenho.emissores_ativos
            ),
            paleta.texto,
        );
        cartao(
            ui,
            "Mat. / Shaders / Img.",
            &format!(
                "{} / {} / {}",
                desempenho.materiais, desempenho.materiais_shader, desempenho.imagens
            ),
            paleta.texto,
        );
        cartao(
            ui,
            "Texturas [est.]",
            &format!("{:.1} MB", desempenho.vram_texturas_estimada_mb),
            paleta.texto,
        );
        if let Some(mb) = desempenho.memoria_mb {
            cartao(ui, "RAM [CPU]", &format!("{mb} MB"), paleta.texto);
        }
    });

    ui.add_space(6.0);

    // Gráfico dos últimos quadros (tempo em ms).
    let altura = ui.available_height().clamp(80.0, 220.0);
    let largura = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(largura, altura), egui::Sense::hover());
    let pintor = ui.painter();
    pintor.rect_filled(rect, 6.0, paleta.campo);
    pintor.rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0, paleta.borda),
        egui::StrokeKind::Inside,
    );

    let topo_ms = desempenho
        .historico
        .iter()
        .copied()
        .fold(35.0_f32, f32::max)
        .min(120.0);

    // Linhas de referência: 16,6 ms (60 FPS) e 33,3 ms (30 FPS).
    for (ms, rotulo, cor) in [
        (
            16.67_f32,
            "16.7 ms (60 FPS)",
            Color32::from_rgb(76, 175, 110),
        ),
        (
            33.33_f32,
            "33.3 ms (30 FPS)",
            Color32::from_rgb(230, 175, 65),
        ),
    ] {
        if ms <= topo_ms {
            let y = rect.bottom() - (ms / topo_ms) * (rect.height() - 10.0) - 4.0;
            pintor.line_segment(
                [pos2(rect.left() + 4.0, y), pos2(rect.right() - 4.0, y)],
                Stroke::new(1.0, cor.gamma_multiply(0.45)),
            );
            pintor.text(
                pos2(rect.right() - 6.0, y - 2.0),
                egui::Align2::RIGHT_BOTTOM,
                rotulo,
                egui::FontId::proportional(10.5),
                cor.gamma_multiply(0.85),
            );
        }
    }

    let n = desempenho.historico.len();
    if n > 0 {
        let passo_x = (rect.width() - 8.0) / (crate::registro::AMOSTRAS_DO_GRAFICO as f32);
        let base_x = rect.right() - 4.0 - n as f32 * passo_x;
        for (i, &ms) in desempenho.historico.iter().enumerate() {
            let frac = (ms / topo_ms).clamp(0.0, 1.0);
            let h = (frac * (rect.height() - 10.0)).max(1.5);
            let x = base_x + i as f32 * passo_x;
            let barra = egui::Rect::from_min_max(
                pos2(x, rect.bottom() - 4.0 - h),
                pos2(x + (passo_x - 0.8).max(1.0), rect.bottom() - 4.0),
            );
            pintor.rect_filled(barra, 1.0, cor_ms(ms));
        }
    }

    if let Some(pos) = resp.hover_pos()
        && n > 0
    {
        let passo_x = (rect.width() - 8.0) / (crate::registro::AMOSTRAS_DO_GRAFICO as f32);
        let base_x = rect.right() - 4.0 - n as f32 * passo_x;
        let idx = ((pos.x - base_x) / passo_x).floor() as isize;
        if (0..n as isize).contains(&idx) {
            let ms = desempenho.historico[idx as usize];
            let fps_local = if ms > 0.01 { 1000.0 / ms } else { 0.0 };
            resp.on_hover_text(format!("{ms:.2} ms ({fps_local:.0} FPS)"));
        }
    }
}

fn cartao(ui: &mut egui::Ui, titulo: &str, valor: &str, cor: Color32) {
    tema::cartao()
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(titulo)
                        .size(11.0)
                        .color(tema::paleta().fraco),
                );
                ui.label(egui::RichText::new(valor).size(15.0).strong().color(cor));
            });
        });
}

fn cor_ms(ms: f32) -> Color32 {
    if ms <= 16.7 {
        Color32::from_rgb(80, 195, 120)
    } else if ms <= 33.4 {
        Color32::from_rgb(235, 180, 65)
    } else {
        Color32::from_rgb(230, 85, 80)
    }
}
