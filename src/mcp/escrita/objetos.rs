//! Criar, mudar e excluir objetos: o que se faz na Hierarquia e no Inspetor.

use super::*;
use crate::{
    animacao::{Clipes, MAXIMO_DE_CAMADAS, NoOsso, ossos_de},
    fisica::{Colisor, GerarColisor, colisores_do_arquivo},
    logica::Ligacao,
    navegacao::Nav,
    rede::comp::{JOGADORES_MAXIMOS, NaRede},
};

/// Os componentes que `criar_objeto` e `mudar_objeto` recebem, com os nomes do
/// arquivo da cena. Um teste confere que nenhum campo de `Objeto` ficou fora.
pub const COMPONENTES: [&str; 11] = [
    "material",
    "scripts",
    "fisica",
    "audio",
    "logica",
    "animacao",
    "particulas",
    "visual",
    "navegacao",
    "no_osso",
    "rede",
];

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
        Tipo::Texto {
            tamanho,
            tipografia,
            ..
        } => {
            positivos(&[*tamanho], "Texto")?;
            crate::fontes::conferir_referencia(&projeto.raiz, tipografia)
        }
        Tipo::Botao {
            tamanho: (x, y),
            aparencia,
            tipografia,
            ..
        }
        | Tipo::Marcacao {
            tamanho: (x, y),
            aparencia,
            tipografia,
            ..
        }
        | Tipo::Lista {
            tamanho: (x, y),
            aparencia,
            tipografia,
            ..
        } => {
            crate::fontes::conferir_referencia(&projeto.raiz, tipografia)?;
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

pub fn procurar(cena: &Instantaneo, id: u32) -> Result<&cena::Objeto, String> {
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

/// `None`: não foi pedido; `Some(None)`: `null`, que remove.
fn componente<T: DeserializeOwned>(
    argumentos: &Argumentos,
    nome: &str,
) -> Result<Option<Option<T>>, String> {
    match argumentos.get(nome) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(valor) => de_json(valor, nome)
            .map(|v| Some(Some(v)))
            .map_err(|e| format!("{e} (formato_dos_componentes mostra o formato de \"{nome}\")")),
    }
}

fn trocar_componente<C: Component>(world: &mut World, entidade: Entity, novo: Option<Option<C>>) {
    match novo {
        Some(Some(componente)) => drop(world.entity_mut(entidade).insert(componente)),
        Some(None) => drop(world.entity_mut(entidade).remove::<C>()),
        None => {}
    }
}

fn faixa(o_que: &str, valores: &[f32], minimo: f32, maximo: f32) -> Result<(), String> {
    if valores.iter().all(|v| (minimo..=maximo).contains(v)) {
        Ok(())
    } else {
        Err(format!("{o_que} vai de {minimo} a {maximo}"))
    }
}

fn conferir_navegacao(nav: &Nav) -> Result<(), String> {
    if let Some(a) = &nav.agente {
        faixa("navegacao: velocidade", &[a.velocidade], 0.0, 100.0)?;
        faixa("navegacao: parada", &[a.parada], 0.0, 100.0)?;
        faixa("navegacao: raio", &[a.raio], 0.05, 10.0)?;
        faixa("navegacao: altura", &[a.altura], 0.1, 20.0)?;
        faixa("navegacao: espera", &[a.espera], 0.0, 600.0)?;
    }
    if let Some(salto) = &nav.salto {
        faixa("navegacao: altura do salto", &[salto.altura], 0.0, 50.0)?;
    }
    match nav.area {
        Some(custo) => faixa("navegacao: area", &[custo], 0.1, 1000.0),
        None => Ok(()),
    }
}

fn conferir_particulas(projeto: &Projeto, p: &Particulas) -> Result<(), String> {
    faixa("particulas: por_segundo", &[p.por_segundo], 0.0, 2000.0)?;
    faixa("particulas: vida", &[p.vida.0, p.vida.1], 0.01, 60.0)?;
    faixa("particulas: abertura", &[p.abertura], 0.0, 180.0)?;
    if p.maximo > 5000 || p.rajada > 5000 {
        return Err("particulas: maximo e rajada vão até 5000".into());
    }
    if p.folha.0 == 0 || p.folha.1 == 0 {
        return Err("particulas: a folha precisa de pelo menos 1 coluna e 1 linha".into());
    }
    imagem_de_fundo(projeto, p.textura.as_deref().unwrap_or_default())?;
    p.outros
        .iter()
        .try_for_each(|outro| conferir_particulas(projeto, outro))
}

fn conferir_animacao(tipo: &Tipo, a: &Animacao) -> Result<(), String> {
    if !matches!(tipo, Tipo::Modelo { .. } | Tipo::Sprite { .. }) && a.proprias.is_empty() {
        return Err("só Modelo 3D, Sprite ou animações próprias do editor têm animações".into());
    }
    if a.camadas.len() > MAXIMO_DE_CAMADAS {
        return Err(format!("animacao: até {MAXIMO_DE_CAMADAS} camadas"));
    }
    for (nome, propria) in &a.proprias {
        positivos(&[propria.duracao], &format!("animacao: duracao de {nome}"))?;
    }
    for (nome, folha) in &a.quadros {
        positivos(&[folha.fps], &format!("animacao: fps de {nome}"))?;
    }
    Ok(())
}

/// O objeto que vai receber os componentes.
struct Alvo<'a> {
    tipo: &'a Tipo,
    /// O objeto em que ele fica dentro.
    pai: Option<&'a cena::Objeto>,
    /// Os ossos do modelo em que está; `None` se ele ainda não carregou.
    ossos: Option<Vec<String>>,
}

