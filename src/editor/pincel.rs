//! Pincéis do Terreno e da Vegetação: os controles deles no Inspetor, o
//! arrasto na vista da cena e a gravação dos arquivos, com desfazer.

use bevy::{ecs::system::SystemParam, prelude::*};
use bevy_egui::egui;

use super::{
    Objetos,
    alcas::Frente,
    historico::{Historico, Troca},
    inspetor::{escolher, secao},
    inspetor_visual::{barra, cor},
};
use crate::{
    cena::{Instantaneo, Tipo},
    console::Console,
    guardados::Dados,
    luz::Luz,
    projeto::{Item, Projeto},
    terreno::{CAMADAS, Camada, Pincel as Relevar, RESOLUCOES, Relevo, Relevos},
    vegetacao::{Especie, Forma, Plantio, Plantios, Sorte},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Modo {
    #[default]
    Nenhum,
    Elevar,
    Baixar,
    Suavizar,
    Nivelar,
    Pintar,
    Plantar,
    Arrancar,
    /// Coloca cópias de um prefab como objetos de verdade.
    Prefab,
}

impl Modo {
    fn do_terreno(self) -> bool {
        matches!(
            self,
            Self::Elevar | Self::Baixar | Self::Suavizar | Self::Nivelar | Self::Pintar
        )
    }

    fn da_vegetacao(self) -> bool {
        matches!(self, Self::Plantar | Self::Arrancar)
    }

    /// Se o modo pinta o objeto selecionado deste tipo.
    pub fn serve(self, tipo: &Tipo) -> bool {
        match tipo {
            Tipo::Terreno { .. } => self.do_terreno() || self == Self::Prefab,
            Tipo::Vegetacao { .. } => self.da_vegetacao() || self == Self::Prefab,
            _ => false,
        }
    }
}

/// Uma cópia de prefab a colocar.
pub struct Colocar {
    pub prefab: String,
    pub onde: Vec3,
    /// Giro em volta da vertical, em graus.
    pub giro: f32,
}

#[derive(Resource)]
pub struct Pincel {
    pub modo: Modo,
    pub raio: f32,
    /// Metros por segundo ao elevar e baixar; nos outros, quanto do alvo.
    forca: f32,
    camada: usize,
    nivel: f32,
    /// Espécies desmarcadas não são plantadas.
    fora: Vec<usize>,
    /// Mudas por metro quadrado.
    densidade: f32,
    prefab: String,
    /// Distância entre duas cópias num arrasto.
    espacamento: f32,
    girar: bool,
    /// Onde o pincel está, no mundo.
    pub mira: Option<Vec3>,
    ultimo: Option<Vec3>,
    pub colocar: Vec<Colocar>,
    /// Arquivos mudados e ainda não gravados.
    pendentes: Vec<String>,
    semente: u32,
    /// Ajustes do "Gerar relevo".
    altura_dos_morros: f32,
    largura_dos_morros: f32,
}

impl Pincel {
    /// `CHRONOS_PINCEL=elevar` já escolhe o modo, para as capturas de tela.
    fn do_ambiente() -> Modo {
        match std::env::var("CHRONOS_PINCEL").as_deref() {
            Ok("elevar") => Modo::Elevar,
            Ok("pintar") => Modo::Pintar,
            Ok("plantar") => Modo::Plantar,
            Ok("objetos") => Modo::Prefab,
            _ => Modo::Nenhum,
        }
    }
}

impl Default for Pincel {
    fn default() -> Self {
        Self {
            modo: Self::do_ambiente(),
            raio: 4.0,
            forca: 3.0,
            camada: 0,
            nivel: 0.0,
            fora: Vec::new(),
            densidade: 1.0,
            prefab: String::new(),
            espacamento: 3.0,
            girar: true,
            mira: None,
            ultimo: None,
            colocar: Vec::new(),
            pendentes: Vec::new(),
            semente: 1,
            altura_dos_morros: 6.0,
            largura_dos_morros: 24.0,
        }
    }
}

/// O que os pincéis leem e mudam.
#[derive(SystemParam)]
pub struct Pintura<'w> {
    pub pincel: ResMut<'w, Pincel>,
    pub relevos: Res<'w, Relevos>,
    pub plantios: Res<'w, Plantios>,
    pub luz: ResMut<'w, Luz>,
}

