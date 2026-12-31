//! Experimento: devolver la dinámica a la música que se aplastó en el mastering para que sonara más fuerte (NDR).
//!
//! No recupera el original: el archivo no trae cuánto se bajó cada instante, y aquí se **estima**. Va en dos pasos, para no
//! adivinar al vuelo: [`Escucha`] oye la canción entera y da un [`Perfil`], y el perfil se aplica al tocarla.
//!
//! ```
//! # let mut cancion = vec![0.0f64; 88_200];
//! let mut e = nepantla_restauracion::Escucha::nueva(44_100, 2).unwrap();
//! e.agregar(&cancion); // entrelazado, las veces que haga falta
//! if let Some(p) = e.terminar() {
//!     // Los picos regresan más altos que el tope: hay que bajar todo antes
//!     p.aplicar(0, 1.0, p.espacio(1.0), &mut cancion);
//! }
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod estimar;
mod oido;
mod par;
mod sonoridad;

pub use par::{Medida, PARTE_S};
pub use sonoridad::Sonoridad;

/// Las frecuencias de muestreo que se aceptan, en Hz
pub const FRECUENCIAS: std::ops::RangeInclusive<u32> = 8_000..=768_000;
/// Lo más que se le devuelve a un instante, en dB
pub const TOPE_DB: f64 = 6.0;

/// Lo que no es un número cuenta como silencio, y lo absurdo se corta
fn limpio(x: f64) -> f64 {
    if x.is_finite() {
        x.clamp(-8.0, 8.0)
    } else {
        0.0
    }
}

/// Oye la canción entera, una sola vez, y anota lo que hace falta para el perfil
pub struct Escucha {
    oido: oido::Oido,
    canales: usize,
}

impl Escucha {
    /// `None` si la frecuencia no está en [`FRECUENCIAS`] o no hay canales
    pub fn nueva(frecuencia: u32, canales: usize) -> Option<Self> {
        (FRECUENCIAS.contains(&frecuencia) && canales > 0)
            .then(|| Self { oido: oido::Oido::nuevo(frecuencia, canales), canales })
    }

    /// Muestras entrelazadas, de -1 a 1, en trozos de frames completos
    pub fn agregar(&mut self, frames: &[f64]) {
        self.oido.agregar(frames);
    }

    /// `None` = silencio
    pub fn terminar(mut self) -> Option<Perfil> {
        self.oido.cerrar();
        let t = &self.oido.tramos;
        let medida = par::medir(t)?;
        let devolver = estimar::devolver(t, &medida);
        let picos = t.iter().map(|t| t.pico).collect();
        Some(Perfil { medida, devolver, picos, largo: self.oido.largo, canales: self.canales })
    }

    /// Lo anotado de cada tramo (pico, nivel y bandas, en dBFS), para `herramientas/ajustar_ndr.py`
    #[doc(hidden)]
    pub fn tramos(mut self) -> Vec<Vec<f32>> {
        self.oido.cerrar();
        self.oido.tramos.iter().map(|t| [t.pico, t.nivel].into_iter().chain(t.bandas).collect()).collect()
    }
}

/// Lo que se le va a hacer a una canción
#[derive(Clone, Debug, PartialEq)]
pub struct Perfil {
    /// Qué tan aplastada está
    pub medida: Medida,
    /// dB que se devuelven en el centro de cada tramo. Vacío = la canción se queda como está
    devolver: Vec<f32>,
    picos: Vec<f32>,
    /// Frames de cada tramo
    largo: usize,
    canales: usize,
}

impl Perfil {
    /// ¿Hay algo que devolver? Si no, `aplicar` no toca ni un bit
    pub fn cambia(&self) -> bool {
        !self.devolver.is_empty()
    }

    /// Cuánto se devuelve en total, en dB: lo más que sube un instante contra otro
    pub fn maximo(&self) -> f64 {
        self.devolver.iter().fold(0.0, |a, d| a.max(*d as f64))
    }

    /// Los dB que hay que bajar todo para que los picos devueltos quepan, de 0 a -[`TOPE_DB`]. `cantidad`, de 0 a 1
    pub fn espacio(&self, cantidad: f64) -> f64 {
        let vecino = |i: usize| self.devolver.get(i).copied().unwrap_or(0.0);
        let alto = (0..self.devolver.len()).fold(0.0, |a: f64, i| {
            // Entre dos centros la ganancia va recta: en el tramo nunca pasa de la mayor de las tres
            let d = vecino(i).max(vecino(i.saturating_sub(1))).max(vecino(i + 1));
            a.max(self.picos[i] as f64 + d as f64 * cantidad.clamp(0.0, 1.0))
        });
        // Un MP3 ya pasa de 0 por su cuenta: eso no es culpa de lo que se devuelve
        -alto.clamp(0.0, TOPE_DB)
    }

    /// dB que se devuelven en un frame, con la cantidad al máximo
    fn en(&self, frame: u64) -> f64 {
        let x = (frame as f64 + 0.5) / self.largo as f64 - 0.5;
        let ultimo = self.devolver.len().saturating_sub(1);
        let i = (x.max(0.0) as usize).min(ultimo);
        let (a, b) = (self.devolver[i] as f64, self.devolver[(i + 1).min(ultimo)] as f64);
        a + (b - a) * (x - i as f64).clamp(0.0, 1.0)
    }

    /// Cambia el audio en su lugar. `desde`: qué frame de la canción es el primero, así que se puede saltar a cualquier parte.
    /// `cantidad`, de 0 a 1; `volumen`, dB que se suman a todo: el de [`Perfil::espacio`], o el que iguale dos versiones
    pub fn aplicar(&self, desde: u64, cantidad: f64, volumen: f64, frames: &mut [f64]) {
        let cantidad = if self.cambia() && cantidad > 0.0 { cantidad.min(1.0) } else { 0.0 };
        if cantidad == 0.0 && volumen == 0.0 {
            return;
        }
        for (i, f) in frames.chunks_mut(self.canales).enumerate() {
            let n = desde.saturating_add(i as u64);
            let db = volumen + if cantidad > 0.0 { cantidad * self.en(n) } else { 0.0 };
            let g = 10f64.powf(db / 20.0);
            f.iter_mut().for_each(|x| *x *= g);
        }
    }
}
