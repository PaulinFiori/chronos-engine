//! `formato_dos_componentes`: os campos, os padrões e um exemplo completo de
//! cada componente. Os campos saem dos próprios tipos em Rust, e os exemplos
//! são structs inteiras: um campo novo não compila sem entrar aqui.

use std::collections::BTreeMap;

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{
    acoes::{self, AcaoPronta},
    animacao::{
        Animacao, CamadaDeOsso, Chave, Clipe, Condicao, DA_ENGINE, FolhaDeQuadros, Marca, Mistura,
        NoOsso, Operador, Propria, Transicao,
    },
    audio::{Audio, Grupo, Queda},
    cena::Tipo,
    config::ConfigDoProjeto,
    editor::hierarquia,
    entrada::{BOTOES, CONTROLE, TECLAS},
    fisica::{
        Colisor, Corpo, Fisica, ForcaConstante, Forma, GerarColisor, Junta, Personagem,
        TipoDeCorpo, TipoDeJunta,
    },
    logica::{Ligacao, Logica, Salva, Valor},
    navegacao::{Agente, ConfigDaNavegacao, Destino, Nav, SaltoNav},
    particulas::{Colisao, FormaDaParticula, FormaDeEmissao, Particulas},
    projeto::Material,
    rede::comp::NaRede,
    ui::elementos::{Aparencia, Opcao},
    visual::{
        Ambiente, Ceu, ConfigBloom, Desfoque, Fundo, Neblina, Pos, Qualidade, QuedaDaNeblina,
        Sombra, Suavizacao, Tom, Visual,
    },
};

/// O que se pode pedir, com uma linha sobre cada um.
pub const FORMATOS: [(&str, &str); 16] = [
    (
        "tipo",
        "o que o objeto é: formas, luzes, interface, sprites, terreno",
    ),
    (
        "fisica",
        "corpo, colisores, Character Controller, juntas e força",
    ),
    ("audio", "Fonte de áudio, inclusive som 3D"),
    (
        "logica",
        "variáveis, grupos, eventos ligados a ações e salvamento",
    ),
    ("acoes", "todas as ações prontas dos eventos"),
    (
        "animacao",
        "animações do modelo, quadros-chave, folha de sprites e Animador",
    ),
    ("particulas", "emissores de partículas"),
    (
        "visual",
        "céu, neblina, pós-processamento (Camera) e sombra (luzes)",
    ),
    ("navegacao", "agente, obstáculo, salto e área"),
    ("no_osso", "preso a um osso do modelo que é o pai"),
    ("rede", "o que se sincroniza no multiplayer e quem controla"),
    ("material", "arquivo materiais/*.ron"),
    ("cena", "arquivo cenas/*.ron"),
    ("prefab", "arquivo prefabs/*.ron"),
    ("idioma", "arquivo idiomas/*.ron"),
    ("projeto", "configurações, para configurar_projeto"),
];

/// Os nomes que um tipo aceita, tirados da mensagem do serde: os campos de um
/// struct (com `deny_unknown_fields`) ou as variantes de um enum.
pub fn nomes<T: DeserializeOwned>() -> Vec<String> {
    let nomes_de = |errado: Value| {
        let erro = serde_json::from_value::<T>(errado).err()?.to_string();
        let (_, lista) = erro.split_once("`, expected ")?;
        let nomes = lista.split('`').skip(1).step_by(2);
        Some(nomes.map(str::to_string).collect::<Vec<_>>())
    };
    nomes_de(json!({ "?": 0 }))
        .filter(|n| !n.is_empty())
        .or_else(|| nomes_de(json!("?")))
        .unwrap_or_default()
}

fn em_json(valor: impl Serialize) -> Value {
    serde_json::to_value(valor).unwrap_or(Value::Null)
}

fn fisica() -> Fisica {
    Fisica {
        corpo: Some(Corpo {
            tipo: TipoDeCorpo::Dinamico,
            massa: 2.0,
            arrasto: 0.0,
            arrasto_angular: 0.05,
            gravidade: 1.0,
            deteccao_continua: true,
            travar_posicao: (false, false, false),
            travar_rotacao: (true, false, true),
            velocidade_inicial: (0.0, 0.0, 0.0),
        }),
        colisores: vec![Colisor {
            forma: Forma::Caixa {
                tamanho: (1.0, 1.0, 1.0),
            },
            centro: (0.0, 0.0, 0.0),
            gatilho: false,
            desligado: true,
            atrito: 0.6,
            elasticidade: 0.0,
            camada: 0,
            colide_com: 255,
        }],
        personagem: Some(Personagem {
            raio: 0.4,
            altura: 1.8,
            inclinacao_maxima: 45.0,
            degrau: 0.35,
            gravidade: true,
            empurrao: 1.0,
            ignora_camera_lenta: false,
        }),
        juntas: vec![Junta {
            tipo: TipoDeJunta::Dobradica {
                eixo: (0.0, 1.0, 0.0),
                limites: Some((-90.0, 90.0)),
            },
            com: Some("Batente".into()),
            ancora: (-0.5, 0.0, 0.0),
        }],
        forca: Some(ForcaConstante {
            forca: (0.0, 5.0, 0.0),
            torque: (0.0, 0.0, 0.0),
        }),
    }
}

