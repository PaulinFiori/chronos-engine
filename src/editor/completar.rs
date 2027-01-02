//! Sugestões do autocompletar do painel Script.

use crate::entrada::TECLAS;

const PALAVRAS: [&str; 14] = [
    "fn", "let", "const", "if", "else", "for", "while", "loop", "return", "break", "continue",
    "switch", "true", "false",
];
/// Funções da engine e as que ela chama pelo nome.
pub const DA_ENGINE: [&str; 155] = [
    "vento",
    "hora_do_dia",
    "velocidade_do_dia",
    "clima",
    "altura_da_agua",
    "criar_decal",
    "mouse_no_chao",
    "mouse_2d",
    "raio_do_mouse",
    "raio_da_tela",
    "salvar_global",
    "ler_global",
    "apagar_global",
    "limpar_globais",
    "sortear",
    "embaralhar",
    "hospedar",
    "entrar",
    "sair_da_rede",
    "procurar_salas",
    "pronto",
    "iniciar_partida",
    "expulsar",
    "adicionar_bot",
    "nome_do_jogador",
    "na_rede",
    "tem_autoridade",
    "sou_anfitriao",
    "quem_sou",
    "jogadores",
    "eh_bot",
    "quem_manda",
    "eh_meu",
    "meu",
    "definir_dono",
    "definir_estado",
    "estado",
    "definir_privado",
    "privado",
    "privado_de",
    "enviar",
    "enviar_a_todos",
    "enviar_para",
    "mover",
    "apresentar",
    "ao_receber",
    "ao_mudar_estado",
    "ao_mudar_privado",
    "ao_jogador_entrar",
    "ao_jogador_sair",
    "ao_jogador_cair",
    "ao_jogador_voltar",
    "ao_conectar",
    "ao_desconectar",
    "ao_iniciar_partida",
    "traduzir",
    "traduzir_com",
    "idioma",
    "raio_2d",
    "bloco_em",
    "mudar_bloco",
    "camera_2d",
    "ao_clicar",
    "ao_mudar",
    "ao_pressionar",
    "ao_arrastar",
    "ao_soltar",
    "ao_cancelar_arrasto",
    "pausar_jogo",
    "continuar_jogo",
    "alternar_pausa",
    "focar",
    "carregar_trecho",
    "descarregar_trecho",
    "sair_do_jogo",
    "salvar_jogo",
    "carregar_jogo",
    "apagar_salvamento",
    "volume",
    "volume_do_som",
    "volume_do_grupo",
    "tocar_audio",
    "neblina",
    "densidade_da_neblina",
    "cor_da_neblina",
    "sem_neblina",
    "exposicao",
    "saturacao",
    "brilho_do_ceu",
    "giro_do_ceu",
    "bloom",
    "ativar_efeito_pos",
    "parametro_pos",
    "escala_resolucao",
    "resolucao_interna",
    "tom_do_som",
    "tocar_som_em",
    "parar_som_em",
    "tela_cheia",
    "sincronizacao_vertical",
    "resolucao",
    "restaurar_opcoes",
    "salvar_valor",
    "ler_valor",
    "apagar_valor",
    "usar_espaco",
    "existe_salvamento",
    "ir_ate",
    "ir_para",
    "patrulhar",
    "parar_de_andar",
    "animar_camada",
    "parar_camada",
    "vibrar",
    "vibrar_jogador",
    "parar_vibracao",
    "caminho",
    "rajada",
    "rajada_ate",
    "rajada_de",
    "atualizar",
    "ao_iniciar",
    "ao_destruir",
    "ao_colidir",
    "ao_sair_colisao",
    "ao_entrar_gatilho",
    "ao_sair_gatilho",
    "ao_terminar_som",
    "ao_animacao",
    "ao_terminar_animacao",
    "animar",
    "reiniciar_animacao",
    "parar_animacao",
    "trocar_cena",
    "variaveis",
    "raio",
    "escala_do_tempo",
    "travar_mouse",
    "emitir",
    "ligar",
    "desligar",
    "grupo",
    "avisar_grupo",
    "depois",
    "a_cada",
    "cancelar",
    "criar",
    "destruir",
    "print",
    "faixa",
    "opcoes",
    "cor",
    "objeto",
    "arquivo",
    "jogo",
];
const DO_OBJ: [&str; 39] = [
    "espelhar_x",
    "espelhar_y",
    "quadro",
    "camada",
    "ordem",
    "opacidade",
    "valor",
    "marcada",
    "escolhida",
    "ativo",
    "cor",
    "emitindo",
    "x",
    "y",
    "z",
    "rot_x",
    "rot_y",
    "rot_z",
    "vx",
    "vy",
    "vz",
    "forca_x",
    "forca_y",
    "forca_z",
    "impulso_x",
    "impulso_y",
    "impulso_z",
    "torque_x",
    "torque_y",
    "torque_z",
    "no_chao",
    "teleportar",
    "tocar_som",
    "parar_som",
    "destruir",
    "nome",
    "animacao",
    "quadro_da_animacao",
    "animacao_tempo_real",
];
const DO_REDE: [&str; 11] = [
    "ativa",
    "modo",
    "conectado",
    "eu",
    "iniciada",
    "codigo",
    "ping",
    "erro",
    "sala",
    "jogadores",
    "salas",
];
const DO_JOGO: [&str; 26] = [
    "vento",
    "hora",
    "clima",
    "vista",
    "rede",
    "digitado",
    "fps",
    "idioma",
    "idiomas",
    "pausado",
    "espaco",
    "opcoes",
    "controles",
    "global",
    "dt_real",
    "tecla",
    "apertou",
    "acao",
    "apertou_acao",
    "soltou_acao",
    "valor",
    "controle",
    "mouse",
    "toques",
    "escala",
    "objetos",
];
const DO_CONTROLE: [&str; 21] = [
    "conectado",
    "lx",
    "ly",
    "rx",
    "ry",
    "lt",
    "rt",
    "a",
    "b",
    "x",
    "y",
    "lb",
    "rb",
    "ls",
    "rs",
    "start",
    "select",
    "cima",
    "baixo",
    "esquerda",
    "direita",
];
const DO_MOUSE: [&str; 8] = [
    "x", "y", "dx", "dy", "rolagem", "esquerdo", "direito", "meio",
];
const DO_VISTA: [&str; 2] = ["largura", "altura"];
const MAXIMO: usize = 40;

