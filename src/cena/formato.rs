//! Formato de cena (RON): tipos serializáveis, leitura, validação e gravação.

use std::path::Path;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    animacao::{Animacao, NoOsso},
    audio::Audio,
    fisica::Fisica,
    logica::Logica,
    navegacao::Nav,
    parentesco,
    particulas::Particulas,
    rede::comp::NaRede,
    ui::{
        Ancora,
        elementos::{Alinhamento, Aparencia, Direcao, Opcao, aparencia_padrao, e_sim, sim},
    },
    visual::Visual,
};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Cena {
    pub objetos: Vec<Objeto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Objeto {
    pub nome: String,
    /// Objeto em que este está dentro: a posição dele na lista, contando do zero.
    /// Na memória (`Instantaneo`) é o número `NaCena`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pai: Option<u32>,
    /// Arquivo de material, relativo a `assets/`. Substitui a cor do `tipo`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// Scripts Rhai que rodam no Play, em ordem, relativos a `assets/`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<String>,
    /// Formato antigo: lido e convertido em `scripts`, nunca gravado.
    #[serde(default, skip_serializing)]
    pub script: Option<String>,
    #[serde(default, skip_serializing)]
    pub papel: Option<PapelAntigo>,
    #[serde(default)]
    pub posicao: (f32, f32, f32),
    /// Em graus, ordem XYZ.
    #[serde(default)]
    pub rotacao: (f32, f32, f32),
    #[serde(default = "escala_padrao")]
    pub escala: (f32, f32, f32),
    pub tipo: Tipo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fisica: Option<Fisica>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<Audio>,
    /// Animações de um modelo: a inicial, ajustes e eventos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animacao: Option<Animacao>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub particulas: Option<Particulas>,
    /// Preso a um osso do modelo que é o pai.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_osso: Option<NoOsso>,
    /// Agente, obstáculo, salto e área da navegação.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub navegacao: Option<Nav>,
    /// Sincronização no multiplayer. Ausente nas cenas antigas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rede: Option<NaRede>,
    /// Variáveis do Inspetor, grupos e ligações de eventos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logica: Option<Logica>,
    /// Faz parte de uma cópia de prefab (ou do próprio arquivo de prefab).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefab: Option<DoPrefab>,
    /// Céu, neblina e pós-processamento (câmera) ou sombra (luzes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visual: Option<Visual>,
}

/// De que prefab o objeto veio. A raiz de uma cópia é a `parte` 0; os de
/// dentro pertencem à raiz mais próxima acima deles. Quando uma raiz de prefab
/// está aninhada dentro de outro prefab, `no_pai` guarda o número de parte dela
/// no prefab pai.
#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct DoPrefab {
    /// Relativo a `assets/`.
    pub arquivo: String,
    pub parte: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_pai: Option<u32>,
}

/// O antigo campo `papel`, que virou um script.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum PapelAntigo {
    Jogador,
    Inimigo,
}

impl Objeto {
    /// Converte os campos antigos, para cenas já salvas continuarem abrindo.
    fn atualizar_formato(&mut self) {
        self.scripts.extend(self.script.take());
        if let Some(papel) = self.papel.take() {
            let arquivo = match papel {
                PapelAntigo::Jogador => "scripts/jogador.rhai",
                PapelAntigo::Inimigo => "scripts/inimigo.rhai",
            };
            if !self.scripts.iter().any(|s| s == arquivo) {
                self.scripts.push(arquivo.to_string());
            }
        }
    }
}

