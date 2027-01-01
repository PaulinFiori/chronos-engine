//! O Inspetor com vários objetos: mostra o que eles têm em comum, e o que se
//! muda ali vale para todos.

use std::mem::discriminant;

use bevy::prelude::*;
use bevy_egui::egui;

use super::{
    Objetos,
    inspetor::{self, Angulos, secao},
    inspetor_fisica, inspetor_navegacao, inspetor_particulas, inspetor_rede, inspetor_visual,
    selecao, tema,
};
use crate::{
    animacao::{Animacao, Clipes},
    audio::Audio,
    cena::{Tipo, UsaMaterial, UsaScripts},
    fisica::Fisica,
    navegacao::Nav,
    parentesco::Pai,
    particulas::Particulas,
    projeto::{Item, Projeto},
    rede::comp::NaRede,
    visual::Visual,
};

struct Retrato {
    entidade: Entity,
    transform: Transform,
    tipo: Tipo,
    material: Option<String>,
    scripts: Vec<String>,
    fisica: Option<Fisica>,
    pai: bool,
    audio: Option<Audio>,
    animacao: Option<Animacao>,
    particulas: Option<Particulas>,
    navegacao: Option<Nav>,
    visual: Option<Visual>,
    rede: Option<NaRede>,
}

/// `selecionados` tem o principal por último.
#[allow(clippy::too_many_arguments)]
pub fn desenhar(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    objetos: &mut Objetos,
    selecionados: &[Entity],
    angulos: &mut Angulos,
    projeto: &Projeto,
    clipes: &Clipes,
    modo_2d: bool,
) -> Option<egui::Rect> {
    let retratos: Vec<Retrato> = selecionados
        .iter()
        .filter_map(|&e| objetos.get(e).ok())
        .map(|o| Retrato {
            entidade: o.0,
            transform: *o.3,
            tipo: o.4.clone(),
            material: o.5.map(|m| m.0.clone()),
            scripts: o.6.map_or_else(Vec::new, |s| s.0.clone()),
            fisica: o.7.cloned(),
            pai: o.8.is_some(),
            audio: o.9.cloned(),
            animacao: o.12.cloned(),
            particulas: o.13.cloned(),
            navegacao: o.14.1.cloned(),
            visual: o.14.2.cloned(),
            rede: o.14.3.cloned(),
        })
        .collect();
    let principal = retratos.last()?;
    // Quem está dentro de outro selecionado não pode seguir o pai agora.
    let dentro: Vec<(Entity, u32)> = selecao::alvos(objetos, selecionados)
        .iter()
        .filter(|a| !a.de_fora)
        .filter_map(|a| retratos.iter().find(|r| r.entidade == a.entidade))
        .filter(|r| r.pai)
        .filter_map(|r| Some((r.entidade, objetos.get(r.entidade).ok()?.8?.numero)))
        .collect();
    let mut nomes: Vec<String> = objetos.iter().map(|o| o.2.to_string()).collect();
    nomes.sort();

    let mut fonte = None;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.label(tema::titulo(format!(
                "{} objetos selecionados",
                retratos.len()
            )));
            let mesmo_tipo = retratos
                .iter()
                .all(|r| discriminant(&r.tipo) == discriminant(&principal.tipo));
            ui.weak(if mesmo_tipo {
                inspetor::nome_do_tipo(&principal.tipo)
            } else {
                "Tipos diferentes"
            });

            let mut moveu = false;
            secao(ui, "Transform", |ui| {
                moveu = editar_transform(ui, objetos, &retratos, angulos);
            });
            if moveu {
                for &(entidade, pai) in &dentro {
                    commands.entity(entidade).insert(Pai::novo(pai));
                }
            }

            if mesmo_tipo {
                editar_tipo(ui, objetos, &retratos, projeto);
            }
            if retratos.iter().all(|r| r.tipo.aceita_material()) {
                editar_materiais(ui, commands, objetos, &retratos, mesmo_tipo, projeto);
            }
            secao(ui, "Scripts", |ui| {
                editar_scripts(ui, commands, &retratos, projeto);
            });

            editar_animacoes(ui, commands, &retratos, clipes);
            if retratos.iter().all(|r| r.audio.is_some()) {
                fonte = Some(secao(ui, "Fonte de áudio", |ui| {
                    editar_audios(ui, commands, &retratos, projeto);
                }));
            }
            editar_particulas(ui, commands, &retratos, projeto);
            editar_sombras(ui, commands, &retratos);
            editar_navegacao(ui, commands, &retratos, &nomes);
            editar_rede(ui, commands, &retratos);
            editar_fisicas(ui, commands, &retratos, &nomes, modo_2d);
        });
    fonte
}