fn audio() -> Audio {
    Audio {
        arquivo: "audios/fogueira.ogg".into(),
        volume: 0.8,
        repetir: true,
        ao_iniciar: true,
        grupo: Grupo::Musica,
        tom: 1.2,
        entrada: 1.0,
        saida: 0.5,
        espacial: true,
        distancia_minima: 2.0,
        distancia_maxima: 25.0,
        queda: Queda::Linear,
    }
}

fn logica() -> Logica {
    Logica {
        mouse: crate::logica::MouseNaInterface::Passa,
        jogador: 1,
        variaveis: BTreeMap::from([
            ("velocidade".into(), Valor::Numero(4.5)),
            ("vidas".into(), Valor::Inteiro(3)),
            ("alvo".into(), Valor::Texto("Jogador".into())),
            ("tinta".into(), Valor::Cor(200, 60, 40)),
            ("ligado".into(), Valor::Logico(true)),
        ]),
        grupos: vec!["inimigos".into()],
        eventos: vec![
            Ligacao {
                evento: "ao_entrar_gatilho".into(),
                alvo: "Porta".into(),
                funcao: "abrir".into(),
                acao: None,
                atraso: 0.0,
                args: vec![Valor::Inteiro(2)],
            },
            Ligacao {
                evento: "ao_clicar".into(),
                alvo: String::new(),
                funcao: String::new(),
                acao: Some(AcaoPronta::TrocarCena("cenas/fase1.ron".into())),
                atraso: 0.5,
                args: Vec::new(),
            },
        ],
        oculto: true,
        na_pausa: true,
        salva: Salva {
            posicao: true,
            variaveis: true,
            visivel: false,
        },
    }
}

fn animacao() -> Animacao {
    let condicao = Condicao {
        parametro: "velocidade".into(),
        operador: Operador::Maior,
        valor: 0.1,
    };
    Animacao {
        inicial: Some("parado".into()),
        transicao: 0.15,
        tempo_real: false,
        clipes: BTreeMap::from([(
            "atacar".into(),
            Clipe {
                repetir: false,
                velocidade: 1.0,
                eventos: vec![Marca {
                    nome: "golpe".into(),
                    quadro: 18,
                    ate: Some(26),
                }],
            },
        )]),
        proprias: BTreeMap::from([(
            "flutuar".into(),
            Propria {
                duracao: 2.0,
                chaves: vec![Chave {
                    tempo: 1.0,
                    posicao: (0.0, 0.3, 0.0),
                    giro: (0.0, 180.0, 0.0),
                    escala: (1.0, 1.0, 1.0),
                    cor: Some((255, 220, 80)),
                    suave: true,
                }],
            },
        )]),
        quadros: BTreeMap::from([(
            "correr".into(),
            FolhaDeQuadros {
                inicio: 4,
                fim: 7,
                lista: vec![4, 5, 6, 5],
                fps: 10.0,
            },
        )]),
        misturas: BTreeMap::from([(
            "locomocao".into(),
            Mistura {
                parametro: "velocidade".into(),
                pontos: vec![(0.0, "parado".into()), (4.0, "correr".into())],
            },
        )]),
        transicoes: vec![Transicao {
            de: "parado".into(),
            para: "locomocao".into(),
            condicoes: vec![condicao.clone()],
            ao_terminar: false,
            duracao: Some(0.2),
        }],
        camadas: vec![CamadaDeOsso {
            nome: "tronco".into(),
            osso: "coluna".into(),
            peso: 1.0,
            transicoes: vec![Transicao {
                para: "atacar".into(),
                condicoes: vec![Condicao {
                    parametro: "apertou:atirar".into(),
                    operador: Operador::Igual,
                    valor: 1.0,
                }],
                ..Transicao::default()
            }],
        }],
        movimento_da_raiz: true,
        posicoes: BTreeMap::from([("parado".into(), (40.0, 40.0))]),
    }
}

