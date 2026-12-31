//! Painel "Grafo de shader": os nós de `shaders/*.grafo.ron`.
//!
//! Cada mudança válida grava o `.wgsl` ao lado, então a cena e a prévia mudam
//! na hora. Um grafo com erro é guardado, mas o último `.wgsl` bom continua.

use std::path::{Path, PathBuf};

use bevy_egui::egui;

use super::{previa_material, tema};
use crate::{
    console::Console,
    projeto::{Item, Material, Projeto},
    visual::grafo::{self, Grafo, No, Tipo},
};

const LARGURA: f32 = 170.0;
const TITULO: f32 = 24.0;
const LINHA: f32 = 20.0;
const RAIO: f32 = 5.0;
const MAX_DESFAZER: usize = 100;

pub struct Editor {
    arquivo: Option<PathBuf>,
    grafo: Grafo,
    desfazer: Vec<Grafo>,
    refazer: Vec<Grafo>,
    /// O grafo antes do gesto em andamento (um arrasto é um passo só).
    antes: Option<Grafo>,
    selecionado: Option<u32>,
    puxando: Option<u32>,
    pan: egui::Vec2,
    zoom: f32,
    erro: Option<String>,
    /// Data do arquivo lido, para reler o que mudou fora.
    lido_em: Option<std::time::SystemTime>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            arquivo: None,
            grafo: Grafo::default(),
            desfazer: Vec::new(),
            refazer: Vec::new(),
            antes: None,
            selecionado: None,
            puxando: None,
            pan: egui::Vec2::ZERO,
            zoom: 1.0,
            erro: None,
            lido_em: None,
        }
    }
}

/// O que o painel pede ao editor.
#[derive(Default)]
pub struct Saida {
    /// Um `.wgsl` mudou: materiais precisam ser refeitos.
    pub mudou: bool,
}

fn data(caminho: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(caminho).and_then(|m| m.modified()).ok()
}

impl Editor {
    pub fn abrir(&mut self, caminho: &Path) -> Result<(), String> {
        let texto = std::fs::read_to_string(caminho).map_err(|e| e.to_string())?;
        let grafo = Grafo::interpretar(&texto)?;
        *self = Self {
            erro: grafo.compilar().err(),
            grafo,
            arquivo: Some(caminho.to_path_buf()),
            lido_em: data(caminho),
            ..Default::default()
        };
        Ok(())
    }

    /// Grava o grafo e, se compilar, o `.wgsl`.
    fn gravar(&mut self, console: &mut Console) -> bool {
        let Some(caminho) = self.arquivo.clone() else {
            return false;
        };
        let gravado = self.grafo.serializar().and_then(|texto| {
            std::fs::write(&caminho, texto).map_err(|e| e.to_string())?;
            crate::vigia::anotar(&caminho);
            Ok(())
        });
        if let Err(erro) = gravado {
            console.escrever(format!("Erro: {erro}"));
            return false;
        }
        self.lido_em = data(&caminho);
        match self
            .grafo
            .compilar()
            .and_then(|codigo| grafo::gravar_wgsl(&caminho, &codigo))
        {
            Ok(mudou) => {
                self.erro = None;
                mudou
            }
            Err(erro) => {
                self.erro = Some(erro);
                false
            }
        }
    }

    fn voltar(&mut self, refazendo: bool) -> bool {
        let (de, para) = if refazendo {
            (&mut self.refazer, &mut self.desfazer)
        } else {
            (&mut self.desfazer, &mut self.refazer)
        };
        let Some(grafo) = de.pop() else {
            return false;
        };
        para.push(std::mem::replace(&mut self.grafo, grafo));
        true
    }