/// Os componentes pedidos, já conferidos.
#[derive(Clone)]
struct Pedidos {
    material: Option<Option<String>>,
    scripts: Option<Option<Vec<String>>>,
    fisica: Option<Option<Fisica>>,
    audio: Option<Option<Audio>>,
    logica: Option<Option<Logica>>,
    animacao: Option<Option<Animacao>>,
    particulas: Option<Option<Particulas>>,
    visual: Option<Option<Visual>>,
    navegacao: Option<Option<Nav>>,
    no_osso: Option<Option<NoOsso>>,
    rede: Option<Option<NaRede>>,
    /// Os colisores tirados do modelo, para trocar os sólidos.
    gerados: Option<Vec<Colisor>>,
}

impl Pedidos {
    fn ler(argumentos: &Argumentos, projeto: &Projeto, alvo: &Alvo) -> Result<Self, String> {
        let material = componente::<String>(argumentos, "material")?;
        if let Some(Some(arquivo)) = &material {
            if !alvo.tipo.aceita_material() {
                return Err("só Plano, Capsula, Caixa, Esfera e Modelo usam material".into());
            }
            existente(projeto, arquivo, Item::Material)?;
        }
        let scripts = componente::<Vec<String>>(argumentos, "scripts")?;
        for script in scripts.iter().flatten().flatten() {
            existente(projeto, script, Item::Script)?;
        }
        let fisica = componente::<Fisica>(argumentos, "fisica")?;
        if let Some(Some(fisica)) = &fisica {
            conferir_fisica(fisica)?;
        }
        let audio = componente::<Audio>(argumentos, "audio")?;
        if let Some(Some(audio)) = &audio {
            audio.conferir()?;
            if !audio.arquivo.is_empty() {
                existente(projeto, &audio.arquivo, Item::Audio)?;
            }
        }
        let logica = componente::<Logica>(argumentos, "logica")?;
        if logica.iter().flatten().any(|l| l.jogador > 4) {
            return Err("logica: jogador vai de 0 (qualquer um) a 4".into());
        }
        let animacao = componente::<Animacao>(argumentos, "animacao")?;
        if let Some(Some(animacao)) = &animacao {
            conferir_animacao(alvo.tipo, animacao)?;
        }
        let particulas = componente::<Particulas>(argumentos, "particulas")?;
        if let Some(Some(particulas)) = &particulas {
            conferir_particulas(projeto, particulas)?;
        }
        let visual = componente::<Visual>(argumentos, "visual")?;
        if let Some(Some(visual)) = &visual {
            visual.conferir(alvo.tipo)?;
            if let Some(Fundo::Imagem(arquivo)) = visual.ceu.as_ref().map(|c| &c.fundo) {
                imagem_de_fundo(projeto, arquivo)?;
            }
        }
        let navegacao = componente::<Nav>(argumentos, "navegacao")?;
        if let Some(Some(nav)) = &navegacao {
            conferir_navegacao(nav)?;
        }
        let no_osso = componente::<NoOsso>(argumentos, "no_osso")?;
        if let Some(Some(preso)) = &no_osso {
            if !alvo
                .pai
                .is_some_and(|p| matches!(p.tipo, Tipo::Modelo { .. }))
            {
                return Err("no_osso: o objeto precisa estar dentro (\"pai\") de um Modelo".into());
            }
            if let Some(ossos) = &alvo.ossos
                && !ossos.contains(&preso.osso)
            {
                return Err(format!(
                    "no_osso: o modelo não tem o osso \"{}\"; ler_objeto do modelo lista os ossos",
                    preso.osso
                ));
            }
        }
        let rede = componente::<NaRede>(argumentos, "rede")?;
        if rede.iter().flatten().any(|r| r.dono > JOGADORES_MAXIMOS) {
            return Err(format!(
                "rede: dono vai de 0 (o anfitrião) a {JOGADORES_MAXIMOS}"
            ));
        }
        let gerados = match argumentos.get("gerar_colisores") {
            None | Some(Value::Null) => None,
            Some(valor) => {
                let escolha: GerarColisor = de_json(valor, "gerar_colisores")?;
                let Tipo::Modelo { arquivo } = alvo.tipo else {
                    return Err("gerar_colisores só vale para um Modelo".into());
                };
                Some(colisores_do_arquivo(&projeto.raiz.join(arquivo), escolha)?)
            }
        };
        Ok(Self {
            material,
            scripts,
            fisica,
            audio,
            logica,
            animacao,
            particulas,
            visual,
            navegacao,
            no_osso,
            rede,
            gerados,
        })
    }

