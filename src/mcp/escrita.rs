//! As ferramentas que alteram o projeto. Rodam no mundo, no fim do quadro, e
//! cada chamada vira um passo do desfazer. Tudo é conferido antes de mudar
//! qualquer coisa.

mod cenario;

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    mem::discriminant,
    path::{Path, PathBuf},
};

use bevy::{ecs::system::RunSystemOnce, prelude::*};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::{Mcp, arquivos, mundo::retrato};
use crate::{
    animacao::Animacao,
    audio::{Audio, Grupo},
    cena::{
        self, ArquivoDaCena, Cena, DadosDaCena, DoPrefab, Instantaneo, Tipo, UsaMaterial,
        UsaScripts, VersaoDosMateriais,
    },
    config::{ARQUIVO_DO_PROJETO, ConfigDoProjeto},
    console::Console,
    editor::{
        Objetos,
        hierarquia::{self, Acao},
        historico::{self, Historico, Troca},
        prefab,
        selecao::Selecionado,
    },
    fisica::{Fisica, Forma},
    jogo::Jogo,
    logica::Logica,
    parentesco::{self, Pai, descende},
    particulas::Particulas,
    projeto::{Item, Material, Projeto},
    scripts::Scripts,
    visual::{Fundo, Visual, shader},
};

type Argumentos = Map<String, Value>;

pub fn executar(world: &mut World, nome: &str, argumentos: &Value) -> Result<Value, String> {
    let mcp = world.resource::<Mcp>();
    if !mcp.permitir_alteracoes {
        return Err("alterações não permitidas: peça para a pessoa marcar \
                    \"Permitir alterações\" em Editar > Acesso para IAs (MCP)"
            .into());
    }
    if world.resource::<Jogo>().rodando() {
        return Err("o editor está no Play; pare o jogo antes de alterar".into());
    }
    if let Some(motivo) = mcp.ocupado {
        return Err(format!("{motivo}; tente de novo depois"));
    }
    let vazio = Map::new();
    let argumentos = match argumentos {
        Value::Null => &vazio,
        Value::Object(mapa) => mapa,
        _ => return Err("os argumentos precisam ser um objeto".into()),
    };
    // Fecha a edição que a pessoa fez e ainda não entrou no desfazer, para ela
    // não se misturar com a da IA.
    let antes = retrato(world)?.0;
    world.resource_mut::<Historico>().observar(antes);
    // Os filhos anotam onde o pai está, para acompanharem o que mudar agora.
    seguir(world)?;

    match nome {
        "criar_objeto" => criar_objeto(world, argumentos),
        "mudar_objeto" => mudar_objeto(world, argumentos),
        "excluir_objetos" => excluir_objetos(world, argumentos),
        "criar_prefab" => criar_prefab(world, argumentos),
        "escrever_arquivo" => escrever_arquivo(world, argumentos),
        "editar_arquivo" => editar_arquivo(world, argumentos),
        "excluir_arquivo" => excluir_arquivo(world, argumentos),
        "abrir_cena" => abrir_cena(world, argumentos),
        "salvar_cena" => salvar_cena(world, argumentos),
        "configurar_projeto" => configurar_projeto(world, argumentos),
        "editar_terreno" => cenario::editar_terreno(world, argumentos),
        "editar_vegetacao" => cenario::editar_vegetacao(world, argumentos),
        "editar_mapa" => cenario::editar_mapa(world, argumentos),
        "calcular_luz" => cenario::calcular_luz(world, argumentos),
        "executar_extensao" => executar_extensao(world, argumentos),
        "exportar_jogo" => exportar_jogo(world, argumentos),
        _ => Err(format!("ferramenta desconhecida: {nome}")),
    }
}

fn seguir(world: &mut World) -> Result<(), String> {
    world
        .run_system_once(parentesco::seguir_pais)
        .map_err(|e| e.to_string())
}

/// Fecha a chamada: um passo no desfazer e uma linha no Console.
fn concluir(world: &mut World, trocas: Vec<Troca>, mensagem: String) -> Result<(), String> {
    seguir(world)?;
    let depois = retrato(world)?.0;
    world.resource_mut::<Historico>().registrar(depois, trocas);
    avisar(world, mensagem);
    Ok(())
}

fn avisar(world: &mut World, mensagem: impl std::fmt::Display) {
    world
        .resource_mut::<Console>()
        .escrever(format!("IA: {mensagem}"));
}

/// Grava as trocas: todas, ou nenhuma.
fn gravar_trocas(world: &mut World, trocas: &[Troca]) -> Result<(), String> {
    let projeto = world.resource::<Projeto>().clone();
    let (mudados, avisos) = historico::trocar_arquivos(&projeto, trocas, false, |_| None);
    if !avisos.is_empty() {
        historico::trocar_arquivos(&projeto, trocas, true, |_| None);
        return Err(format!("não foi possível gravar: {}", avisos.join("; ")));
    }
    if mudados.iter().any(|c| c.ends_with(".rhai")) {
        world.resource_mut::<Scripts>().limpar();
    }
    if !mudados.is_empty() {
        world.resource_mut::<VersaoDosMateriais>().0 += 1;
    }
    if mudados.iter().any(|c| c == ARQUIVO_DO_PROJETO) {
        world.insert_resource(ConfigDoProjeto::carregar(&projeto));
    }
    Ok(())
}

// ---- Argumentos ----

fn so_estes(argumentos: &Argumentos, nomes: &[&str]) -> Result<(), String> {
    match argumentos.keys().find(|k| !nomes.contains(&k.as_str())) {
        Some(sobra) => Err(format!("argumento desconhecido: \"{sobra}\"")),
        None => Ok(()),
    }
}

fn texto<'a>(argumentos: &'a Argumentos, nome: &str) -> Result<&'a str, String> {
    argumentos
        .get(nome)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("passe \"{nome}\", um texto"))
}

fn numero(valor: &Value) -> Option<u32> {
    valor.as_u64().and_then(|n| u32::try_from(n).ok())
}

fn de_json<T: DeserializeOwned>(valor: &Value, nome: &str) -> Result<T, String> {
    serde_json::from_value(valor.clone()).map_err(|e| format!("\"{nome}\" inválido: {e}"))
}

fn vetor(argumentos: &Argumentos, nome: &str) -> Result<Option<Vec3>, String> {
    let Some(valor) = argumentos.get(nome) else {
        return Ok(None);
    };
    let [x, y, z]: [f32; 3] = de_json(valor, nome)?;
    let v = Vec3::new(x, y, z);
    if !v.is_finite() {
        return Err(format!("\"{nome}\" tem um número grande demais"));
    }
    Ok(Some(v))
}

