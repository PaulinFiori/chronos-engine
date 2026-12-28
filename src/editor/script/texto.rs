//! Funções auxiliares de texto, cursor, seleção, atalhos e operações por linha.

use std::{collections::BTreeSet, path::Path};

use bevy_egui::egui::{
    self, Key, Modifiers,
    text::{CCursor, CCursorRange, CharIndex},
};

use super::{Acao, Operacao, dobras, tema};

pub(super) const RECUO: &str = "    ";

pub(super) fn id_do_texto(caminho: &Path) -> egui::Id {
    egui::Id::new(("codigo", caminho))
}

/// Atalhos que valem com o painel à mostra. O Ctrl+S é do editor todo.
pub(super) fn atalhos(ui: &mut egui::Ui) -> Option<Acao> {
    let ctrl = Modifiers::COMMAND;
    let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    ui.input_mut(|i| {
        // Os com mais teclas primeiro: o egui aceita um Shift a mais.
        [
            (ctrl_shift, Key::F, Acao::Procurar),
            // Com o Shift, o colchete pode chegar como chave.
            (ctrl_shift, Key::OpenBracket, Acao::Dobrar),
            (ctrl_shift, Key::OpenCurlyBracket, Acao::Dobrar),
            (ctrl_shift, Key::CloseBracket, Acao::Desdobrar),
            (ctrl_shift, Key::CloseCurlyBracket, Acao::Desdobrar),
            (ctrl_shift, Key::H, Acao::Procurar),
            (ctrl_shift, Key::D, Acao::Linhas(Operacao::Duplicar)),
            (ctrl_shift, Key::K, Acao::Linhas(Operacao::Apagar)),
            (Modifiers::ALT, Key::ArrowUp, Acao::Linhas(Operacao::Subir)),
            (
                Modifiers::ALT,
                Key::ArrowDown,
                Acao::Linhas(Operacao::Descer),
            ),
            (ctrl, Key::F2, Acao::Marcar),
            (Modifiers::SHIFT, Key::F2, Acao::MarcadorAnterior),
            (Modifiers::NONE, Key::F2, Acao::MarcadorProximo),
            (Modifiers::NONE, Key::F1, Acao::Ajuda),
            (ctrl, Key::W, Acao::Fechar),
            (ctrl, Key::F, Acao::Buscar),
            (ctrl, Key::H, Acao::Substituir),
            (ctrl, Key::L, Acao::IrParaLinha),
            (ctrl, Key::K, Acao::Comentar),
            (Modifiers::NONE, Key::F3, Acao::Proximo),
        ]
        .into_iter()
        .find_map(|(m, tecla, acao)| i.consume_key(m, tecla).then_some(acao))
    })
}

/// Enter mantém o recuo, Tab indenta e os comandos de Editar. Vem antes do
/// campo de texto, que senão trataria as teclas.
pub(super) fn editar(
    ui: &mut egui::Ui,
    id: egui::Id,
    texto: &mut String,
    acao: Option<Acao>,
) -> Option<Remapa> {
    let (inicio, fim) = cursor_de(ui.ctx(), id).map(|(a, b)| (a.min(b), a.max(b)))?;
    if let Some(Acao::Linhas(operacao)) = acao {
        ponto_de_desfazer(ui.ctx(), id, texto);
        let (a, b, remapa) = operar_linhas(texto, inicio, fim, operacao)?;
        selecionar(ui.ctx(), id, a, b);
        ui.memory_mut(|m| m.request_focus(id));
        return Some(remapa);
    }
    let focado = ui.memory(|m| m.has_focus(id));
    let tecla = |m, k| focado && ui.input_mut(|i| i.consume_key(m, k));
    let desindentar = tecla(Modifiers::SHIFT, Key::Tab);
    let tab = !desindentar && tecla(Modifiers::NONE, Key::Tab);
    let enter = tecla(Modifiers::NONE, Key::Enter);

    let novo = if enter {
        Some(nova_linha(texto, inicio, fim))
    } else if desindentar || matches!(acao, Some(Acao::Desindentar)) {
        Some(mudar_linhas(texto, inicio, fim, Mudanca::Desindentar))
    } else if matches!(acao, Some(Acao::Indentar)) || tab && inicio != fim {
        Some(mudar_linhas(texto, inicio, fim, Mudanca::Indentar))
    } else if tab {
        texto.insert_str(byte(texto, inicio), RECUO);
        Some((inicio + RECUO.len(), inicio + RECUO.len()))
    } else if matches!(acao, Some(Acao::Comentar)) {
        Some(mudar_linhas(texto, inicio, fim, Mudanca::Comentar))
    } else {
        None
    };
    if let Some((a, b)) = novo {
        selecionar(ui.ctx(), id, a, b);
        ui.memory_mut(|m| m.request_focus(id));
    }
    None
}