    fn aplicar(self, world: &mut World, e: Entity) {
        trocar_componente(world, e, self.material.map(|m| m.map(UsaMaterial)));
        trocar_componente(
            world,
            e,
            self.scripts
                .map(|s| s.filter(|s| !s.is_empty()).map(UsaScripts)),
        );
        trocar_componente(world, e, self.fisica.map(|f| f.filter(|f| !f.vazia())));
        if let Some(solidos) = self.gerados {
            // Como no botão do Inspetor: troca os sólidos e mantém os gatilhos.
            let mut fisica = world.get::<Fisica>(e).cloned().unwrap_or_default();
            fisica.colisores.retain(|c| c.gatilho);
            fisica.colisores.extend(solidos);
            world.entity_mut(e).insert(fisica);
        }
        trocar_componente(world, e, self.audio);
        trocar_componente(world, e, self.logica.map(|l| l.filter(|l| !l.vazia())));
        trocar_componente(world, e, self.animacao);
        trocar_componente(world, e, self.particulas);
        trocar_componente(world, e, self.visual.map(|v| v.filter(|v| !v.vazio())));
        trocar_componente(world, e, self.navegacao);
        trocar_componente(world, e, self.no_osso);
        trocar_componente(world, e, self.rede);
    }
}

/// Os ossos de um modelo da cena; `None` se ele ainda não carregou.
pub fn ossos(world: &mut World, modelo: Entity) -> Option<Vec<String>> {
    if world.get::<Children>(modelo).is_none_or(|f| f.is_empty()) {
        return None;
    }
    world
        .run_system_once_with(
            |In(modelo): In<Entity>, filhos: Query<&Children>, nomes: Query<_, _>| {
                ossos_de(modelo, &filhos, &nomes)
            },
            modelo,
        )
        .ok()
}