/// Posição, giro (graus, ordem XYZ, como no arquivo) e escala pedidos.
#[derive(Default)]
struct Transformacao {
    posicao: Option<Vec3>,
    rotacao: Option<Vec3>,
    escala: Option<Vec3>,
}

impl Transformacao {
    fn ler(argumentos: &Argumentos) -> Result<Self, String> {
        let escala = vetor(argumentos, "escala")?;
        if escala.is_some_and(|e| e.cmpeq(Vec3::ZERO).any()) {
            return Err("a escala não pode ser zero".into());
        }
        Ok(Self {
            posicao: vetor(argumentos, "posicao")?,
            rotacao: vetor(argumentos, "rotacao")?,
            escala,
        })
    }

    fn aplicar(&self, world: &mut World, entidade: Entity) {
        let Some(mut transform) = world.get_mut::<Transform>(entidade) else {
            return;
        };
        if let Some(posicao) = self.posicao {
            transform.translation = posicao;
        }
        if let Some(r) = self.rotacao {
            transform.rotation = Quat::from_euler(
                EulerRot::XYZ,
                r.x.to_radians(),
                r.y.to_radians(),
                r.z.to_radians(),
            );
        }
        if let Some(escala) = self.escala {
            transform.scale = escala;
        }
    }
}

fn positivos(valores: &[f32], o_que: &str) -> Result<(), String> {
    if valores.iter().all(|v| v.is_finite() && *v > 0.0) {
        Ok(())
    } else {
        Err(format!(
            "{o_que}: os tamanhos precisam ser maiores que zero"
        ))
    }
}

