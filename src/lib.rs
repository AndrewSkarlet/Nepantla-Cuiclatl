//! BPM y tonalidad de una canción, en Rust puro y sin dependencias.
//!
//! Recibe el audio ya decodificado, en mono, y no sabe nada de archivos ni de pantallas:
//!
//! ```
//! # let muestras = vec![0.0f32; 44_100];
//! let a = nepantla_cuiclatl::analizar(&muestras, 44_100);
//! if let Some(t) = a.tonalidad {
//!     println!("{} ({}), confianza {:.2}", t.valor.en_palabras(), t.valor.camelot(), t.confianza);
//! }
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod fft;
mod ritmo;
mod tonalidad;

pub use tonalidad::Tonalidad;

/// Con menos segundos no se busca el BPM ni la tonalidad
pub const SEGUNDOS_MINIMOS: u32 = 10;
/// Las frecuencias de muestreo que se aceptan, en Hz
pub const FRECUENCIAS: std::ops::RangeInclusive<u32> = 8_000..=768_000;

/// Un dato con su confianza, de 0 (al azar) a 1. Sirve para ordenar y para marcar lo dudoso
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dato<T> {
    /// Lo encontrado
    pub valor: T,
    /// De 0 a 1
    pub confianza: f64,
}

/// Lo que se encontró. `None` = no se sabe
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Analisis {
    /// Pulsos por minuto, de 50 a 220. Puede ser el doble o la mitad de lo que contaría una persona
    pub bpm: Option<Dato<f64>>,
    /// Tonalidad de la canción entera: si cambia a la mitad, la que más suena
    pub tonalidad: Option<Dato<Tonalidad>>,
    /// Afinación, en centésimas de semitono respecto a La = 440 Hz, de -50 a 50
    pub afinacion: Option<f64>,
}

/// Analiza la canción conforme llega, sin guardarla: `nuevo`, `agregar` las veces que haga falta, y `terminar`
pub struct Analizador {
    pulso: ritmo::Pulso,
    oido: tonalidad::Oido,
    frecuencia: u32,
    llevan: u64,
    limpio: Vec<f32>,
}

impl Analizador {
    /// `None` si la frecuencia de muestreo no está en [`FRECUENCIAS`]
    pub fn nuevo(frecuencia: u32) -> Option<Self> {
        FRECUENCIAS.contains(&frecuencia).then(|| Self {
            pulso: ritmo::Pulso::nuevo(frecuencia),
            oido: tonalidad::Oido::nuevo(frecuencia),
            frecuencia,
            llevan: 0,
            limpio: Vec::new(),
        })
    }

    /// Muestras en mono, de -1 a 1. Lo que no sea un número cuenta como silencio
    pub fn agregar(&mut self, mono: &[f32]) {
        self.llevan += mono.len() as u64;
        for trozo in mono.chunks(1 << 15) {
            self.limpio.clear();
            self.limpio.extend(trozo.iter().map(|v| if v.is_finite() { v.clamp(-8.0, 8.0) } else { 0.0 }));
            self.pulso.agregar(&self.limpio);
            self.oido.agregar(&self.limpio);
        }
    }

    /// El resultado de todo lo agregado
    pub fn terminar(self) -> Analisis {
        if self.llevan < SEGUNDOS_MINIMOS as u64 * self.frecuencia as u64 {
            return Analisis::default();
        }
        let tonalidad = self.oido.terminar();
        Analisis {
            bpm: self.pulso.terminar().map(|(valor, confianza)| Dato { valor, confianza }),
            tonalidad: tonalidad.map(|(valor, confianza, _)| Dato { valor, confianza }),
            afinacion: tonalidad.map(|t| t.2),
        }
    }
}

/// Analiza de una vez un audio en mono, de -1 a 1
pub fn analizar(mono: &[f32], frecuencia: u32) -> Analisis {
    let Some(mut a) = Analizador::nuevo(frecuencia) else { return Analisis::default() };
    a.agregar(mono);
    a.terminar()
}

/// Cuánto suena cada nota, de Do a Si, en todo y en el bajo. Solo para `herramientas/ajustar.py`
#[doc(hidden)]
pub fn notas(mono: &[f32], frecuencia: u32) -> Option<[[f64; 12]; 2]> {
    let mut o = FRECUENCIAS.contains(&frecuencia).then(|| tonalidad::Oido::nuevo(frecuencia))?;
    o.agregar(mono);
    o.notas().map(|n| n.0)
}
