//! A cena como arquivo de texto (RON): formato, carregamento e gravação.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use bevy::{
    camera::primitives::Aabb,
    gltf::{GltfAssetLabel, GltfLoaderSettings},
    light::CascadeShadowConfigBuilder,
    math::Affine3A,
    prelude::*,
    world_serialization::WorldAssetRoot,
};
use serde::{Deserialize, Serialize};

use crate::{
    animacao::{Animacao, NoOsso},
    audio::Audio,
    config::ConfigDoProjeto,
    fisica::Fisica,
    logica::Logica,
    navegacao::Nav,
    parentesco::{self, Pai},
    particulas::Particulas,
    projeto::{Material, Projeto},
    ui::{
        Ancora,
        elementos::{Alinhamento, Aparencia, Direcao, Opcao, aparencia_padrao, e_sim, sim},
    },
    visual::{
        Visual,
        shader::{ComShader, DoProjeto, ParametrosDoArquivo, Shaders},
        texturas::Texturas,
    },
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
    },
    /// Ilumina em cone, na direção para onde o objeto aponta (-Z).
    Holofote {
        lumens: f32,
        alcance: f32,
        /// Abertura do cone, em graus, do centro até a borda.
        angulo: f32,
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
}

/// A caixa que envolve um modelo, nas medidas dele. Só existe depois que o
/// arquivo carrega.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Limites {
    pub centro: Vec3,
    pub meia: Vec3,
}

/// Junta as caixas das malhas que o modelo criou dentro do objeto.
fn medir_modelos(
    mut commands: Commands,
    objetos: Query<(Entity, &Tipo, Option<&Limites>), With<NaCena>>,
    filhos: Query<&Children>,
    partes: Query<(&Transform, Option<&Aabb>), Without<NaCena>>,
) {
    for (entidade, tipo, atual) in &objetos {
        if !matches!(tipo, Tipo::Modelo { .. }) {
            continue;
        }
        let mut minimo = Vec3::MAX;
        let mut maximo = Vec3::MIN;
        let mut fila = vec![(entidade, Affine3A::IDENTITY)];
        while let Some((pai, acima)) = fila.pop() {
            for &filho in filhos.get(pai).into_iter().flatten() {
                let Ok((transform, aabb)) = partes.get(filho) else {
                    continue;
                };
                let aqui = acima * transform.compute_affine();
                if let Some(aabb) = aabb {
                    for n in 0..8u32 {
                        let sinal = |bit: u32| if n & bit == 0 { -1.0 } else { 1.0 };
                        let meia = Vec3::from(aabb.half_extents);
                        let canto = Vec3::from(aabb.center)
                            + meia * Vec3::new(sinal(1), sinal(2), sinal(4));
                        let canto = aqui.transform_point3(canto);
                        minimo = minimo.min(canto);
                        maximo = maximo.max(canto);
                    }
                }
                fila.push((filho, aqui));
            }
        }
        if minimo.x > maximo.x {
            continue;
        }
        let novo = Limites {
            centro: (minimo + maximo) / 2.0,
            meia: (maximo - minimo) / 2.0,
        };
        if atual != Some(&novo) {
            commands.entity(entidade).insert(novo);
        }
    }
}

fn escala_padrao() -> (f32, f32, f32) {
    (1.0, 1.0, 1.0)
}

#[derive(Component, Debug, Clone, PartialEq)]
pub struct UsaMaterial(pub String);

#[derive(Component, Debug, Clone, PartialEq)]
pub struct UsaScripts(pub Vec<String>);

/// Muda quando um arquivo de material é editado, para os objetos se atualizarem.
#[derive(Resource, Default)]
pub struct VersaoDosMateriais(pub u32);

/// Marca o que pertence à cena. O número guarda a ordem do arquivo.
#[derive(Component)]
pub struct NaCena(pub u32);

/// Retrato da cena em memória, com o número de cada objeto. Usado no desfazer e no Play.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Instantaneo(pub Vec<(u32, Objeto)>);

impl Instantaneo {
    pub fn cena(&self) -> Cena {
        // No arquivo o pai é a posição na lista, que não tem os buracos dos números.
        let indice = |numero: u32| self.0.iter().position(|(n, _)| *n == numero);
        let objetos = self.0.iter().map(|(_, o)| Objeto {
            pai: o.pai.and_then(indice).map(|i| i as u32),
            ..o.clone()
        });
        Cena {
            objetos: objetos.collect(),
        }
    }
}

#[derive(Resource)]
pub struct ArquivoDaCena {
    /// Como a cena está no disco, para saber se há mudanças não salvas.
    pub salvo: Option<Cena>,
    pub caminho: PathBuf,
    /// Falso se a última leitura falhou: salvar apagaria o arquivo com erro.
    pub pode_salvar: bool,
    pub aviso: String,
    /// O texto do arquivo como o editor o conhece; `None` sem ter lido.
    pub no_disco: Option<String>,
    /// Outro programa mexeu na cena e o editor ainda não resolveu.
    pub mudou_fora: bool,
    /// Um salvamento foi recusado por causa disso.
    pub recusou: bool,
    /// Lida há pouco: o editor anota como ela ficou na tela.
    pub assentar: bool,
}

impl ArquivoDaCena {
    pub fn novo(caminho: PathBuf) -> Self {
        Self {
            caminho,
            salvo: None,
            pode_salvar: false,
            aviso: String::new(),
            no_disco: None,
            mudou_fora: false,
            recusou: false,
            assentar: false,
        }
    }