fn particulas() -> Particulas {
    Particulas {
        emitindo: true,
        por_segundo: 40.0,
        rajada: 20,
        ao_iniciar: false,
        maximo: 300,
        destruir_ao_acabar: false,
        vida: (0.6, 1.2),
        velocidade: (1.0, 2.0),
        direcao: (0.0, 1.0, 0.0),
        abertura: 20.0,
        raio: 0.2,
        centro: (0.0, 0.0, 0.0),
        gravidade: -0.2,
        arrasto: 0.5,
        vento: 0.5,
        modo: crate::particulas::ModoSimulacaoParticulas::Gpu,
        forma: FormaDaParticula::Traco { comprimento: 0.3 },
        tamanho: (0.2, 0.05),
        cor: (255, 200, 80, 255),
        cor_final: (255, 80, 20, 0),
        cor_variacao: Some((255, 230, 140, 255)),
        brilho: 1.5,
        aditivo: true,
        mistura: Some(crate::particulas::ModoMisturaParticula::Aditivo),
        bloom_explicito: true,
        orientacao: crate::particulas::OrientacaoDaParticula::BillboardCilindrico,
        rotacao_inicial: (0.0, 360.0),
        velocidade_angular: (-45.0, 45.0),
        alongamento_velocidade: 0.25,
        suavizar_intersecao: 0.5,
        no_mundo: true,
        tempo_real: false,
        emissao: FormaDeEmissao::Caixa {
            tamanho: (1.0, 0.1, 1.0),
        },
        textura: Some("imagens/fumaca.png".into()),
        amostragem: crate::visual::Amostragem::pixelado(),
        material: Some("materiais/fogo.ron".into()),
        shader: Some("shaders/fogo.wgsl".into()),
        folha: (4, 4),
        quadros_por_segundo: 12.0,
        quadro_inicial_aleatorio: true,
        curva_de_tamanho: vec![(0.0, 0.1), (0.3, 0.4), (1.0, 0.0)],
        curva_de_cor: vec![(0.0, (255, 255, 255, 255)), (1.0, (90, 90, 90, 0))],
        rastro: 0.2,
        colisao: Some(Colisao {
            quique: 0.4,
            desgaste: 0.2,
        }),
        nome: "chama".into(),
        outros: vec![Particulas {
            nome: "fumaca".into(),
            ..Particulas::default()
        }],
    }
}

fn visual_da_camera() -> Visual {
    Visual {
        ortografica: Some(10.0),
        ceu: Some(Ceu {
            fundo: Fundo::Degrade {
                alto: (70, 130, 210),
                horizonte: (190, 215, 240),
                chao: (80, 75, 70),
            },
            brilho: 1.0,
            giro: 0.0,
            luz: 1.0,
        }),
        ambiente: Some(Ambiente {
            cor: (255, 255, 255),
            intensidade: 1.0,
        }),
        neblina: Some(Neblina {
            cor: (180, 195, 210),
            queda: QuedaDaNeblina::Linear {
                inicio: 20.0,
                fim: 90.0,
            },
            cor_do_sol: Some((255, 230, 190)),
            expoente_do_sol: 24.0,
            altura: Some(crate::visual::NeblinaPorAltura::default()),
            volumetrica: Some(crate::visual::NeblinaVolumetrica::default()),
        }),
        pos: Some(Pos {
            tom: Tom::Aces,
            exposicao: 0.0,
            saturacao: 1.0,
            contraste: 1.0,
            temperatura: 0.0,
            matiz: 0.0,
            vinheta: 0.2,
            aberracao: 0.0,
            desfoque: Some(Desfoque {
                distancia: 10.0,
                abertura: 1.4,
            }),
            suavizacao: Suavizacao::Msaa4,
            oclusao: false,
        }),
        bloom: Some(ConfigBloom::default()),
        efeitos_pos: Vec::new(),
        resolucao_interna: None,
        qualidade: Some(Qualidade::default()),
        sombra: None,
        amostragem: None,
        parametros_material: BTreeMap::new(),
        materiais_do_modelo: BTreeMap::new(),
        projetar_sombras: None,
        receber_sombras: None,
        bloom_explicito: None,
        rastro: None,
        volume_de_neblina: None,
        visibilidade: Some(crate::visual::ConfigVisibilidade::default()),
        lod: Some(crate::visual::ConfigLod::default()),
        ignorar_culling: false,
        expansao_limites: 0.0,
        decal: Some(crate::visual::ConfigDecal::default()),
        volume_visual: Some(crate::visual::VolumeVisual::default()),
        sonda: Some(crate::visual::SondaDeLuz::default()),
        hlod: Some(crate::visual::hlod::ConfigHlod::default()),
        reflexos: Some(crate::visual::reflexos::ConfigReflexos::default()),
        vento: Some(crate::visual::VentoGlobal::default()),
        clima: Some(crate::visual::ClimaDinamico::default()),
        agua: Some(crate::visual::ConfigAgua::default()),
        luz_2d: Some(crate::visual::Luz2d::default()),
        efeito_2d: Some(crate::visual::Efeito2d::default()),
    }
}