/// O que aponta para algo que não existe. Não impede: pode ser criado depois.
fn pontas_soltas(world: &World, cena: &Instantaneo, objeto: &cena::Objeto) -> Vec<String> {
    let projeto = world.resource::<Projeto>();
    let mut avisos = Vec::new();
    let mut objeto_existe = |nome: &str, onde: &str| {
        if !nome.is_empty() && !cena.0.iter().any(|o| o.1.nome == nome) {
            avisos.push(format!(
                "{onde} aponta para \"{nome}\", que não está na cena"
            ));
        }
    };
    let eventos: &[Ligacao] = objeto.logica.as_ref().map_or(&[], |l| &l.eventos);
    for ligacao in eventos {
        objeto_existe(&ligacao.alvo, "um evento");
        if let Some(AcaoPronta::AndarAte(nome)) = &ligacao.acao {
            objeto_existe(nome, "a ação AndarAte");
        }
    }
    for junta in objeto.fisica.iter().flat_map(|f| &f.juntas) {
        objeto_existe(junta.com.as_deref().unwrap_or_default(), "uma junta");
    }
    if let Some(nav) = &objeto.navegacao {
        if let Some(agente) = &nav.agente {
            if let Destino::Objeto(nome) = &agente.destino {
                objeto_existe(nome, "o destino do agente");
            }
            for ponto in &agente.patrulha {
                objeto_existe(ponto, "a patrulha");
            }
        }
        if let Some(salto) = &nav.salto {
            objeto_existe(&salto.ate, "o salto");
        }
    }
    for ligacao in eventos {
        if let Some(AcaoPronta::Criar(arquivo) | AcaoPronta::TrocarCena(arquivo)) = &ligacao.acao
            && !projeto.raiz.join(arquivo).is_file()
        {
            avisos.push(format!("uma ação usa {arquivo}, que não existe"));
        }
        if ligacao.acao.as_ref().is_some_and(AcaoPronta::incompleta) {
            avisos.push(format!("a ação de {} está incompleta", ligacao.evento));
        }
    }
    let clipes = match &objeto.tipo {
        Tipo::Modelo { arquivo } => world
            .get_resource::<Clipes>()
            .and_then(|c| c.0.get(arquivo).cloned()),
        _ => None,
    };
    if let (Some(clipes), Some(a)) = (clipes, &objeto.animacao) {
        let existe = |nome: &String| {
            clipes.iter().any(|c| c.nome == *nome)
                || a.proprias.contains_key(nome)
                || a.misturas.contains_key(nome)
        };
        let usadas = a
            .inicial
            .iter()
            .chain(a.clipes.keys())
            .chain(
                a.misturas
                    .values()
                    .flat_map(|m| m.pontos.iter().map(|p| &p.1)),
            )
            .chain(a.transicoes.iter().flat_map(|t| [&t.de, &t.para]))
            .filter(|n| !n.is_empty());
        let mut faltam: Vec<&String> = usadas.filter(|n| !existe(n)).collect();
        faltam.dedup();
        for nome in faltam {
            avisos.push(format!("o modelo não tem a animação \"{nome}\""));
        }
    }
    avisos.dedup();
    avisos
}