/// Devolve verdadeiro se a posição ou a rotação mudou.
fn editar_transform(
    ui: &mut egui::Ui,
    objetos: &mut Objetos,
    retratos: &[Retrato],
    angulos: &mut Angulos,
) -> bool {
    let principal = &retratos[retratos.len() - 1];
    let misto = |valores: &[Vec3]| {
        let ultimo = valores[valores.len() - 1];
        std::array::from_fn(|i| valores.iter().any(|v| (v[i] - ultimo[i]).abs() > 1e-3))
    };

    let posicoes: Vec<Vec3> = retratos.iter().map(|r| r.transform.translation).collect();
    let mut posicao = principal.transform.translation;
    let mudou_posicao = inspetor::linha_vetor(
        ui,
        "Posição",
        &mut posicao,
        0.05,
        Vec3::ZERO,
        misto(&posicoes),
    );

    let graus: Vec<Vec3> = retratos
        .iter()
        .map(|r| inspetor::em_graus(r.transform.rotation))
        .collect();
    let mut rotacao = angulos.de(principal.entidade, principal.transform.rotation);
    let mudou_rotacao =
        inspetor::linha_vetor(ui, "Rotação", &mut rotacao, 1.0, Vec3::ZERO, misto(&graus));

    let escalas: Vec<Vec3> = retratos.iter().map(|r| r.transform.scale).collect();
    let mut escala = principal.transform.scale;
    let mudou_escala =
        inspetor::linha_vetor(ui, "Escala", &mut escala, 0.05, Vec3::ONE, misto(&escalas));

    let mudou = |eixos: [bool; 3]| eixos.contains(&true);
    let com_os_eixos = |mut atual: Vec3, novo: Vec3, eixos: [bool; 3]| {
        for i in 0..3 {
            if eixos[i] {
                atual[i] = novo[i];
            }
        }
        atual
    };
    let mut girado = principal.transform.rotation;
    for (retrato, graus) in retratos.iter().zip(graus) {
        let Ok(mut item) = objetos.get_mut(retrato.entidade) else {
            continue;
        };
        if mudou(mudou_posicao) {
            item.3.translation = com_os_eixos(item.3.translation, posicao, mudou_posicao);
        }
        if mudou(mudou_rotacao) {
            let e_o_principal = retrato.entidade == principal.entidade;
            let base = if e_o_principal { rotacao } else { graus };
            let novos = com_os_eixos(base, rotacao, mudou_rotacao);
            item.3.rotation = inspetor::de_graus(novos);
            if e_o_principal {
                girado = item.3.rotation;
            }
        }
        if mudou(mudou_escala) {
            item.3.scale = com_os_eixos(item.3.scale, escala, mudou_escala);
        }
    }
    angulos.guardar(principal.entidade, girado, rotacao);
    mudou(mudou_posicao) || mudou(mudou_rotacao)
}