fn conferir_tipo(projeto: &Projeto, tipo: &Tipo) -> Result<(), String> {
    match tipo {
        Tipo::Camera => Err("a cena já tem a câmera dela e só pode ter uma".into()),
        Tipo::Plano { tamanho, .. } => positivos(&[*tamanho], "Plano"),
        Tipo::Capsula {
            raio, comprimento, ..
        } => positivos(&[*raio, *comprimento], "Capsula"),
        Tipo::Caixa {
            tamanho: (x, y, z), ..
        } => positivos(&[*x, *y, *z], "Caixa"),
        Tipo::Esfera { raio, .. } => positivos(&[*raio], "Esfera"),
        Tipo::Modelo { arquivo } => existente(projeto, arquivo, Item::Modelo).map(drop),
        // Sem arquivo, o editor cria um novo.
        Tipo::Terreno { arquivo } if !arquivo.is_empty() => {
            existente(projeto, arquivo, Item::Terreno).map(drop)
        }
        Tipo::Vegetacao { arquivo } if !arquivo.is_empty() => {
            existente(projeto, arquivo, Item::Vegetacao).map(drop)
        }
        Tipo::MapaDeBlocos { arquivo, .. } if !arquivo.is_empty() => {
            existente(projeto, arquivo, Item::Mapa).map(drop)
        }
        Tipo::Sprite {
            arquivo,
            tamanho: (w, h),
            folha: (c, l),
            ..
        } => {
            positivos(&[*w, *h], "Sprite")?;
            if *c == 0 || *l == 0 {
                return Err("Sprite: folha precisa ter pelo menos 1 coluna e 1 linha".into());
            }
            match arquivo.is_empty() {
                true => Ok(()),
                false => existente(projeto, arquivo, Item::Imagem).map(drop),
            }
        }
        Tipo::Trecho { cena, raio, .. } => {
            positivos(&[*raio], "Trecho")?;
            match cena.is_empty() {
                true => Ok(()),
                false => existente(projeto, cena, Item::Cena).map(drop),
            }
        }
        Tipo::Canvas { largura, altura } => positivos(&[*largura, *altura], "Canvas"),
        Tipo::Imagem {
            arquivo,
            tamanho: (x, y),
            ..
        } => {
            positivos(&[*x, *y], "Imagem")?;
            match arquivo.is_empty() {
                true => Ok(()),
                false => existente(projeto, arquivo, Item::Imagem).map(drop),
            }
        }
        Tipo::Texto { tamanho, .. } => positivos(&[*tamanho], "Texto"),
        Tipo::Botao {
            tamanho: (x, y),
            aparencia,
            ..
        }
        | Tipo::Marcacao {
            tamanho: (x, y),
            aparencia,
            ..
        }
        | Tipo::Lista {
            tamanho: (x, y),
            aparencia,
            ..
        } => {
            positivos(&[*x, *y, aparencia.fonte], "controle")?;
            imagem_de_fundo(projeto, &aparencia.imagem)
        }
        Tipo::Barra {
            tamanho: (x, y),
            minimo,
            maximo,
            passo,
            aparencia,
            ..
        } => {
            positivos(&[*x, *y], "Barra")?;
            if maximo <= minimo || *passo < 0.0 {
                return Err(
                    "Barra: o máximo precisa passar do mínimo, e o passo não é negativo".into(),
                );
            }
            imagem_de_fundo(projeto, &aparencia.imagem)
        }
        Tipo::Grupo {
            tamanho: (x, y),
            espacamento,
            margem,
            ..
        } => {
            if [x, y, espacamento, margem]
                .iter()
                .any(|v| !v.is_finite() || **v < 0.0)
            {
                return Err("Grupo: tamanho, espaçamento e margem não são negativos".into());
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn imagem_de_fundo(projeto: &Projeto, arquivo: &str) -> Result<(), String> {
    match arquivo.is_empty() {
        true => Ok(()),
        false => existente(projeto, arquivo, Item::Imagem).map(drop),
    }
}

/// Um arquivo do projeto que existe e é do tipo esperado.
fn existente(projeto: &Projeto, caminho: &str, item: Item) -> Result<PathBuf, String> {
    let real = arquivos::resolver(&projeto.raiz, caminho)?;
    if !real.is_file() || Item::de(&real) != Some(item) {
        return Err(format!(
            "\"{caminho}\" não é um arquivo do tipo {}",
            item.nome()
        ));
    }
    Ok(real)
}

fn conferir_fisica(fisica: &Fisica) -> Result<(), String> {
    for colisor in &fisica.colisores {
        match colisor.forma {
            Forma::Caixa { tamanho: (x, y, z) } => positivos(&[x, y, z], "colisor")?,
            Forma::Esfera { raio } => positivos(&[raio], "colisor")?,
            Forma::Capsula { raio, altura } | Forma::Cilindro { raio, altura } => {
                positivos(&[raio, altura], "colisor")?
            }
            Forma::Malha { .. } | Forma::Decomposta => {}
        }
        if colisor.camada > 7 {
            return Err("a camada vai de 0 a 7".into());
        }
    }
    if let Some(corpo) = &fisica.corpo {
        positivos(&[corpo.massa], "massa")?;
    }
    if let Some(p) = &fisica.personagem {
        positivos(&[p.raio, p.altura], "Character Controller")?;
        if !(0.0..=1.0).contains(&p.degrau) {
            return Err("o degrau vai de 0 a 1".into());
        }
    }
    Ok(())
}

// ---- Objetos ----

/// Roda uma ação da Hierarquia sem mexer na seleção de quem usa o editor.
fn na_hierarquia(world: &mut World, acao: Acao) -> Result<(), String> {
    world
        .run_system_once_with(
            |In(acao): In<Acao>, mut commands: Commands, objetos: Objetos| {
                hierarquia::executar(acao, &mut commands, &objetos, &mut Selecionado::default());
            },
            acao,
        )
        .map_err(|e| e.to_string())
}

fn procurar(cena: &Instantaneo, id: u32) -> Result<&cena::Objeto, String> {
    cena.0
        .iter()
        .find(|o| o.0 == id)
        .map(|o| &o.1)
        .ok_or_else(|| format!("não há objeto com id {id}"))
}

/// "Botão" e "botao" são o mesmo pedido.
fn sem_acento(nome: &str) -> String {
    nome.to_lowercase()
        .chars()
        .map(|c| match c {
            'ã' | 'á' | 'â' => 'a',
            'ç' => 'c',
            'õ' | 'ó' | 'ô' => 'o',
            'é' | 'ê' => 'e',
            'í' => 'i',
            c => c,
        })
        .collect()
}

/// "Caixa", "Caixa 2"... sem repetir o nome de outro objeto.
fn nome_livre(cena: &Instantaneo, menos: u32, pedido: &str) -> String {
    let existe = |nome: &str| cena.0.iter().any(|o| o.0 != menos && o.1.nome == nome);
    if !existe(pedido) {
        return pedido.to_string();
    }
    (2..)
        .map(|n| format!("{pedido} {n}"))
        .find(|nome| !existe(nome))
        .expect("sempre há um número livre")
}

fn nome_pedido(argumentos: &Argumentos) -> Result<Option<String>, String> {
    let Some(valor) = argumentos.get("nome") else {
        return Ok(None);
    };
    match valor.as_str().map(str::trim) {
        Some(nome) if !nome.is_empty() => Ok(Some(nome.to_string())),
        _ => Err("\"nome\" precisa ser um texto não vazio".into()),
    }
}

/// Troca o nome nas juntas e eventos dos objetos de `entre`.
fn renomear(world: &mut World, entre: &[Entity], antigo: &str, novo: &str) {
    for &entidade in entre {
        if let Some(mut fisica) = world.get_mut::<Fisica>(entidade) {
            for junta in &mut fisica.juntas {
                if junta.com.as_deref() == Some(antigo) {
                    junta.com = Some(novo.to_string());
                }
            }
        }
        if let Some(mut logica) = world.get_mut::<Logica>(entidade) {
            for ligacao in &mut logica.eventos {
                if ligacao.alvo == antigo {
                    ligacao.alvo = novo.to_string();
                }
            }
        }
    }
}

fn criar_objeto(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(
        argumentos,
        &[
            "tipo", "modelo", "prefab", "nome", "pai", "posicao", "rotacao", "escala",
        ],
    )?;
    let projeto = world.resource::<Projeto>().clone();
    let (antes, _) = retrato(world)?;
    let pedida = Transformacao::ler(argumentos)?;
    let nome = nome_pedido(argumentos)?;
    let pai = match argumentos.get("pai") {
        None | Some(Value::Null) => None,
        Some(valor) => {
            let id = numero(valor).ok_or("\"pai\" precisa ser o id de um objeto")?;
            procurar(&antes, id)?;
            Some(id)
        }
    };
    let origens = ["tipo", "modelo", "prefab"]
        .into_iter()
        .filter(|o| argumentos.contains_key(*o))
        .count();
    if origens != 1 {
        return Err("passe um só: \"tipo\", \"modelo\" ou \"prefab\"".into());
    }
    let acao = if let Some(valor) = argumentos.get("tipo") {
        let prontos = hierarquia::modelos();
        let pronto = valor.as_str().and_then(|nome| {
            prontos
                .iter()
                .find(|(n, _)| sem_acento(n) == sem_acento(nome))
                .cloned()
        });
        match pronto {
            Some((nome, tipo)) => Acao::Criar(nome, tipo),
            None if valor.as_str() == Some("Camera") => {
                return Err("a cena já tem a câmera dela e só pode ter uma".into());
            }
            None => {
                let tipo: Tipo = de_json(valor, "tipo")?;
                conferir_tipo(&projeto, &tipo)?;
                let pronto = prontos
                    .iter()
                    .find(|(_, t)| discriminant(t) == discriminant(&tipo));
                match (pronto, &tipo) {
                    (_, Tipo::Modelo { arquivo }) => {
                        Acao::Modelo(arquivo.clone(), Vec3::ZERO, None)
                    }
                    (Some((nome, _)), _) => Acao::Criar(nome, tipo),
                    (None, _) => return Err("tipo desconhecido".into()),
                }
            }
        }
    } else if argumentos.contains_key("modelo") {
        let arquivo = arquivos::normalizar(texto(argumentos, "modelo")?)?;
        existente(&projeto, &arquivo, Item::Modelo)?;
        Acao::Modelo(arquivo, Vec3::ZERO, None)
    } else {
        let arquivo = arquivos::normalizar(texto(argumentos, "prefab")?)?;
        let real = existente(&projeto, &arquivo, Item::Prefab)?;
        Acao::Instanciar(hierarquia::do_prefab(&real)?, Vec3::ZERO)
    };
    // Sem Canvas na cena, um é criado junto; o pedido é o elemento, o último.
    let elemento = matches!(&acao, Acao::Criar(_, tipo) if tipo.e_elemento());
    na_hierarquia(world, acao)?;

    let (cena, entidades) = retrato(world)?;
    let ja_havia: BTreeSet<u32> = antes.0.iter().map(|o| o.0).collect();
    let novos: Vec<u32> = cena
        .0
        .iter()
        .map(|o| o.0)
        .filter(|n| !ja_havia.contains(n))
        .collect();
    let raiz = *novos
        .iter()
        .find(|&&n| procurar(&cena, n).is_ok_and(|o| o.pai.is_none_or(|p| !novos.contains(&p))))
        .filter(|_| !elemento)
        .or_else(|| novos.iter().max())
        .ok_or("nada foi criado")?;
    // Os de dentro de um prefab anotam onde a raiz está antes de ela se mover.
    seguir(world)?;
    let entidade = entidades[&raiz];
    pedida.aplicar(world, entidade);
    let atual = procurar(&cena, raiz)?.nome.clone();
    let mut nome_final = atual.clone();
    if let Some(nome) = nome {
        nome_final = nome_livre(&cena, raiz, &nome);
        world
            .entity_mut(entidade)
            .insert(Name::new(nome_final.clone()));
        let entre: Vec<Entity> = novos.iter().map(|n| entidades[n]).collect();
        renomear(world, &entre, &atual, &nome_final);
    }
    if let Some(pai) = pai {
        world.entity_mut(entidade).insert(Pai::novo(pai));
    }
    concluir(world, Vec::new(), format!("criou o objeto {nome_final}"))?;
    Ok(json!({ "id": raiz, "nome": nome_final, "ids_criados": novos }))
}

/// `None`: não foi pedido; `Some(None)`: `null`, que remove.
fn componente<T: DeserializeOwned>(
    argumentos: &Argumentos,
    nome: &str,
) -> Result<Option<Option<T>>, String> {
    match argumentos.get(nome) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(valor) => de_json(valor, nome).map(|v| Some(Some(v))),
    }
}

fn trocar_componente<C: Component>(world: &mut World, entidade: Entity, novo: Option<Option<C>>) {
    match novo {
        Some(Some(componente)) => drop(world.entity_mut(entidade).insert(componente)),
        Some(None) => drop(world.entity_mut(entidade).remove::<C>()),
        None => {}
    }
}

fn mudar_objeto(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(
        argumentos,
        &[
            "id",
            "nome",
            "pai",
            "posicao",
            "rotacao",
            "escala",
            "material",
            "scripts",
            "fisica",
            "audio",
            "logica",
            "animacao",
            "particulas",
            "visual",
            "tipo",
        ],
    )?;
    if argumentos.len() < 2 {
        return Err("diga o que mudar".into());
    }
    let projeto = world.resource::<Projeto>().clone();
    let (cena, entidades) = retrato(world)?;
    let id = argumentos
        .get("id")
        .and_then(numero)
        .ok_or("passe o id do objeto")?;
    let objeto = procurar(&cena, id)?;
    let entidade = entidades[&id];

    // Confere tudo antes de mudar qualquer coisa.
    let nome = nome_pedido(argumentos)?;
    let pedida = Transformacao::ler(argumentos)?;
    let pai = match argumentos.get("pai") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(valor) => {
            let pai = numero(valor).ok_or("\"pai\" precisa ser o id de um objeto")?;
            procurar(&cena, pai)?;
            let pai_de: HashMap<u32, u32> = cena
                .0
                .iter()
                .filter_map(|o| Some((o.0, o.1.pai?)))
                .collect();
            if descende(&pai_de, pai, id) {
                return Err("um objeto não pode ficar dentro dele mesmo".into());
            }
            Some(Some(pai))
        }
    };
    let material = componente::<String>(argumentos, "material")?;
    if let Some(Some(arquivo)) = &material {
        if !objeto.tipo.tem_malha() {
            return Err("só Plano, Capsula, Caixa e Esfera usam material".into());
        }
        existente(&projeto, arquivo, Item::Material)?;
    }
    let scripts = componente::<Vec<String>>(argumentos, "scripts")?;
    for script in scripts.iter().flatten().flatten() {
        existente(&projeto, script, Item::Script)?;
    }
    let fisica = componente::<Fisica>(argumentos, "fisica")?;
    if let Some(Some(fisica)) = &fisica {
        conferir_fisica(fisica)?;
    }
    let audio = componente::<Audio>(argumentos, "audio")?;
    if let Some(Some(audio)) = &audio {
        audio.conferir()?;
        if !audio.arquivo.is_empty() {
            existente(&projeto, &audio.arquivo, Item::Audio)?;
        }
    }
    let logica = componente::<Logica>(argumentos, "logica")?;
    let animacao = componente::<Animacao>(argumentos, "animacao")?;
    if let Some(Some(anim)) = &animacao
        && !matches!(objeto.tipo, Tipo::Modelo { .. } | Tipo::Sprite { .. })
        && anim.proprias.is_empty()
    {
        return Err("só Modelo 3D, Sprite ou animações próprias do editor têm animações".into());
    }
    let particulas = componente::<Particulas>(argumentos, "particulas")?;
    let visual = componente::<Visual>(argumentos, "visual")?;
    if let Some(Some(visual)) = &visual {
        visual.conferir(&objeto.tipo)?;
        if let Some(Fundo::Imagem(arquivo)) = visual.ceu.as_ref().map(|c| &c.fundo)
            && !arquivo.is_empty()
        {
            existente(&projeto, arquivo, Item::Imagem)?;
        }
    }
    let tipo = match argumentos.get("tipo") {
        None => None,
        Some(valor) => {
            let tipo: Tipo = de_json(valor, "tipo")?;
            if discriminant(&tipo) != discriminant(&objeto.tipo) {
                return Err("o \"tipo\" muda medidas e aparência, não a espécie do objeto".into());
            }
            if tipo != Tipo::Camera {
                conferir_tipo(&projeto, &tipo)?;
            }
            Some(tipo)
        }
    };

    pedida.aplicar(world, entidade);
    let mut avisos = Vec::new();
    if let Some(nome) = &nome
        && *nome != objeto.nome
    {
        world.entity_mut(entidade).insert(Name::new(nome.clone()));
        let usado = cena.0.iter().any(|(_, o)| {
            o.fisica
                .iter()
                .flat_map(|f| &f.juntas)
                .any(|j| j.com.as_ref() == Some(&objeto.nome))
                || o.logica
                    .iter()
                    .flat_map(|l| &l.eventos)
                    .any(|l| l.alvo == objeto.nome)
        });
        if usado {
            avisos.push(format!(
                "há juntas ou eventos apontando para \"{}\"; eles não mudam sozinhos",
                objeto.nome
            ));
        }
    }
    match pai {
        Some(Some(pai)) if objeto.pai != Some(pai) => {
            world.entity_mut(entidade).insert(Pai::novo(pai));
        }
        Some(None) => drop(world.entity_mut(entidade).remove::<Pai>()),
        _ => {}
    }
    trocar_componente(world, entidade, material.map(|m| m.map(UsaMaterial)));
    trocar_componente(
        world,
        entidade,
        scripts.map(|s| s.filter(|s| !s.is_empty()).map(UsaScripts)),
    );
    trocar_componente(world, entidade, fisica.map(|f| f.filter(|f| !f.vazia())));
    trocar_componente(world, entidade, audio);
    trocar_componente(world, entidade, animacao);
    trocar_componente(world, entidade, particulas);
    trocar_componente(world, entidade, visual.map(|v| v.filter(|v| !v.vazio())));
    if let Some(tipo) = tipo {
        world.entity_mut(entidade).insert(tipo);
    }
    trocar_componente(world, entidade, logica.map(|l| l.filter(|l| !l.vazia())));
    let nome = nome.unwrap_or_else(|| objeto.nome.clone());
    concluir(world, Vec::new(), format!("mudou o objeto {nome}"))?;
    Ok(json!({ "id": id, "nome": nome, "avisos": avisos }))
}

fn excluir_objetos(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["ids"])?;
    let ids: Vec<u32> = de_json(argumentos.get("ids").unwrap_or(&Value::Null), "ids")?;
    if ids.is_empty() {
        return Err("passe ao menos um id".into());
    }
    let (antes, entidades) = retrato(world)?;
    let mut nomes = Vec::new();
    for &id in &ids {
        let objeto = procurar(&antes, id)?;
        if objeto.tipo == Tipo::Camera {
            return Err("a câmera não pode ser excluída: a cena precisa de uma".into());
        }
        nomes.push(objeto.nome.clone());
    }
    let alvos = ids.iter().map(|id| entidades[id]).collect();
    na_hierarquia(world, Acao::Excluir(alvos))?;
    let (depois, _) = retrato(world)?;
    let sairam: Vec<u32> = antes
        .0
        .iter()
        .map(|o| o.0)
        .filter(|n| !depois.0.iter().any(|o| o.0 == *n))
        .collect();
    concluir(world, Vec::new(), format!("excluiu {}", nomes.join(", ")))?;
    Ok(json!({ "excluidos": sairam }))
}

fn criar_prefab(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["id"])?;
    let id = argumentos
        .get("id")
        .and_then(numero)
        .ok_or("passe o id do objeto")?;
    let projeto = world.resource::<Projeto>().clone();
    let (cena, entidades) = retrato(world)?;
    let nome = procurar(&cena, id)?.nome.clone();
    let (arquivo, ligacoes, prefab) = prefab::preparar(&projeto, &cena.0, id)?;
    let trocas = vec![Troca {
        caminho: arquivo.clone(),
        antes: None,
        depois: Some(cena::texto(&prefab)?.into_bytes()),
    }];
    gravar_trocas(world, &trocas)?;
    for (numero, ligacao) in ligacoes {
        world
            .entity_mut(entidades[&numero])
            .insert::<DoPrefab>(ligacao);
    }
    concluir(world, trocas, format!("criou o prefab {arquivo} de {nome}"))?;
    Ok(json!({ "caminho": arquivo }))
}

