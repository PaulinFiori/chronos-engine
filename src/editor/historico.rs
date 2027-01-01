//! Desfazer e refazer, guardando retratos da cena inteira.

use std::path::{Path, PathBuf};

use bevy::prelude::*;

use crate::{cena::Instantaneo, mcp::arquivos, projeto::Projeto};

const LIMITE: usize = 200;

/// Um arquivo que um passo da IA criou, mudou ou excluiu.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Troca {
    /// Relativo a `assets/`.
    pub caminho: String,
    /// `None` é o arquivo não existir.
    pub antes: Option<Vec<u8>>,
    pub depois: Option<Vec<u8>>,
    /// Uma imagem, som, modelo ou pasta: muda de lugar inteiro, sem ficar na
    /// memória, e `antes` e `depois` não valem.
    pub item: Option<ItemMovido>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemMovido {
    /// O passo o pôs no projeto (importar) ou o tirou (excluir).
    pub entrou: bool,
    /// Onde fica, na `.lixeira`, enquanto está fora do projeto.
    guardado: PathBuf,
    /// Como a IA o deixou, para não mexer no que mudou depois.
    soma: String,
}

impl Troca {
    /// Um item que está em `assets/` agora. `entrou`: acabou de ser importado;
    /// senão, vai sair quando a troca for feita.
    pub fn de_item(projeto: &Projeto, caminho: &str, entrou: bool) -> Result<Self, String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static QUAL: AtomicU64 = AtomicU64::new(0);
        let real = arquivos::lugar(&projeto.raiz, caminho)?;
        let nome = real.file_name().ok_or("sem nome")?;
        let agora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let pasta = format!("ia-{agora}-{}", QUAL.fetch_add(1, Ordering::Relaxed));
        let guardado = projeto
            .raiz
            .parent()
            .ok_or("projeto sem pasta acima")?
            .join(".lixeira")
            .join(pasta)
            .join(nome);
        Ok(Self {
            caminho: caminho.to_string(),
            item: Some(ItemMovido {
                entrou,
                guardado,
                soma: arquivos::soma_do_item(&real)?,
            }),
            ..default()
        })
    }
}

impl ItemMovido {
    /// Leva o item para a lixeira ou de volta. Falso se ele já estava lá.
    fn mover(&self, caminho: &Path, para_fora: bool) -> Result<bool, String> {
        let ha = |p: &Path| std::fs::symlink_metadata(p).is_ok();
        let (de, para) = if para_fora {
            (caminho, self.guardado.as_path())
        } else {
            (self.guardado.as_path(), caminho)
        };
        if !ha(de) && (para_fora || ha(para)) {
            return Ok(false);
        }
        if !ha(de) {
            return Err("não está mais na .lixeira".into());
        }
        if ha(para) {
            return Err("há outro no lugar dele".into());
        }
        if para_fora && arquivos::soma_do_item(de)? != self.soma {
            return Err("mudou depois e ficou como está".into());
        }
        if let Some(acima) = para.parent() {
            std::fs::create_dir_all(acima).map_err(|e| e.to_string())?;
        }
        std::fs::rename(de, para).map_err(|e| e.to_string())?;
        crate::projeto::anotar_movidos(caminho, para);
        Ok(true)
    }
}

struct Passo {
    /// A cena para onde o passo leva; `None` se ele só mexeu em arquivos.
    cena: Option<Instantaneo>,
    arquivos: Vec<Troca>,
    /// Feito por uma ferramenta do MCP, e não pela pessoa.
    da_ia: bool,
}

/// O que um Ctrl+Z ou Ctrl+Y devolve para o editor aplicar.
#[derive(Default)]
pub struct Volta {
    pub cena: Option<Instantaneo>,
    pub arquivos: Vec<Troca>,
}

#[derive(Resource, Default)]
pub struct Historico {
    pub atual: Option<Instantaneo>,
    passado: Vec<Passo>,
    futuro: Vec<Passo>,
    ressincronizar: bool,
}

impl Historico {
    /// Chamado quando nenhuma edição está no meio (mouse solto).
    pub fn observar(&mut self, novo: Instantaneo) {
        if novo.0.is_empty() {
            return;
        }
        // Depois de restaurar, os arredondamentos podem diferir: não é uma edição nova.
        if std::mem::take(&mut self.ressincronizar) {
            self.atual = Some(novo);
            return;
        }
        if self.atual.as_ref().is_some_and(|a| a.equivale(&novo)) {
            return;
        }
        if let Some(anterior) = self.atual.replace(novo) {
            self.empilhar(Passo {
                cena: Some(anterior),
                arquivos: Vec::new(),
                da_ia: false,
            });
        }
    }