fn mundo_para_local(transform: &Transform, ponto: Vec3) -> Vec3 {
    transform.compute_affine().inverse().transform_point3(ponto)
}

/// Onde o raio toca o terreno mais próximo dos objetos da cena.
pub fn no_terreno(
    objetos: &Objetos,
    relevos: &Relevos,
    projeto: &Projeto,
    raio: Ray3d,
) -> Option<(Entity, Vec3)> {
    objetos
        .iter()
        .filter_map(|item| {
            let Tipo::Terreno { arquivo } = item.4 else {
                return None;
            };
            let (relevo, _) = relevos.obter(&projeto.raiz, arquivo)?;
            let inverso = item.3.compute_affine().inverse();
            let local = relevo.atingir(
                inverso.transform_point3(raio.origin),
                inverso.transform_vector3(*raio.direction),
            )?;
            Some((item.0, item.3.transform_point(local)))
        })
        .min_by(|a, b| {
            let d = |p: Vec3| p.distance_squared(raio.origin);
            d(a.1).total_cmp(&d(b.1))
        })
}

impl Pintura<'_> {
    /// O pincel está em uso sobre o objeto principal da seleção?
    pub fn ativo(&self, objetos: &Objetos, principal: Option<Entity>) -> bool {
        principal
            .and_then(|e| objetos.get(e).ok())
            .is_some_and(|o| self.pincel.modo.serve(o.4))
    }

    /// Onde o mouse aponta: no terreno, ou num plano na altura do objeto.
    pub fn apontar(
        &self,
        objetos: &Objetos,
        principal: Entity,
        projeto: &Projeto,
        raio: Ray3d,
    ) -> Option<Vec3> {
        if let Some((_, ponto)) = no_terreno(objetos, &self.relevos, projeto, raio) {
            return Some(ponto);
        }
        let altura = objetos.get(principal).ok()?.3.translation.y;
        let plano = InfinitePlane3d::new(Vec3::Y);
        let distancia = raio.intersect_plane(Vec3::Y * altura, plano)?;
        (distancia < 500.0).then(|| raio.get_point(distancia))
    }

    /// Um quadro com o botão apertado sobre a vista.
    pub fn aplicar(
        &mut self,
        objetos: &Objetos,
        principal: Entity,
        projeto: &Projeto,
        ponto: Vec3,
        dt: f32,
        inverter: bool,
    ) {
        let Ok(item) = objetos.get(principal) else {
            return;
        };
        let (transform, tipo) = (item.3, item.4);
        let modo = self.pincel.modo;
        if modo == Modo::Prefab {
            let longe = self
                .pincel
                .ultimo
                .is_none_or(|u| u.distance(ponto) >= self.pincel.espacamento);
            if longe && !self.pincel.prefab.is_empty() {
                self.pincel.ultimo = Some(ponto);
                self.pincel.semente += 1;
                let giro = if self.pincel.girar {
                    Sorte::nova(self.pincel.semente).proximo() * 360.0
                } else {
                    0.0
                };
                let prefab = self.pincel.prefab.clone();
                self.pincel.colocar.push(Colocar {
                    prefab,
                    onde: ponto,
                    giro,
                });
            }
            return;
        }
        match tipo {
            Tipo::Terreno { arquivo } => {
                let Some((relevo, _)) = self.relevos.obter(&projeto.raiz, arquivo) else {
                    return;
                };
                let local = mundo_para_local(transform, ponto);
                let escala = transform.scale.x.abs().max(0.001);
                let forca = self.pincel.forca * dt;
                // Shift faz o contrário: cava onde elevaria.
                let (pincel, forca) = match modo {
                    Modo::Elevar if inverter => (Relevar::Baixar, forca),
                    Modo::Baixar if inverter => (Relevar::Elevar, forca),
                    Modo::Elevar => (Relevar::Elevar, forca),
                    Modo::Baixar => (Relevar::Baixar, forca),
                    Modo::Suavizar => (Relevar::Suavizar, forca * 2.0),
                    Modo::Nivelar => (Relevar::Nivelar(self.pincel.nivel), forca),
                    Modo::Pintar => (Relevar::Pintar(self.pincel.camada), forca * 2.0),
                    _ => return,
                };
                let mut novo = (*relevo).clone();
                novo.pincelar(
                    pincel,
                    Vec2::new(local.x, local.z),
                    self.pincel.raio / escala,
                    forca,
                );
                self.relevos.definir(arquivo, novo);
                self.marcar(arquivo);
            }
            Tipo::Vegetacao { arquivo } => {
                let Some((plantio, _)) = self.plantios.obter(&projeto.raiz, arquivo) else {
                    return;
                };
                // Uma pincelada a cada passo do tamanho do pincel.
                let perto = self
                    .pincel
                    .ultimo
                    .is_some_and(|u| u.distance(ponto) < self.pincel.raio * 0.25);
                if perto {
                    return;
                }
                self.pincel.ultimo = Some(ponto);
                self.pincel.semente += 1;
                let mut novo = (*plantio).clone();
                let local = mundo_para_local(transform, ponto);
                let centro = Vec2::new(local.x, local.z);
                let mudou = if modo == Modo::Arrancar || inverter {
                    novo.arrancar(centro, self.pincel.raio)
                } else {
                    let especies: Vec<usize> = (0..novo.especies.len())
                        .filter(|i| !self.pincel.fora.contains(i))
                        .collect();
                    let relevos = &self.relevos;
                    let chao = |p: Vec2| {
                        let origem = transform.transform_point(Vec3::new(p.x, 0.0, p.y));
                        let raio = Ray3d::new(origem.with_y(10_000.0), Dir3::NEG_Y);
                        let y = no_terreno(objetos, relevos, projeto, raio)
                            .map_or(ponto.y, |(_, toque)| toque.y);
                        Some(mundo_para_local(transform, origem.with_y(y)).y)
                    };
                    novo.plantar(
                        &especies,
                        centro,
                        self.pincel.raio,
                        self.pincel.densidade,
                        self.pincel.semente,
                        chao,
                    )
                };
                if mudou > 0 {
                    self.plantios.definir(arquivo, novo);
                    self.marcar(arquivo);
                }
            }
            _ => {}
        }
    }

    pub fn soltar(&mut self) {
        self.pincel.ultimo = None;
    }

    fn marcar(&mut self, arquivo: &str) {
        if !self.pincel.pendentes.iter().any(|p| p == arquivo) {
            self.pincel.pendentes.push(arquivo.to_string());
        }
    }

    /// Ao soltar o mouse: grava o que mudou, como um passo do desfazer.
    pub fn gravar(
        &mut self,
        projeto: &Projeto,
        retrato: &Instantaneo,
        historico: &mut Historico,
        console: &mut Console,
    ) {
        if self.pincel.pendentes.is_empty() {
            return;
        }
        let mut trocas = Vec::new();
        for arquivo in std::mem::take(&mut self.pincel.pendentes) {
            let gravado = if self.relevos.obter(&projeto.raiz, &arquivo).is_some() {
                self.relevos.gravar(&projeto.raiz, &arquivo)
            } else {
                self.plantios.gravar(&projeto.raiz, &arquivo)
            };
            match gravado {
                Ok(Some((antes, depois))) => trocas.push(Troca {
                    caminho: arquivo,
                    antes,
                    depois: Some(depois),
                }),
                Ok(None) => {}
                Err(erro) => console.escrever(format!("Erro: {arquivo}: {erro}")),
            }
        }
        historico.registrar(retrato.clone(), trocas);
    }

    /// Os controles do objeto selecionado, no Inspetor.
    pub fn inspetor(&mut self, ui: &mut egui::Ui, tipo: &Tipo, projeto: &Projeto) {
        match tipo {
            // A luz é da cena inteira: fica com o céu e a neblina, na câmera.
            Tipo::Camera => super::inspetor_visual::luz_assada(ui, &mut self.luz),
            Tipo::Terreno { arquivo } => {
                let Some((relevo, _)) = self.relevos.obter(&projeto.raiz, arquivo) else {
                    ui.weak(format!("Não foi possível ler {arquivo}."));
                    return;
                };
                let mut novo = (*relevo).clone();
                self.terreno(ui, &mut novo, projeto);
                if novo != *relevo {
                    self.relevos.definir(arquivo, novo);
                    self.marcar(arquivo);
                }
            }
            Tipo::Vegetacao { arquivo } => {
                let Some((plantio, _)) = self.plantios.obter(&projeto.raiz, arquivo) else {
                    ui.weak(format!("Não foi possível ler {arquivo}."));
                    return;
                };
                let mut novo = (*plantio).clone();
                self.vegetacao(ui, &mut novo, projeto);
                if novo != *plantio {
                    self.plantios.definir(arquivo, novo);
                    self.marcar(arquivo);
                }
            }
            _ => {}
        }
    }

    /// Botões que ligam e desligam um modo.
    fn modos(&mut self, ui: &mut egui::Ui, modos: &[(Modo, &str)]) {
        ui.horizontal_wrapped(|ui| {
            for &(modo, nome) in modos {
                if ui
                    .selectable_label(self.pincel.modo == modo, nome)
                    .clicked()
                {
                    self.pincel.modo = if self.pincel.modo == modo {
                        Modo::Nenhum
                    } else {
                        modo
                    };
                }
            }
        });
    }

    fn prefabs(&mut self, ui: &mut egui::Ui, projeto: &Projeto) {
        let atual = (!self.pincel.prefab.is_empty()).then(|| self.pincel.prefab.clone());
        ui.horizontal(|ui| {
            ui.label("Prefab");
            let opcoes = projeto.todos(Item::Prefab);
            if let Some(novo) = escolher(ui, "pincel_prefab", atual, opcoes, false) {
                self.pincel.prefab = novo.unwrap_or_default();
            }
        });
        barra(ui, "Espaço (m)", &mut self.pincel.espacamento, 0.5..=30.0);
        ui.checkbox(&mut self.pincel.girar, "Sortear o giro");
    }

    fn terreno(&mut self, ui: &mut egui::Ui, relevo: &mut Relevo, projeto: &Projeto) {
        secao(ui, "Pincel", |ui| {
            self.modos(
                ui,
                &[
                    (Modo::Elevar, "Elevar"),
                    (Modo::Baixar, "Baixar"),
                    (Modo::Suavizar, "Suavizar"),
                    (Modo::Nivelar, "Nivelar"),
                    (Modo::Pintar, "Pintar"),
                    (Modo::Prefab, "Objetos"),
                ],
            );
            if self.pincel.modo == Modo::Nenhum {
                ui.weak("Escolha um modo e arraste na vista da cena.");
                return;
            }
            barra(ui, "Raio (m)", &mut self.pincel.raio, 0.5..=50.0);
            if self.pincel.modo == Modo::Prefab {
                self.prefabs(ui, projeto);
                return;
            }
            barra(ui, "Força", &mut self.pincel.forca, 0.1..=20.0);
            match self.pincel.modo {
                Modo::Elevar | Modo::Baixar => {
                    ui.weak("Shift faz o contrário.");
                }
                Modo::Nivelar => barra(ui, "Altura (m)", &mut self.pincel.nivel, -50.0..=50.0),
                Modo::Pintar => {
                    ui.horizontal(|ui| {
                        ui.label("Camada");
                        for i in 0..relevo.camadas.len() {
                            let nome = format!("{}", i + 1);
                            ui.selectable_value(&mut self.pincel.camada, i, nome);
                        }
                    });
                }
                _ => {}
            }
        });
        secao(ui, "Terreno", |ui| {
            barra(ui, "Lado (m)", &mut relevo.tamanho, 8.0..=512.0);
            ui.horizontal(|ui| {
                ui.label("Vértices por lado");
                let mut resolucao = relevo.resolucao;
                egui::ComboBox::from_id_salt("resolucao_do_terreno")
                    .selected_text(resolucao.to_string())
                    .show_ui(ui, |ui| {
                        for r in RESOLUCOES {
                            ui.selectable_value(&mut resolucao, r, r.to_string());
                        }
                    });
                if resolucao != relevo.resolucao {
                    relevo.redimensionar(resolucao);
                }
            });
            ui.separator();
            barra(
                ui,
                "Altura dos morros",
                &mut self.pincel.altura_dos_morros,
                0.0..=40.0,
            );
            barra(
                ui,
                "Largura dos morros",
                &mut self.pincel.largura_dos_morros,
                4.0..=128.0,
            );
            if ui
                .button("Gerar relevo")
                .on_hover_text("Troca o relevo inteiro; Ctrl+Z desfaz")
                .clicked()
            {
                self.pincel.semente += 1;
                relevo.gerar(
                    self.pincel.semente,
                    self.pincel.altura_dos_morros,
                    self.pincel.largura_dos_morros,
                );
            }
        });
        secao(ui, "Camadas", |ui| {
            let imagens = projeto.todos(Item::Imagem);
            let mut tirar = None;
            for (i, camada) in relevo.camadas.iter_mut().enumerate() {
                ui.strong(format!("Camada {}", i + 1));
                ui.horizontal(|ui| {
                    ui.label("Textura");
                    let atual = (!camada.textura.is_empty()).then(|| camada.textura.clone());
                    let id = format!("camada_{i}");
                    if let Some(novo) = escolher(ui, &id, atual, imagens.clone(), false) {
                        camada.textura = novo.unwrap_or_default();
                    }
                });
                cor(ui, "Cor", &mut camada.cor);
                barra(ui, "Metros por repetição", &mut camada.metros, 0.5..=64.0);
                if ui.small_button("Remover").clicked() {
                    tirar = Some(i);
                }
            }
            if let Some(i) = tirar {
                relevo.camadas.remove(i);
            }
            if relevo.camadas.len() < CAMADAS && ui.button("+ Camada").clicked() {
                relevo.camadas.push(Camada::default());
            }
        });
    }

    fn vegetacao(&mut self, ui: &mut egui::Ui, plantio: &mut Plantio, projeto: &Projeto) {
        secao(ui, "Pincel", |ui| {
            self.modos(
                ui,
                &[
                    (Modo::Plantar, "Plantar"),
                    (Modo::Arrancar, "Arrancar"),
                    (Modo::Prefab, "Objetos"),
                ],
            );
            ui.weak(format!("{} mudas", plantio.mudas.len()));
            if self.pincel.modo == Modo::Nenhum {
                ui.weak("Escolha um modo e arraste na vista da cena.");
                return;
            }
            barra(ui, "Raio (m)", &mut self.pincel.raio, 0.5..=50.0);
            match self.pincel.modo {
                Modo::Plantar => {
                    barra(ui, "Mudas por m²", &mut self.pincel.densidade, 0.01..=8.0);
                    ui.weak("Shift arranca.");
                }
                Modo::Prefab => self.prefabs(ui, projeto),
                _ => {}
            }
        });
        secao(ui, "Espécies", |ui| {
            let modelos = projeto.todos(Item::Modelo);
            let materiais = projeto.todos(Item::Material);
            let mut tirar = None;
            for (i, especie) in plantio.especies.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    let mut plantar = !self.pincel.fora.contains(&i);
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(&mut plantar, "")
                            .on_hover_text("Plantar")
                            .changed()
                        {
                            if plantar {
                                self.pincel.fora.retain(|&n| n != i);
                            } else {
                                self.pincel.fora.push(i);
                            }
                        }
                        ui.add(egui::TextEdit::singleline(&mut especie.nome).desired_width(120.0));
                        if ui.small_button("Remover").clicked() {
                            tirar = Some(i);
                        }
                    });
                    egui::CollapsingHeader::new("Aparência").show(ui, |ui| {
                        editar_especie(ui, especie, &modelos, &materiais);
                    });
                });
            }
            if let Some(i) = tirar {
                plantio.especies.remove(i);
                // As mudas dela saem, e as das seguintes mudam de número.
                plantio.mudas.retain(|m| m.0 as usize != i);
                for muda in &mut plantio.mudas {
                    if muda.0 as usize > i {
                        muda.0 -= 1;
                    }
                }
                self.pincel.fora.clear();
            }
            if plantio.especies.len() < 64 && ui.button("+ Espécie").clicked() {
                plantio.especies.push(Especie::default());
            }
        });
    }
}