/// Só os campos que mudaram passam para o outro objeto.
fn mesclar(antes: &Tipo, depois: &Tipo, alvo: &mut Tipo) {
    use Tipo::*;
    fn copiar<T: PartialEq + Copy>(antes: &T, depois: &T, alvo: &mut T) {
        if antes != depois {
            *alvo = *depois;
        }
    }
    // A fonte vale para todos os que mostram texto, mesmo diferentes no resto.
    let (mut velho, mut novo) = (antes.clone(), depois.clone());
    if let (Some(a), Some(d)) = (tipografia_de(&mut velho), tipografia_de(&mut novo))
        && a != d
    {
        if let Some(tipografia) = tipografia_de(alvo) {
            tipografia.clone_from(d);
        }
        return;
    }
    match (antes, depois, alvo) {
        (Plano { tamanho: a, cor: b }, Plano { tamanho: c, cor: d }, Plano { tamanho, cor }) => {
            copiar(a, c, tamanho);
            copiar(b, d, cor);
        }
        (
            Capsula {
                raio: a,
                comprimento: b,
                cor: c,
            },
            Capsula {
                raio: d,
                comprimento: e,
                cor: f,
            },
            Capsula {
                raio,
                comprimento,
                cor,
            },
        ) => {
            copiar(a, d, raio);
            copiar(b, e, comprimento);
            copiar(c, f, cor);
        }
        (Caixa { tamanho: a, cor: b }, Caixa { tamanho: c, cor: d }, Caixa { tamanho, cor }) => {
            copiar(&a.0, &c.0, &mut tamanho.0);
            copiar(&a.1, &c.1, &mut tamanho.1);
            copiar(&a.2, &c.2, &mut tamanho.2);
            copiar(b, d, cor);
        }
        (Esfera { raio: a, cor: b }, Esfera { raio: c, cor: d }, Esfera { raio, cor }) => {
            copiar(a, c, raio);
            copiar(b, d, cor);
        }
        (
            Sprite {
                arquivo: a1,
                cor: a2,
                opacidade: a3,
                tamanho: a4,
                camada: a5,
                ordem: a6,
                espelhar_x: a7,
                espelhar_y: a8,
                pixelado: a9,
                folha: a10,
                quadro: a11,
            },
            Sprite {
                arquivo: b1,
                cor: b2,
                opacidade: b3,
                tamanho: b4,
                camada: b5,
                ordem: b6,
                espelhar_x: b7,
                espelhar_y: b8,
                pixelado: b9,
                folha: b10,
                quadro: b11,
            },
            Sprite {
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
            },
        ) => {
            if a1 != b1 {
                *arquivo = b1.clone();
            }
            copiar(a2, b2, cor);
            copiar(a3, b3, opacidade);
            copiar(&a4.0, &b4.0, &mut tamanho.0);
            copiar(&a4.1, &b4.1, &mut tamanho.1);
            copiar(a5, b5, camada);
            copiar(a6, b6, ordem);
            copiar(a7, b7, espelhar_x);
            copiar(a8, b8, espelhar_y);
            copiar(a9, b9, pixelado);
            copiar(&a10.0, &b10.0, &mut folha.0);
            copiar(&a10.1, &b10.1, &mut folha.1);
            copiar(a11, b11, quadro);
        }
        (
            MapaDeBlocos {
                camada: a1,
                ordem: a2,
                ..
            },
            MapaDeBlocos {
                camada: b1,
                ordem: b2,
                ..
            },
            MapaDeBlocos { camada, ordem, .. },
        ) => {
            copiar(a1, b1, camada);
            copiar(a2, b2, ordem);
        }
        (
            Sol {
                lux: a,
                cor: ca,
                ligada: la,
            },
            Sol {
                lux: b,
                cor: cb,
                ligada: lb,
            },
            Sol { lux, cor, ligada },
        ) => {
            copiar(a, b, lux);
            copiar(ca, cb, cor);
            copiar(la, lb, ligada);
        }
        (
            LuzPontual {
                lumens: a,
                alcance: b,
                cor: ca,
                raio: ra,
                ligada: la,
            },
            LuzPontual {
                lumens: c,
                alcance: d,
                cor: cb,
                raio: rb,
                ligada: lb,
            },
            LuzPontual {
                lumens,
                alcance,
                cor,
                raio,
                ligada,
            },
        ) => {
            copiar(a, c, lumens);
            copiar(b, d, alcance);
            copiar(ca, cb, cor);
            copiar(ra, rb, raio);
            copiar(la, lb, ligada);
        }
        (
            Holofote {
                lumens: a,
                alcance: b,
                angulo: c,
                angulo_interno: ia,
                cor: ca,
                raio: ra,
                ligada: la,
            },
            Holofote {
                lumens: d,
                alcance: e,
                angulo: f,
                angulo_interno: ib,
                cor: cb,
                raio: rb,
                ligada: lb,
            },
            Holofote {
                lumens,
                alcance,
                angulo,
                angulo_interno,
                cor,
                raio,
                ligada,
            },
        ) => {
            copiar(a, d, lumens);
            copiar(b, e, alcance);
            copiar(c, f, angulo);
            copiar(ia, ib, angulo_interno);
            copiar(ca, cb, cor);
            copiar(ra, rb, raio);
            copiar(la, lb, ligada);
        }
        (
            Canvas {
                largura: a,
                altura: b,
            },
            Canvas {
                largura: c,
                altura: d,
            },
            Canvas { largura, altura },
        ) => {
            copiar(a, c, largura);
            copiar(b, d, altura);
        }
        (
            Imagem {
                arquivo: a,
                cor: b,
                opacidade: c,
                tamanho: d,
                preenchimento: e,
                ancora: f,
            },
            Imagem {
                arquivo: g,
                cor: h,
                opacidade: i,
                tamanho: j,
                preenchimento: k,
                ancora: l,
            },
            Imagem {
                arquivo,
                cor,
                opacidade,
                tamanho,
                preenchimento,
                ancora,
            },
        ) => {
            if a != g {
                arquivo.clone_from(g);
            }
            copiar(b, h, cor);
            copiar(c, i, opacidade);
            copiar(&d.0, &j.0, &mut tamanho.0);
            copiar(&d.1, &j.1, &mut tamanho.1);
            copiar(e, k, preenchimento);
            copiar(f, l, ancora);
        }
        (
            Texto {
                texto: a,
                tipografia: _,
                tamanho: b,
                cor: c,
                opacidade: d,
                ancora: e,
            },
            Texto {
                texto: f,
                tipografia: _,
                tamanho: g,
                cor: h,
                opacidade: i,
                ancora: j,
            },
            Texto {
                texto,
                tipografia: _,
                tamanho,
                cor,
                opacidade,
                ancora,
            },
        ) => {
            if a != f {
                texto.clone_from(f);
            }
            copiar(b, g, tamanho);
            copiar(c, h, cor);
            copiar(d, i, opacidade);
            copiar(e, j, ancora);
        }
        // Nos demais, quem era igual ao editado recebe a mudança.
        (a, d, alvo) => {
            if *alvo == *a {
                *alvo = d.clone();
            }
        }
    }
}