/// O que se pede em `criar_objeto`, e o tipo do objeto que sai.
fn origem(
    world: &World,
    argumentos: &Argumentos,
    antes: &Instantaneo,
    entidades: &HashMap<u32, Entity>,
) -> Result<(Acao, Tipo), String> {
    let projeto = world.resource::<Projeto>();
    let origens = ["tipo", "modelo", "prefab", "copia_de"];
    if origens
        .iter()
        .filter(|o| argumentos.contains_key(**o))
        .count()
        != 1
    {
        return Err("passe um só: \"tipo\", \"modelo\", \"prefab\" ou \"copia_de\"".into());
    }
    if let Some(valor) = argumentos.get("copia_de") {
        let id = numero(valor).ok_or("\"copia_de\" precisa ser o id de um objeto")?;
        let tipo = procurar(antes, id)?.tipo.clone();
        if tipo == Tipo::Camera {
            return Err("a cena já tem a câmera dela e só pode ter uma".into());
        }
        return Ok((Acao::Duplicar(vec![entidades[&id]]), tipo));
    }
    if argumentos.contains_key("prefab") {
        let arquivo = arquivos::normalizar(texto(argumentos, "prefab")?)?;
        let real = existente(projeto, &arquivo, Item::Prefab)?;
        let tipo = cena::ler_objetos(&real)?
            .objetos
            .first()
            .map(|o| o.tipo.clone())
            .ok_or("o prefab está vazio")?;
        let acao = Acao::Instanciar(hierarquia::do_prefab(&real)?, Vec3::ZERO);
        return Ok((acao, tipo));
    }
    let do_modelo = |arquivo: String| {
        let tipo = Tipo::Modelo {
            arquivo: arquivo.clone(),
        };
        (Acao::Modelo(arquivo, Vec3::ZERO, None), tipo)
    };
    if argumentos.contains_key("modelo") {
        let arquivo = arquivos::normalizar(texto(argumentos, "modelo")?)?;
        existente(projeto, &arquivo, Item::Modelo)?;
        return Ok(do_modelo(arquivo));
    }
    let valor = &argumentos["tipo"];
    let prontos = hierarquia::modelos();
    if let Some(nome) = valor.as_str() {
        if nome == "Camera" {
            return Err("a cena já tem a câmera dela e só pode ter uma".into());
        }
        if let Some((nome, tipo)) = prontos
            .iter()
            .find(|(n, t)| {
                let pedido = sem_acento(nome);
                sem_acento(n) == pedido || sem_acento(&nome_do_tipo(t)) == pedido
            })
            .cloned()
        {
            return Ok((Acao::Criar(nome, tipo.clone()), tipo));
        }
    }
    let tipo: Tipo = de_json(valor, "tipo")?;
    conferir_tipo(projeto, &tipo)?;
    if let Tipo::Modelo { arquivo } = tipo {
        return Ok(do_modelo(arquivo));
    }
    prontos
        .iter()
        .find(|(_, t)| discriminant(t) == discriminant(&tipo))
        .map(|(nome, _)| (Acao::Criar(nome, tipo.clone()), tipo))
        .ok_or_else(|| "tipo desconhecido".into())
}

