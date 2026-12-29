//! BPM, tonalidad y calidad de una canción, en Rust puro y sin dependencias.
//!
//! Recibe el audio ya decodificado y no sabe nada de archivos ni de pantallas:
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

mod calidad;
mod fft;
mod marcas;
mod rejilla;
mod ritmo;
mod tonalidad;

pub use calidad::{BuscaCalidad, Calidad, Marcas, CORTE_MAXIMO, MOMENTOS, TONOS};
pub use marcas::Codec;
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

/// Con qué se pudo confundir el BPM
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OtroBpm {
    /// El BPM que sigue, después del elegido. Si el elegido está mal, suele ser este
    pub valor: f64,
    /// De 0 a 1, qué tan seguro es que el elegido sea el bueno, y ningún otro: cuántas veces acertó con canciones
    /// parecidas. En las lentas se pasa de confiado, porque una balada a 60 se parece mucho a una canción a 120
    pub confianza_en_el_elegido: f64,
}

/// Lo que se encontró. `None` = no se sabe
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Analisis {
    /// Pulsos por minuto, de 50 a 220. Puede ser el doble o la mitad de lo que contaría una persona: eso lo dice `otro_bpm`.
    /// La confianza dice qué tan marcado está el ritmo
    pub bpm: Option<Dato<f64>>,
    /// La segunda opción: el doble, la mitad, o tres por cada dos
    pub otro_bpm: Option<OtroBpm>,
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
            limpiar(trozo, &mut self.limpio);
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
        let ritmo = self.pulso.terminar();
        Analisis {
            bpm: ritmo.as_ref().map(|r| Dato { valor: r.bpm, confianza: r.marcado }),
            otro_bpm: ritmo.and_then(|r| r.otro).map(|o| OtroBpm { valor: o.0, confianza_en_el_elegido: o.1 }),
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

/// Dónde caen los golpes de una canción de tempo constante. En segundos desde la primera muestra que se agregó
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Golpes {
    /// Donde empieza la cuenta, de 0 a `cada`. La canción puede estar aún en silencio: el ritmo se oye desde `entra`
    pub primero: f64,
    /// Cuánto hay de un golpe al siguiente
    pub cada: f64,
    /// El golpe en que entra el ritmo, después de una entrada sin él. Antes, los golpes son la misma cuenta hacia atrás, y ahí
    /// la canción puede no tener ritmo o llevar otro
    pub entra: f64,
}

impl Golpes {
    /// Los mismos golpes, en pulsos por minuto. Más exacto que el de [`Analisis`]
    pub fn bpm(&self) -> f64 {
        60.0 / self.cada
    }

    /// Cuándo cae el golpe `n`, contando desde 0
    pub fn golpe(&self, n: u64) -> f64 {
        self.primero + n as f64 * self.cada
    }

    /// Cuánto falta en el segundo `t` para el golpe que sigue: de 0 a `cada`
    pub fn falta(&self, t: f64) -> f64 {
        (self.primero - t).rem_euclid(self.cada)
    }
}

/// Busca dónde caen los golpes, conforme llega la canción. Va aparte de [`Analizador`] porque solo hace falta para juntar
/// dos canciones, y pide la canción **entera**: con un trozo, el error crece al alejarse de él
pub struct BuscaGolpes {
    ataques: rejilla::Ataques,
    limpio: Vec<f32>,
}

impl BuscaGolpes {
    /// `None` si la frecuencia de muestreo no está en [`FRECUENCIAS`]
    pub fn nuevo(frecuencia: u32) -> Option<Self> {
        FRECUENCIAS
            .contains(&frecuencia)
            .then(|| Self { ataques: rejilla::Ataques::nuevo(frecuencia), limpio: Vec::new() })
    }

    /// Igual que [`Analizador::agregar`]
    pub fn agregar(&mut self, mono: &[f32]) {
        for trozo in mono.chunks(1 << 15) {
            limpiar(trozo, &mut self.limpio);
            self.ataques.agregar(&self.limpio);
        }
    }

    /// `bpm`: el detectado, el de la etiqueta o el corregido a mano, con hasta 0,6 % de error. También sirve el doble o la
    /// mitad. `None` si no hay golpes.
    ///
    /// La confianza dice si la canción sigue la rejilla en todas las partes que tienen ritmo. Con menos de 0,6, mejor preguntar: el tempo se
    /// mueve, como en una grabación en vivo, o los golpes no se distinguen. Lo que no nota bien es el contratiempo: a veces
    /// los pone todos medio golpe tarde, y quien la use tiene que poder correrlos.
    pub fn terminar(self, bpm: f64) -> Option<Dato<Golpes>> {
        let (primero, cada, entra, confianza) = self.ataques.terminar(BPM.contains(&bpm).then_some(bpm)?)?;
        Some(Dato { valor: Golpes { primero, cada, entra }, confianza })
    }
}

/// Los BPM con que se pueden buscar golpes
const BPM: std::ops::RangeInclusive<f64> = 20.0..=400.0;

/// Busca de una vez los golpes de una canción en mono, de -1 a 1
pub fn golpes(mono: &[f32], frecuencia: u32, bpm: f64) -> Option<Dato<Golpes>> {
    let mut b = BuscaGolpes::nuevo(frecuencia)?;
    b.agregar(mono);
    b.terminar(bpm)
}

fn limpiar(trozo: &[f32], limpio: &mut Vec<f32>) {
    limpio.clear();
    limpio.extend(trozo.iter().map(|v| if v.is_finite() { v.clamp(-8.0, 8.0) } else { 0.0 }));
}
