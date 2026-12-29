//! Os valores que viajam pela rede (o que um script consegue enviar), com um
//! formato próprio: o limite de profundidade e de itens vale na leitura, para um
//! pacote hostil não estourar a pilha nem a memória.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

pub const PROFUNDIDADE_MAXIMA: usize = 16;
pub const ITENS_MAXIMOS: usize = 4096;
pub const TEXTO_MAXIMO: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Valor {
    #[default]
    Nada,
    Logico(bool),
    Inteiro(i64),
    Real(f64),
    Texto(String),
    Lista(Vec<Valor>),
    Mapa(BTreeMap<String, Valor>),
}

impl Valor {
    pub fn codificar(&self) -> Vec<u8> {
        let mut saida = Vec::new();
        let mut itens = 0;
        self.escrever(&mut saida, 0, &mut itens);
        saida
    }

    /// O que passa dos limites é cortado (vira `Nada` ou encurta), nunca enviado.
    fn escrever(&self, saida: &mut Vec<u8>, nivel: usize, itens: &mut usize) {
        *itens += 1;
        match self {
            Self::Nada => saida.push(0),
            Self::Logico(v) => saida.extend([1, u8::from(*v)]),
            Self::Inteiro(v) => {
                saida.push(2);
                saida.extend(v.to_le_bytes());
            }
            Self::Real(v) => {
                saida.push(3);
                saida.extend(v.to_le_bytes());
            }
            Self::Texto(t) => {
                saida.push(4);
                escrever_texto(saida, t);
            }
            Self::Lista(l) if nivel < PROFUNDIDADE_MAXIMA => {
                let cabem = l.len().min(ITENS_MAXIMOS.saturating_sub(*itens));
                saida.push(5);
                saida.extend((cabem as u32).to_le_bytes());
                for v in &l[..cabem] {
                    v.escrever(saida, nivel + 1, itens);
                }
            }
            Self::Mapa(m) if nivel < PROFUNDIDADE_MAXIMA => {
                let cabem = m.len().min(ITENS_MAXIMOS.saturating_sub(*itens));
                saida.push(6);
                saida.extend((cabem as u32).to_le_bytes());
                for (chave, v) in m.iter().take(cabem) {
                    escrever_texto(saida, chave);
                    v.escrever(saida, nivel + 1, itens);
                }
            }
            Self::Lista(_) | Self::Mapa(_) => saida.push(0),
        }
    }

    pub fn decodificar(bytes: &[u8]) -> Result<Self, &'static str> {
        let mut leitor = Leitor { bytes, itens: 0 };
        let valor = leitor.valor(0)?;
        if leitor.bytes.is_empty() {
            Ok(valor)
        } else {
            Err("sobraram bytes no valor")
        }
    }
}

fn escrever_texto(saida: &mut Vec<u8>, texto: &str) {
    let mut fim = texto.len().min(TEXTO_MAXIMO);
    while !texto.is_char_boundary(fim) {
        fim -= 1;
    }
    saida.extend((fim as u32).to_le_bytes());
    saida.extend(&texto.as_bytes()[..fim]);
}

struct Leitor<'a> {
    bytes: &'a [u8],
    itens: usize,
}

impl Leitor<'_> {
    fn pegar(&mut self, n: usize) -> Result<&[u8], &'static str> {
        if n > self.bytes.len() {
            return Err("valor cortado");
        }
        let (parte, resto) = self.bytes.split_at(n);
        self.bytes = resto;
        Ok(parte)
    }

    fn oito(&mut self) -> Result<[u8; 8], &'static str> {
        Ok(self.pegar(8)?.try_into().expect("tamanho conferido"))
    }

    fn tamanho(&mut self) -> Result<usize, &'static str> {
        let b = self.pegar(4)?.try_into().expect("tamanho conferido");
        Ok(u32::from_le_bytes(b) as usize)
    }

    fn texto(&mut self) -> Result<String, &'static str> {
        let n = self.tamanho()?;
        if n > TEXTO_MAXIMO {
            return Err("texto grande demais");
        }
        String::from_utf8(self.pegar(n)?.to_vec()).map_err(|_| "texto inválido")
    }

    fn valor(&mut self, nivel: usize) -> Result<Valor, &'static str> {
        if nivel > PROFUNDIDADE_MAXIMA {
            return Err("valor fundo demais");
        }
        self.itens += 1;
        if self.itens > ITENS_MAXIMOS {
            return Err("valor com itens demais");
        }
        Ok(match self.pegar(1)?[0] {
            0 => Valor::Nada,
            1 => Valor::Logico(self.pegar(1)?[0] != 0),
            2 => Valor::Inteiro(i64::from_le_bytes(self.oito()?)),
            3 => Valor::Real(f64::from_le_bytes(self.oito()?)),
            4 => Valor::Texto(self.texto()?),
            5 => {
                let n = self.tamanho()?;
                let mut lista = Vec::new();
                for _ in 0..n {
                    lista.push(self.valor(nivel + 1)?);
                }
                Valor::Lista(lista)
            }
            6 => {
                let n = self.tamanho()?;
                let mut mapa = BTreeMap::new();
                for _ in 0..n {
                    let chave = self.texto()?;
                    mapa.insert(chave, self.valor(nivel + 1)?);
                }
                Valor::Mapa(mapa)
            }
            _ => return Err("tipo de valor desconhecido"),
        })
    }
}

impl Serialize for Valor {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(&self.codificar())
    }
}

impl<'de> Deserialize<'de> for Valor {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let bytes = <&[u8]>::deserialize(d)?;
        Self::decodificar(bytes).map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn vai_e_volta() {
        let v = Valor::Mapa(BTreeMap::from([
            (
                "a".into(),
                Valor::Lista(vec![Valor::Inteiro(-3), Valor::Real(0.5)]),
            ),
            ("b".into(), Valor::Texto("ação".into())),
            ("c".into(), Valor::Logico(true)),
            ("d".into(), Valor::Nada),
        ]));
        assert_eq!(Valor::decodificar(&v.codificar()), Ok(v));
    }

    #[test]
    fn recusa_o_hostil() {
        // Uma lista que diz ter 4 bilhões de itens.
        assert!(Valor::decodificar(&[5, 255, 255, 255, 255]).is_err());
        // Listas dentro de listas sem fim.
        let fundo: Vec<u8> = [5u8, 1, 0, 0, 0].repeat(10_000);
        assert!(Valor::decodificar(&fundo).is_err());
        assert!(Valor::decodificar(&[9]).is_err());
        assert!(Valor::decodificar(&[0, 0]).is_err());
    }
}