pub fn criar_objeto(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    let mut aceitos = vec![
        "tipo",
        "modelo",
        "prefab",
        "copia_de",
        "nome",
        "pai",
        "posicao",
        "rotacao",
        "escala",
        "gerar_colisores",
    ];
    aceitos.extend(COMPONENTES);
    so_estes(argumentos, &aceitos)?;
    let projeto = world.resource::<Projeto>().clone();
    let (antes, entidades) = retrato(world)?;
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
    let (acao, tipo) = origem(world, argumentos, &antes, &entidades)?;
    // Uma cópia fica no mesmo pai do original.
    let pai_final = pai.or_else(|| {
        let id = argumentos.get("copia_de").and_then(numero)?;
        procurar(&antes, id).ok()?.pai
    });
    let mut pedidos = Pedidos::ler(
        argumentos,
        &projeto,
        &Alvo {
            tipo: &tipo,
            pai: pai_final.and_then(|p| procurar(&antes, p).ok()),
            ossos: pai_final.and_then(|p| ossos(world, entidades[&p])),
        },
    )?;
    let mut avisos = Vec::new();
    // O colisor escolhido ao importar o modelo, como ao arrastá-lo para a cena.
    if let Acao::Modelo(arquivo, ..) = &acao
        && pedidos.gerados.is_none()
        && pedidos.fisica.is_none()
        && let Some(&escolha) = world
            .resource::<ConfigDoProjeto>()
            .colisores_de_modelos
            .get(arquivo)
    {
        match colisores_do_arquivo(&projeto.raiz.join(arquivo), escolha) {
            Ok(colisores) => pedidos.gerados = Some(colisores),
            Err(erro) => avisos.push(format!("sem o colisor do modelo: {erro}")),
        }
    }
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
    pedidos.aplicar(world, entidade);
    concluir(world, Vec::new(), format!("criou o objeto {nome_final}"))?;
    let (cena, _) = retrato(world)?;
    avisos.extend(pontas_soltas(world, &cena, procurar(&cena, raiz)?));
    Ok(json!({ "id": raiz, "nome": nome_final, "ids_criados": novos, "avisos": avisos }))
}

pub fn mudar_objeto(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
    let mut aceitos = vec![
        "id",
        "ids",
        "nome",
        "pai",
        "posicao",
        "rotacao",
        "escala",
        "tipo",
        "gerar_colisores",
        "desligar_do_prefab",
    ];
    aceitos.extend(COMPONENTES);
    so_estes(argumentos, &aceitos)?;
    let ids: Vec<u32> = match (argumentos.get("id"), argumentos.get("ids")) {
        (Some(id), None) => vec![numero(id).ok_or("\"id\" precisa ser o id de um objeto")?],
        (None, Some(ids)) => {
            let ids: BTreeSet<u32> = de_json(ids, "ids")?;
            ids.into_iter().collect()
        }
        (Some(_), Some(_)) => return Err("passe \"id\" ou \"ids\", não os dois".into()),
        (None, None) => return Err("passe o id do objeto".into()),
    };
    if ids.is_empty() {
        return Err("passe ao menos um id".into());
    }
    if argumentos.len() < 2 {
        return Err("diga o que mudar".into());
    }
    let projeto = world.resource::<Projeto>().clone();
    let (cena, entidades) = retrato(world)?;
    let pai_de: HashMap<u32, u32> = cena
        .0
        .iter()
        .filter_map(|o| Some((o.0, o.1.pai?)))
        .collect();

    // Confere tudo antes de mudar qualquer coisa.
    let nome = nome_pedido(argumentos)?;
    if nome.is_some() && ids.len() > 1 {
        return Err("\"nome\" é de um objeto só".into());
    }
    let pedida = Transformacao::ler(argumentos)?;
    if (pedida.posicao.is_some() || pedida.rotacao.is_some())
        && ids
            .iter()
            .any(|&a| ids.iter().any(|&b| a != b && descende(&pai_de, a, b)))
    {
        return Err(
            "há pai e filho entre os \"ids\": mova só o de fora, porque o filho vai junto".into(),
        );
    }
    let pai = match argumentos.get("pai") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(valor) => {
            let pai = numero(valor).ok_or("\"pai\" precisa ser o id de um objeto")?;
            procurar(&cena, pai)?;
            if ids.iter().any(|&id| descende(&pai_de, pai, id)) {
                return Err("um objeto não pode ficar dentro dele mesmo".into());
            }
            Some(Some(pai))
        }
    };
    let desligar = match argumentos.get("desligar_do_prefab") {
        None | Some(Value::Null) => false,
        Some(valor) => valor
            .as_bool()
            .ok_or("\"desligar_do_prefab\" precisa ser true ou false")?,
    };
    let tipo_pedido: Option<Tipo> = match argumentos.get("tipo") {
        None => None,
        Some(valor) => Some(de_json(valor, "tipo")?),
    };
    let mut pedidos = Vec::new();
    for &id in &ids {
        let objeto = procurar(&cena, id)?;
        if let Some(tipo) = &tipo_pedido {
            if discriminant(tipo) != discriminant(&objeto.tipo) {
                return Err("o \"tipo\" muda medidas e aparência, não a espécie do objeto".into());
            }
            if *tipo != Tipo::Camera {
                conferir_tipo(&projeto, tipo)?;
            }
        }
        if desligar && objeto.prefab.is_none() {
            return Err(format!("{} não faz parte de um prefab", objeto.nome));
        }
        let pai_final = pai.unwrap_or(objeto.pai);
        let alvo = Alvo {
            tipo: tipo_pedido.as_ref().unwrap_or(&objeto.tipo),
            pai: pai_final.and_then(|p| procurar(&cena, p).ok()),
            ossos: pai_final.and_then(|p| ossos(world, entidades[&p])),
        };
        pedidos.push(Pedidos::ler(argumentos, &projeto, &alvo)?);
    }

    let mut avisos = Vec::new();
    for (&id, pedidos) in ids.iter().zip(pedidos) {
        let objeto = procurar(&cena, id)?;
        let entidade = entidades[&id];
        pedida.aplicar(world, entidade);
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
        if let Some(tipo) = &tipo_pedido {
            world.entity_mut(entidade).insert(tipo.clone());
        }
        pedidos.aplicar(world, entidade);
        if desligar {
            desligar_do_prefab(world, &cena, &entidades, &pai_de, id);
        }
    }
    let nomes: Vec<String> = match nome {
        Some(nome) => vec![nome],
        None => ids
            .iter()
            .filter_map(|&id| Some(procurar(&cena, id).ok()?.nome.clone()))
            .collect(),
    };
    let mensagem = match nomes.as_slice() {
        [um] => format!("mudou o objeto {um}"),
        varios => format!("mudou {} objetos: {}", varios.len(), varios.join(", ")),
    };
    concluir(world, Vec::new(), mensagem)?;
    let (cena, _) = retrato(world)?;
    for &id in &ids {
        avisos.extend(pontas_soltas(world, &cena, procurar(&cena, id)?));
    }
    avisos.dedup();
    let mut saida = json!({ "avisos": avisos });
    if let ([id], [nome]) = (ids.as_slice(), nomes.as_slice()) {
        saida["id"] = json!(id);
        saida["nome"] = json!(nome);
    } else {
        saida["ids"] = json!(ids);
    }
    Ok(saida)
}