fn rede() -> NaRede {
    NaRede {
        dono: 1,
        posicao: false,
        animacao: true,
        prever: true,
        so_com_jogador: true,
        variaveis: vec!["vida".into()],
    }
}

fn navegacao() -> Nav {
    Nav {
        agente: Some(Agente {
            destino: Destino::Patrulha,
            patrulha: vec!["Ponto A".into(), "Ponto B".into()],
            espera: 1.0,
            velocidade: 3.5,
            parada: 0.5,
            raio: 0.4,
            altura: 1.8,
            desviar: true,
            girar: true,
        }),
        obstaculo: true,
        salto: Some(SaltoNav {
            ate: "Beiral".into(),
            ida_e_volta: true,
            altura: 1.0,
        }),
        area: Some(4.0),
    }
}

fn material() -> Material {
    Material {
        pai: Some("materiais/mestre.ron".into()),
        cor: (180, 60, 50),
        metalico: 0.1,
        rugosidade: 0.6,
        textura: "imagens/tijolo.png".into(),
        normal: "imagens/tijolo_normal.png".into(),
        textura_de_metal: "imagens/tijolo_metal.png".into(),
        oclusao: "imagens/tijolo_oclusao.png".into(),
        cor_emissiva: (255, 120, 40),
        brilho: 2.0,
        textura_emissiva: "imagens/tijolo_luz.png".into(),
        repeticao: (4.0, 4.0),
        deslocamento: (0.5, 0.0),
        rotacao_uv: 15.0,
        canal_uv: crate::projeto::CanalUv::Uv1,
        opacidade: 0.9,
        recorte: 0.5,
        dupla_face: true,
        faces: crate::projeto::FacesVisiveis::Ambas,
        modo_transparencia: crate::projeto::ModoDeTransparencia::Mistura,
        sem_luz: true,
        refletancia: 0.35,
        cor_especular: (255, 240, 220),
        inverter_normal_y: true,
        intensidade_normal: 1.2,
        intensidade_oclusao: 0.8,
        cor_emissiva_hdr: Some((4.0, 2.0, 0.5)),
        peso_exposicao_emissiva: 0.5,
        receber_neblina: false,
        receber_sombras: false,
        projetar_sombras: false,
        vies_profundidade: 0.5,
        intensidade_affine: 0.5,
        expansao_culling: 0.25,
        bloom_explicito: true,
        shader: "shaders/agua.wgsl".into(),
        parametros: (1.0, 0.5, 0.0, 0.0),
        parametros_nomeados: BTreeMap::from([(
            "velocidade".into(),
            crate::visual::shader_params::ValorDeParametro::Float(1.5),
        )]),
        amostragem: crate::visual::Amostragem::pixelado(),
        amostragem_por_mapa: BTreeMap::from([(
            "normal".into(),
            crate::visual::Amostragem::suave(),
        )]),
    }
}

const CENA: &str = r#"// A ordem da lista importa: `pai` é a posição do pai nela, a partir de 0.
// Posição, rotação (graus, ordem XYZ) e escala são do mundo, também nos filhos.
// Uma cena tem exatamente uma Camera. Os componentes têm os mesmos campos do
// JSON das ferramentas, na sintaxe do RON: campo: valor, Some((...)), (x, y, z).
(objetos: [
    (nome: "Chao", tipo: Plano(tamanho: 20.0, cor: (90, 110, 95)),
     fisica: Some((colisores: [
        (forma: Caixa(tamanho: (20.0, 0.1, 20.0)), centro: (0.0, -0.05, 0.0)),
     ]))),
    (nome: "Sol", rotacao: (-60.0, 25.0, 0.0), tipo: Sol(lux: 10000.0)),
    (nome: "Camera", posicao: (0.0, 4.0, 9.0), rotacao: (-20.0, 0.0, 0.0), tipo: Camera),
    (nome: "Porta", posicao: (0.0, 1.0, 0.0), tipo: Caixa(tamanho: (1.0, 2.0, 0.2), cor: (150, 90, 50)),
     scripts: ["scripts/porta.rhai"], logica: Some((grupos: ["portas"]))),
    (nome: "Macaneta", pai: Some(3), posicao: (0.4, 1.0, 0.15), tipo: Esfera(raio: 0.06, cor: (220, 200, 90))),
])
"#;