/// O arquivo de fonte de quem mostra texto.
fn tipografia_de(tipo: &mut Tipo) -> Option<&mut String> {
    match tipo {
        Tipo::Texto { tipografia, .. }
        | Tipo::Botao { tipografia, .. }
        | Tipo::Marcacao { tipografia, .. }
        | Tipo::Lista { tipografia, .. } => Some(tipografia),
        _ => None,
    }
}

fn cor_de(tipo: &mut Tipo) -> Option<&mut (u8, u8, u8)> {
    match tipo {
        Tipo::Plano { cor, .. }
        | Tipo::Capsula { cor, .. }
        | Tipo::Caixa { cor, .. }
        | Tipo::Esfera { cor, .. }
        | Tipo::Imagem { cor, .. }
        | Tipo::Texto { cor, .. }
        | Tipo::Grupo { cor, .. } => Some(cor),
        _ => None,
    }
}

/// Mesma forma e medidas, sem olhar a cor.
fn mesma_forma(a: &Tipo, b: &Tipo) -> bool {
    let (mut a, mut b) = (a.clone(), b.clone());
    for tipo in [&mut a, &mut b] {
        if let Some(cor) = cor_de(tipo) {
            *cor = (0, 0, 0);
        }
    }
    a == b
}

fn editar_tipo(ui: &mut egui::Ui, objetos: &mut Objetos, retratos: &[Retrato], projeto: &Projeto) {
    let principal = &retratos[retratos.len() - 1];
    let sem_arquivo = retratos.iter().all(|r| r.material.is_none());
    if retratos.iter().any(|r| r.tipo != principal.tipo) {
        ui.weak("Há valores diferentes: aparecem os do último clicado.");
    }
    let mut novo = principal.tipo.clone();
    inspetor::editar_tipo(ui, &mut novo, sem_arquivo, projeto);
    if novo == principal.tipo {
        return;
    }
    for retrato in retratos {
        let mut tipo = retrato.tipo.clone();
        mesclar(&principal.tipo, &novo, &mut tipo);
        if tipo != retrato.tipo
            && let Ok(mut item) = objetos.get_mut(retrato.entidade)
        {
            *item.4 = tipo;
        }
    }
}