/// Como o "Desligar" do Inspetor: a raiz solta as partes dela; prefabs de
/// dentro continuam ligados aos próprios arquivos.
fn desligar_do_prefab(
    world: &mut World,
    cena: &Instantaneo,
    entidades: &HashMap<u32, Entity>,
    pai_de: &HashMap<u32, u32>,
    id: u32,
) {
    let Some(ligacao) = procurar(cena, id).ok().and_then(|o| o.prefab.clone()) else {
        return;
    };
    world.entity_mut(entidades[&id]).remove::<DoPrefab>();
    if ligacao.parte != 0 {
        return;
    }
    for (numero, objeto) in &cena.0 {
        let Some(p) = &objeto.prefab else {
            continue;
        };
        if *numero == id || !descende(pai_de, *numero, id) {
            continue;
        }
        let mut entidade = world.entity_mut(entidades[numero]);
        if p.arquivo == ligacao.arquivo {
            entidade.remove::<DoPrefab>();
        } else if p.parte == 0 && p.no_pai.is_some() {
            entidade.insert(DoPrefab {
                no_pai: None,
                ..p.clone()
            });
        }
    }
}

pub fn excluir_objetos(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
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

pub fn criar_prefab(world: &mut World, argumentos: &Argumentos) -> Result<Value, String> {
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
        ..default()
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
