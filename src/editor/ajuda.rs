//! F1 no painel Script e visualização formatada da API dos scripts (seções, Markdown e Rhai).

use bevy_egui::egui::{self, FontId, Stroke, TextFormat, text::LayoutJob};

use super::{janelas::api_dos_scripts, realce, tema};

/// Trechos mostrados de uma vez no F1.
const MAXIMO: usize = 3;

/// Uma seção (`### Título`) da API dos scripts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Secao {
    pub titulo: String,
    pub corpo: String,
}

#[derive(Debug, PartialEq, Eq)]
enum Bloco {
    Subtitulo(String),
    Codigo(String),
    Item(String),
    Paragrafo(String),
}

#[derive(Debug, PartialEq, Eq)]
enum Trecho<'a> {
    Normal(&'a str),
    Codigo(&'a str),
    Negrito(&'a str),
}

fn letra(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A palavra em que o cursor está, ou em que acabou de passar.
pub fn palavra(texto: &str, cursor: usize) -> Option<String> {
    let letras: Vec<char> = texto.chars().collect();
    let mut inicio = cursor.min(letras.len());
    while inicio > 0 && letra(letras[inicio - 1]) {
        inicio -= 1;
    }
    let mut fim = cursor.min(letras.len());
    while fim < letras.len() && letra(letras[fim]) {
        fim += 1;
    }
    (fim > inicio).then(|| letras[inicio..fim].iter().collect())
}

/// Divide a API dos scripts pelas seções `### `.
pub fn secoes(api: &str) -> Vec<Secao> {
    let mut lista = Vec::new();
    let mut titulo = String::new();
    let mut corpo = String::new();
    let mut em_codigo = false;

    for linha in api.lines() {
        if linha.trim_start().starts_with("```") {
            em_codigo = !em_codigo;
        }
        if !em_codigo && let Some(novo) = linha.strip_prefix("### ") {
            let corpo_limpo = corpo.trim().to_string();
            if !corpo_limpo.is_empty() {
                lista.push(Secao {
                    titulo: if titulo.is_empty() {
                        "Visão geral".to_string()
                    } else {
                        titulo
                    },
                    corpo: corpo_limpo,
                });
            }
            titulo = novo.trim().to_string();
            corpo.clear();
            continue;
        }
        corpo.push_str(linha);
        corpo.push('\n');
    }

    let corpo_limpo = corpo.trim().to_string();
    if !corpo_limpo.is_empty() {
        lista.push(Secao {
            titulo: if titulo.is_empty() {
                "Visão geral".to_string()
            } else {
                titulo
            },
            corpo: corpo_limpo,
        });
    }
    lista
}

/// Parágrafos, itens de lista e blocos de código da API, preservando Markdown.
fn blocos(api: &str) -> Vec<String> {
    let mut blocos = Vec::new();
    let mut atual = String::new();
    let mut em_codigo = false;

    let empurrar = |blocos: &mut Vec<String>, atual: &mut String| {
        let limpo = atual.trim_end().to_string();
        if !limpo.is_empty() {
            blocos.push(limpo);
        }
        atual.clear();
    };

    for linha in api.lines() {
        let cerca = linha.trim_start().starts_with("```");
        if cerca {
            if em_codigo {
                atual.push_str(linha);
                atual.push('\n');
                em_codigo = false;
                empurrar(&mut blocos, &mut atual);
            } else {
                empurrar(&mut blocos, &mut atual);
                em_codigo = true;
                atual.push_str(linha);
                atual.push('\n');
            }
            continue;
        }
        if em_codigo {
            atual.push_str(linha);
            atual.push('\n');
            continue;
        }
        if linha.trim().is_empty() || linha.starts_with('#') {
            empurrar(&mut blocos, &mut atual);
            continue;
        }
        if linha.starts_with("- ") {
            empurrar(&mut blocos, &mut atual);
        }
        atual.push_str(linha);
        atual.push('\n');
    }
    empurrar(&mut blocos, &mut atual);
    blocos
}

/// Converte um texto Markdown simples em blocos lógicos para renderização.
fn analisar_blocos(texto: &str) -> Vec<Bloco> {
    let mut saida = Vec::new();
    let mut em_codigo = false;
    let mut codigo = String::new();
    let mut paragrafo = String::new();
    let mut item: Option<String> = None;

    let fechar_texto =
        |saida: &mut Vec<Bloco>, paragrafo: &mut String, item: &mut Option<String>| {
            if let Some(texto_item) = item.take() {
                let limpo = texto_item.trim().to_string();
                if !limpo.is_empty() {
                    saida.push(Bloco::Item(limpo));
                }
            }
            let limpo = paragrafo.trim().to_string();
            if !limpo.is_empty() {
                saida.push(Bloco::Paragrafo(limpo));
            }
            paragrafo.clear();
        };

    for linha in texto.lines() {
        if linha.trim_start().starts_with("```") {
            if em_codigo {
                saida.push(Bloco::Codigo(codigo.trim_end_matches('\n').to_string()));
                codigo.clear();
                em_codigo = false;
            } else {
                fechar_texto(&mut saida, &mut paragrafo, &mut item);
                em_codigo = true;
            }
            continue;
        }
        if em_codigo {
            codigo.push_str(linha);
            codigo.push('\n');
            continue;
        }
        let aparada = linha.trim();
        if aparada.is_empty() {
            fechar_texto(&mut saida, &mut paragrafo, &mut item);
            continue;
        }
        if let Some(titulo) = aparada.strip_prefix("### ") {
            fechar_texto(&mut saida, &mut paragrafo, &mut item);
            saida.push(Bloco::Subtitulo(titulo.trim().to_string()));
            continue;
        }
        // Cada item numerado começa o seu parágrafo.
        let numero = aparada.trim_start_matches(|c: char| c.is_ascii_digit());
        if numero.len() < aparada.len() && numero.starts_with(". ") {
            fechar_texto(&mut saida, &mut paragrafo, &mut item);
        }
        if let Some(resto) = aparada.strip_prefix("- ") {
            fechar_texto(&mut saida, &mut paragrafo, &mut item);
            item = Some(resto.trim().to_string());
            continue;
        }
        if let Some(texto_item) = item.as_mut() {
            texto_item.push(' ');
            texto_item.push_str(aparada);
        } else {
            if !paragrafo.is_empty() {
                paragrafo.push(' ');
            }
            paragrafo.push_str(aparada);
        }
    }

    if em_codigo && !codigo.is_empty() {
        saida.push(Bloco::Codigo(codigo.trim_end_matches('\n').to_string()));
    }
    fechar_texto(&mut saida, &mut paragrafo, &mut item);
    saida
}

/// Divide uma linha em trechos normais, `` `código` `` e `**negrito**`.
fn analisar_inline(texto: &str) -> Vec<Trecho<'_>> {
    let mut trechos = Vec::new();
    let mut inicio = 0;
    let mut i = 0;

    while i < texto.len() {
        let resto = &texto[i..];
        if let Some(apos_crase) = resto.strip_prefix('`')
            && let Some(fim_rel) = apos_crase.find('`')
        {
            if i > inicio {
                trechos.push(Trecho::Normal(&texto[inicio..i]));
            }
            let conteudo_ini = i + 1;
            let conteudo_fim = conteudo_ini + fim_rel;
            trechos.push(Trecho::Codigo(&texto[conteudo_ini..conteudo_fim]));
            i = conteudo_fim + 1;
            inicio = i;
            continue;
        } else if resto.starts_with("**")
            && let Some(fim_rel) = resto[2..].find("**")
        {
            if i > inicio {
                trechos.push(Trecho::Normal(&texto[inicio..i]));
            }
            let conteudo_ini = i + 2;
            let conteudo_fim = conteudo_ini + fim_rel;
            trechos.push(Trecho::Negrito(&texto[conteudo_ini..conteudo_fim]));
            i = conteudo_fim + 2;
            inicio = i;
            continue;
        }
        let passo = resto.chars().next().map_or(1, char::len_utf8);
        i += passo;
    }

    if inicio < texto.len() {
        trechos.push(Trecho::Normal(&texto[inicio..]));
    }
    trechos
}

/// Encontra intervalos de bytes `(inicio, fim)` em `texto` que casam com `filtro`
/// sem diferenciar maiúsculas/minúsculas (seguro para UTF-8/acentos).
fn intervalos_de_busca(texto: &str, filtro: &str) -> Vec<(usize, usize)> {
    let agulha: Vec<char> = filtro.trim().chars().flat_map(char::to_lowercase).collect();
    if agulha.is_empty() {
        return Vec::new();
    }
    // Cada caractere em minúscula aponta para o intervalo de bytes no texto original.
    let mut mapa: Vec<(char, usize, usize)> = Vec::new();
    for (byte_ini, ch) in texto.char_indices() {
        let byte_fim = byte_ini + ch.len_utf8();
        for baixo in ch.to_lowercase() {
            mapa.push((baixo, byte_ini, byte_fim));
        }
    }
    if mapa.len() < agulha.len() {
        return Vec::new();
    }
    let mut saida = Vec::new();
    let mut i = 0;
    while i + agulha.len() <= mapa.len() {
        if mapa[i..i + agulha.len()]
            .iter()
            .zip(agulha.iter())
            .all(|(m, a)| m.0 == *a)
        {
            let ini = mapa[i].1;
            let fim = mapa[i + agulha.len() - 1].2;
            saida.push((ini, fim));
            i += agulha.len();
        } else {
            i += 1;
        }
    }
    saida
}

/// Acrescenta um trecho ao `LayoutJob`, destacando ocorrências do `filtro`.
fn anexar_com_destaque(job: &mut LayoutJob, texto: &str, formato: TextFormat, filtro: &str) {
    let cores = tema::paleta();
    let intervalos = intervalos_de_busca(texto, filtro);
    if intervalos.is_empty() {
        job.append(texto, 0.0, formato);
        return;
    }
    let mut pos = 0;
    for (ini, fim) in intervalos {
        if ini > pos {
            job.append(&texto[pos..ini], 0.0, formato.clone());
        }
        let mut destaque = formato.clone();
        destaque.background = cores.selecao;
        destaque.color = cores.destaque;
        job.append(&texto[ini..fim], 0.0, destaque);
        pos = fim;
    }
    if pos < texto.len() {
        job.append(&texto[pos..], 0.0, formato);
    }
}

fn montar_job_inline(texto: &str, largura_max: f32, filtro: &str) -> LayoutJob {
    let cores = tema::paleta();
    let fundo_codigo = match tema::atual() {
        tema::Tema::Escuro => cores.campo,
        tema::Tema::Claro => cores.botao,
    };
    let mut job = LayoutJob::default();
    job.wrap.max_width = largura_max.max(60.0);

    for trecho in analisar_inline(texto) {
        match trecho {
            Trecho::Normal(t) => {
                let formato = TextFormat::simple(FontId::proportional(13.0), cores.texto);
                anexar_com_destaque(&mut job, t, formato, filtro);
            }
            Trecho::Codigo(t) => {
                let mut formato = TextFormat::simple(FontId::monospace(12.0), cores.prefab);
                formato.background = fundo_codigo;
                anexar_com_destaque(&mut job, t, formato, filtro);
            }
            Trecho::Negrito(t) => {
                // Suporta `código` dentro de **negrito** (ex.: **Transform de `obj`**).
                let mut resto = t;
                while let Some(abre) = resto.find('`') {
                    if let Some(fecha_rel) = resto[abre + 1..].find('`') {
                        if abre > 0 {
                            let formato = TextFormat::simple(tema::fonte_forte(13.0), cores.titulo);
                            anexar_com_destaque(&mut job, &resto[..abre], formato, filtro);
                        }
                        let cod_ini = abre + 1;
                        let cod_fim = cod_ini + fecha_rel;
                        let mut formato = TextFormat::simple(FontId::monospace(12.0), cores.prefab);
                        formato.background = fundo_codigo;
                        anexar_com_destaque(&mut job, &resto[cod_ini..cod_fim], formato, filtro);
                        resto = &resto[cod_fim + 1..];
                    } else {
                        break;
                    }
                }
                if !resto.is_empty() {
                    let formato = TextFormat::simple(tema::fonte_forte(13.0), cores.titulo);
                    anexar_com_destaque(&mut job, resto, formato, filtro);
                }
            }
        }
    }
    job
}

fn desenhar_bloco_codigo(ui: &mut egui::Ui, codigo: &str, indice: usize, filtro: &str) {
    let cores = tema::paleta();
    let id_copiado = egui::Id::new(("api_copiado", ui.id(), indice, codigo.len()));
    let agora = ui.ctx().input(|i| i.time);
    let copiado_ate: f64 = ui.ctx().data(|d| d.get_temp(id_copiado)).unwrap_or(0.0);
    let recem_copiado = agora < copiado_ate;

    egui::Frame::new()
        .fill(cores.campo)
        .stroke(Stroke::new(1.0, cores.borda))
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("rhai")
                        .font(FontId::monospace(11.0))
                        .color(cores.fraco),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let rotulo = if recem_copiado { "Copiado!" } else { "Copiar" };
                    let botao = egui::Button::new(egui::RichText::new(rotulo).size(11.0).color(
                        if recem_copiado {
                            cores.sucesso
                        } else {
                            cores.fraco
                        },
                    ))
                    .small();
                    if ui.add(botao).on_hover_text("Copiar trecho").clicked() {
                        ui.ctx().copy_text(codigo.to_string());
                        ui.ctx()
                            .data_mut(|d| d.insert_temp(id_copiado, agora + 1.5));
                    }
                });
            });
            ui.add_space(4.0);
            let mut job = LayoutJob::default();
            job.wrap.max_width = ui.available_width().max(80.0);
            let fonte = FontId::monospace(12.0);
            for (parte, cor) in realce::dividir(codigo) {
                let formato = TextFormat::simple(fonte.clone(), cor);
                anexar_com_destaque(&mut job, parte, formato, filtro);
            }
            ui.add(egui::Label::new(job).wrap().selectable(true));
        });
}