// ---- Arquivos ----

/// O caminho de um arquivo que a IA quer mudar, se ela pode.
fn alteravel(world: &World, caminho: &str) -> Result<(String, PathBuf), String> {
    let projeto = world.resource::<Projeto>();
    let caminho = arquivos::normalizar(caminho)?;
    let destino = arquivos::destino(&projeto.raiz, &caminho)?;
    if mesmo_arquivo(&destino, &world.resource::<ArquivoDaCena>().caminho) {
        return Err("esta é a cena aberta: mude os objetos e use salvar_cena".into());
    }
    let pendente = world
        .resource::<Mcp>()
        .nao_salvos
        .read()
        .is_ok_and(|t| t.contains_key(&caminho));
    if pendente {
        return Err(format!(
            "{caminho} tem mudanças não salvas no painel Script; peça para a pessoa salvar antes"
        ));
    }
    Ok((caminho, destino))
}

fn mesmo_arquivo(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (dunce::canonicalize(a), dunce::canonicalize(b)),
            (Ok(a), Ok(b)) if a == b
        )
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Conteudo {
    Projeto,
    Material,
    Idioma,
    Cena,
    Prefab,
    Script,
    Shader,
}

/// O que é um `.ron`, se for válido.
fn classificar(caminho: &str, conteudo: &str) -> Result<Conteudo, String> {
    if caminho == ARQUIVO_DO_PROJETO {
        ron::from_str::<ConfigDoProjeto>(conteudo).map_err(|e| e.to_string())?;
        return Ok(Conteudo::Projeto);
    }
    if caminho.starts_with("idiomas/") {
        crate::idioma::Idioma::interpretar(conteudo)?;
        return Ok(Conteudo::Idioma);
    }
    if ron::from_str::<Material>(conteudo).is_ok() {
        return Ok(Conteudo::Material);
    }
    let cena = cena::interpretar(conteudo).map_err(|erro| {
        // Na pasta dos materiais, o erro que ajuda é o do material.
        match ron::from_str::<Material>(conteudo) {
            Err(do_material) if caminho.starts_with("materiais/") => do_material.to_string(),
            _ => erro,
        }
    })?;
    match cena
        .objetos
        .iter()
        .filter(|o| o.tipo == Tipo::Camera)
        .count()
    {
        1 => Ok(Conteudo::Cena),
        0 => {
            conferir_prefab(caminho, &cena)?;
            Ok(Conteudo::Prefab)
        }
        n => Err(format!("a cena precisa de 1 câmera, mas tem {n}")),
    }
}