fn editar_especie(ui: &mut egui::Ui, e: &mut Especie, modelos: &[String], materiais: &[String]) {
    ui.horizontal(|ui| {
        ui.label("Modelo");
        let atual = (!e.modelo.is_empty()).then(|| e.modelo.clone());
        if let Some(novo) = escolher(ui, "modelo", atual, modelos.to_vec(), false) {
            e.modelo = novo.unwrap_or_default();
        }
    });
    if e.modelo.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for (forma, nome) in [
                (Forma::Placas, "Placas"),
                (Forma::Cone, "Cone"),
                (Forma::Caixa, "Caixa"),
                (Forma::Esfera, "Esfera"),
                (Forma::Cilindro, "Cilindro"),
            ] {
                ui.selectable_value(&mut e.forma, forma, nome);
            }
        });
        barra(ui, "Largura", &mut e.tamanho.0, 0.05..=10.0);
        barra(ui, "Altura", &mut e.tamanho.1, 0.05..=20.0);
        cor(ui, "Cor", &mut e.cor);
        ui.horizontal(|ui| {
            ui.label("Material");
            let atual = (!e.material.is_empty()).then(|| e.material.clone());
            if let Some(novo) = escolher(ui, "material", atual, materiais.to_vec(), false) {
                e.material = novo.unwrap_or_default();
            }
        });
    } else {
        barra(ui, "Altura do tronco", &mut e.tamanho.1, 0.05..=20.0);
    }
    barra(ui, "Menor escala", &mut e.escala.0, 0.1..=5.0);
    barra(ui, "Maior escala", &mut e.escala.1, 0.1..=5.0);
    e.escala.1 = e.escala.1.max(e.escala.0);
    barra(ui, "Raio do tronco", &mut e.colisor, 0.0..=3.0);
    barra(ui, "Desenhar até (m)", &mut e.distancia, 0.0..=500.0);
    ui.checkbox(&mut e.sombra, "Faz sombra");
}