    /// Se gravar agora apagaria algo que o editor não leu. Sem arquivo, não.
    pub fn mudou_no_disco(&self) -> bool {
        match crate::arquivos::ler_texto(&self.caminho) {
            Ok(texto) => self.no_disco.as_ref() != Some(&texto),
            Err(erro) => erro.kind() != std::io::ErrorKind::NotFound,
        }
    }

    /// Recusa o salvamento e pede para o editor resolver.
    pub fn recusar(&mut self) -> String {
        self.mudou_fora = true;
        self.recusou = true;
        "não salvo: a cena mudou no disco".to_string()
    }

    /// Chame depois de ler ou gravar o arquivo.
    pub fn conhecer_o_disco(&mut self) {
        self.no_disco = crate::arquivos::ler_texto(&self.caminho).ok();
        self.mudou_fora = false;
        self.recusou = false;
    }
}

#[derive(Message, Clone)]
pub enum PedidoDeCena {
    Salvar,
    /// Grava em outro arquivo, que passa a ser o da cena aberta.
    SalvarComo(PathBuf),
    Carregar,
    Abrir(PathBuf),
    Restaurar(Instantaneo),
    /// Troca os objetos pelos desta cena, lida do arquivo aberto (o texto).
    Substituir(Cena, String),
}

pub struct CenaPlugin;

/// Onde a cena é salva, aberta e restaurada, em `Last`.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CenaNoFimDoQuadro;

impl Plugin for CenaPlugin {
    fn build(&self, app: &mut App) {
        let caminho = std::env::var_os("CHRONOS_CENA")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let projeto = Projeto::default();
                let inicial = ConfigDoProjeto::carregar(&projeto).cena_inicial;
                projeto.raiz.join(inicial)
            });
        app.init_resource::<Projeto>()
            .init_resource::<VersaoDosMateriais>();
        app.insert_resource(ArquivoDaCena::novo(caminho))
            .add_message::<PedidoDeCena>()
            .add_systems(Startup, pedir_carregamento)
            .add_systems(PreUpdate, aplicar_tipo)
            .add_systems(Update, medir_modelos)
            .add_systems(
                Last,
                (parentesco::seguir_pais, atender_pedidos)
                    .chain()
                    .in_set(CenaNoFimDoQuadro),
            );
    }
}