fn editar_materiais(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    objetos: &mut Objetos,
    retratos: &[Retrato],
    mesmo_tipo: bool,
    projeto: &Projeto,
) {
    let principal = &retratos[retratos.len() - 1];
    // Formas diferentes ainda têm a cor em comum.
    if !mesmo_tipo
        && retratos
            .iter()
            .all(|r| r.material.is_none() && r.tipo.tem_malha())
    {
        let mut tipo = principal.tipo.clone();
        let Some(&mut antes) = cor_de(&mut tipo) else {
            return;
        };
        let mut cor = antes;
        secao(ui, "Material", |ui| inspetor::editar_cor(ui, &mut cor));
        if cor != antes {
            for retrato in retratos {
                if let Ok(mut item) = objetos.get_mut(retrato.entidade)
                    && let Some(alvo) = cor_de(&mut item.4)
                {
                    *alvo = cor;
                }
            }
        }
    }
    let misto = retratos.iter().any(|r| r.material != principal.material);
    secao(ui, "Material em arquivo", |ui| {
        let opcoes = projeto.todos(Item::Material);
        let atual = principal.material.clone();
        if let Some(novo) = inspetor::escolher(ui, "material", atual, opcoes, misto) {
            for retrato in retratos {
                let mut entidade = commands.entity(retrato.entidade);
                match &novo {
                    Some(a) => entidade.insert(UsaMaterial(a.clone())),
                    None => entidade.remove::<UsaMaterial>(),
                };
            }
        }
    });
}

/// Lista os scripts que todos têm; adicionar e remover valem para todos.
fn editar_scripts(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    retratos: &[Retrato],
    projeto: &Projeto,
) {
    let comuns: Vec<String> = retratos[retratos.len() - 1]
        .scripts
        .iter()
        .filter(|s| retratos.iter().all(|r| r.scripts.contains(s)))
        .cloned()
        .collect();
    if retratos.iter().any(|r| r.scripts.len() > comuns.len()) {
        ui.weak("Só aparecem os scripts que todos têm.");
    }
    let mut remover = None;
    for arquivo in &comuns {
        if inspetor::item_script(ui, arquivo, "Remover de todos") {
            remover = Some(arquivo.clone());
        }
    }
    let novo = inspetor::botao_adicionar_script(ui, &comuns, projeto);
    if remover.is_none() && novo.is_none() {
        return;
    }
    for retrato in retratos {
        let mut scripts = retrato.scripts.clone();
        scripts.retain(|s| Some(s) != remover.as_ref());
        if let Some(novo) = &novo
            && !scripts.contains(novo)
        {
            scripts.push(novo.clone());
        }
        let mut entidade = commands.entity(retrato.entidade);
        if scripts.is_empty() {
            entidade.remove::<UsaScripts>();
        } else {
            entidade.insert(UsaScripts(scripts));
        }
    }
}

fn editar_audios(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    retratos: &[Retrato],
    projeto: &Projeto,
) {
    let Some(antes) = retratos.last().and_then(|r| r.audio.clone()) else {
        return;
    };
    if retratos.iter().any(|r| r.audio.as_ref() != Some(&antes)) {
        ui.weak("Há valores diferentes: aparecem os do último clicado.");
    }
    let mut novo = antes.clone();
    let remover = inspetor::editar_audio(ui, &mut novo, projeto);
    if !remover && novo == antes {
        return;
    }
    for retrato in retratos {
        let mut entidade = commands.entity(retrato.entidade);
        if remover {
            entidade.remove::<Audio>();
            continue;
        }
        let Some(mut audio) = retrato.audio.clone() else {
            continue;
        };
        // Só o campo mexido vale para todos.
        macro_rules! mudados {
            ($($campo:ident),*) => {$(
                if novo.$campo != antes.$campo {
                    audio.$campo = novo.$campo.clone();
                }
            )*};
        }
        mudados!(
            arquivo,
            volume,
            ao_iniciar,
            repetir,
            grupo,
            tom,
            entrada,
            saida,
            espacial,
            distancia_minima,
            distancia_maxima,
            queda
        );
        audio.distancia_maxima = audio.distancia_maxima.max(audio.distancia_minima + 0.01);
        entidade.insert(audio);
    }
}