    /// Um passo inteiro de uma vez: a cena depois dele e os arquivos que
    /// mudaram. Antes, `observar` fecha a edição que estava em andamento.
    pub fn registrar(&mut self, depois: Instantaneo, arquivos: Vec<Troca>) {
        self.registrar_de(depois, arquivos, false);
    }

    pub fn registrar_da_ia(&mut self, depois: Instantaneo, arquivos: Vec<Troca>) {
        self.registrar_de(depois, arquivos, true);
    }

    fn registrar_de(&mut self, depois: Instantaneo, arquivos: Vec<Troca>, da_ia: bool) {
        let mudou =
            !depois.0.is_empty() && !self.atual.as_ref().is_some_and(|a| a.equivale(&depois));
        let cena = if mudou {
            self.atual.replace(depois)
        } else {
            None
        };
        if cena.is_some() || !arquivos.is_empty() {
            self.empilhar(Passo {
                cena,
                arquivos,
                da_ia,
            });
        }
    }

    fn empilhar(&mut self, passo: Passo) {
        self.passado.push(passo);
        if self.passado.len() > LIMITE {
            self.passado.remove(0);
        }
        self.futuro.clear();
    }

    /// Outra cena: o que mexia na anterior não vale mais. Os passos que só
    /// mexeram em arquivos continuam.
    pub fn trocar_de_cena(&mut self) {
        self.atual = None;
        self.ressincronizar = false;
        self.passado.retain(|p| p.cena.is_none());
        self.futuro.retain(|p| p.cena.is_none());
    }

    /// A cena foi relida do disco por um desfazer: não é uma edição nova.
    pub fn reler(&mut self) {
        self.ressincronizar = true;
    }

    pub fn pode_desfazer(&self) -> bool {
        !self.passado.is_empty()
    }

    pub fn pode_refazer(&self) -> bool {
        !self.futuro.is_empty()
    }

    /// Se o próximo a desfazer (ou refazer) é da IA; `None` se não há nenhum.
    pub fn proximo_e_da_ia(&self, refazendo: bool) -> Option<bool> {
        let pilha = if refazendo {
            &self.futuro
        } else {
            &self.passado
        };
        pilha.last().map(|p| p.da_ia)
    }

    pub fn desfazer(&mut self) -> Option<Volta> {
        let passo = self.passado.pop()?;
        let (volta, inverso) = self.aplicar(passo);
        self.futuro.push(inverso);
        Some(volta)
    }

    pub fn refazer(&mut self) -> Option<Volta> {
        let passo = self.futuro.pop()?;
        let (volta, inverso) = self.aplicar(passo);
        self.passado.push(inverso);
        Some(volta)
    }

    fn aplicar(&mut self, passo: Passo) -> (Volta, Passo) {
        let mut anterior = None;
        if let Some(alvo) = &passo.cena {
            anterior = self.atual.replace(alvo.clone());
            self.ressincronizar = true;
        }
        let volta = Volta {
            cena: passo.cena,
            arquivos: passo.arquivos.clone(),
        };
        let inverso = Passo {
            cena: anterior,
            arquivos: passo.arquivos,
            da_ia: passo.da_ia,
        };
        (volta, inverso)
    }
}

/// Leva os arquivos de um passo para antes ou depois dele. Um arquivo que
/// mudou desde então não é sobrescrito. `proibido` diz por que não mexer num
/// caminho. Devolve o que mudou no disco e os avisos para o Console.
pub fn trocar_arquivos(
    projeto: &Projeto,
    trocas: &[Troca],
    desfazendo: bool,
    proibido: impl Fn(&str) -> Option<String>,
) -> (Vec<String>, Vec<String>) {
    let (mut mudados, mut avisos) = (Vec::new(), Vec::new());
    for troca in trocas {
        let (esperado, alvo) = if desfazendo {
            (&troca.depois, &troca.antes)
        } else {
            (&troca.antes, &troca.depois)
        };
        let nome = &troca.caminho;
        if let Some(item) = &troca.item {
            let feito = arquivos::lugar(&projeto.raiz, nome)
                .and_then(|caminho| item.mover(&caminho, item.entrou == desfazendo));
            match feito {
                Ok(true) => mudados.push(nome.clone()),
                Ok(false) => {}
                Err(erro) => avisos.push(format!("{nome}: {erro}")),
            }
            continue;
        }
        let resultado = arquivos::destino(&projeto.raiz, nome).and_then(|caminho| {
            let atual = std::fs::read(&caminho).ok();
            if atual == *alvo {
                return Ok(false);
            }
            if atual != *esperado {
                return Err("mudou depois e ficou como está".to_string());
            }
            if let Some(motivo) = proibido(nome) {
                return Err(motivo);
            }
            match alvo {
                Some(bytes) => arquivos::gravar(&caminho, bytes)?,
                // Nada é apagado de vez.
                None => drop(projeto.excluir(&caminho)?),
            }
            Ok(true)
        });
        match resultado {
            Ok(true) => mudados.push(nome.clone()),
            Ok(false) => {}
            Err(erro) => avisos.push(format!("{nome}: {erro}")),
        }
    }
    (mudados, avisos)
}

