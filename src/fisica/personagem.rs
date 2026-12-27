//! O movimento do Character Controller num passo: andar e escorregar, subir
//! degraus, acompanhar o chão na descida e não subir rampas íngremes.

use std::time::Duration;

use avian3d::prelude::*;
use bevy::prelude::*;

use super::Personagem;

/// Folga que o `move_and_slide` mantém das paredes e do chão.
const FOLGA: f32 = 0.01;
/// Até onde o chão conta como tocado.
const ALCANCE_DO_CHAO: f32 = 0.06;

pub(super) struct Passo<'a> {
    pub fisica: &'a MoveAndSlide<'a, 'a>,
    pub personagem: Personagem,
    pub forma: &'a Collider,
    pub filtro: &'a SpatialQueryFilter,
    pub dt: f32,
    /// Colisores tocados e a normal deles, para empurrar os corpos dinâmicos.
    pub tocados: Vec<(Entity, Vec3)>,
}

impl Passo<'_> {
    /// Devolve onde o personagem parou e se está no chão. `apoiado` é quem já
    /// estava no chão e não está pulando: só ele sobe degrau e segue a descida.
    pub fn mover(&mut self, inicio: Vec3, lado: Vec3, subida: f32, apoiado: bool) -> (Vec3, bool) {
        // Primeiro de lado, depois para cima ou para baixo, para não
        // escorregar parado em cima das bordas.
        let mut posicao = inicio;
        if lado != Vec3::ZERO {
            posicao = self.deslizar(inicio, lado, true);
            if apoiado && let Some(acima) = self.degrau(inicio, posicao, lado) {
                posicao = acima;
            }
        }
        if subida != 0.0 {
            posicao = self.deslizar(posicao, Vec3::Y * subida, false);
        }
        let alcance = if apoiado {
            self.personagem.degrau.max(ALCANCE_DO_CHAO)
        } else {
            ALCANCE_DO_CHAO
        };
        let Some(chao) = self.chao(posicao, alcance) else {
            return (posicao, false);
        };
        // Só um desnível de verdade o move: a folga do plano fica como está.
        if apoiado && (chao - posicao.y).abs() > ALCANCE_DO_CHAO {
            posicao.y = chao;
        }
        (posicao, true)
    }

    /// Movimento 2D sem gravidade (jogos de vista de cima): anda em X e Y e
    /// escorrega em qualquer parede do plano XY.
    pub fn mover_livre_2d(&mut self, inicio: Vec3, movimento: Vec3) -> Vec3 {
        let movimento = Vec3::new(movimento.x, movimento.y, 0.0);
        if movimento == Vec3::ZERO {
            return inicio;
        }
        let tocados = &mut self.tocados;
        let mut pos = self
            .fisica
            .move_and_slide(
                self.forma,
                inicio,
                Quat::IDENTITY,
                movimento / self.dt,
                Duration::from_secs_f32(self.dt),
                &MoveAndSlideConfig::default(),
                self.filtro,
                |toque| {
                    let n = **toque.normal;
                    tocados.push((toque.entity, n));
                    if let Ok(no_plano) = Dir3::new(Vec3::new(n.x, n.y, 0.0)) {
                        *toque.normal = no_plano;
                    }
                    MoveAndSlideHitResponse::Accept
                },
            )
            .position;
        pos.z = inicio.z;
        pos
    }

    fn pode_pisar(&self, normal: Vec3) -> bool {
        normal.y >= self.personagem.inclinacao_maxima.to_radians().cos()
    }

    fn deslizar(&mut self, de: Vec3, movimento: Vec3, de_lado: bool) -> Vec3 {
        let minimo = self.personagem.inclinacao_maxima.to_radians().cos();
        let tocados = &mut self.tocados;
        self.fisica
            .move_and_slide(
                self.forma,
                de,
                Quat::IDENTITY,
                movimento / self.dt,
                Duration::from_secs_f32(self.dt),
                &MoveAndSlideConfig::default(),
                self.filtro,
                |toque| {
                    tocados.push((toque.entity, **toque.normal));
                    // Andando, o que é íngreme demais vale como parede.
                    let n = **toque.normal;
                    if de_lado
                        && n.y > 0.0
                        && n.y < minimo
                        && let Ok(parede) = Dir3::new(Vec3::new(n.x, 0.0, n.z))
                    {
                        *toque.normal = parede;
                    }
                    MoveAndSlideHitResponse::Accept
                },
            )
            .position
    }

    /// Se algo baixo barrou o caminho, a posição já em cima dele.
    fn degrau(&self, inicio: Vec3, parou: Vec3, lado: Vec3) -> Option<Vec3> {
        let p = self.personagem;
        let direcao = lado.normalize();
        let andou = (parou - inicio).dot(direcao);
        if p.degrau <= 0.0 || andou >= lado.length() * 0.9 {
            return None;
        }
        // Procura o topo do obstáculo logo à frente.
        let pes = inicio.y - p.altura / 2.0 - FOLGA;
        let frente = inicio + direcao * (p.raio + 3.0 * FOLGA);
        let de = Vec3::new(frente.x, pes + p.degrau + 2.0 * FOLGA, frente.z);
        let topo = self.fisica.spatial_query.cast_ray(
            de,
            Dir3::NEG_Y,
            p.degrau + 2.0 * FOLGA,
            true,
            self.filtro,
        )?;
        let altura = de.y - topo.distance - pes;
        if !self.pode_pisar(topo.normal) || altura <= FOLGA || altura > p.degrau + FOLGA {
            return None;
        }
        // Há lugar para levantar e seguir?
        let livre = |de: Vec3, movimento: Vec3| {
            self.fisica
                .cast_move(
                    self.forma,
                    de,
                    Quat::IDENTITY,
                    movimento,
                    FOLGA,
                    self.filtro,
                )
                .is_none()
        };
        let cima = Vec3::Y * (altura + 2.0 * FOLGA);
        (livre(inicio, cima) && livre(inicio + cima, lado)).then(|| inicio + cima + lado)
    }

    /// Altura em que o personagem fica apoiado, se há chão até `alcance`
    /// abaixo dele.
    fn chao(&self, posicao: Vec3, alcance: f32) -> Option<f32> {
        let toque = self.fisica.spatial_query.cast_shape(
            self.forma,
            posicao,
            Quat::IDENTITY,
            Dir3::NEG_Y,
            &ShapeCastConfig::from_max_distance(alcance),
            self.filtro,
        )?;
        if self.pode_pisar(toque.normal1) {
            return Some(posicao.y - toque.distance + FOLGA);
        }
        // Numa quina a normal é inclinada: vale a superfície de cima dela.
        let para_fora = Vec3::new(toque.point1.x - posicao.x, 0.0, toque.point1.z - posicao.z)
            .normalize_or_zero();
        let de = toque.point1 + para_fora * FOLGA + Vec3::Y * 0.05;
        let topo = self
            .fisica
            .spatial_query
            .cast_ray(de, Dir3::NEG_Y, 0.1, true, self.filtro)?;
        if topo.distance == 0.0 || !self.pode_pisar(topo.normal) {
            return None;
        }
        Some(de.y - topo.distance + self.personagem.altura / 2.0 + FOLGA)
    }
}
