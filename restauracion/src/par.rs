//! PAR: cuánto sobresalen los picos sobre el nivel promedio. Por canción y por partes.

use crate::oido::{Tramo, PISO, TRAMO_S};

/// Segundos de cada parte
pub const PARTE_S: f64 = 3.0;
/// Bajo este nivel, en dBFS, una parte es silencio y no tiene PAR
const SILENCIO: f32 = -70.0;
/// A cuántos dB del tope cuenta un pico como pegado a él
const PEGADO_DB: f32 = 0.5;

/// Qué tan aplastada está la canción
#[derive(Clone, Debug, PartialEq)]
pub struct Medida {
    /// Del pico más alto al nivel promedio de la canción, en dB. Un seno da 3,01
    pub par: f64,
    /// Lo mismo, cada [`PARTE_S`] segundos. `None` = silencio
    pub partes: Vec<Option<f64>>,
    /// El del medio de las partes que suenan. Depende menos de un solo golpe que `par`
    pub par_tipico: f64,
    /// De 0 a 1: en cuántos tramos de 5 ms el pico llega al tope. Sin limitador casi nunca pasa
    pub pegado: f64,
}

fn media(t: &[Tramo]) -> f64 {
    t.iter().map(|t| 10f64.powf(t.nivel as f64 / 10.0)).sum::<f64>() / t.len().max(1) as f64
}

fn par(t: &[Tramo]) -> Option<f64> {
    let nivel = 10.0 * media(t).log10();
    (nivel > SILENCIO as f64).then(|| tope(t) as f64 - nivel)
}

pub fn tope(t: &[Tramo]) -> f32 {
    t.iter().fold(PISO, |a, t| a.max(t.pico))
}

pub fn medir(t: &[Tramo]) -> Option<Medida> {
    let todo = par(t)?;
    let por_parte = (PARTE_S / TRAMO_S) as usize;
    // Una parte cortada al final, de menos de la mitad, daría un número que no se compara con los demás
    let partes: Vec<_> = t.chunks(por_parte).filter(|p| p.len() * 2 >= por_parte).map(par).collect();
    let mut suenan: Vec<f64> = partes.iter().flatten().copied().collect();
    suenan.sort_by(f64::total_cmp);
    let techo = tope(t) - PEGADO_DB;
    Some(Medida {
        par: todo,
        par_tipico: suenan.get(suenan.len() / 2).copied().unwrap_or(todo),
        partes,
        pegado: t.iter().filter(|t| t.pico >= techo).count() as f64 / t.len() as f64,
    })
}