fn conferir_prefab(caminho: &str, cena: &Cena) -> Result<(), String> {
    let raiz = cena
        .objetos
        .first()
        .and_then(|o| o.prefab.as_ref())
        .is_some_and(|p| p.arquivo == caminho && p.parte == 0);
    let mut partes = BTreeSet::new();
    let resto = cena.objetos.iter().enumerate().all(|(i, o)| {
        let Some(p) = &o.prefab else {
            return false;
        };
        if i == 0 {
            return partes.insert(p.parte);
        }
        let Some(pai_idx) = o.pai else {
            return false;
        };
        if p.arquivo == caminho {
            partes.insert(p.parte)
        } else if p.parte == 0 {
            // Raiz de um prefab aninhado: se pendurada diretamente neste prefab,
            // ocupa a parte `no_pai` dele.
            let pai_e_deste = cena
                .objetos
                .get(pai_idx as usize)
                .and_then(|pai| pai.prefab.as_ref())
                .is_some_and(|pp| pp.arquivo == caminho);
            if pai_e_deste {
                p.no_pai.is_some_and(|np| partes.insert(np))
            } else {
                true
            }
        } else {
            // Parte interna de um prefab aninhado: precisa existir a raiz dele na cena.
            cena.objetos.iter().any(|r| {
                r.prefab
                    .as_ref()
                    .is_some_and(|rp| rp.arquivo == p.arquivo && rp.parte == 0)
            })
        }
    });
    if raiz && resto {
        Ok(())
    } else {
        Err(format!(
            "sem câmera, só vale como prefab: a raiz primeiro, os outros dentro dela, e cada \
             objeto com prefab: Some((arquivo: \"{caminho}\", parte: N)), a raiz na parte 0 \
             (ou um prefab aninhado com parte: 0 e no_pai: Some(N))"
        ))
    }
}