    pub fn desenhar(
        &mut self,
        ui: &mut egui::Ui,
        projeto: &Projeto,
        previa: &mut previa_material::PreviaDeMaterial,
        console: &mut Console,
        editando: bool,
    ) -> Saida {
        let mut saida = Saida::default();
        if let Some(caminho) = self.arquivo.clone() {
            if !caminho.exists() {
                self.arquivo = None;
            } else if data(&caminho) != self.lido_em && self.antes.is_none() {
                // Mudado fora (MCP, outro editor): relê, mantendo a vista.
                let (pan, zoom) = (self.pan, self.zoom);
                if let Err(erro) = self.abrir(&caminho) {
                    self.erro = Some(erro);
                    self.lido_em = data(&caminho);
                }
                (self.pan, self.zoom) = (pan, zoom);
            }
        }

        let mut refeito = false;
        // Sem nenhum aberto, mostra o primeiro do projeto.
        let mut abrir = self
            .arquivo
            .is_none()
            .then(|| projeto.todos(Item::Grafo).into_iter().next())
            .flatten()
            .map(|relativo| projeto.raiz.join(relativo));
        ui.horizontal_wrapped(|ui| {
            let atual = self
                .arquivo
                .as_ref()
                .map_or_else(|| "Escolha um grafo".into(), |c| projeto.relativo(c));
            egui::ComboBox::from_id_salt("grafo_arquivo")
                .selected_text(atual)
                .show_ui(ui, |ui| {
                    for relativo in projeto.todos(Item::Grafo) {
                        if ui.selectable_label(false, &relativo).clicked() {
                            abrir = Some(projeto.raiz.join(relativo));
                        }
                    }
                });
            if ui
                .add_enabled(editando, egui::Button::new("Novo grafo"))
                .clicked()
            {
                let pasta = projeto.raiz.join("shaders");
                let _ = std::fs::create_dir_all(&pasta);
                let livre = (1..)
                    .map(|n| format!("grafo_{n}"))
                    .find(|nome| {
                        !pasta.join(format!("{nome}{}", grafo::SUFIXO)).exists()
                            && !pasta.join(format!("{nome}.wgsl")).exists()
                    })
                    .unwrap_or_default();
                match projeto.criar(&pasta, Item::Grafo, &livre) {
                    Ok(caminho) => abrir = Some(caminho),
                    Err(erro) => console.escrever(format!("Erro: {erro}")),
                }
            }
            if self.arquivo.is_none() {
                return;
            }
            ui.separator();
            if ui
                .add_enabled(
                    editando && !self.desfazer.is_empty(),
                    egui::Button::new("Desfazer"),
                )
                .clicked()
            {
                refeito |= self.voltar(false);
            }
            if ui
                .add_enabled(
                    editando && !self.refazer.is_empty(),
                    egui::Button::new("Refazer"),
                )
                .clicked()
            {
                refeito |= self.voltar(true);
            }
            if ui.button("Centralizar").clicked() {
                (self.pan, self.zoom) = (egui::Vec2::ZERO, 1.0);
            }
            if ui
                .add_enabled(editando, egui::Button::new("Converter para WGSL editável"))
                .on_hover_text("O .wgsl passa a ser seu e o grafo vai para a .lixeira.")
                .clicked()
            {
                self.converter(projeto, console);
            }
        });
        if let Some(caminho) = abrir {
            if let Err(erro) = self.abrir(&caminho) {
                console.escrever(format!("Erro: {erro}"));
            } else {
                saida.mudou |= self.gravar(console);
            }
        }
        let Some(arquivo) = self.arquivo.clone() else {
            ui.weak("Crie um grafo ou abra um .grafo.ron no painel Projeto.");
            return saida;
        };
        match &self.erro {
            Some(erro) => ui.colored_label(tema::paleta().perigo, erro),
            None => ui.colored_label(
                tema::paleta().sucesso,
                "Sem erros. Botão direito no fundo acrescenta nós.",
            ),
        };

        let antes_do_quadro = self.grafo.clone();
        egui::Panel::right("grafo_lado")
            .default_size(230.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_enabled_ui(editando, |ui| self.propriedades(ui));
                    ui.separator();
                    if let Some(wgsl) = grafo::wgsl_do_grafo(&arquivo).filter(|w| w.exists()) {
                        let material = Material {
                            cor: (220, 220, 220),
                            shader: projeto.relativo(&wgsl),
                            ..Default::default()
                        };
                        previa_material::widget(ui, previa, material);
                    }
                });
            });
        self.tela(ui, editando);

        // Um gesto contínuo (arrastar) vira um passo só, gravado ao soltar.
        if self.grafo != antes_do_quadro && self.antes.is_none() {
            self.antes = Some(antes_do_quadro);
        }
        if ui.input(|i| !i.pointer.any_down()) {
            if let Some(antes) = self.antes.take()
                && antes != self.grafo
            {
                self.desfazer.push(antes);
                if self.desfazer.len() > MAX_DESFAZER {
                    self.desfazer.remove(0);
                }
                self.refazer.clear();
                saida.mudou |= self.gravar(console);
            }
        }
        if refeito {
            saida.mudou |= self.gravar(console);
        }
        saida
    }

    fn converter(&mut self, projeto: &Projeto, console: &mut Console) {
        let Some(caminho) = self.arquivo.clone() else {
            return;
        };
        let resultado = self.grafo.compilar().and_then(|codigo| {
            grafo::gravar_wgsl(&caminho, &codigo)?;
            let destino = grafo::wgsl_do_grafo(&caminho).ok_or("nome inesperado")?;
            let livre = codigo.replacen(&format!("{}\n", grafo::CABECALHO), "", 1);
            projeto.excluir(&caminho)?;
            std::fs::write(&destino, livre).map_err(|e| e.to_string())?;
            crate::vigia::anotar(&destino);
            Ok(destino)
        });
        match resultado {
            Ok(destino) => {
                console.escrever(format!(
                    "{} agora é um shader comum; o grafo foi para a .lixeira.",
                    projeto.relativo(&destino)
                ));
                *self = Self::default();
            }
            Err(erro) => console.escrever(format!("Erro: {erro}")),
        }
    }

    /// Os valores do nó selecionado.
    fn propriedades(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.selecionado else {
            ui.weak("Clique num nó para ver os valores dele.");
            return;
        };
        let Some(indice) = self.grafo.nos.iter().position(|n| n.id == id) else {
            self.selecionado = None;
            return;
        };
        let no = &mut self.grafo.nos[indice].no;
        ui.strong(no.nome());
        let numero = |ui: &mut egui::Ui, rotulo: &str, v: &mut f32| {
            ui.horizontal(|ui| {
                ui.label(rotulo);
                ui.add(egui::DragValue::new(v).speed(0.01));
            });
        };
        match no {
            No::Numero(v) => numero(ui, "Valor", v),
            No::Vetor2(x, y) => {
                numero(ui, "X", x);
                numero(ui, "Y", y);
            }
            No::Vetor3(x, y, z) => {
                numero(ui, "X", x);
                numero(ui, "Y", y);
                numero(ui, "Z", z);
            }
            No::Cor(r, g, b, a) => {
                let mut cor = [*r, *g, *b, *a];
                if ui.color_edit_button_srgba_unmultiplied(&mut cor).changed() {
                    [*r, *g, *b, *a] = cor;
                }
            }
            No::Parametro {
                nome,
                padrao,
                minimo,
                maximo,
            } => {
                ui.horizontal(|ui| {
                    ui.label("Nome");
                    ui.text_edit_singleline(nome);
                });
                numero(ui, "Padrão", padrao);
                numero(ui, "Mínimo", minimo);
                numero(ui, "Máximo", maximo);
            }
            No::ParametroDeCor { nome, padrao } => {
                ui.horizontal(|ui| {
                    ui.label("Nome");
                    ui.text_edit_singleline(nome);
                });
                let mut cor = [padrao.0, padrao.1, padrao.2];
                if ui.color_edit_button_srgb(&mut cor).changed() {
                    *padrao = (cor[0], cor[1], cor[2]);
                }
            }
            _ => {
                ui.weak("Este nó não tem valores.");
            }
        }
        let portas = no.entradas();
        let ligadas: Vec<usize> = self
            .grafo
            .ligacoes
            .iter()
            .filter(|l| l.para == id)
            .map(|l| l.entrada)
            .collect();
        for i in ligadas {
            if ui.button(format!("Desligar {}", portas[i].nome)).clicked() {
                self.grafo.desligar(id, i);
            }
        }
        if ui.button("Excluir nó").clicked() {
            self.grafo.remover(id);
            self.selecionado = None;
        }
    }

    /// O desenho dos nós, com arrastar, ligar, mover e aproximar.
    fn tela(&mut self, ui: &mut egui::Ui, editando: bool) {
        let area = ui.available_rect_before_wrap();
        let fundo = ui.allocate_rect(area, egui::Sense::click_and_drag());
        let pintor = ui.painter_at(area);
        let p = tema::paleta();
        pintor.rect_filled(area, 0.0, p.janela);

        if let Some(onde) = fundo.hover_pos() {
            let (roda, pinca) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let fator = (pinca * (roda * 0.0015).exp()).clamp(0.5, 2.0);
            if (fator - 1.0).abs() > 1e-4 {
                let novo = (self.zoom * fator).clamp(0.35, 2.0);
                // Aproxima em volta do cursor.
                let fixo = (onde - area.min - self.pan) / self.zoom;
                self.pan = onde - area.min - fixo * novo;
                self.zoom = novo;
            }
        }
        if fundo.dragged() {
            self.pan += fundo.drag_delta();
        }
        if fundo.clicked() {
            self.selecionado = None;
        }

        let (zoom, origem) = (self.zoom, area.min + self.pan);
        let na_tela = |lugar: (f32, f32)| origem + egui::vec2(lugar.0, lugar.1) * zoom;
        let clicou_direito = fundo
            .secondary_clicked()
            .then(|| fundo.interact_pointer_pos())
            .flatten();
        let memoria = egui::Id::new("grafo_novo_no");
        if let Some(onde) = clicou_direito {
            ui.data_mut(|d| d.insert_temp(memoria, ((onde - origem) / zoom).to_pos2()));
        }
        if editando {
            fundo.context_menu(|ui| {
                let onde: egui::Pos2 = ui
                    .data(|d| d.get_temp(memoria))
                    .unwrap_or(egui::pos2(40.0, 40.0));
                for (grupo, nos) in No::catalogo() {
                    ui.menu_button(grupo, |ui| {
                        for no in nos {
                            if ui.button(no.nome()).clicked() {
                                self.selecionado =
                                    Some(self.grafo.acrescentar(no, (onde.x, onde.y)));
                                ui.close();
                            }
                        }
                    });
                }
            });
        }

        let entrada = |lugar: (f32, f32), i: usize| {
            na_tela(lugar) + egui::vec2(0.0, TITULO + LINHA * (i as f32 + 0.5)) * zoom
        };
        let saida = |lugar: (f32, f32)| na_tela(lugar) + egui::vec2(LARGURA, TITULO * 0.5) * zoom;
        let fio = |a: egui::Pos2, b: egui::Pos2, cor: egui::Color32| {
            let dx = ((b.x - a.x).abs() * 0.5).max(30.0 * zoom);
            pintor.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [a, a + egui::vec2(dx, 0.0), b - egui::vec2(dx, 0.0), b],
                false,
                egui::Color32::TRANSPARENT,
                egui::Stroke::new(2.0 * zoom, cor),
            ));
        };
        for l in &self.grafo.ligacoes {
            if let (Some(de), Some(para)) = (self.grafo.no(l.de), self.grafo.no(l.para)) {
                fio(saida(de.lugar), entrada(para.lugar, l.entrada), p.destaque);
            }
        }

        let fonte = tema::fonte_forte(12.0 * zoom);
        let pequena = egui::FontId::proportional(11.0 * zoom);
        let mut ligar = None;
        let soltou = ui
            .input(|i| i.pointer.any_released().then(|| i.pointer.interact_pos()))
            .flatten();
        let mut mover = None;
        for n in &self.grafo.nos {
            let portas = n.no.entradas();
            let altura = TITULO + LINHA * portas.len().max(1) as f32;
            let caixa =
                egui::Rect::from_min_size(na_tela(n.lugar), egui::vec2(LARGURA, altura) * zoom);
            let id = egui::Id::new(("grafo_no", n.id));
            let resposta = ui.interact(caixa.intersect(area), id, egui::Sense::click_and_drag());
            if resposta.clicked() || resposta.drag_started() {
                self.selecionado = Some(n.id);
            }
            if resposta.dragged() && editando {
                mover = Some((n.id, resposta.drag_delta() / zoom));
            }
            let marcado = self.selecionado == Some(n.id);
            pintor.rect(
                caixa,
                6.0 * zoom,
                p.fundo,
                egui::Stroke::new(
                    if marcado { 2.0 } else { 1.0 },
                    if marcado { p.destaque } else { p.borda },
                ),
                egui::StrokeKind::Outside,
            );
            let titulo = match &n.no {
                No::Numero(v) => format!("{}: {v}", n.no.nome()),
                No::Parametro { nome, .. } | No::ParametroDeCor { nome, .. } => {
                    format!("Parâmetro: {nome}")
                }
                _ => n.no.nome().to_string(),
            };
            pintor.text(
                caixa.min + egui::vec2(8.0, TITULO * 0.5) * zoom,
                egui::Align2::LEFT_CENTER,
                titulo,
                fonte.clone(),
                p.titulo,
            );
            if let No::Cor(r, g, b, _) = n.no {
                pintor.rect_filled(
                    egui::Rect::from_min_size(
                        caixa.min + egui::vec2(8.0, TITULO + 3.0) * zoom,
                        egui::vec2(LARGURA - 16.0, LINHA - 6.0) * zoom,
                    ),
                    3.0,
                    egui::Color32::from_rgb(r, g, b),
                );
            }
            for (i, porta) in portas.iter().enumerate() {
                let onde = entrada(n.lugar, i);
                pintor.circle(
                    onde,
                    RAIO * zoom,
                    p.botao,
                    egui::Stroke::new(1.0, p.destaque),
                );
                pintor.text(
                    onde + egui::vec2(10.0 * zoom, 0.0),
                    egui::Align2::LEFT_CENTER,
                    porta.nome,
                    pequena.clone(),
                    p.fraco,
                );
                let alvo = egui::Rect::from_center_size(onde, egui::Vec2::splat(LINHA * zoom));
                if editando && let Some(de) = self.puxando {
                    if soltou.is_some_and(|s| alvo.contains(s)) {
                        ligar = Some((de, n.id, i));
                    }
                }
            }
            if !n.no.eh_saida() {
                let onde = saida(n.lugar);
                pintor.circle_filled(onde, RAIO * zoom, p.destaque);
                let alvo = egui::Rect::from_center_size(onde, egui::Vec2::splat(18.0 * zoom));
                let porta =
                    ui.interact(alvo.intersect(area), id.with("saida"), egui::Sense::drag());
                if editando && porta.drag_started() {
                    self.puxando = Some(n.id);
                }
            }
        }
        if let Some((id, delta)) = mover
            && let Some(n) = self.grafo.nos.iter_mut().find(|n| n.id == id)
        {
            n.lugar = (n.lugar.0 + delta.x, n.lugar.1 + delta.y);
        }
        if let Some(de) = self.puxando
            && let Some(no) = self.grafo.no(de)
            && let Some(ponteiro) = ui.input(|i| i.pointer.interact_pos())
        {
            fio(saida(no.lugar), ponteiro, p.fraco);
        }
        if let Some((de, para, indice)) = ligar
            && let Err(erro) = self.grafo.ligar(de, para, indice)
        {
            self.erro = Some(erro);
        }
        if ui.input(|i| !i.pointer.any_down()) {
            self.puxando = None;
        }
        // Os tipos, para quem estiver começando.
        pintor.text(
            area.left_bottom() + egui::vec2(8.0, -8.0),
            egui::Align2::LEFT_BOTTOM,
            format!(
                "Fios: {}, {}, {} e {}",
                Tipo::Num.nome(),
                Tipo::Vetor2.nome(),
                Tipo::Vetor3.nome(),
                Tipo::Vetor4.nome()
            ),
            egui::FontId::proportional(11.0),
            p.fraco,
        );
    }
}