fn letra(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// O que dá para escrever no cursor: onde a palavra começa (em caracteres) e
/// as opções. `pedido` é o Ctrl+Espaço, que sugere mesmo sem nada digitado.
pub fn sugerir(
    texto: &str,
    cursor: usize,
    acoes: &[String],
    pedido: bool,
) -> Option<(usize, Vec<String>)> {
    let antes: String = texto.chars().take(cursor).collect();
    let prefixo: String = {
        let fim: Vec<char> = antes.chars().rev().take_while(|&c| letra(c)).collect();
        fim.into_iter().rev().collect()
    };
    let inicio = cursor - prefixo.chars().count();
    let resto = &antes[..antes.len() - prefixo.len()];
    // Dentro de um comentário não há o que completar.
    if resto.rsplit('\n').next().unwrap_or_default().contains("//") {
        return None;
    }
    let caminho = resto.strip_suffix('.').map(|r| {
        let fim: Vec<char> = r
            .chars()
            .rev()
            .take_while(|&c| letra(c) || c == '.')
            .collect();
        fim.into_iter().rev().collect::<String>()
    });
    let textos = |lista: &[&str]| lista.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let opcoes = match caminho.as_deref() {
        Some("obj") => {
            let mut lista = textos(&DO_OBJ);
            // As variáveis que este script já usa.
            for (_, depois) in texto
                .match_indices("obj.")
                .map(|(i, m)| (i, &texto[i + m.len()..]))
            {
                lista.push(depois.chars().take_while(|&c| letra(c)).collect());
            }
            lista
        }
        Some("jogo") => textos(&DO_JOGO),
        Some("jogo.rede") => textos(&DO_REDE),
        // Os valores globais que este script já usa.
        Some("jogo.global") => texto
            .match_indices("global.")
            .map(|(i, m)| {
                texto[i + m.len()..]
                    .chars()
                    .take_while(|&c| letra(c))
                    .collect()
            })
            .collect(),
        Some("jogo.tecla" | "jogo.apertou") => TECLAS.iter().map(|t| t.0.to_string()).collect(),
        Some("jogo.acao" | "jogo.apertou_acao" | "jogo.soltou_acao" | "jogo.valor") => {
            acoes.to_vec()
        }
        Some("jogo.controle") => textos(&DO_CONTROLE),
        Some("jogo.mouse") => textos(&DO_MOUSE),
        Some("jogo.vista") => textos(&DO_VISTA),
        Some(_) => return None,
        None if prefixo.is_empty() && !pedido => return None,
        None if prefixo.starts_with(|c: char| c.is_ascii_digit()) => return None,
        None => {
            let mut lista = textos(&PALAVRAS);
            lista.extend(textos(&DA_ENGINE));
            lista.push("obj".into());
            // E os nomes que o próprio script usa.
            lista.extend(
                texto
                    .split(|c| !letra(c))
                    .filter(|p| p.len() > 2 && !p.starts_with(|c: char| c.is_ascii_digit()))
                    .map(str::to_string),
            );
            lista
        }
    };
    let baixo = prefixo.to_lowercase();
    let mut vistas = std::collections::HashSet::new();
    let achadas: Vec<String> = opcoes
        .into_iter()
        .filter(|o| !o.is_empty() && *o != prefixo && o.to_lowercase().starts_with(&baixo))
        .filter(|o| vistas.insert(o.clone()))
        .take(MAXIMO)
        .collect();
    (!achadas.is_empty()).then_some((inicio, achadas))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sugere_campos_nomes_do_script_e_acoes() {
        let de = |texto: &str, acoes: &[String]| {
            sugerir(texto, texto.chars().count(), acoes, false).map(|s| s.1)
        };
        assert_eq!(de("é; obj.ro", &[]).unwrap(), ["rot_x", "rot_y", "rot_z"]);
        assert!(
            de("obj.vida = 1; obj.vi", &[])
                .unwrap()
                .contains(&"vida".into())
        );
        assert!(
            de("let velocidade = 1; velo", &[])
                .unwrap()
                .contains(&"velocidade".into())
        );
        assert_eq!(de("jogo.acao.pu", &["pular".into()]).unwrap(), ["pular"]);
        assert_eq!(de("// obj.", &[]), None);
        assert_eq!(de("outro.", &[]), None);
        assert_eq!(de("a = ", &[]), None);
    }
}