fn validar(caminho: &str, conteudo: &str, antigo: Option<&[u8]>) -> Result<Conteudo, String> {
    if caminho.ends_with(".rhai") {
        return Ok(Conteudo::Script);
    }
    if caminho.ends_with(".wgsl") {
        return Ok(Conteudo::Shader);
    }
    let novo = classificar(caminho, conteudo).map_err(|e| format!("{caminho} inválido: {e}"))?;
    let da_pasta = match caminho.split('/').next() {
        Some("cenas") => Some(Conteudo::Cena),
        Some("materiais") => Some(Conteudo::Material),
        Some("prefabs") => Some(Conteudo::Prefab),
        Some("idiomas") => Some(Conteudo::Idioma),
        _ => None,
    };
    // Um arquivo que já existe e é válido continua sendo o que era.
    let era = antigo
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .and_then(|texto| classificar(caminho, texto).ok());
    match era.or(da_pasta) {
        Some(esperado) if esperado != novo => Err(format!(
            "{caminho} precisa ser um arquivo do tipo {esperado:?}, não {novo:?}"
        )),
        _ => Ok(novo),
    }
}

fn escrever_arquivo(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["caminho", "conteudo", "versao"])?;
    let (caminho, destino) = alteravel(world, texto(argumentos, "caminho")?)?;
    let conteudo = texto(argumentos, "conteudo")?;
    let antigo = fs::read(&destino).ok();
    let versao = argumentos.get("versao").and_then(Value::as_str);
    match (&antigo, versao) {
        (Some(_), None) => {
            return Err(format!(
                "{caminho} já existe: para substituir, passe a \"versao\" que o ler_arquivo deu"
            ));
        }
        (Some(antigo), Some(versao)) if arquivos::versao(antigo) != versao => {
            return Err(format!(
                "{caminho} mudou desde que foi lido: leia de novo com ler_arquivo"
            ));
        }
        (None, Some(_)) => {
            return Err(format!("{caminho} não existe mais: crie sem \"versao\""));
        }
        _ => {}
    }
    gravar_arquivo(world, caminho, antigo, conteudo)
}

fn editar_arquivo(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["caminho", "antigo", "novo"])?;
    let (caminho, _) = alteravel(world, texto(argumentos, "caminho")?)?;
    let procurado = texto(argumentos, "antigo")?;
    let novo = texto(argumentos, "novo")?;
    if procurado.is_empty() {
        return Err("\"antigo\" não pode ser vazio".into());
    }
    let atual = arquivos::ler_texto(&world.resource::<Projeto>().raiz, &caminho)?;
    match atual.matches(procurado).count() {
        1 => {}
        0 => return Err("o trecho não está no arquivo".into()),
        n => {
            return Err(format!(
                "o trecho aparece {n} vezes; passe um que seja único"
            ));
        }
    }
    let conteudo = atual.replacen(procurado, novo, 1);
    gravar_arquivo(world, caminho, Some(atual.into_bytes()), &conteudo)
}

fn gravar_arquivo(
    world: &mut World,
    caminho: String,
    antigo: Option<Vec<u8>>,
    conteudo: &str,
) -> Result<Value, String> {
    let tipo = validar(&caminho, conteudo, antigo.as_deref())?;
    let projeto = world.resource::<Projeto>().clone();
    let criado = antigo.is_none();
    let mut trocas = vec![Troca {
        caminho: caminho.clone(),
        antes: antigo.clone(),
        depois: Some(conteudo.as_bytes().to_vec()),
    }];
    let mut avisos = Vec::new();
    // Um material pode ser escrito antes do que ele aponta, mas é bom avisar.
    if tipo == Conteudo::Material
        && let Ok(m) = ron::from_str::<Material>(conteudo)
    {
        for arquivo in [
            &m.textura,
            &m.normal,
            &m.textura_de_metal,
            &m.oclusao,
            &m.textura_emissiva,
            &m.shader,
        ] {
            if !arquivo.is_empty() && !projeto.raiz.join(arquivo).is_file() {
                avisos.push(format!("o material aponta para {arquivo}, que não existe"));
            }
        }
    }
    let mut na_aberta = None;
    let mut cenas = Vec::new();
    // Valida que um prefab gravado não cria ciclo (A contém B que contém A).
    if tipo == Conteudo::Prefab
        && let Ok((modelo_novo, _)) = prefab::de_cena(&cena::interpretar(conteudo)?)
    {
        prefab::validar_sem_ciclo(&projeto, &caminho, &modelo_novo)?;
    }
    // Um prefab que muda leva as cópias junto, como o "Alterar todas",
    // tanto nas cenas quanto em outros prefabs que o contenham aninhado.
    let modelo_antigo = (tipo == Conteudo::Prefab && !criado)
        .then(|| prefab::ler(&projeto.raiz.join(&caminho)).ok())
        .flatten();
    if let Some((modelo_antigo, _)) = modelo_antigo {
        let (modelo_novo, _) = prefab::de_cena(&cena::interpretar(conteudo)?)?;
        let aberta = world.resource::<ArquivoDaCena>().caminho.clone();
        let (atual, _) = retrato(world)?;
        let mut lista = atual.0.clone();
        prefab::atualizar(&mut lista, &caminho, &modelo_antigo, &modelo_novo, None);
        if lista != atual.0 {
            na_aberta = Some(Instantaneo(lista));
        }
        let destinos = prefab::outras_cenas(&projeto, &aberta)
            .into_iter()
            .chain(prefab::outros_prefabs(&projeto, &caminho));
        for outra in destinos {
            let nome = projeto.relativo(&outra);
            let lida = arquivos::destino(&projeto.raiz, &nome).and_then(|destino| {
                let bytes = fs::read(&destino).map_err(|e| e.to_string())?;
                Ok((bytes, cena::ler_objetos(&destino)?))
            });
            let (bytes, outra) = match lida {
                Ok(lida) => lida,
                Err(erro) => {
                    avisos.push(format!("{nome} ficou como estava: {erro}"));
                    continue;
                }
            };
            let mut objetos = prefab::lista_de(&outra);
            let antes = objetos.clone();
            prefab::atualizar(&mut objetos, &caminho, &modelo_antigo, &modelo_novo, None);
            if objetos != antes {
                trocas.push(Troca {
                    caminho: nome.clone(),
                    antes: Some(bytes),
                    depois: Some(cena::texto(&Instantaneo(objetos).cena())?.into_bytes()),
                });
                cenas.push(nome);
            }
        }
    }
    trocas.retain(|t| t.antes != t.depois);
    gravar_trocas(world, &trocas)?;
    let aberta_mudou = na_aberta.is_some();
    if let Some(cena) = na_aberta {
        world
            .run_system_once_with(
                |In(cena): In<Instantaneo>, mut commands: Commands, objetos: DadosDaCena| {
                    cena::restaurar(&mut commands, &objetos, &cena);
                },
                cena,
            )
            .map_err(|e| e.to_string())?;
        // Já propagadas: salvar não pergunta de novo sobre elas.
        let (atual, _) = retrato(world)?;
        let copias = prefab::copias(&atual.0, &caminho);
        world.resource_mut::<Mcp>().propagadas = copias;
    }
    let verbo = if criado { "criou" } else { "alterou" };
    let mut mensagem = format!("{verbo} o arquivo {caminho}");
    if aberta_mudou || !cenas.is_empty() {
        mensagem += " e atualizou as cópias do prefab";
    }
    concluir(world, trocas, mensagem)?;
    for aviso in &avisos {
        avisar(world, aviso);
    }
    let mut saida = json!({
        "caminho": caminho,
        "versao": arquivos::versao(conteudo.as_bytes()),
        "criado": criado,
    });
    if aberta_mudou {
        saida["cena_aberta"] = json!("cópias atualizadas; ainda não salvas");
    }
    if !cenas.is_empty() {
        saida["cenas_alteradas"] = json!(cenas);
    }
    if !avisos.is_empty() {
        saida["avisos"] = json!(avisos);
    }
    if tipo == Conteudo::Script
        && let Err(erro) = rhai::Engine::new().compile(conteudo)
    {
        // Gravado mesmo assim: quem escreve precisa saber.
        saida["erro_de_sintaxe"] = json!({
            "linha": erro.position().line(),
            "mensagem": erro.to_string(),
        });
    }
    if tipo == Conteudo::Shader
        && let Err(erro) = shader::conferir(conteudo)
    {
        saida["erro_de_sintaxe"] = json!({ "mensagem": erro });
    }
    Ok(saida)
}

