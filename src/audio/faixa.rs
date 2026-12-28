//! O som como a engine o entrega ao Bevy: um volume para cada ouvido, que muda
//! enquanto toca, e a repetição feita aqui.
//!
//! O som espacial do Bevy (rodio) não tem distância mínima e máxima e quase não
//! separa os lados. E o `PlaybackMode::Loop` dele grava as amostras na primeira
//! volta: um volume aplicado aqui dentro ficaria preso nas voltas seguintes.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

use bevy::{
    audio::{ChannelCount, Decodable, Sample, SampleRate, Source},
    prelude::*,
};

/// Quanto o ganho de um ouvido leva para ir de 0 a 1, para não estalar.
const SUAVIZACAO: f32 = 0.01;

/// O que se muda num som que já toca.
#[derive(Debug)]
pub struct Controles {
    esquerda: AtomicU32,
    direita: AtomicU32,
    repetir: AtomicBool,
}

impl Controles {
    pub fn novos(ouvidos: [f32; 2], repetir: bool) -> Arc<Self> {
        Arc::new(Self {
            esquerda: AtomicU32::new(ouvidos[0].to_bits()),
            direita: AtomicU32::new(ouvidos[1].to_bits()),
            repetir: AtomicBool::new(repetir),
        })
    }

    pub fn definir(&self, ouvidos: [f32; 2], repetir: bool) {
        self.esquerda.store(ouvidos[0].to_bits(), Ordering::Relaxed);
        self.direita.store(ouvidos[1].to_bits(), Ordering::Relaxed);
        self.repetir.store(repetir, Ordering::Relaxed);
    }

    pub fn ouvidos(&self) -> [f32; 2] {
        [&self.esquerda, &self.direita].map(|v| f32::from_bits(v.load(Ordering::Relaxed)))
    }
}

/// Um som pronto para tocar.
#[derive(Asset, TypePath, Clone)]
pub struct Faixa {
    pub fonte: AudioSource,
    pub controles: Arc<Controles>,
    /// Vira mono e sai nos dois ouvidos, cada um com o seu volume. Sem isso, o
    /// arquivo toca como é.
    pub espacial: bool,
}

impl Decodable for Faixa {
    type Decoder = Leitor<<AudioSource as Decodable>::Decoder>;

    fn decoder(&self) -> Self::Decoder {
        let fonte = self.fonte.clone();
        Leitor::novo(
            move || fonte.decoder(),
            self.controles.clone(),
            self.espacial,
        )
    }
}

pub struct Leitor<S> {
    abrir: Box<dyn Fn() -> S + Send>,
    entrada: S,
    controles: Arc<Controles>,
    espacial: bool,
    canais: ChannelCount,
    taxa: SampleRate,
    ganho: [f32; 2],
    /// A amostra mono que ainda falta sair no ouvido direito.
    pendente: Option<Sample>,
}

impl<S: Source> Leitor<S> {
    pub fn novo(
        abrir: impl Fn() -> S + Send + 'static,
        controles: Arc<Controles>,
        espacial: bool,
    ) -> Self {
        let entrada = abrir();
        Self {
            canais: entrada.channels(),
            taxa: entrada.sample_rate(),
            entrada,
            abrir: Box::new(abrir),
            ganho: controles.ouvidos(),
            controles,
            espacial,
            pendente: None,
        }
    }

    /// A próxima amostra do arquivo, voltando ao começo se for para repetir.
    fn ler(&mut self) -> Option<Sample> {
        if let Some(amostra) = self.entrada.next() {
            return Some(amostra);
        }
        if !self.controles.repetir.load(Ordering::Relaxed) {
            return None;
        }
        // Um arquivo vazio acaba aqui, em vez de girar para sempre.
        self.entrada = (self.abrir)();
        self.entrada.next()
    }
}

impl<S: Source> Iterator for Leitor<S> {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        if !self.espacial {
            return self.ler();
        }
        if let Some(mono) = self.pendente.take() {
            return Some(mono * self.ganho[1]);
        }
        let canais = self.canais.get();
        let mut soma = self.ler()?;
        for _ in 1..canais {
            soma += self.ler().unwrap_or(0.0);
        }
        let mono = soma / canais as Sample;
        let passo = 1.0 / (self.taxa.get() as f32 * SUAVIZACAO);
        for (atual, alvo) in self.ganho.iter_mut().zip(self.controles.ouvidos()) {
            *atual += (alvo - *atual).clamp(-passo, passo);
        }
        self.pendente = Some(mono);
        Some(mono * self.ganho[0])
    }
}

impl<S: Source> Source for Leitor<S> {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        if self.espacial {
            ChannelCount::new(2).expect("2 não é zero")
        } else {
            self.canais
        }
    }

    fn sample_rate(&self) -> SampleRate {
        self.taxa
    }

    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    struct Fixa {
        amostras: std::iter::Copied<std::slice::Iter<'static, Sample>>,
        canais: u16,
    }

    impl Iterator for Fixa {
        type Item = Sample;
        fn next(&mut self) -> Option<Sample> {
            self.amostras.next()
        }
    }

    impl Source for Fixa {
        fn current_span_len(&self) -> Option<usize> {
            None
        }
        fn channels(&self) -> ChannelCount {
            ChannelCount::new(self.canais).unwrap()
        }
        fn sample_rate(&self) -> SampleRate {
            SampleRate::new(100).unwrap()
        }
        fn total_duration(&self) -> Option<std::time::Duration> {
            None
        }
    }

    fn leitor(
        amostras: &'static [Sample],
        canais: u16,
        controles: &Arc<Controles>,
        espacial: bool,
    ) -> Leitor<Fixa> {
        let abrir = move || Fixa {
            amostras: amostras.iter().copied(),
            canais,
        };
        Leitor::novo(abrir, controles.clone(), espacial)
    }

    #[test]
    fn cada_ouvido_tem_o_seu_volume_e_o_estereo_vira_mono() {
        let controles = Controles::novos([1.0, 0.5], false);
        let saida: Vec<_> = leitor(&[1.0, 0.0, 0.5, 0.5], 2, &controles, true).collect();
        assert_eq!(saida, [0.5, 0.25, 0.5, 0.25]);
        // Sem posição, o arquivo passa como é.
        let saida: Vec<_> = leitor(&[1.0, 0.0, 0.5, 0.5], 2, &controles, false).collect();
        assert_eq!(saida, [1.0, 0.0, 0.5, 0.5]);
    }

    #[test]
    fn repete_enquanto_se_pede_e_o_volume_muda_tocando() {
        let controles = Controles::novos([1.0, 1.0], true);
        let mut som = leitor(&[1.0], 1, &controles, true);
        assert_eq!(som.by_ref().take(6).collect::<Vec<_>>(), [1.0; 6]);
        // A 100 Hz, a suavização deixa o ganho mudar tudo de uma vez.
        controles.definir([0.0, 0.25], true);
        assert_eq!(
            som.by_ref().take(4).collect::<Vec<_>>(),
            [0.0, 0.25, 0.0, 0.25]
        );
        controles.definir([0.0, 0.25], false);
        assert_eq!(som.next(), None);
    }

    #[test]
    fn um_arquivo_vazio_nao_trava() {
        let controles = Controles::novos([1.0, 1.0], true);
        assert_eq!(leitor(&[], 1, &controles, false).next(), None);
    }
}