/// Renderiza Markdown simples da API (subtítulos, parágrafos, listas e código Rhai).
pub fn desenhar_markdown(ui: &mut egui::Ui, texto: &str, filtro: &str) {
    let cores = tema::paleta();
    let blocos = analisar_blocos(texto);
    for (i, bloco) in blocos.iter().enumerate() {
        match bloco {
            Bloco::Subtitulo(titulo) => {
                if i > 0 {
                    ui.add_space(6.0);
                }
                ui.label(
                    egui::RichText::new(titulo)
                        .font(tema::fonte_forte(13.5))
                        .color(cores.titulo),
                );
                ui.add_space(2.0);
            }
            Bloco::Paragrafo(p) => {
                let job = montar_job_inline(p, ui.available_width(), filtro);
                ui.add(egui::Label::new(job).wrap().selectable(true));
                ui.add_space(4.0);
            }
            Bloco::Item(item) => {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("•")
                            .font(FontId::proportional(13.0))
                            .color(cores.destaque),
                    );
                    let largura = ui.available_width();
                    let job = montar_job_inline(item, largura, filtro);
                    ui.add(egui::Label::new(job).wrap().selectable(true));
                });
                ui.add_space(2.0);
            }
            Bloco::Codigo(codigo) => {
                ui.add_space(2.0);
                desenhar_bloco_codigo(ui, codigo, i, filtro);
                ui.add_space(6.0);
            }
        }
    }
}