/// Guarda o texto de agora no desfazer do campo, antes de mudá-lo por fora.
pub(super) fn ponto_de_desfazer(ctx: &egui::Context, id: egui::Id, texto: &str) {
    let mut estado = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let faixa = estado.cursor.char_range().unwrap_or_default();
    let mut desfazer = estado.undoer();
    desfazer.add_undo(&(faixa, texto.to_string()));
    estado.set_undoer(desfazer);
    egui::TextEdit::store_state(ctx, id, estado);
}

/// Para onde foi cada linha depois de uma operação. As linhas contam de 1.
pub(super) struct Remapa {
    operacao: Operacao,
    primeira: usize,
    ultima: usize,
}

impl Remapa {
    /// `None` se a linha foi apagada.
    pub(super) fn linha(&self, l: usize) -> Option<usize> {
        let (a, b) = (self.primeira, self.ultima);
        let total = b - a + 1;
        let dentro = (a..=b).contains(&l);
        Some(match self.operacao {
            Operacao::Subir if dentro => l - 1,
            Operacao::Subir if l + 1 == a => b,
            Operacao::Descer if dentro => l + 1,
            Operacao::Descer if l == b + 1 => a,
            Operacao::Duplicar if l > b => l + total,
            Operacao::Apagar if dentro => return None,
            Operacao::Apagar if l > b => l - total,
            _ => l,
        })
    }
}

/// Move, duplica ou apaga as linhas tocadas pela seleção. Devolve a nova
/// seleção, ou `None` se não há para onde mover.
pub(super) fn operar_linhas(
    texto: &mut String,
    inicio: usize,
    fim: usize,
    operacao: Operacao,
) -> Option<(usize, usize, Remapa)> {
    let mut linhas: Vec<String> = texto.split('\n').map(str::to_string).collect();
    let (primeira, coluna) = linha_e_coluna(texto, inicio);
    let (mut ultima, mut coluna_fim) = linha_e_coluna(texto, fim);
    // Uma seleção que termina no começo de uma linha não a inclui.
    if ultima > primeira && coluna_fim == 1 {
        ultima -= 1;
        coluna_fim = linhas[ultima - 1].chars().count() + 1;
    }
    let (a, b) = (primeira - 1, ultima);
    let (mut nova_primeira, total) = (primeira, ultima - primeira + 1);
    match operacao {
        Operacao::Subir => {
            if a == 0 {
                return None;
            }
            linhas[a - 1..b].rotate_left(1);
            nova_primeira -= 1;
        }
        Operacao::Descer => {
            if b == linhas.len() {
                return None;
            }
            linhas[a..=b].rotate_right(1);
            nova_primeira += 1;
        }
        Operacao::Duplicar => {
            let copia = linhas[a..b].to_vec();
            linhas.splice(b..b, copia);
            nova_primeira += total;
        }
        Operacao::Apagar => {
            linhas.drain(a..b);
        }
    }
    *texto = linhas.join("\n");
    let remapa = Remapa {
        operacao,
        primeira,
        ultima,
    };
    let posicao = |texto: &str, linha: usize, coluna: usize| {
        let comeco = inicio_da_linha(texto, linha);
        let tamanho = texto
            .split('\n')
            .nth(linha - 1)
            .map_or(0, |l| l.chars().count());
        comeco + (coluna - 1).min(tamanho)
    };
    if operacao == Operacao::Apagar {
        let linha = primeira.min(texto.split('\n').count());
        let cursor = posicao(texto, linha, coluna);
        return Some((cursor, cursor, remapa));
    }
    let a = posicao(texto, nova_primeira, coluna);
    let b = posicao(texto, nova_primeira + total - 1, coluna_fim);
    Some((a, b, remapa))
}