/// O que o objeto é. Cores em RGB de 0 a 255.
#[derive(Component, Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Tipo {
    Plano {
        tamanho: f32,
        cor: (u8, u8, u8),
    },
    Capsula {
        raio: f32,
        comprimento: f32,
        cor: (u8, u8, u8),
    },
    Caixa {
        tamanho: (f32, f32, f32),
        cor: (u8, u8, u8),
    },
    Esfera {
        raio: f32,
        cor: (u8, u8, u8),
    },
    Sol {
        lux: f32,
        #[serde(default = "branco", skip_serializing_if = "e_branco")]
        cor: (u8, u8, u8),
        #[serde(default = "sim", skip_serializing_if = "e_sim")]
        ligada: bool,
    },
    Camera,
    /// Campo de alturas pintável, de um arquivo em `terrenos/`.
    Terreno {
        arquivo: String,
    },
    /// Plantas e pedras pintadas, de um arquivo em `vegetacao/`.
    Vegetacao {
        arquivo: String,
    },
    /// Carrega os objetos de outra cena quando o alvo chega perto
    /// (`trechos.rs`).
    Trecho {
        cena: String,
        raio: f32,
        /// Nome do objeto seguido; vazio é a câmera.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        alvo: String,
    },
    /// Só um ponto no mundo, para agrupar outros objetos.
    Vazio,
    LuzPontual {
        lumens: f32,
        alcance: f32,
        #[serde(default = "branco", skip_serializing_if = "e_branco")]
        cor: (u8, u8, u8),
        #[serde(default, skip_serializing_if = "e_zero_f32")]
        raio: f32,
        #[serde(default = "sim", skip_serializing_if = "e_sim")]
        ligada: bool,
    },
    /// Ilumina em cone, na direção para onde o objeto aponta (-Z).
    Holofote {
        lumens: f32,
        alcance: f32,
        /// Abertura do cone externo, em graus, do centro até a borda.
        angulo: f32,
        /// Abertura do cone interno (graus); `None` usa `angulo * 0.8`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        angulo_interno: Option<f32>,
        #[serde(default = "branco", skip_serializing_if = "e_branco")]
        cor: (u8, u8, u8),
        #[serde(default, skip_serializing_if = "e_zero_f32")]
        raio: f32,
        #[serde(default = "sim", skip_serializing_if = "e_sim")]
        ligada: bool,
    },
    /// Um modelo 3D importado (`.glb` ou `.gltf`), relativo a `assets/`.
    Modelo {
        arquivo: String,
    },
    /// Uma imagem 2D no mundo (plano XY), com camada de desenho e folha de quadros.
    Sprite {
        /// Relativo a `assets/`; vazio é um retângulo na cor.
        #[serde(default)]
        arquivo: String,
        #[serde(default = "branco")]
        cor: (u8, u8, u8),
        #[serde(default = "inteiro")]
        opacidade: f32,
        /// Largura e altura em unidades do mundo.
        #[serde(default = "um_por_um")]
        tamanho: (f32, f32),
        /// Camada de desenho (números maiores ficam na frente).
        #[serde(default)]
        camada: i32,
        /// Ordem dentro da mesma camada (números maiores ficam na frente).
        #[serde(default)]
        ordem: i32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        espelhar_x: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        espelhar_y: bool,
        /// Filtro sem borrado (pixel art).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pixelado: bool,
        /// Folha de sprites (colunas, linhas); (1, 1) é a imagem inteira.
        #[serde(default = "folha_padrao", skip_serializing_if = "e_folha_padrao")]
        folha: (u32, u32),
        /// Quadro atual da folha (começando em 0).
        #[serde(default, skip_serializing_if = "e_zero_u32")]
        quadro: u32,
    },
    /// Mapa de blocos 2D (tilemap), pintado no editor e guardado em `mapas/`.
    MapaDeBlocos {
        arquivo: String,
        #[serde(default)]
        camada: i32,
        #[serde(default)]
        ordem: i32,
    },
    /// Raiz da interface do jogo, na resolução em que ela é desenhada. O que
    /// está dentro escala junto com a janela.
    Canvas {
        largura: f32,
        altura: f32,
    },
    /// Um retângulo de cor ou uma imagem `.png` na interface.
    Imagem {
        /// Relativo a `assets/`; vazio é só a cor.
        #[serde(default)]
        arquivo: String,
        cor: (u8, u8, u8),
        #[serde(default = "inteiro")]
        opacidade: f32,
        tamanho: (f32, f32),
        /// Quanto aparece, da esquerda, de 0 a 1 (barras de vida).
        #[serde(default = "inteiro")]
        preenchimento: f32,
        #[serde(default)]
        ancora: Ancora,
    },
    /// Um texto na interface.
    Texto {
        texto: String,
        /// Arquivo de fonte em `assets/`; vazio herda a do projeto.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tipografia: String,
        tamanho: f32,
        cor: (u8, u8, u8),
        #[serde(default = "inteiro")]
        opacidade: f32,
        #[serde(default)]
        ancora: Ancora,
    },
    /// Um botão clicável. O clique emite `ao_clicar`.
    Botao {
        texto: String,
        /// Arquivo de fonte em `assets/`; vazio herda a do projeto.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tipografia: String,
        tamanho: (f32, f32),
        #[serde(default)]
        ancora: Ancora,
        #[serde(default = "sim", skip_serializing_if = "e_sim")]
        ativo: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opcao: Option<Opcao>,
        #[serde(default, skip_serializing_if = "aparencia_padrao")]
        aparencia: Aparencia,
    },
    /// Uma barra deslizante. Mudar emite `ao_mudar`.
    Barra {
        tamanho: (f32, f32),
        #[serde(default)]
        ancora: Ancora,
        valor: f32,
        #[serde(default)]
        minimo: f32,
        #[serde(default = "inteiro")]
        maximo: f32,
        /// Quanto anda nas setas e no controle; 0 é um vigésimo da faixa.
        #[serde(default)]
        passo: f32,
        #[serde(default = "sim", skip_serializing_if = "e_sim")]
        ativo: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opcao: Option<Opcao>,
        #[serde(default, skip_serializing_if = "aparencia_padrao")]
        aparencia: Aparencia,
    },
    /// Uma caixa de marcar. Mudar emite `ao_mudar`.
    Marcacao {
        texto: String,
        /// Arquivo de fonte em `assets/`; vazio herda a do projeto.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tipografia: String,
        tamanho: (f32, f32),
        #[serde(default)]
        ancora: Ancora,
        #[serde(default)]
        marcada: bool,
        #[serde(default = "sim", skip_serializing_if = "e_sim")]
        ativo: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opcao: Option<Opcao>,
        #[serde(default, skip_serializing_if = "aparencia_padrao")]
        aparencia: Aparencia,
    },
    /// Uma lista de opções. Mudar emite `ao_mudar`.
    Lista {
        opcoes: Vec<String>,
        /// Arquivo de fonte em `assets/`; vazio herda a do projeto.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tipografia: String,
        tamanho: (f32, f32),
        #[serde(default)]
        ancora: Ancora,
        #[serde(default)]
        escolhida: u32,
        #[serde(default = "sim", skip_serializing_if = "e_sim")]
        ativo: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opcao: Option<Opcao>,
        #[serde(default, skip_serializing_if = "aparencia_padrao")]
        aparencia: Aparencia,
    },
    /// Arruma o que está dentro em linha ou coluna.
    Grupo {
        #[serde(default)]
        direcao: Direcao,
        #[serde(default)]
        espacamento: f32,
        #[serde(default)]
        margem: f32,
        #[serde(default)]
        alinhamento: Alinhamento,
        /// Zero em um eixo: o tamanho do que está dentro.
        #[serde(default)]
        tamanho: (f32, f32),
        /// Cobre a vista inteira (fundo de um menu).
        #[serde(default)]
        tela_inteira: bool,
        #[serde(default)]
        cor: (u8, u8, u8),
        /// 0 é sem fundo.
        #[serde(default)]
        opacidade: f32,
        #[serde(default)]
        ancora: Ancora,
    },
}