/// Cria o arquivo de um Terreno ou de uma Vegetação recém-postos na cena.
pub fn criar_arquivos(mut objetos: Query<&mut Tipo, Changed<Tipo>>, projeto: Res<Projeto>) {
    for mut tipo in &mut objetos {
        let (pasta, nome, conteudo) = match &*tipo {
            Tipo::Terreno { arquivo } if arquivo.is_empty() => {
                ("terrenos", "terreno", Relevo::novo(64.0, 129).texto())
            }
            Tipo::Vegetacao { arquivo } if arquivo.is_empty() => (
                "vegetacao",
                "vegetacao",
                Plantio {
                    especies: vec![Especie::default()],
                    mudas: Vec::new(),
                }
                .texto(),
            ),
            _ => continue,
        };
        let novo = (1..)
            .map(|n| match n {
                1 => format!("{pasta}/{nome}.ron"),
                n => format!("{pasta}/{nome} {n}.ron"),
            })
            .find(|c| !projeto.raiz.join(c).exists())
            .unwrap_or_default();
        let gravado = conteudo
            .and_then(|c| crate::mcp::arquivos::gravar(&projeto.raiz.join(&novo), c.as_bytes()));
        match gravado {
            Ok(()) => match &mut *tipo {
                Tipo::Terreno { arquivo } | Tipo::Vegetacao { arquivo } => *arquivo = novo,
                _ => {}
            },
            Err(erro) => error!("{novo}: {erro}"),
        }
    }
}

/// O círculo do pincel sobre a vista.
pub fn desenhar(mut gizmos: Gizmos<Frente>, pincel: Res<Pincel>) {
    let Some(mira) = pincel.mira.filter(|_| pincel.modo != Modo::Nenhum) else {
        return;
    };
    let raio = if pincel.modo == Modo::Prefab {
        0.5
    } else {
        pincel.raio
    };
    let deitado = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let cor = Color::srgb(1.0, 0.75, 0.2);
    gizmos.circle(Isometry3d::new(mira, deitado), raio, cor);
}