fn excluir_arquivo(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["caminho"])?;
    let (caminho, destino) = alteravel(world, texto(argumentos, "caminho")?)?;
    if caminho == ARQUIVO_DO_PROJETO {
        return Err("as configurações do projeto não podem ser excluídas".into());
    }
    let antes = fs::read(&destino).map_err(|_| format!("não encontrado: {caminho}"))?;
    let trocas = vec![Troca {
        caminho: caminho.clone(),
        antes: Some(antes),
        depois: None,
    }];
    gravar_trocas(world, &trocas)?;
    concluir(
        world,
        trocas,
        format!("excluiu o arquivo {caminho} (está na .lixeira)"),
    )?;
    Ok(json!({ "excluido": caminho }))
}

// ---- Cena ----

/// Troca chaves de primeiro nível do `projeto.ron`; o resto fica como está.
fn configurar_projeto(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    if argumentos.is_empty() {
        return Err("diga o que configurar".into());
    }
    if argumentos.contains_key("versao_do_editor") {
        return Err("\"versao_do_editor\" é do editor".into());
    }
    let projeto = world.resource::<Projeto>().clone();
    let destino = arquivos::destino(&projeto.raiz, ARQUIVO_DO_PROJETO)?;
    let antigo = fs::read(&destino).ok();
    let atual = match &antigo {
        Some(_) => ConfigDoProjeto::tentar_ler(&projeto)
            .map_err(|e| format!("o projeto.ron está com problema: {e}"))?,
        None => ConfigDoProjeto::default(),
    };
    let mut mapa = serde_json::to_value(&atual).map_err(|e| e.to_string())?;
    for (chave, valor) in argumentos {
        mapa[chave.as_str()] = valor.clone();
    }
    let nova: ConfigDoProjeto =
        serde_json::from_value(mapa).map_err(|e| format!("configuração inválida: {e}"))?;
    conferir_config(&projeto, &nova)?;
    let formato = ron::ser::PrettyConfig::default();
    let texto = ron::ser::to_string_pretty(&nova, formato).map_err(|e| e.to_string())? + "\n";
    let trocas = vec![Troca {
        caminho: ARQUIVO_DO_PROJETO.into(),
        antes: antigo,
        depois: Some(texto.into_bytes()),
    }];
    gravar_trocas(world, &trocas)?;
    let chaves: Vec<&str> = argumentos.keys().map(String::as_str).collect();
    let mensagem = format!("mudou as configurações: {}", chaves.join(", "));
    concluir(world, trocas, mensagem)?;
    Ok(json!({ "alteradas": chaves }))
}

fn conferir_config(projeto: &Projeto, c: &ConfigDoProjeto) -> Result<(), String> {
    if c.nome.trim().is_empty() {
        return Err("o nome do jogo não pode ficar vazio".into());
    }
    existente(projeto, &c.cena_inicial, Item::Cena)?;
    for script in &c.scripts_globais {
        existente(projeto, script, Item::Script)?;
    }
    imagem_de_fundo(projeto, &c.carregamento.imagem)?;
    imagem_de_fundo(projeto, &c.icone)?;
    if !(320..=7680).contains(&c.largura) || !(240..=4320).contains(&c.altura) {
        return Err("a janela vai de 320x240 a 7680x4320".into());
    }
    if !(0.0..=100.0).contains(&c.gravidade)
        || !(0.0..=0.9).contains(&c.zona_morta)
        || !(0.0..=1.0).contains(&c.brilho_ao_redor)
        || !(0.0..=10.0).contains(&c.carregamento.minimo)
    {
        return Err("gravidade, zona_morta, brilho_ao_redor ou tempo mínimo fora da faixa".into());
    }
    let fora = |g| !(0.0..=1.0).contains(&c.mixer.de(g));
    if Grupo::TODOS.into_iter().any(fora) {
        return Err("os volumes do mixer vão de 0 a 1".into());
    }
    if !c.idioma_padrao.is_empty() {
        let caminho = format!("idiomas/{}.ron", c.idioma_padrao);
        if !projeto.raiz.join(&caminho).is_file() {
            return Err(format!("o idioma padrão {caminho} não existe"));
        }
    }
    Ok(())
}