fn inteiro() -> f32 {
    1.0
}

fn branco() -> (u8, u8, u8) {
    (255, 255, 255)
}

fn e_branco(c: &(u8, u8, u8)) -> bool {
    *c == (255, 255, 255)
}

fn e_zero_f32(v: &f32) -> bool {
    *v == 0.0
}

fn um_por_um() -> (f32, f32) {
    (1.0, 1.0)
}

fn folha_padrao() -> (u32, u32) {
    (1, 1)
}

fn e_folha_padrao(f: &(u32, u32)) -> bool {
    *f == (1, 1)
}

fn e_zero_u32(v: &u32) -> bool {
    *v == 0
}

impl Tipo {
    /// É da interface 2D: não tem lugar no mundo.
    pub fn e_interface(&self) -> bool {
        matches!(self, Self::Canvas { .. }) || self.e_elemento()
    }

    /// Um elemento da interface, que vive dentro de um Canvas.
    pub fn e_elemento(&self) -> bool {
        matches!(
            self,
            Self::Imagem { .. }
                | Self::Texto { .. }
                | Self::Botao { .. }
                | Self::Barra { .. }
                | Self::Marcacao { .. }
                | Self::Lista { .. }
                | Self::Grupo { .. }
        )
    }

    /// Reage ao mouse, ao teclado e ao controle.
    pub fn e_clicavel(&self) -> bool {
        matches!(
            self,
            Self::Botao { .. } | Self::Barra { .. } | Self::Marcacao { .. } | Self::Lista { .. }
        )
    }