fn pedir_carregamento(mut pedidos: MessageWriter<PedidoDeCena>) {
    pedidos.write(PedidoDeCena::Carregar);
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
        if let Some(pai) = objeto.pai {
            if pai as usize >= cena.objetos.len() || parentesco::descende(&pai_de, pai, i) {
                return Err(format!("o pai de \"{}\" é inválido", objeto.nome));
            }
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

pub type DadosDaCena<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static NaCena,
        &'static Name,
        &'static Transform,
        &'static Tipo,
        Option<&'static UsaMaterial>,
        Option<&'static UsaScripts>,
        Option<&'static Fisica>,
        Option<&'static Pai>,
        Option<&'static Audio>,
        Option<&'static DoPrefab>,
        Option<&'static Logica>,
        Option<&'static Animacao>,
        Option<&'static Particulas>,
        (
            Option<&'static NoOsso>,
            Option<&'static Nav>,
            Option<&'static Visual>,
        ),
    ),
>;

fn atender_pedidos(
    mut pedidos: MessageReader<PedidoDeCena>,
    mut arquivo: ResMut<ArquivoDaCena>,
    mut commands: Commands,
    objetos: DadosDaCena,
) {
    for pedido in pedidos.read() {
        let resultado = match pedido {
            PedidoDeCena::Restaurar(retrato) => {
                restaurar(&mut commands, &objetos, retrato);
                continue;
            }
            PedidoDeCena::Salvar if !arquivo.pode_salvar => {
                Err("não salvo por cima de um arquivo que não foi lido".to_string())
            }
            PedidoDeCena::Salvar if arquivo.mudou_no_disco() => Err(arquivo.recusar()),
            PedidoDeCena::Salvar => {
                let cena = capturar(&objetos).cena();
                gravar(&arquivo.caminho, &cena).map(|()| {
                    arquivo.salvo = Some(cena);
                    arquivo.conhecer_o_disco();
                    "Cena salva"
                })
            }
            PedidoDeCena::SalvarComo(caminho) => {
                let cena = capturar(&objetos).cena();
                gravar(caminho, &cena).map(|()| {
                    arquivo.caminho = caminho.clone();
                    arquivo.salvo = Some(cena);
                    arquivo.pode_salvar = true;
                    arquivo.conhecer_o_disco();
                    "Cena salva"
                })
            }
            PedidoDeCena::Carregar | PedidoDeCena::Abrir(_) => {
                if let PedidoDeCena::Abrir(caminho) = pedido {
                    arquivo.caminho = caminho.clone();
                }
                let lido = crate::arquivos::ler_texto(&arquivo.caminho)
                    .map_err(|e| e.to_string())
                    .and_then(|t| Ok((interpretar(&t).and_then(conferir)?, t)));
                match lido {
                    Ok((cena, texto)) => {
                        povoar(&mut commands, &objetos, &mut arquivo, cena, texto);
                        Ok("Cena carregada")
                    }
                    Err(erro) => {
                        arquivo.pode_salvar = false;
                        arquivo.no_disco = None;
                        Err(erro)
                    }
                }
            }
            PedidoDeCena::Substituir(cena, texto) => {
                let (cena, texto) = (cena.clone(), texto.clone());
                povoar(&mut commands, &objetos, &mut arquivo, cena, texto);
                Ok("Cena recarregada do disco")
            }
        };
        arquivo.aviso = match resultado {
            Ok(texto) => texto.to_string(),
            Err(erro) => {
                error!("{}: {erro}", arquivo.caminho.display());
                format!("Erro: {erro}")
            }
        };
    }
}

/// Troca os objetos da tela pelos de uma cena lida do arquivo aberto.
fn povoar(
    commands: &mut Commands,
    objetos: &DadosDaCena,
    arquivo: &mut ArquivoDaCena,
    cena: Cena,
    texto: String,
) {
    for (entidade, ..) in objetos {
        commands.entity(entidade).despawn();
    }
    for (ordem, objeto) in cena.objetos.iter().enumerate() {
        criar(commands, ordem as u32, objeto.clone());
    }
    arquivo.salvo = Some(cena);
    arquivo.pode_salvar = true;
    arquivo.no_disco = Some(texto);
    arquivo.mudou_fora = false;
    arquivo.recusou = false;
    arquivo.assentar = true;
}

/// Altera os objetos no lugar, para a seleção e as câmeras não serem recriadas.
pub fn restaurar(commands: &mut Commands, objetos: &DadosDaCena, retrato: &Instantaneo) {
    let mut faltando: Vec<_> = retrato.0.iter().collect();
    for (entidade, ordem, _, _, tipo, ..) in objetos {
        let achado = faltando.iter().position(|(n, o)| {
            *n == ordem.0 && std::mem::discriminant(&o.tipo) == std::mem::discriminant(tipo)
        });
        let Some(indice) = achado else {
            commands.entity(entidade).despawn();
            continue;
        };
        let (_, objeto) = faltando.remove(indice);
        let mut alvo = commands.entity(entidade);
        alvo.insert((Name::new(objeto.nome.clone()), transform_de(objeto)));
        // Reinserir o mesmo `Tipo` recriaria a malha sem necessidade.
        if objeto.tipo != *tipo {
            alvo.insert(objeto.tipo.clone());
        }
        // O Play pode ter escondido o objeto.
        if !objeto.tipo.e_interface() {
            alvo.insert(Visibility::Inherited);
        }
        // Sempre reinserido: esquece onde o pai estava antes de restaurar.
        match objeto.pai {
            Some(pai) => alvo.insert(Pai::novo(pai)),
            None => alvo.remove::<Pai>(),
        };
        match &objeto.prefab {
            Some(prefab) => alvo.insert(prefab.clone()),
            None => alvo.remove::<DoPrefab>(),
        };
        match &objeto.audio {
            Some(audio) => alvo.insert(audio.clone()),
            None => alvo.remove::<Audio>(),
        };
        match &objeto.animacao {
            Some(animacao) => alvo.insert(animacao.clone()),
            None => alvo.remove::<Animacao>(),
        };
        match &objeto.no_osso {
            Some(no_osso) => alvo.insert(no_osso.clone()),
            None => alvo.remove::<NoOsso>(),
        };
        match &objeto.navegacao {
            Some(nav) => alvo.insert(nav.clone()),
            None => alvo.remove::<Nav>(),
        };
        match &objeto.visual {
            Some(visual) => alvo.insert(visual.clone()),
            None => alvo.remove::<Visual>(),
        };
        match &objeto.particulas {
            Some(particulas) => alvo.insert(particulas.clone()),
            None => alvo.remove::<Particulas>(),
        };
        match &objeto.material {
            Some(arquivo) => alvo.insert(UsaMaterial(arquivo.clone())),
            None => alvo.remove::<UsaMaterial>(),
        };
        match &objeto.fisica {
            Some(fisica) => alvo.insert(fisica.clone()),
            None => alvo.remove::<Fisica>(),
        };
        match &objeto.logica {
            Some(logica) => alvo.insert(logica.clone()),
            None => alvo.remove::<Logica>(),
        };
        match objeto.scripts.is_empty() {
            false => alvo.insert(UsaScripts(objeto.scripts.clone())),
            true => alvo.remove::<UsaScripts>(),
        };
    }
    for (ordem, objeto) in faltando {
        criar(commands, *ordem, objeto.clone());
    }
}

pub fn transform_de(objeto: &Objeto) -> Transform {
    let (x, y, z) = objeto.rotacao;
    Transform {
        translation: objeto.posicao.into(),
        rotation: Quat::from_euler(
            EulerRot::XYZ,
            x.to_radians(),
            y.to_radians(),
            z.to_radians(),
        ),
        scale: objeto.escala.into(),
    }
}

pub fn criar(commands: &mut Commands, ordem: u32, objeto: Objeto) -> Entity {
    let transform = transform_de(&objeto);
    let mut entidade = commands.spawn((
        NaCena(ordem),
        Name::new(objeto.nome),
        transform,
        objeto.tipo,
    ));
    if let Some(pai) = objeto.pai {
        entidade.insert(Pai::novo(pai));
    }
    if let Some(prefab) = objeto.prefab {
        entidade.insert(prefab);
    }
    if let Some(audio) = objeto.audio {
        entidade.insert(audio);
    }
    if let Some(arquivo) = objeto.material {
        entidade.insert(UsaMaterial(arquivo));
    }
    if !objeto.scripts.is_empty() {
        entidade.insert(UsaScripts(objeto.scripts));
    }
    if let Some(fisica) = objeto.fisica {
        entidade.insert(fisica);
    }
    if let Some(animacao) = objeto.animacao {
        entidade.insert(animacao);
    }
    if let Some(particulas) = objeto.particulas {
        entidade.insert(particulas);
    }
    if let Some(no_osso) = objeto.no_osso {
        entidade.insert(no_osso);
    }
    if let Some(nav) = objeto.navegacao {
        entidade.insert(nav);
    }
    if let Some(logica) = objeto.logica {
        entidade.insert(logica);
    }
    if let Some(visual) = objeto.visual {
        entidade.insert(visual);
    }
    entidade.id()
}

/// A última leitura boa de cada prefab.
pub type PrefabsBons = std::collections::HashMap<std::path::PathBuf, Vec<Objeto>>;

/// Os objetos do prefab. Enquanto outro programa o escreve (existe, mas não se
/// lê), vale a última leitura boa.
fn ler_prefab(caminho: &Path, bons: &mut PrefabsBons) -> Result<Vec<Objeto>, String> {
    match ler_objetos(caminho) {
        Ok(cena) => {
            bons.insert(caminho.to_path_buf(), cena.objetos.clone());
            Ok(cena.objetos)
        }
        Err(erro) if caminho.exists() => bons.get(caminho).cloned().ok_or(erro),
        Err(erro) => {
            bons.remove(caminho);
            Err(erro)
        }
    }
}

/// Uma cópia de prefab criada por um script: a raiz vai para `posicao` com o
/// nome dado, e os de dentro mantêm a distância dela.
pub fn instanciar(
    commands: &mut Commands,
    caminho: &Path,
    nome: &str,
    posicao: Vec3,
    primeiro: u32,
    ocupados: &mut std::collections::BTreeSet<String>,
    bons: &mut PrefabsBons,
) -> Result<u32, String> {
    let mut objetos = ler_prefab(caminho, bons)?;
    if objetos.iter().any(|o| o.tipo == Tipo::Camera) {
        return Err("um prefab com câmera não pode ser criado".into());
    }
    let raiz = objetos.iter().position(|o| o.pai.is_none());
    let raiz = raiz.ok_or("o prefab está vazio")?;
    let deslocamento = posicao - Vec3::from(objetos[raiz].posicao);
    // Os nomes de antes, para juntas e eventos entre eles apontarem para a cópia.
    let mut nomes = std::collections::HashMap::new();
    for (i, objeto) in objetos.iter().enumerate() {
        let novo = if i == raiz {
            nome.to_string()
        } else {
            let mut novo = objeto.nome.clone();
            let mut n = 1;
            while !ocupados.insert(novo.clone()) {
                n += 1;
                novo = format!("{} {n}", objeto.nome);
            }
            novo
        };
        nomes.insert(objeto.nome.clone(), novo);
    }
    let total = objetos.len() as u32;
    for (i, objeto) in objetos.iter_mut().enumerate() {
        objeto.nome = nomes[&objeto.nome].clone();
        objeto.pai = objeto.pai.map(|p| primeiro + p);
        objeto.posicao = (Vec3::from(objeto.posicao) + deslocamento).into();
        for junta in objeto.fisica.iter_mut().flat_map(|f| &mut f.juntas) {
            if let Some(novo) = junta.com.as_ref().and_then(|c| nomes.get(c)) {
                junta.com = Some(novo.clone());
            }
        }
        for ligacao in objeto.logica.iter_mut().flat_map(|l| &mut l.eventos) {
            if let Some(novo) = nomes.get(&ligacao.alvo) {
                ligacao.alvo = novo.clone();
            }
        }
        criar(commands, primeiro + i as u32, objeto.clone());
    }
    Ok(total)
}

/// Câmeras e luzes do arquivo ficam de fora: a cena manda nisso.
fn ajustar_gltf(ajustes: &mut GltfLoaderSettings) {
    ajustes.load_cameras = false;
    ajustes.load_lights = false;
}

/// O arquivo inteiro do modelo, com os mesmos ajustes da cena dele.
pub fn carregar_gltf(servidor: &AssetServer, arquivo: &str) -> Handle<bevy::gltf::Gltf> {
    servidor
        .load_builder()
        .with_settings(ajustar_gltf)
        .load(PathBuf::from(arquivo))
}

/// A cena 0 de um modelo, sem as câmeras e luzes dele.
pub fn carregar_cena_do_modelo(
    servidor: &AssetServer,
    arquivo: &str,
) -> Handle<bevy::world_serialization::WorldAsset> {
    servidor
        .load_builder()
        .with_settings(ajustar_gltf)
        .load(GltfAssetLabel::Scene(0).from_asset(PathBuf::from(arquivo)))
}

/// Cria ou atualiza malha, material e luz quando o `Tipo` ou o material mudam.
/// Assim o editor só precisa alterar os componentes.
#[allow(clippy::too_many_arguments)]
fn aplicar_tipo(
    mut commands: Commands,
    objetos: Query<(
        Entity,
        Ref<Tipo>,
        Option<Ref<UsaMaterial>>,
        Option<Ref<Visual>>,
    )>,
    mut removidos: RemovedComponents<UsaMaterial>,
    mut sem_visual: RemovedComponents<Visual>,
    // Sem eles (nos testes), materiais saem sem textura nem shader.
    imagens: Option<ResMut<Assets<Image>>>,
    mut texturas: Option<ResMut<Texturas>>,
    mut shaders: Option<ResMut<Shaders>>,
    codigos: Option<ResMut<Assets<bevy::shader::Shader>>>,
    com_shader: Option<ResMut<Assets<ComShader>>>,
    versao: Res<VersaoDosMateriais>,
    projeto: Res<Projeto>,
    // Sem ele (nos testes), os modelos não carregam.
    servidor: Option<Res<AssetServer>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materiais: ResMut<Assets<StandardMaterial>>,
    // O último material bom de cada arquivo, enquanto outro programa o escreve.
    mut ultimos: Local<HashMap<String, Material>>,
) {
    let removidos: Vec<Entity> = removidos.read().collect();
    let sem_visual: Vec<Entity> = sem_visual.read().collect();
    let (mut imagens, mut codigos, mut com_shader) = (imagens, codigos, com_shader);
    for (entidade, tipo, usa, visual) in &objetos {
        // A sombra é do componente de luz, que se refaz junto.
        let luz_mudou = matches!(
            *tipo,
            Tipo::Sol { .. } | Tipo::LuzPontual { .. } | Tipo::Holofote { .. }
        ) && (sem_visual.contains(&entidade)
            || visual.as_ref().is_some_and(|v| v.is_changed()));
        let sombra = visual
            .as_ref()
            .and_then(|v| v.sombra.clone())
            .unwrap_or_default();
        let mudou = luz_mudou
            || tipo.is_changed()
            || removidos.contains(&entidade)
            || usa
                .as_ref()
                .is_some_and(|m| m.is_changed() || versao.is_changed());
        if !mudou {
            continue;
        }
        // Sem arquivo (ou com arquivo quebrado), vale a cor do `Tipo`.
        let do_arquivo = usa.as_ref().and_then(|m| {
            let caminho = projeto.raiz.join(&m.0);
            match Material::ler(&caminho) {
                Ok(lido) => {
                    ultimos.insert(m.0.clone(), lido.clone());
                    Some(lido)
                }
                Err(_) if caminho.exists() => ultimos.get(&m.0).cloned(),
                Err(_) => None,
            }
        });
        // O material pronto do objeto, comum ou com shader.
        if tipo.tem_malha() {
            let cor = match *tipo {
                Tipo::Plano { cor, .. }
                | Tipo::Capsula { cor, .. }
                | Tipo::Caixa { cor, .. }
                | Tipo::Esfera { cor, .. } => cor,
                _ => default(),
            };
            let dados = do_arquivo.unwrap_or(Material {
                cor,
                rugosidade: 0.5,
                ..default()
            });
            let mut textura = |arquivo: &str, e_cor: bool| {
                texturas
                    .as_mut()?
                    .carregar(&projeto.raiz, arquivo, e_cor, imagens.as_mut()?)
            };
            let base = material_padrao(&dados, &mut textura);
            let shader = (!dados.shader.is_empty())
                .then(|| {
                    shaders
                        .as_mut()?
                        .carregar(&projeto.raiz, &dados.shader, codigos.as_mut()?)
                })
                .flatten();
            let mut alvo = commands.entity(entidade);
            match (shader, com_shader.as_mut()) {
                (Some(shader), Some(com_shader)) => {
                    let parametros = Vec4::from(<[f32; 4]>::from(dados.parametros));
                    let novo = com_shader.add(ComShader {
                        extension: DoProjeto {
                            parametros,
                            textura: textura(&dados.textura, true),
                            shader,
                        },
                        base,
                    });
                    alvo.insert((MeshMaterial3d(novo), ParametrosDoArquivo(parametros)));
                    alvo.remove::<MeshMaterial3d<StandardMaterial>>();
                }
                _ => {
                    alvo.insert(MeshMaterial3d(materiais.add(base)));
                    alvo.remove::<(MeshMaterial3d<ComShader>, ParametrosDoArquivo)>();
                }
            }
        }
        let mut entidade = commands.entity(entidade);
        match *tipo {
            Tipo::Modelo { ref arquivo } => {
                if tipo.is_changed()
                    && let Some(servidor) = &servidor
                {
                    let cena = carregar_cena_do_modelo(servidor, arquivo);
                    entidade.insert((WorldAssetRoot(cena), Visibility::default()));
                }
                &mut entidade
            }
            Tipo::Plano { tamanho, .. } => entidade.insert(Mesh3d(meshes.add(da_forma(
                &tipo,
                Plane3d::default().mesh().size(tamanho, tamanho),
            )))),
            Tipo::Capsula {
                raio, comprimento, ..
            } => entidade.insert(Mesh3d(
                meshes.add(da_forma(&tipo, Capsule3d::new(raio, comprimento))),
            )),
            Tipo::Caixa {
                tamanho: (x, y, z), ..
            } => entidade.insert(Mesh3d(meshes.add(da_forma(&tipo, Cuboid::new(x, y, z))))),
            Tipo::Esfera { raio, .. } => entidade.insert(Mesh3d(
                meshes.add(da_forma(&tipo, Sphere::new(raio).mesh().uv(48, 24))),
            )),
            Tipo::Sol { lux } => entidade.insert((
                DirectionalLight {
                    illuminance: lux,
                    shadow_maps_enabled: sombra.ligada,
                    shadow_depth_bias: DirectionalLight::DEFAULT_SHADOW_DEPTH_BIAS * sombra.vies,
                    shadow_normal_bias: DirectionalLight::DEFAULT_SHADOW_NORMAL_BIAS * sombra.vies,
                    ..default()
                },
                CascadeShadowConfigBuilder {
                    maximum_distance: sombra.distancia,
                    first_cascade_far_bound: (sombra.distancia / 15.0).max(1.0),
                    ..default()
                }
                .build(),
            )),
            Tipo::Camera => entidade.insert(Camera3d::default()),
            // A malha vem de `terreno.rs`, `sprite.rs`, `mapa.rs` e a interface, de `ui.rs`.
            Tipo::Terreno { .. }
            | Tipo::Vegetacao { .. }
            | Tipo::Trecho { .. }
            | Tipo::Sprite { .. }
            | Tipo::MapaDeBlocos { .. }
            | Tipo::Vazio
            | Tipo::Canvas { .. }
            | Tipo::Imagem { .. }
            | Tipo::Texto { .. }
            | Tipo::Botao { .. }
            | Tipo::Barra { .. }
            | Tipo::Marcacao { .. }
            | Tipo::Lista { .. }
            | Tipo::Grupo { .. } => &mut entidade,
            Tipo::LuzPontual { lumens, alcance } => entidade.insert(PointLight {
                intensity: lumens,
                range: alcance,
                shadow_maps_enabled: sombra.ligada,
                shadow_depth_bias: PointLight::DEFAULT_SHADOW_DEPTH_BIAS * sombra.vies,
                shadow_normal_bias: PointLight::DEFAULT_SHADOW_NORMAL_BIAS * sombra.vies,
                ..default()
            }),
            Tipo::Holofote {
                lumens,
                alcance,
                angulo,
            } => entidade.insert(SpotLight {
                intensity: lumens,
                range: alcance,
                outer_angle: angulo.to_radians(),
                inner_angle: angulo.to_radians() * 0.8,
                shadow_maps_enabled: sombra.ligada,
                shadow_depth_bias: SpotLight::DEFAULT_SHADOW_DEPTH_BIAS * sombra.vies,
                shadow_normal_bias: SpotLight::DEFAULT_SHADOW_NORMAL_BIAS * sombra.vies,
                ..default()
            }),
        };
    }
}

/// A malha de uma forma, com tangentes (para o mapa de relevo) e o segundo UV
/// (para a luz pré-calculada).
fn da_forma(tipo: &Tipo, forma: impl Into<Mesh>) -> Mesh {
    let mut malha: Mesh = forma.into();
    crate::luz::com_uv2(&mut malha, tipo);
    if let Err(erro) = malha.generate_tangents() {
        warn!("tangentes: {erro}");
    }
    malha
}

/// O material do Bevy feito dos dados do arquivo.
pub fn material_padrao(
    m: &Material,
    textura: &mut impl FnMut(&str, bool) -> Option<Handle<Image>>,
) -> StandardMaterial {
    let emissiva = Color::srgb_u8(m.cor_emissiva.0, m.cor_emissiva.1, m.cor_emissiva.2);
    let alpha_mode = if m.opacidade < 1.0 {
        AlphaMode::Blend
    } else if m.recorte > 0.0 {
        AlphaMode::Mask(m.recorte)
    } else {
        AlphaMode::Opaque
    };
    let com_metal = textura(&m.textura_de_metal, false);
    let textura_emissiva = textura(&m.textura_emissiva, true);
    StandardMaterial {
        base_color: Color::srgb_u8(m.cor.0, m.cor.1, m.cor.2).with_alpha(m.opacidade),
        base_color_texture: textura(&m.textura, true),
        // Com o mapa, os números multiplicam: 1 deixa o mapa mandar.
        metallic: m.metalico,
        perceptual_roughness: m.rugosidade,
        metallic_roughness_texture: com_metal,
        normal_map_texture: textura(&m.normal, false),
        occlusion_texture: textura(&m.oclusao, false),
        emissive: emissiva.to_linear() * m.brilho,
        emissive_texture: textura_emissiva,
        uv_transform: bevy::math::Affine2::from_scale_angle_translation(
            Vec2::from(m.repeticao),
            0.0,
            Vec2::from(m.deslocamento),
        ),
        alpha_mode,
        unlit: m.sem_luz,
        double_sided: m.dupla_face,
        cull_mode: (!m.dupla_face).then_some(bevy::render::render_resource::Face::Back),
        ..default()
    }
}

/// Quatro casas decimais bastam e evitam ruído como `-0.0000001` no arquivo.
fn arredondar(v: Vec3) -> (f32, f32, f32) {
    let f = |n: f32| (n * 10_000.0).round() / 10_000.0 + 0.0;
    (f(v.x), f(v.y), f(v.z))
}

/// -180 e 180 são o mesmo ângulo: grava sempre 180, para o arquivo não oscilar.
fn sem_menos_180((x, y, z): (f32, f32, f32)) -> (f32, f32, f32) {
    let f = |n: f32| if n == -180.0 { 180.0 } else { n };
    (f(x), f(y), f(z))
}

/// Grava o `Transform` no formato do arquivo.
pub fn posicionar(objeto: &mut Objeto, transform: &Transform) {
    let (x, y, z) = transform.rotation.to_euler(EulerRot::XYZ);
    objeto.posicao = arredondar(transform.translation);
    objeto.rotacao = sem_menos_180(arredondar(
        Vec3::new(x, y, z) * 180.0 / std::f32::consts::PI,
    ));
    objeto.escala = arredondar(transform.scale);
}

/// Monta a descrição da cena a partir do que está na tela.
pub fn capturar(objetos: &DadosDaCena) -> Instantaneo {
    let mut lista: Vec<_> = objetos.iter().collect();
    lista.sort_by_key(|item| item.1.0);

    let objetos = lista
        .into_iter()
        .map(
            |(
                _,
                ordem,
                nome,
                transform,
                tipo,
                material,
                scripts,
                fisica,
                pai,
                audio,
                prefab,
                logica,
                animacao,
                particulas,
                (no_osso, nav, visual),
            )| {
                let mut objeto = Objeto {
                    nome: nome.to_string(),
                    pai: pai.map(|p| p.numero),
                    papel: None,
                    material: material.map(|m| m.0.clone()),
                    scripts: scripts.map_or_else(Vec::new, |s| s.0.clone()),
                    script: None,
                    posicao: default(),
                    rotacao: default(),
                    escala: escala_padrao(),
                    tipo: tipo.clone(),
                    fisica: fisica.filter(|f| !f.vazia()).cloned(),
                    audio: audio.cloned(),
                    animacao: animacao.cloned(),
                    particulas: particulas.cloned(),
                    no_osso: no_osso.cloned(),
                    navegacao: nav.cloned(),
                    prefab: prefab.cloned(),
                    logica: logica.filter(|l| !l.vazia()).cloned(),
                    visual: visual.filter(|v| !v.vazio()).cloned(),
                };
                posicionar(&mut objeto, transform);
                // Quem segue um osso tem a posição recalculada a cada quadro:
                // gravá-la deixaria a cena sempre "não salva".
                if objeto.no_osso.is_some() {
                    objeto.posicao = default();
                    objeto.rotacao = default();
                }
                (ordem.0, objeto)
            },
        )
        .collect();
    Instantaneo(objetos)
}

#[cfg(test)]
mod testes {
    #[test]
    fn um_prefab_pela_metade_ainda_cria_a_ultima_leitura_boa() {
        let pasta = std::env::temp_dir().join(format!("chronos-prefab-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join("bala.ron");
        let mut bons = super::PrefabsBons::default();
        let bom = "(objetos: [(nome: \"Bala\", tipo: Vazio)])";
        std::fs::write(&caminho, bom).unwrap();
        assert_eq!(super::ler_prefab(&caminho, &mut bons).unwrap().len(), 1);
        std::fs::write(&caminho, &bom[..bom.len() / 2]).unwrap();
        assert_eq!(super::ler_prefab(&caminho, &mut bons).unwrap().len(), 1);
        std::fs::remove_file(&caminho).unwrap();
        assert!(super::ler_prefab(&caminho, &mut bons).is_err());
        std::fs::remove_dir_all(pasta).unwrap();
    }

    use super::*;

    fn app_sem_janela(caminho: &Path) -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .add_plugins(CenaPlugin);
        app.world_mut().resource_mut::<ArquivoDaCena>().caminho = caminho.into();
        app.update();
        app
    }

    fn pedir(app: &mut App, pedido: PedidoDeCena) {
        app.world_mut().write_message(pedido);
        app.update();
    }

    fn temporario(nome: &str) -> PathBuf {
        std::env::temp_dir().join(format!("chronos-{}-{nome}.ron", std::process::id()))
    }

    #[test]
    fn edicao_salva_volta_ao_recarregar() {
        let caminho = temporario("ida-e-volta");
        let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
        std::fs::copy(&original, &caminho).unwrap();
        let mut app = app_sem_janela(&caminho);

        // Sem mexer em nada, salvar mantém o mesmo conteúdo.
        pedir(&mut app, PedidoDeCena::Salvar);
        assert_eq!(ler(&caminho).unwrap(), ler(&original).unwrap());

        let mut consulta = app.world_mut().query::<(&Name, &mut Transform)>();
        for (nome, mut transform) in consulta.iter_mut(app.world_mut()) {
            if nome.as_str() == "Jogador" {
                transform.translation.x = 3.5;
            }
        }
        pedir(&mut app, PedidoDeCena::Salvar);
        pedir(&mut app, PedidoDeCena::Carregar);
        pedir(&mut app, PedidoDeCena::Salvar);

        let salva = ler(&caminho).unwrap();
        assert_eq!(salva.objetos.len(), 5);
        assert_eq!(salva.objetos[1].posicao.0, 3.5);
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn mudar_o_tipo_atualiza_a_malha_e_e_salvo() {
        let caminho = temporario("tipo");
        let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
        std::fs::copy(original, &caminho).unwrap();
        let mut app = app_sem_janela(&caminho);
        app.update();

        let mut consulta = app
            .world_mut()
            .query::<(Entity, &mut Tipo, &Mesh3d, &Name)>();
        let (jogador, malha_antes) = {
            let (entidade, mut tipo, malha, _) = consulta
                .iter_mut(app.world_mut())
                .find(|item| item.3.as_str() == "Jogador")
                .unwrap();
            *tipo = Tipo::Caixa {
                tamanho: (1.0, 2.0, 3.0),
                cor: (1, 2, 3),
            };
            (entidade, malha.0.id())
        };
        app.update();
        assert_ne!(
            app.world().get::<Mesh3d>(jogador).unwrap().0.id(),
            malha_antes
        );

        pedir(&mut app, PedidoDeCena::Salvar);
        let salva = ler(&caminho).unwrap();
        assert_eq!(
            salva.objetos[1].tipo,
            Tipo::Caixa {
                tamanho: (1.0, 2.0, 3.0),
                cor: (1, 2, 3),
            }
        );
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn restaurar_traz_de_volta_o_que_foi_excluido() {
        use bevy::ecs::system::RunSystemOnce;

        let caminho = temporario("restaurar");
        let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
        std::fs::copy(original, &caminho).unwrap();
        let mut app = app_sem_janela(&caminho);
        let retrato = |app: &mut App| {
            app.world_mut()
                .run_system_once(|objetos: DadosDaCena| capturar(&objetos))
                .unwrap()
        };
        let antes = retrato(&mut app);

        let mut consulta = app.world_mut().query::<(Entity, &Name)>();
        let (jogador, _) = consulta
            .iter(app.world())
            .find(|(_, n)| n.as_str() == "Jogador")
            .unwrap();
        app.world_mut().despawn(jogador);
        assert_eq!(retrato(&mut app).0.len(), antes.0.len() - 1);

        pedir(&mut app, PedidoDeCena::Restaurar(antes.clone()));
        assert_eq!(retrato(&mut app), antes);
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn papel_antigo_vira_script_e_some_do_arquivo() {
        let caminho = temporario("papel");
        let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
        std::fs::copy(original, &caminho).unwrap();
        let mut app = app_sem_janela(&caminho);

        pedir(&mut app, PedidoDeCena::Salvar);
        let salva = ler(&caminho).unwrap();
        assert_eq!(salva.objetos[1].scripts, ["scripts/jogador.rhai"]);
        assert_eq!(salva.objetos[2].scripts, ["scripts/inimigo.rhai"]);
        assert!(!std::fs::read_to_string(&caminho).unwrap().contains("papel"));
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn arquivo_com_erro_nao_e_sobrescrito() {
        let caminho = temporario("com-erro");
        std::fs::write(&caminho, "(objetos: [").unwrap();
        let mut app = app_sem_janela(&caminho);

        pedir(&mut app, PedidoDeCena::Salvar);
        assert_eq!(std::fs::read_to_string(&caminho).unwrap(), "(objetos: [");
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn o_pai_e_salvo_leva_o_filho_e_o_desfazer_nao_move_duas_vezes() {
        use bevy::ecs::system::RunSystemOnce;

        let caminho = temporario("pai");
        let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
        std::fs::copy(original, &caminho).unwrap();
        let mut app = app_sem_janela(&caminho);
        let achar = |app: &mut App, nome: &str| {
            let mut consulta = app.world_mut().query::<(Entity, &Name, &NaCena)>();
            let item = consulta
                .iter(app.world())
                .find(|item| item.1.as_str() == nome)
                .unwrap();
            (item.0, item.2.0)
        };
        let posicao = |app: &App, e| app.world().get::<Transform>(e).unwrap().translation;
        let retrato = |app: &mut App| {
            app.world_mut()
                .run_system_once(|objetos: DadosDaCena| capturar(&objetos))
                .unwrap()
        };

        let (jogador, numero) = achar(&mut app, "Jogador");
        let (camera, _) = achar(&mut app, "Camera");
        app.world_mut().entity_mut(camera).insert(Pai::novo(numero));
        app.update();
        let antes = retrato(&mut app);
        let inicio = posicao(&app, camera);

        app.world_mut()
            .get_mut::<Transform>(jogador)
            .unwrap()
            .translation
            .x += 2.0;
        app.update();
        assert_eq!(posicao(&app, camera), inicio + Vec3::X * 2.0);

        pedir(&mut app, PedidoDeCena::Salvar);
        assert_eq!(ler(&caminho).unwrap().objetos[4].pai, Some(1));

        pedir(&mut app, PedidoDeCena::Restaurar(antes.clone()));
        app.update();
        assert_eq!(retrato(&mut app), antes);
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn pai_em_ciclo_e_recusado() {
        let caminho = temporario("ciclo");
        let objeto = |pai| format!("(nome: \"a\", pai: Some({pai}), tipo: Camera)");
        std::fs::write(&caminho, format!("(objetos: [{}])", objeto(0))).unwrap();
        assert!(ler(&caminho).unwrap_err().contains("pai"));
        std::fs::remove_file(caminho).unwrap();
    }

    #[test]
    fn salvar_como_troca_o_arquivo_e_grava_os_tipos_novos() {
        let caminho = temporario("antes-de-salvar-como");
        let outro = temporario("salvar-como");
        let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/cena.ron");
        std::fs::copy(original, &caminho).unwrap();
        let mut app = app_sem_janela(&caminho);
        app.world_mut().spawn((
            NaCena(9),
            Name::new("Foco"),
            Transform::default(),
            Audio {
                arquivo: "audios/passo.ogg".into(),
                ..default()
            },
            Tipo::Holofote {
                lumens: 100.0,
                alcance: 5.0,
                angulo: 30.0,
            },
            DoPrefab {
                arquivo: "prefabs/foco.ron".into(),
                parte: 0,
                no_pai: None,
            },
        ));

        pedir(&mut app, PedidoDeCena::SalvarComo(outro.clone()));
        assert_eq!(app.world().resource::<ArquivoDaCena>().caminho, outro);
        let salva = ler(&outro).unwrap();
        assert_eq!(salva.objetos.len(), 6);
        assert_eq!(
            salva.objetos[5].audio.as_ref().unwrap().arquivo,
            "audios/passo.ogg"
        );
        assert_eq!(
            salva.objetos[5].prefab.as_ref().unwrap().arquivo,
            "prefabs/foco.ron"
        );
        assert_eq!(ler(&caminho).unwrap().objetos.len(), 5);
        std::fs::remove_file(caminho).unwrap();
        std::fs::remove_file(outro).unwrap();
    }
}