pub(super) fn cursor_em(indice: usize) -> CCursor {
    CCursor {
        index: CharIndex(indice),
        prefer_next_row: true,
    }
}

/// (outra ponta, cursor), em caracteres.
pub(super) fn cursor_de(ctx: &egui::Context, id: egui::Id) -> Option<(usize, usize)> {
    let faixa = egui::TextEdit::load_state(ctx, id)?.cursor.char_range()?;
    Some((faixa.secondary.index.0, faixa.primary.index.0))
}

pub(super) fn cursor_guardado(ctx: &egui::Context, caminho: &Path) -> Option<(usize, usize)> {
    cursor_de(ctx, id_do_texto(caminho))
}

pub(super) fn selecionar(ctx: &egui::Context, id: egui::Id, inicio: usize, fim: usize) {
    let mut estado = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let faixa = CCursorRange::two(cursor_em(inicio), cursor_em(fim));
    estado.cursor.set_char_range(Some(faixa));
    egui::TextEdit::store_state(ctx, id, estado);
}

/// Consome o Enter, para ele não virar uma linha nova no código.
pub(super) fn apertou_enter(ui: &mut egui::Ui) -> bool {
    ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
}

pub(super) fn tem_texto(entrada: &egui::InputState) -> bool {
    entrada
        .events
        .iter()
        .any(|e| matches!(e, egui::Event::Text(_) | egui::Event::Paste(_)))
}

pub(super) fn opcao(
    ui: &mut egui::Ui,
    ligado: bool,
    texto: &str,
    tecla: &str,
    nova: Acao,
    acao: &mut Option<Acao>,
) {
    let botao = egui::Button::new(texto).shortcut_text(tecla);
    if ui.add_enabled(ligado, botao).clicked() {
        *acao = Some(nova);
        ui.close();
    }
}

pub(super) fn filtro(ui: &mut egui::Ui, texto: &mut String, dica: &str) {
    ui.add(
        egui::TextEdit::singleline(texto)
            .hint_text(dica.to_string())
            .desired_width(f32::INFINITY),
    );
}

/// Posição em bytes do caractere de número `indice`.
pub(super) fn byte(texto: &str, indice: usize) -> usize {
    texto
        .char_indices()
        .nth(indice)
        .map_or(texto.len(), |(b, _)| b)
}

pub(super) fn linha_e_coluna(texto: &str, indice: usize) -> (usize, usize) {
    let antes = &texto[..byte(texto, indice)];
    let linha = antes.matches('\n').count() + 1;
    let coluna = antes.rsplit('\n').next().unwrap_or_default();
    (linha, coluna.chars().count() + 1)
}

/// Em caracteres; `linha` conta a partir de 1 e para na última.
pub(super) fn inicio_da_linha(texto: &str, linha: usize) -> usize {
    let mut inicio = 0;
    let mut posicao = 0;
    for (numero, conteudo) in texto.split('\n').enumerate() {
        if numero < linha {
            inicio = posicao;
        }
        posicao += conteudo.chars().count() + 1;
    }
    inicio
}

/// Abre as dobras que escondem a linha, ou a que começa nela.
pub(super) fn desdobrar_linha(texto: &str, dobradas: &mut BTreeSet<usize>, linha: usize) {
    for (inicio, fim) in dobras::blocos(texto) {
        if inicio < linha && linha < fim || inicio == linha {
            dobradas.remove(&inicio);
        }
    }
}

/// Em caracteres, antes do `\n`.
pub(super) fn fim_da_linha(texto: &str, linha: usize) -> usize {
    let tamanho = texto
        .split('\n')
        .nth(linha - 1)
        .map_or(0, |l| l.chars().count());
    inicio_da_linha(texto, linha) + tamanho
}

/// Move as linhas guardadas depois de `limite`, quando o texto cresce ou encolhe.
pub(super) fn deslocar(linhas: &mut BTreeSet<usize>, delta: isize, limite: isize) {
    *linhas = linhas
        .iter()
        .map(|&l| {
            if l as isize > limite {
                (l as isize + delta).max(1) as usize
            } else {
                l
            }
        })
        .collect();
}