    pub fn tem_malha(&self) -> bool {
        matches!(
            self,
            Self::Plano { .. } | Self::Capsula { .. } | Self::Caixa { .. } | Self::Esfera { .. }
        )
    }

    /// Aceita `UsaMaterial` (formas primitivas e modelos 3D `.glb`/`.gltf`).
    pub fn aceita_material(&self) -> bool {
        self.tem_malha() || matches!(self, Self::Modelo { .. })
    }
}

pub(super) fn escala_padrao() -> (f32, f32, f32) {
    (1.0, 1.0, 1.0)
}

pub fn ler(caminho: &Path) -> Result<Cena, String> {
    conferir(ler_objetos(caminho)?)
}

/// Uma cena de verdade, e não um prefab: tem uma câmera.
pub fn conferir(cena: Cena) -> Result<Cena, String> {
    let cameras = cena
        .objetos
        .iter()
        .filter(|o| o.tipo == Tipo::Camera)
        .count();
    if cameras != 1 {
        return Err(format!("a cena precisa de 1 câmera, mas tem {cameras}"));
    }
    Ok(cena)
}

/// Lê a lista de objetos sem exigir câmera, para os prefabs.
pub fn ler_objetos(caminho: &Path) -> Result<Cena, String> {
    let texto = crate::arquivos::ler_texto(caminho).map_err(|e| e.to_string())?;
    interpretar(&texto)
}

pub fn interpretar(texto: &str) -> Result<Cena, String> {
    let mut cena: Cena = ron::from_str(texto).map_err(|e| e.to_string())?;
    cena.objetos.iter_mut().for_each(Objeto::atualizar_formato);
    // Um pai que não existe, ou um ciclo, deixaria objetos fora da hierarquia.
    let pai_de = (0..)
        .zip(&cena.objetos)
        .filter_map(|(i, o)| Some((i, o.pai?)))
        .collect();
    for (i, objeto) in (0..).zip(&cena.objetos) {
        if let Some(pai) = objeto.pai
            && (pai as usize >= cena.objetos.len() || parentesco::descende(&pai_de, pai, i))
        {
            return Err(format!("o pai de \"{}\" é inválido", objeto.nome));
        }
    }
    Ok(cena)
}

/// A cena no formato do arquivo.
pub fn texto(cena: &Cena) -> Result<String, String> {
    let formato = ron::ser::PrettyConfig::default().struct_names(false);
    let texto = ron::ser::to_string_pretty(cena, formato).map_err(|e| e.to_string())?;
    Ok(texto + "\n")
}

/// Grava em um arquivo temporário e renomeia, para nunca deixar a cena pela metade.
pub fn gravar(caminho: &Path, cena: &Cena) -> Result<(), String> {
    let temporario = caminho.with_extension("ron.tmp");
    std::fs::write(&temporario, texto(cena)?).map_err(|e| e.to_string())?;
    std::fs::rename(&temporario, caminho).map_err(|e| e.to_string())?;
    crate::vigia::anotar(caminho);
    Ok(())
}