/// Por que um desfazer não pode mexer na cena aberta: ela tem mudanças, ou o
/// arquivo dela sumiria.
pub fn proteger_a_aberta<'a>(
    aberta: &'a str,
    alterada: bool,
    trocas: &'a [Troca],
    desfazendo: bool,
) -> impl Fn(&str) -> Option<String> + 'a {
    move |nome| {
        if nome != aberta {
            return None;
        }
        let some = trocas.iter().any(|t| {
            let alvo = if desfazendo { &t.antes } else { &t.depois };
            t.caminho == nome && alvo.is_none()
        });
        if alterada {
            Some("é a cena aberta, com mudanças não salvas".into())
        } else {
            some.then(|| "é a cena aberta: abra outra antes".into())
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::{Objeto, Tipo};

    fn retrato(nome: &str) -> Instantaneo {
        Instantaneo(vec![(
            0,
            Objeto {
                nome: nome.into(),
                pai: None,
                material: None,
                scripts: Vec::new(),
                script: None,
                papel: None,
                posicao: (0.0, 0.0, 0.0),
                rotacao: (0.0, 0.0, 0.0),
                escala: (1.0, 1.0, 1.0),
                tipo: Tipo::Camera,
                fisica: None,
                audio: None,
                animacao: None,
                particulas: None,
                visual: None,
                no_osso: None,
                navegacao: None,
                rede: None,
                prefab: None,
                logica: None,
            },
        )])
    }

    #[test]
    fn desfaz_refaz_e_uma_edicao_nova_apaga_o_futuro() {
        let mut historico = Historico::default();
        historico.observar(retrato("a"));
        historico.observar(retrato("b"));

        let cena = |volta: Option<Volta>| volta.and_then(|v| v.cena);
        assert_eq!(cena(historico.desfazer()), Some(retrato("a")));
        historico.observar(retrato("a"));
        assert_eq!(cena(historico.refazer()), Some(retrato("b")));
        historico.observar(retrato("b"));

        historico.desfazer();
        historico.observar(retrato("a"));
        historico.observar(retrato("c"));
        assert!(!historico.pode_refazer());
        assert_eq!(cena(historico.desfazer()), Some(retrato("a")));
    }

    #[test]
    fn passos_de_arquivo_entram_na_mesma_pilha() {
        let troca = |nome: &str| Troca {
            caminho: nome.into(),
            antes: None,
            depois: Some(b"x".to_vec()),
            item: None,
        };
        let mut historico = Historico::default();
        historico.observar(retrato("a"));
        historico.registrar(retrato("a"), vec![troca("um.rhai")]);
        historico.observar(retrato("b"));
        historico.registrar(retrato("c"), vec![troca("dois.rhai")]);

        let volta = historico.desfazer().unwrap();
        assert_eq!(volta.cena, Some(retrato("b")));
        assert_eq!(volta.arquivos, [troca("dois.rhai")]);
        historico.observar(retrato("b"));
        assert_eq!(historico.desfazer().unwrap().cena, Some(retrato("a")));
        historico.observar(retrato("a"));
        // Só arquivo: a cena não é restaurada.
        let volta = historico.desfazer().unwrap();
        assert!(volta.cena.is_none());
        assert_eq!(volta.arquivos, [troca("um.rhai")]);
        assert!(!historico.pode_desfazer());

        historico.refazer();
        historico.refazer();
        historico.observar(retrato("b"));
        historico.trocar_de_cena();
        assert_eq!(historico.desfazer().unwrap().arquivos, [troca("um.rhai")]);
        assert!(!historico.pode_desfazer() && historico.pode_refazer());
    }
}