/// Se `nome` aparece como palavra inteira, e se é chamado (`nome(`).
fn menciona(bloco: &str, nome: &str) -> (bool, bool) {
    let mut achou = (false, false);
    for (i, _) in bloco.match_indices(nome) {
        let antes = bloco[..i].chars().next_back();
        let depois = bloco[i + nome.len()..].chars().next();
        if !antes.is_some_and(letra) && !depois.is_some_and(letra) {
            achou.0 = true;
            achou.1 |= depois == Some('(');
        }
    }
    achou
}

/// Os trechos da API sobre `nome`, os que o chamam primeiro.
pub fn sobre(nome: &str) -> Option<String> {
    let mut achados: Vec<(bool, String)> = blocos(api_dos_scripts())
        .into_iter()
        .filter_map(|b| {
            let (achou, chamado) = menciona(&b, nome);
            achou.then_some((!chamado, b))
        })
        .collect();
    achados.sort_by_key(|a| a.0);
    let trechos: Vec<String> = achados.into_iter().take(MAXIMO).map(|a| a.1).collect();
    (!trechos.is_empty()).then(|| trechos.join("\n\n"))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_a_palavra_e_a_ajuda_de_cada_funcao_da_engine() {
        let texto = "é; trocar_cena(\"a\")";
        assert_eq!(palavra(texto, 3).as_deref(), Some("trocar_cena"));
        assert_eq!(palavra(texto, 14).as_deref(), Some("trocar_cena"));
        assert_eq!(palavra(texto, 2), None);
        for nome in super::super::completar::DA_ENGINE {
            if nome != "obj" && nome != "jogo" {
                assert!(sobre(nome).is_some(), "sem ajuda para {nome}");
            }
        }
        assert!(sobre("trocar_cena").unwrap().contains("fim do quadro"));
        assert_eq!(sobre("nada_disso"), None);
    }

    #[test]
    fn separa_secoes_e_blocos_markdown() {
        let lista = secoes(api_dos_scripts());
        assert!(
            lista.len() >= 10,
            "esperava várias seções, veio {}",
            lista.len()
        );
        assert!(lista.iter().any(|s| s.titulo.contains("Ciclo de vida")));
        assert!(lista.iter().any(|s| s.titulo.contains("Depuração")));

        let exemplo =
            "Introdução\ncontinua.\n\n- **A**: use `foo()`\n  aqui.\n\n```rhai\nlet x = 1;\n```";
        let bs = analisar_blocos(exemplo);
        assert_eq!(
            bs,
            vec![
                Bloco::Paragrafo("Introdução continua.".into()),
                Bloco::Item("**A**: use `foo()` aqui.".into()),
                Bloco::Codigo("let x = 1;".into()),
            ]
        );

        let ts = analisar_inline("**A**: use `foo()` ok");
        assert_eq!(
            ts,
            vec![
                Trecho::Negrito("A"),
                Trecho::Normal(": use "),
                Trecho::Codigo("foo()"),
                Trecho::Normal(" ok"),
            ]
        );

        assert_eq!(
            intervalos_de_busca("AÇÃO ação", "ação"),
            vec![(0, 6), (7, 13)]
        );
    }
}