/// Os componentes de física só se editam juntos quando são iguais.
fn editar_fisicas(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    retratos: &[Retrato],
    nomes: &[String],
    modo_2d: bool,
) {
    let principal = &retratos[retratos.len() - 1];
    let iguais = retratos
        .iter()
        .all(|r| r.fisica == principal.fisica && mesma_forma(&r.tipo, &principal.tipo));
    if !iguais {
        ui.separator();
        ui.weak("Física: as formas ou os componentes são diferentes. Selecione um por vez.");
        return;
    }
    let tem_audio = retratos.iter().all(|r| r.audio.is_some());
    let mudanca = inspetor_fisica::desenhar(
        ui,
        &principal.tipo,
        principal.fisica.as_ref(),
        nomes,
        // Animação e osso se adicionam com um objeto só selecionado.
        inspetor_fisica::Componentes {
            audio: tem_audio,
            particulas: retratos.iter().all(|r| r.particulas.is_some()),
            animacao: true,
            navegacao: retratos.iter().all(|r| r.navegacao.is_some()),
            rede: retratos.iter().all(|r| r.rede.is_some()),
            pode_prender: false,
        },
        modo_2d,
    );
    for retrato in retratos {
        let mut entidade = commands.entity(retrato.entidade);
        if let Some(nova) = &mudanca.particulas
            && retrato.particulas.is_none()
        {
            entidade.insert(nova.clone());
        }
        match &mudanca.fisica {
            Some(f) if f.vazia() => {
                entidade.remove::<Fisica>();
            }
            Some(f) => {
                entidade.insert(f.clone());
            }
            None => {}
        }
        if mudanca.audio && retrato.audio.is_none() {
            entidade.insert(Audio::default());
        }
        if mudanca.navegacao && retrato.navegacao.is_none() {
            entidade.insert(Nav::default());
        }
        if mudanca.rede && retrato.rede.is_none() {
            entidade.insert(NaRede::default());
        }
    }
}

/// Ajustes de navegação iguais mudam juntos.
fn editar_navegacao(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    retratos: &[Retrato],
    nomes: &[String],
) {
    let Some(principal) = &retratos[retratos.len() - 1].navegacao else {
        return;
    };
    if retratos
        .iter()
        .any(|r| r.navegacao.as_ref() != Some(principal))
    {
        if retratos.iter().all(|r| r.navegacao.is_some()) {
            ui.separator();
            ui.weak("Navegação: os ajustes são diferentes. Selecione um por vez.");
        }
        return;
    }
    let Some(nova) = inspetor_navegacao::desenhar(ui, principal, nomes) else {
        return;
    };
    for retrato in retratos {
        let mut entidade = commands.entity(retrato.entidade);
        match &nova {
            Some(nova) => entidade.insert(nova.clone()),
            None => entidade.remove::<Nav>(),
        };
    }
}

/// Rede com os mesmos ajustes muda junto.
fn editar_rede(ui: &mut egui::Ui, commands: &mut Commands, retratos: &[Retrato]) {
    let Some(principal) = &retratos[retratos.len() - 1].rede else {
        return;
    };
    if retratos.iter().any(|r| r.rede.as_ref() != Some(principal)) {
        if retratos.iter().all(|r| r.rede.is_some()) {
            ui.separator();
            ui.weak("Rede: os ajustes são diferentes. Selecione um por vez.");
        }
        return;
    }
    let Some(nova) = inspetor_rede::desenhar(ui, principal) else {
        return;
    };
    for retrato in retratos {
        let mut entidade = commands.entity(retrato.entidade);
        match &nova {
            Some(nova) => entidade.insert(nova.clone()),
            None => entidade.remove::<NaRede>(),
        };
    }
}

/// Várias luzes: a sombra de todas muda junto.
fn editar_sombras(ui: &mut egui::Ui, commands: &mut Commands, retratos: &[Retrato]) {
    let principal = &retratos[retratos.len() - 1];
    let luz = |t: &Tipo| {
        matches!(
            t,
            Tipo::Sol { .. } | Tipo::LuzPontual { .. } | Tipo::Holofote { .. }
        )
    };
    if !retratos.iter().all(|r| luz(&r.tipo)) {
        return;
    }
    let de = |r: &Retrato| r.visual.as_ref().and_then(|v| v.sombra.clone());
    let mut nova = de(principal);
    let antes = nova.clone();
    let do_sol = retratos.iter().all(|r| matches!(r.tipo, Tipo::Sol { .. }));
    secao(ui, "Sombra", |ui| {
        inspetor_visual::sombra(ui, &mut nova, do_sol);
    });
    if nova == antes {
        return;
    }
    for retrato in retratos {
        let mut visual = retrato.visual.clone().unwrap_or_default();
        visual.sombra = nova.clone();
        let mut entidade = commands.entity(retrato.entidade);
        if visual.vazio() {
            entidade.remove::<Visual>();
        } else {
            entidade.insert(visual);
        }
    }
}