/// A seta da margem: para baixo aberta, para o lado dobrada.
pub(super) fn triangulo(pintor: &egui::Painter, centro: egui::Pos2, dobrada: bool) {
    let pontos = if dobrada {
        [(-2.0, -4.0), (3.0, 0.0), (-2.0, 4.0)]
    } else {
        [(-4.0, -2.0), (4.0, -2.0), (0.0, 3.0)]
    };
    let pontos = pontos.map(|(x, y)| centro + egui::vec2(x, y)).to_vec();
    let cor = tema::paleta().fraco;
    pintor.add(egui::Shape::convex_polygon(pontos, cor, egui::Stroke::NONE));
}

/// Nome de cada `fn` e onde a linha dela começa.
pub(super) fn funcoes(texto: &str) -> Vec<(String, usize)> {
    let mut inicio = 0;
    let mut achadas = Vec::new();
    for linha in texto.split('\n') {
        let limpa = linha.trim_start();
        let limpa = limpa.strip_prefix("private ").unwrap_or(limpa);
        if let Some(resto) = limpa.strip_prefix("fn ") {
            let nome = resto.split('(').next().unwrap_or_default().trim();
            achadas.push((nome.to_string(), inicio));
        }
        inicio += linha.chars().count() + 1;
    }
    achadas
}

/// Quebra a linha no cursor, repetindo o recuo (e mais um depois de `{`).
pub(super) fn nova_linha(texto: &mut String, inicio: usize, fim: usize) -> (usize, usize) {
    let (a, b) = (byte(texto, inicio), byte(texto, fim));
    let antes = texto[..a].rsplit('\n').next().unwrap_or_default();
    let mut recuo: String = antes
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    if antes.trim_end().ends_with(['{', '[', '(']) {
        recuo.push_str(RECUO);
    }
    let novo = format!("\n{recuo}");
    texto.replace_range(a..b, &novo);
    let cursor = inicio + novo.chars().count();
    (cursor, cursor)
}

#[derive(Clone, Copy)]
pub(super) enum Mudanca {
    Indentar,
    Desindentar,
    Comentar,
}

/// Aplica a mudança nas linhas tocadas pela seleção e devolve a nova seleção.
pub(super) fn mudar_linhas(
    texto: &mut String,
    inicio: usize,
    fim: usize,
    mudanca: Mudanca,
) -> (usize, usize) {
    let a = byte(texto, inicio);
    let mut b = byte(texto, fim);
    // Uma seleção que termina no começo de uma linha não a inclui.
    if b > a && texto[..b].ends_with('\n') {
        b -= 1;
    }
    let de = texto[..a].rfind('\n').map_or(0, |p| p + 1);
    let ate = texto[b..].find('\n').map_or(texto.len(), |p| b + p);
    let trecho = &texto[de..ate];
    let ja_comentado = trecho
        .lines()
        .filter(|l| !l.trim().is_empty())
        .all(|l| l.trim_start().starts_with("//"));
    let novas: Vec<String> = trecho
        .split('\n')
        .map(|linha| match mudanca {
            Mudanca::Indentar => format!("{RECUO}{linha}"),
            Mudanca::Desindentar => {
                let espacos = linha.len() - linha.trim_start_matches(' ').len();
                match linha.strip_prefix('\t') {
                    Some(resto) => resto.to_string(),
                    None => linha[espacos.min(RECUO.len())..].to_string(),
                }
            }
            Mudanca::Comentar if linha.trim().is_empty() => linha.to_string(),
            Mudanca::Comentar => {
                let corpo = linha.trim_start();
                let recuo = &linha[..linha.len() - corpo.len()];
                if ja_comentado {
                    let corpo = &corpo[2..];
                    format!("{recuo}{}", corpo.strip_prefix(' ').unwrap_or(corpo))
                } else {
                    format!("{recuo}// {corpo}")
                }
            }
        })
        .collect();
    let novo = novas.join("\n");
    let comeco = texto[..de].chars().count();
    let tamanho = novo.chars().count();
    texto.replace_range(de..ate, &novo);
    if inicio == fim {
        let cursor = comeco + tamanho;
        (cursor, cursor)
    } else {
        (comeco, comeco + tamanho)
    }
}