fn abrir_cena(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["caminho"])?;
    let projeto = world.resource::<Projeto>().clone();
    let caminho = arquivos::normalizar(texto(argumentos, "caminho")?)?;
    let destino = arquivos::destino(&projeto.raiz, &caminho)?;
    let (atual, entidades) = retrato(world)?;
    if world.resource::<ArquivoDaCena>().salvo.as_ref() != Some(&atual.cena()) {
        return Err("a cena aberta tem mudanças não salvas; salve ou desfaça antes".into());
    }
    let cena = cena::ler(&destino).map_err(|e| format!("{caminho}: {e}"))?;
    for entidade in entidades.values() {
        world.despawn(*entidade);
    }
    for (ordem, objeto) in cena.objetos.iter().enumerate() {
        cena::criar(&mut world.commands(), ordem as u32, objeto.clone());
    }
    world.flush();
    let mut arquivo = world.resource_mut::<ArquivoDaCena>();
    arquivo.caminho = destino;
    arquivo.salvo = Some(cena);
    arquivo.pode_salvar = true;
    arquivo.conhecer_o_disco();
    arquivo.aviso = "Cena carregada".into();
    world.resource_mut::<Historico>().trocar_de_cena();
    world.resource_mut::<Mcp>().para_o_editor.cena_trocada = true;
    avisar(world, format_args!("abriu a cena {caminho}"));
    Ok(json!({ "cena": caminho }))
}

fn salvar_cena(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &[])?;
    let projeto = world.resource::<Projeto>().clone();
    let arquivo = world.resource::<ArquivoDaCena>();
    if !arquivo.pode_salvar {
        return Err("a cena não foi lida do disco: salvar apagaria o arquivo com erro".into());
    }
    let caminho = projeto.relativo(&arquivo.caminho);
    let destino = arquivos::destino(&projeto.raiz, &caminho)?;
    let salvo = arquivo.salvo.clone();
    if world.resource::<ArquivoDaCena>().mudou_no_disco() {
        return Err(world.resource_mut::<ArquivoDaCena>().recusar());
    }
    let (atual, _) = retrato(world)?;
    let cena = atual.cena();
    // Como no Ctrl+S: a pessoa decide se as outras cópias mudam.
    let ja = &world.resource::<Mcp>().propagadas;
    let perguntas = prefab::alteradas(&projeto, &atual.0, salvo.as_ref(), ja);
    arquivos::gravar(&destino, cena::texto(&cena)?.as_bytes())?;
    let mut arquivo = world.resource_mut::<ArquivoDaCena>();
    arquivo.salvo = Some(cena);
    arquivo.conhecer_o_disco();
    arquivo.aviso = "Cena salva".into();
    let perguntando = !perguntas.is_empty();
    let mut mcp = world.resource_mut::<Mcp>();
    mcp.para_o_editor.salvar_scripts = true;
    mcp.para_o_editor.perguntas = Some(perguntas);
    if perguntando {
        mcp.ocupado = Some("há uma janela aberta no editor");
    }
    avisar(world, format_args!("salvou a cena {caminho}"));
    let mut saida = json!({ "cena": caminho });
    if perguntando {
        saida["aviso"] = json!(
            "o editor está perguntando à pessoa se as outras cópias do prefab alterado mudam \
             também"
        );
    }
    Ok(saida)
}

fn executar_extensao(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["arquivo", "acao", "ids"])?;
    let projeto = world.resource::<Projeto>().clone();
    let arquivo = arquivos::normalizar(texto(argumentos, "arquivo")?)?;
    if !arquivo.starts_with("extensoes/") || !arquivo.ends_with(".rhai") {
        return Err("extensões ficam em extensoes/*.rhai".into());
    }
    let _ = arquivos::destino(&projeto.raiz, &arquivo)?;
    let acao = texto(argumentos, "acao")?;
    let ids: Vec<u32> = match argumentos.get("ids") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(lista)) => lista
            .iter()
            .map(|v| {
                v.as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or_else(|| "\"ids\" precisa ser uma lista de inteiros".to_string())
            })
            .collect::<Result<Vec<_>, _>>()?,
        _ => return Err("\"ids\" precisa ser uma lista de inteiros".into()),
    };
    let (atual, _) = retrato(world)?;
    let mut lista = atual.0.clone();
    let res = crate::editor::extensoes::executar(&projeto.raiz, &arquivo, acao, &mut lista, &ids)?;
    if res.mudou {
        world
            .run_system_once_with(
                |In(cena): In<Instantaneo>, mut commands: Commands, objetos: DadosDaCena| {
                    cena::restaurar(&mut commands, &objetos, &cena);
                },
                Instantaneo(lista),
            )
            .map_err(|e| e.to_string())?;
    }
    concluir(
        world,
        Vec::new(),
        format!("executou extensão {arquivo} ({acao})"),
    )?;
    Ok(json!({
        "mudou": res.mudou,
        "mensagens": res.mensagens,
    }))
}

fn exportar_jogo(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    so_estes(argumentos, &["plataforma", "pasta", "servidor"])?;
    let servidor = match argumentos.get("servidor") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        _ => return Err("\"servidor\" precisa ser verdadeiro ou falso".into()),
    };
    let plataforma = match argumentos.get("plataforma") {
        None | Some(Value::Null) => crate::exportar::Plataforma::EsteSistema,
        Some(Value::String(s)) => crate::exportar::Plataforma::de_chave(s)?,
        _ => {
            return Err(
                "\"plataforma\" precisa ser \"nativo\", \"windows\", \"web\" ou \"android\"".into(),
            );
        }
    };
    let pasta = match argumentos.get("pasta") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.as_str()),
        _ => return Err("\"pasta\" precisa ser um texto simples".into()),
    };
    let cena_atual = retrato(world)?.0;
    let salva = world.resource::<ArquivoDaCena>().salvo.as_ref() == Some(&cena_atual.cena());
    if !salva {
        return Err("salve a cena antes de exportar (use salvar_cena)".into());
    }
    let projeto = world.resource::<Projeto>().clone();
    let config = world.resource::<ConfigDoProjeto>().clone();
    if !projeto.raiz.join(&config.cena_inicial).is_file() {
        return Err("a cena inicial configurada em projeto.ron não existe".into());
    }
    let (destino, exibicao) =
        crate::exportar::destino_mcp(&projeto.raiz, plataforma, &config.nome, pasta)?;
    {
        let mut build = world
            .get_resource_mut::<crate::exportar::EstadoDoBuild>()
            .ok_or("este editor não tem suporte a build")?;
        build.iniciar(
            projeto.raiz,
            destino,
            exibicao.clone(),
            config.nome,
            config.icone,
            config.orientacao_android,
            plataforma,
            None,
            servidor,
        )?;
    }
    avisar(
        world,
        format!("iniciou build ({}) em {exibicao}.", plataforma.rotulo()),
    );
    Ok(json!({
        "estado": "em_andamento",
        "plataforma": plataforma.chave(),
        "destino": exibicao,
    }))
}