/// Modelos do mesmo arquivo, com os mesmos ajustes, mudam juntos.
fn editar_particulas(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    retratos: &[Retrato],
    projeto: &Projeto,
) {
    let principal = &retratos[retratos.len() - 1];
    let Some(particulas) = &principal.particulas else {
        return;
    };
    if retratos
        .iter()
        .any(|r| r.particulas != principal.particulas)
    {
        if retratos.iter().all(|r| r.particulas.is_some()) {
            ui.separator();
            ui.weak("Partículas: os ajustes são diferentes. Selecione um por vez.");
        }
        return;
    }
    // A prévia é só do principal, então o botão de repetir fica de fora.
    let mudanca = inspetor_particulas::desenhar(ui, particulas, false, projeto);
    let Some(nova) = mudanca.particulas else {
        return;
    };
    for retrato in retratos {
        let mut entidade = commands.entity(retrato.entidade);
        match &nova {
            Some(nova) => entidade.insert(nova.clone()),
            None => entidade.remove::<Particulas>(),
        };
    }
}

fn editar_animacoes(
    ui: &mut egui::Ui,
    commands: &mut Commands,
    retratos: &[Retrato],
    clipes: &Clipes,
) {
    let principal = &retratos[retratos.len() - 1];
    let Tipo::Modelo { arquivo } = &principal.tipo else {
        return;
    };
    if retratos.iter().any(|r| r.tipo != principal.tipo) {
        return;
    }
    let Some(modelo) = clipes.0.get(arquivo).filter(|m| !m.is_empty()) else {
        return;
    };
    if retratos.iter().any(|r| r.animacao != principal.animacao) {
        ui.separator();
        ui.weak("Animações: os ajustes são diferentes. Selecione um por vez.");
        return;
    }
    let mut nova = principal.animacao.clone().unwrap_or_default();
    let antes = nova.clone();
    secao(ui, "Animações", |ui| {
        super::inspetor_animacao::gerais(ui, &mut nova, modelo);
    });
    if nova == antes {
        return;
    }
    for retrato in retratos {
        let mut entidade = commands.entity(retrato.entidade);
        if nova == Animacao::default() {
            entidade.remove::<Animacao>();
        } else {
            entidade.insert(nova.clone());
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_o_campo_mudado_passa_para_os_outros() {
        let caixa = |x, y, cor| Tipo::Caixa {
            tamanho: (x, y, 1.0),
            cor,
        };
        let antes = caixa(1.0, 1.0, (1, 1, 1));
        let depois = caixa(3.0, 1.0, (1, 1, 1));
        let mut outro = caixa(2.0, 5.0, (9, 9, 9));
        mesclar(&antes, &depois, &mut outro);
        assert_eq!(outro, caixa(3.0, 5.0, (9, 9, 9)));
        assert!(mesma_forma(
            &caixa(1.0, 1.0, (1, 1, 1)),
            &caixa(1.0, 1.0, (2, 2, 2))
        ));
        assert!(!mesma_forma(&antes, &depois));
    }

    #[test]
    fn a_fonte_passa_para_todos_os_que_mostram_texto() {
        let texto = |t: &str, fonte: &str| Tipo::Texto {
            texto: t.into(),
            tipografia: fonte.into(),
            tamanho: 20.0,
            cor: (1, 1, 1),
            opacidade: 1.0,
            ancora: default(),
        };
        let botao = |fonte: &str| Tipo::Botao {
            texto: "Ir".into(),
            tipografia: fonte.into(),
            tamanho: (10.0, 10.0),
            ancora: default(),
            ativo: true,
            opcao: None,
            aparencia: default(),
        };
        let (antes, depois) = (texto("a", ""), texto("a", "fontes/x.ttf"));
        let mut outro = botao("fontes/y.ttf");
        mesclar(&antes, &depois, &mut outro);
        assert_eq!(outro, botao("fontes/x.ttf"));
        let mut outro = texto("b", "");
        mesclar(&antes, &depois, &mut outro);
        assert_eq!(outro, texto("b", "fontes/x.ttf"));
        // Mudar a fonte é uma alteração a salvar e a desfazer.
        let cena = |t: Tipo| {
            let texto = format!(
                "(objetos: [(nome: \"T\", tipo: {})])",
                ron::to_string(&t).unwrap()
            );
            super::super::recarregar::retrato(&crate::cena::interpretar(&texto).unwrap())
        };
        assert!(cena(depois).difere_de(Some(&cena(antes).cena())));
    }
}