const PREFAB: &str = r#"// Sem câmera; a raiz primeiro e os outros dentro dela. `parte` identifica cada
// objeto e não se repete. O jeito mais simples de criar é montar na cena e usar
// criar_prefab.
(objetos: [
    (nome: "Moeda", tipo: Vazio, prefab: Some((arquivo: "prefabs/moeda.ron", parte: 0))),
    (nome: "Disco", pai: Some(0), tipo: Esfera(raio: 0.3, cor: (250, 200, 60)),
     prefab: Some((arquivo: "prefabs/moeda.ron", parte: 1))),
])
"#;

const IDIOMA: &str = r#"// Num elemento da interface, o texto "@menu.jogar" vira a tradução.
(nome: "Português", textos: {
    "menu.jogar": "Jogar",
    "hud.pontos": "Pontos: {0}",
})
"#;

fn em_ron(valor: &impl Serialize) -> String {
    ron::ser::to_string_pretty(valor, ron::ser::PrettyConfig::default()).unwrap_or_default()
}

/// A resposta para um dos nomes de [`FORMATOS`].
pub fn formato(nome: &str) -> Result<Value, String> {
    let descricao = FORMATOS.iter().find(|f| f.0 == nome).map(|f| f.1);
    let Some(descricao) = descricao else {
        let nomes: Vec<&str> = FORMATOS.iter().map(|f| f.0).collect();
        return Err(format!(
            "\"{nome}\" não é um formato; há: {}",
            nomes.join(", ")
        ));
    };
    let mut saida = match nome {
        "tipo" => json!({
            "notas": "No criar_objeto basta o nome (\"Caixa\"); com medidas, {\"Nome\": {campos}}. \
                No mudar_objeto passe o tipo inteiro, da mesma espécie. Cores são [r, g, b] de 0 a \
                255. Interface: fica dentro de um Canvas (pai); x e y são pixels da referência a \
                partir da âncora (y para cima) e z é a ordem; o Grupo arruma os filhos sozinho, \
                pela ordem de z. Um elemento com opcao mostra e muda uma opção do jogador. Sprite e \
                Mapa de blocos ficam no plano XY. Terreno, Vegetacao e MapaDeBlocos com arquivo \
                vazio criam um arquivo novo. Texto, Botao, Marcacao e Lista aceitam tipografia (arquivo \
                .ttf/.otf de fontes/, \"embutida\" para a Noto Sans; sem ela, herda o \
                tipografia_padrao do projeto). Pinte com editar_terreno, editar_vegetacao e \
                editar_mapa. Trecho carrega outra cena quando o alvo chega a raio metros.",
            "campos": {
                "especies": nomes::<Tipo>(),
                "aparencia": nomes::<Aparencia>(),
                "opcao": nomes::<Opcao>(),
            },
            "exemplos": hierarquia::modelos().map(|m| em_json(m.1)),
            "padrao_da_aparencia": em_json(Aparencia::default()),
            "exemplos_de_opcao": em_json([
                Opcao::Volume,
                Opcao::VolumeDoGrupo(Grupo::Musica),
                Opcao::Tecla("pular".into()),
                Opcao::Salvamento(1),
            ]),
        }),
        "fisica" => json!({
            "notas": "Tudo é opcional. Só colisor é cenário parado; corpo é o Rigidbody; \
                personagem é o Character Controller (o script anda mudando obj.x e obj.z e pula \
                com obj.vy) e já é uma cápsula: não ponha corpo nem colisor sólido junto. centro e \
                tamanho dos colisores são relativos ao objeto, antes da escala. gatilho avisa os \
                scripts e não bloqueia. camada vai de 0 a 7 e colide_com é um bit por camada (255 \
                são todas). junta: com é o nome do outro objeto (null prende no mundo). Colisor \
                Malha usa a malha do objeto; Decomposta são partes convexas. Num Modelo, prefira \
                gerar_colisores.",
            "campos": {
                "fisica": nomes::<Fisica>(), "corpo": nomes::<Corpo>(),
                "tipo do corpo": nomes::<TipoDeCorpo>(), "colisor": nomes::<Colisor>(),
                "forma": nomes::<Forma>(), "personagem": nomes::<Personagem>(),
                "junta": nomes::<Junta>(), "tipo da junta": nomes::<TipoDeJunta>(),
                "forca": nomes::<ForcaConstante>(), "gerar_colisores": nomes::<GerarColisor>(),
            },
            "exemplo_com_todos_os_campos": em_json(fisica()),
            "exemplos_de_forma": em_json([
                Forma::Caixa { tamanho: (1.0, 1.0, 1.0) }, Forma::Esfera { raio: 0.5 },
                Forma::Capsula { raio: 0.4, altura: 1.8 }, Forma::Cilindro { raio: 0.5, altura: 1.0 },
                Forma::Malha { convexa: false }, Forma::Decomposta,
            ]),
            "exemplos_de_junta": em_json([
                TipoDeJunta::Fixa,
                TipoDeJunta::Dobradica { eixo: (0.0, 1.0, 0.0), limites: None },
                TipoDeJunta::Esferica,
                TipoDeJunta::Mola { distancia: 1.0, rigidez: 20.0 },
                TipoDeJunta::Distancia { minima: 0.0, maxima: 2.0 },
                TipoDeJunta::Deslizante { eixo: (1.0, 0.0, 0.0), limites: Some((0.0, 3.0)) },
            ]),
            "jogador_tipico": { "personagem": em_json(Personagem::default()) },
        }),
        "audio" => json!({
            "notas": "volume de 0 a 2, tom de 0.1 a 4, entrada e saida em segundos. espacial é o \
                som 3D, ouvido da câmera. Uma fonte por objeto.",
            "campos": {
                "audio": nomes::<Audio>(), "grupo": nomes::<Grupo>(), "queda": nomes::<Queda>(),
            },
            "padrao": em_json(Audio::default()),
            "exemplo_com_todos_os_campos": em_json(audio()),
        }),
        "logica" => json!({
            "notas": "variaveis muda as de fn variaveis() dos scripts, cada uma com o tipo dela. \
                eventos: quando evento acontece neste objeto, chama funcao num script do alvo, ou \
                faz acao (veja acoes) nele; alvo vazio é o próprio objeto; atraso em segundos. Os \
                eventos possíveis estão em eventos_disponiveis, no ler_objeto. oculto começa \
                escondido; na_pausa continua com o jogo pausado; jogador liga a um controle (0 é \
                qualquer).",
            "campos": {
                "logica": nomes::<Logica>(), "evento": nomes::<Ligacao>(),
                "valor": nomes::<Valor>(), "salva": nomes::<Salva>(),
            },
            "exemplo_com_todos_os_campos": em_json(logica()),
        }),
        "acoes" => json!({
            "notas": "O campo acao de um evento em logica. Rajada null usa a quantidade do \
                componente; salvamento 0 é o espaço atual; volumes vão de 0 a 1 no grupo e de 0 a \
                2 no som; segundos 0 é na hora.",
            "acoes": acoes::modelos().iter()
                .map(|a| json!({ "acao": em_json(a), "nome": a.nome() }))
                .collect::<Vec<_>>(),
        }),
        "animacao" => json!({
            "notas": "clipes ajusta as animações do modelo, pelo nome (ler_objeto do modelo lista \
                as que ele tem); quadro é 1/60 s e, com ate, o evento emite nome ao abrir e \
                nome:fim ao fechar. proprias são quadros-chave, em qualquer objeto, relativos ao \
                começo. quadros são animações de folha, num Sprite. Estados são animações ou \
                misturas: transicoes troca de um a outro (de vazio é qualquer um) e precisa de \
                condicoes ou ao_terminar. camadas (até 5) tocam só do osso para baixo. \
                movimento_da_raiz move o objeto com a animação. posicoes só arruma o painel \
                Animador.",
            "parametros_das_condicoes": DA_ENGINE.map(|(n, o_que)| json!({ "nome": n, "o_que": o_que })),
            "outros_parametros": "acao:<nome>, apertou:<nome> e as variáveis do objeto",
            "campos": {
                "animacao": nomes::<Animacao>(), "clipe": nomes::<Clipe>(),
                "evento": nomes::<Marca>(), "propria": nomes::<Propria>(),
                "chave": nomes::<Chave>(), "quadros": nomes::<FolhaDeQuadros>(),
                "mistura": nomes::<Mistura>(), "transicao": nomes::<Transicao>(),
                "condicao": nomes::<Condicao>(), "operador": nomes::<Operador>(),
                "camada": nomes::<CamadaDeOsso>(),
            },
            "exemplo_com_todos_os_campos": em_json(animacao()),
        }),
        "particulas" => json!({
            "notas": "vida em segundos e velocidade em m/s, sorteadas entre os dois valores; \
                abertura em graus (180 é para todos os lados); gravidade 1 cai como um corpo e \
                negativa sobe; cores com transparência; tamanho no começo e no fim. As curvas são \
                pontos (fração da vida, valor) e valem no lugar de tamanho e cor. folha é colunas \
                e linhas da textura. Para uma explosão avulsa, faça um prefab com ao_iniciar e \
                destruir_ao_acabar. outros são mais emissores no mesmo objeto.",
            "campos": {
                "particulas": nomes::<Particulas>(), "emissao": nomes::<FormaDeEmissao>(),
                "forma": nomes::<FormaDaParticula>(), "colisao": nomes::<Colisao>(),
            },
            "padrao": em_json(Particulas::default()),
            "exemplo_com_todos_os_campos": em_json(particulas()),
        }),
        "visual" => json!({
            "notas": "sombra é do Sol, da LuzPontual e do Holofote; o resto é da Camera. \
                ortografica é a altura visível de uma câmera 2D (tire para perspectiva). ceu.luz é \
                quanto o céu ilumina.",
            "campos": {
                "visual": nomes::<Visual>(), "ceu": nomes::<Ceu>(), "fundo": nomes::<Fundo>(),
                "ambiente": nomes::<Ambiente>(), "neblina": nomes::<Neblina>(),
                "queda": nomes::<QuedaDaNeblina>(), "pos": nomes::<Pos>(), "tom": nomes::<Tom>(),
                "desfoque": nomes::<Desfoque>(), "suavizacao": nomes::<Suavizacao>(),
                "qualidade": nomes::<Qualidade>(), "sombra": nomes::<Sombra>(),
            },
            "exemplo_da_camera": em_json(visual_da_camera()),
            "exemplo_de_luz": { "sombra": em_json(Sombra::default()) },
        }),
        "navegacao" => json!({
            "notas": "agente anda sozinho pela área (cenário com colisor sólido e parado): destino \
                Parado, {\"Objeto\": \"Jogador\"}, {\"Ponto\": [x,y,z]} ou Patrulha, que percorre os \
                objetos de patrulha. girar vira o +Z para onde anda. obstaculo fecha a passagem. \
                salto liga este objeto a outro. area multiplica o custo dentro da caixa do objeto. \
                As medidas gerais estão em navegacao, no projeto.",
            "campos": {
                "navegacao": nomes::<Nav>(), "agente": nomes::<Agente>(),
                "destino": nomes::<Destino>(), "salto": nomes::<SaltoNav>(),
            },
            "exemplo_com_todos_os_campos": em_json(navegacao()),
        }),
        "rede" => json!({
            "notas": "Sincroniza o objeto no multiplayer. dono é a vaga de quem controla (0 é o \
                anfitrião). prever roda a função mover na máquina do dono (use com Character \
                Controller). so_com_jogador esconde o objeto de vaga vazia. variaveis são campos \
                do obj enviados a todos, além dos de aparência.",
            "campos": { "rede": nomes::<NaRede>() },
            "exemplo_com_todos_os_campos": em_json(rede()),
        }),
        "no_osso" => json!({
            "notas": "O objeto precisa estar dentro (pai) de um Modelo e segue o osso: arma na mão \
                ou caixa de dano. posicao é em relação ao osso e giro em graus (YXZ). Uma caixa de \
                dano é um Vazio com no_osso e um colisor gatilho, desligado até o golpe (ação \
                Colisor).",
            "campos": { "no_osso": nomes::<NoOsso>() },
            "exemplo_com_todos_os_campos": em_json(NoOsso {
                osso: "mao_d".into(),
                posicao: (0.0, 0.1, 0.0),
                giro: (0.0, 90.0, 0.0),
            }),
        }),
        "material" => json!({
            "notas": "Só cor, metalico e rugosidade são obrigatórios. Vale para formas e para \
                Modelo (sobrescrevendo os materiais do glTF). sem_luz mostra a cor como está. \
                recorte some com o que a textura tem de mais transparente. parametros são os \
                quatro números do shader.",
            "campos": { "material": nomes::<Material>() },
            "exemplo_com_todos_os_campos": em_ron(&material()),
        }),
        "cena" => json!({ "exemplo": CENA }),
        "prefab" => json!({ "exemplo": PREFAB }),
        "idioma" => json!({ "exemplo": IDIOMA }),
        "projeto" => json!({
            "notas": "acoes, scripts_globais e as outras listas são trocadas inteiras. \
                navegacao são as medidas de quem anda (celula é o lado da grade; menor é mais \
                preciso e mais lento). colisores_de_modelos diz o colisor que cada modelo ganha ao \
                ir para a cena.",
            "campos": {
                "projeto": nomes::<ConfigDoProjeto>(),
                "navegacao": nomes::<ConfigDaNavegacao>(),
                "colisores_de_modelos": nomes::<GerarColisor>(),
            },
            "padrao": em_json(ConfigDoProjeto::default()),
            "exemplo_de_navegacao": em_json(ConfigDaNavegacao::default()),
            "exemplo_de_colisores": { "modelos/casa.glb": "Malha" },
            "entradas": {
                "teclas": TECLAS.iter().map(|t| t.0).collect::<Vec<_>>(),
                "mouse": BOTOES.iter().map(|b| b.0).collect::<Vec<_>>(),
                "controle": CONTROLE.iter().map(|c| c.0).collect::<Vec<_>>(),
            },
        }),
        _ => Value::Null,
    };
    saida["formato"] = json!(nome);
    saida["descricao"] = json!(descricao);
    Ok(saida)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{cena, idioma::Idioma};

    /// Todos os campos do tipo aparecem no exemplo dele.
    fn completo<T: DeserializeOwned>(exemplo: &Value) {
        let nomes = nomes::<T>();
        assert!(!nomes.is_empty(), "{}", std::any::type_name::<T>());
        for campo in nomes {
            assert!(
                exemplo.get(&campo).is_some(),
                "{}: falta {campo} em {exemplo}",
                std::any::type_name::<T>()
            );
        }
        serde_json::from_value::<T>(exemplo.clone()).unwrap();
    }

    #[test]
    fn os_exemplos_trazem_todos_os_campos_e_sao_validos() {
        let f = em_json(fisica());
        completo::<Fisica>(&f);
        completo::<Corpo>(&f["corpo"]);
        completo::<Colisor>(&f["colisores"][0]);
        completo::<Junta>(&f["juntas"][0]);
        completo::<Audio>(&em_json(audio()));
        completo::<Logica>(&em_json(logica()));
        let a = em_json(animacao());
        completo::<Animacao>(&a);
        completo::<Clipe>(&a["clipes"]["atacar"]);
        completo::<Chave>(&a["proprias"]["flutuar"]["chaves"][0]);
        completo::<FolhaDeQuadros>(&a["quadros"]["correr"]);
        completo::<Transicao>(&a["transicoes"][0]);
        completo::<CamadaDeOsso>(&a["camadas"][0]);
        completo::<Particulas>(&em_json(particulas()));
        let n = em_json(navegacao());
        completo::<Nav>(&n);
        completo::<NaRede>(&em_json(rede()));
        completo::<Agente>(&n["agente"]);
        completo::<Material>(&em_json(material()));
        let v = em_json(visual_da_camera());
        completo::<Pos>(&v["pos"]);
        completo::<Neblina>(&v["neblina"]);
        visual_da_camera().conferir(&Tipo::Camera).unwrap();
    }

    #[test]
    fn cada_formato_responde_e_os_textos_em_ron_sao_validos() {
        for (nome, _) in FORMATOS {
            let f = formato(nome).unwrap();
            assert_eq!(f["formato"], nome);
            for (grupo, campos) in f["campos"].as_object().into_iter().flatten() {
                assert!(!campos.as_array().unwrap().is_empty(), "{nome}: {grupo}");
            }
        }
        assert!(formato("teleporte").unwrap_err().contains("navegacao"));
        assert_eq!(cena::interpretar(CENA).unwrap().objetos.len(), 5);
        assert_eq!(cena::interpretar(PREFAB).unwrap().objetos.len(), 2);
        Idioma::interpretar(IDIOMA).unwrap();
        ron::from_str::<Material>(&em_ron(&material())).unwrap();
        // Toda ação pronta aparece.
        let nomes = nomes::<AcaoPronta>();
        let modelos: Vec<String> = acoes::modelos().iter().map(|a| format!("{a:?}")).collect();
        for acao in nomes {
            assert!(modelos.iter().any(|m| m.starts_with(&acao)), "{acao}");
        }
    }
}
