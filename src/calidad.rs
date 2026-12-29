//! El espectro de la canción entera, hasta dónde llegan sus agudos, y si tiene marcas de haberse comprimido con pérdida.

use crate::fft::Fft;
use crate::marcas::{self, Codec, Trozo};

/// En cuántas partes se da el espectro
pub const TONOS: usize = 32;
/// Hasta cuántos puntos tiene [`Calidad::momentos`]
pub const MOMENTOS: usize = 96;
/// Un corte más arriba, como parte de la mitad de la frecuencia de muestreo, es el filtro de cualquier grabación
pub const CORTE_MAXIMO: f64 = 0.95;

/// Donde terminan los graves y donde empiezan los agudos, en Hz
const GRAVES: f64 = 250.0;
const AGUDOS: f64 = 4_000.0;
/// Bloques de unos 90 ms: a más frecuencia, más grandes
const BLOQUE_S: f64 = 0.08;
/// Lo que se da por silencio
const NADA_DB: f64 = -150.0;
/// Por debajo de esto, en cada punto del espectro, solo queda el redondeo a 16 bits
const SUELO_DB: f64 = -118.0;
/// El espectro se mira de 100 en 100 Hz
const CELDA_HZ: f64 = 100.0;
/// Lo que tiene que caer en menos de 500 Hz para llamarlo un corte seco. La música baja poco a poco
const CAIDA_DB: f64 = 20.0;
/// Cada cuánto se guarda un trozo para buscar las marcas, al empezar
const CADA_S: f64 = 1.0;

/// Si se encontraron marcas de compresión con pérdida
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marcas {
    /// No se buscaron: es muy corta, casi todo es silencio, o va a más de 48 kHz
    SinBuscar,
    /// Se buscaron y no hay. No prueba que nunca se comprimiera: Opus no las deja, y si después se le cambió el tono, la velocidad
    /// o la frecuencia de muestreo, se pierden
    Ninguna,
    /// Las hay, y se parecen a las de ese códec
    De(Codec),
}

/// Lo que se midió de la canción entera
#[derive(Clone, Debug, PartialEq)]
pub struct Calidad {
    /// Cuánto suena cada parte del espectro, del grave al agudo, en dB. Un seno a todo volumen da cerca de 0. La parte `i` va de
    /// [`Calidad::tono_hz`]`(i)` a `(i + 1)`
    pub tonos: [f64; TONOS],
    /// Cómo cambian los graves, las voces y los agudos a lo largo de la canción, en dB
    pub momentos: Vec<[f64; 3]>,
    /// Lo más agudo que se oye en el archivo, en Hz
    pub llega: f64,
    /// Dónde se acaban de golpe los agudos, en Hz. Lo hacen los códecs con pérdida, y también algunos filtros y grabaciones viejas
    pub corte: Option<f64>,
    /// Lo que dejan MP3, AAC y Ogg Vorbis
    pub marcas: Marcas,
    frecuencia: u32,
}

impl Calidad {
    /// Dónde empieza la parte `i` del espectro, en Hz. Van más juntas en los graves, como se oyen
    pub fn tono_hz(&self, i: usize) -> f64 {
        (i as f64 / TONOS as f64).powi(2) * self.frecuencia as f64 / 2.0
    }
}

/// Mide la calidad conforme llega la canción: `nuevo`, `agregar` las veces que haga falta, y `terminar`
pub struct BuscaCalidad {
    frecuencia: u32,
    canales: usize,
    fft: Fft,
    n: usize,
    /// Lo que falta por completar de un bloque, de los dos primeros canales
    bloque: [Vec<f32>; 2],
    magnitudes: Vec<f32>,
    potencia: Vec<f64>,
    bloques: u64,
    momentos: Vec<[f64; 3]>,
    /// `None`: no se buscan marcas
    trozos: Option<Vec<Trozo>>,
    cada: u64,
    llevan: u64,
}

impl BuscaCalidad {
    /// `con_marcas`: si se buscan las de compresión, que es lo que más tarda. En un MP3 no hace falta: ya se sabe.
    /// `None` si la frecuencia de muestreo no está en [`crate::FRECUENCIAS`], o no hay canales
    pub fn nuevo(frecuencia: u32, canales: usize, con_marcas: bool) -> Option<Self> {
        if !crate::FRECUENCIAS.contains(&frecuencia) || canales == 0 {
            return None;
        }
        let n = ((frecuencia as f64 * BLOQUE_S) as usize).next_power_of_two();
        Some(Self {
            frecuencia,
            canales,
            fft: Fft::nueva(n),
            n,
            bloque: [Vec::with_capacity(n), Vec::with_capacity(n)],
            magnitudes: Vec::new(),
            potencia: vec![0.0; n / 2 + 1],
            bloques: 0,
            momentos: Vec::new(),
            trozos: (con_marcas && frecuencia <= 48_000).then(Vec::new),
            cada: (CADA_S * frecuencia as f64) as u64,
            llevan: 0,
        })
    }

    /// Muestras de -1 a 1, con los canales intercalados. Si son más de dos, se miran los dos primeros
    pub fn agregar(&mut self, muestras: &[f32]) {
        let otro = usize::from(self.canales > 1);
        let limpia = |v: f32| if v.is_finite() { v.clamp(-8.0, 8.0) } else { 0.0 };
        for m in muestras.chunks_exact(self.canales) {
            let (i, d) = (limpia(m[0]), limpia(m[otro]));
            self.bloque[0].push(i);
            self.bloque[1].push(d);
            if self.bloque[0].len() == self.n {
                self.cerrar_bloque();
            }
            if let Some(trozos) = &mut self.trozos {
                if self.llevan % self.cada == 0 {
                    let nuevo = || Vec::with_capacity(marcas::TROZO);
                    trozos.push(Trozo { desde: self.llevan, izquierdo: nuevo(), derecho: nuevo() });
                }
                if let Some(t) = trozos.last_mut().filter(|t| t.izquierdo.len() < marcas::TROZO) {
                    t.izquierdo.push(i);
                    t.derecho.push(d);
                }
                // No se sabe cuánto durará: al juntarse muchos queda uno de cada dos, y siguen repartidos
                if trozos.len() > 4 * marcas::TROZOS {
                    self.cada *= 2;
                    trozos.retain(|t| t.desde % self.cada == 0);
                }
            }
            self.llevan += 1;
        }
    }

    fn cerrar_bloque(&mut self) {
        let hz = self.frecuencia as f64 / self.n as f64;
        let mut m = [0.0; 3];
        for canal in &mut self.bloque {
            self.fft.magnitudes(canal, &mut self.magnitudes);
            for (k, (p, v)) in self.potencia.iter_mut().zip(&self.magnitudes).enumerate() {
                let v = (*v as f64).powi(2) / 2.0;
                *p += v;
                let f = k as f64 * hz;
                m[usize::from(f >= GRAVES) + usize::from(f >= AGUDOS)] += v;
            }
            canal.clear();
        }
        self.bloques += 1;
        self.momentos.push(m);
    }

    /// `None` si es más corta que un bloque, o puro silencio
    pub fn terminar(self) -> Option<Calidad> {
        let db = |p: f64| if p > 0.0 { (10.0 * p.log10()).max(NADA_DB) } else { NADA_DB };
        let (hz, medio) = (self.frecuencia as f64 / self.n as f64, self.frecuencia as f64 / 2.0);
        let potencia: Vec<f64> = self.potencia.iter().map(|p| p / self.bloques.max(1) as f64).collect();
        if potencia.iter().sum::<f64>() < 1e-12 {
            return None;
        }
        let media = |desde: f64, hasta: f64| {
            // Los graves son más angostos que un punto del espectro: al menos uno
            let a = ((desde / hz).round() as usize).min(potencia.len() - 1);
            let b = ((hasta / hz).round() as usize).clamp(a + 1, potencia.len());
            potencia[a..b].iter().sum::<f64>() / (b - a) as f64
        };
        let tono = |i: usize| (i as f64 / TONOS as f64).powi(2) * medio;
        let tonos = std::array::from_fn(|i| db(media(tono(i).max(20.0), tono(i + 1))));

        let celdas: Vec<f64> = (0..(medio / CELDA_HZ) as usize)
            .map(|i| db(media(i as f64 * CELDA_HZ, (i + 1) as f64 * CELDA_HZ)))
            .collect();
        let suelo = celdas.iter().copied().fold(0.0, f64::min);
        // El ruido parejo del final no es música: puede ser el del redondeo, más alto si se le puso «dither»
        let suelo = if suelo < -100.0 { SUELO_DB.max(suelo + 6.0) } else { SUELO_DB };
        let llega = celdas.iter().rposition(|v| *v > suelo).map_or(0.0, |i| (i + 1) as f64 * CELDA_HZ);

        let puntos = self.momentos.len().min(MOMENTOS);
        let momentos = (0..puntos)
            .map(|i| {
                let parte = &self.momentos[i * self.momentos.len() / puntos..(i + 1) * self.momentos.len() / puntos];
                std::array::from_fn(|b| db(parte.iter().map(|m| m[b]).sum::<f64>() / parte.len() as f64))
            })
            .collect();
        let marcas = match self.trozos.and_then(|t| marcas::buscar(&escoger(t))) {
            None => Marcas::SinBuscar,
            Some(None) => Marcas::Ninguna,
            Some(Some(c)) => Marcas::De(c),
        };
        let corte = corte(&celdas).filter(|f| *f < medio * CORTE_MAXIMO);
        Some(Calidad { tonos, momentos, llega: corte.unwrap_or(llega), corte, marcas, frecuencia: self.frecuencia })
    }
}

/// Dónde cae de golpe el espectro y ya no vuelve a subir
fn corte(celdas: &[f64]) -> Option<f64> {
    const ANTES: usize = 10;
    const PASO: usize = 5;
    // Lo más alto que hay de cada celda en adelante
    let mut resto = celdas.to_vec();
    for i in (0..resto.len().saturating_sub(1)).rev() {
        resto[i] = resto[i].max(resto[i + 1]);
    }
    // Debajo de 3 kHz no es un corte: es una canción sin agudos
    let (i, caida) = (30..celdas.len().saturating_sub(PASO))
        .map(|i| {
            let mut antes = celdas[i - ANTES..i].to_vec();
            antes.sort_by(f64::total_cmp);
            (i, antes[ANTES / 2] - resto[i + PASO])
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    // Lo que ya casi no se oía no se corta: se pierde en el ruido
    let mut antes = celdas[i - ANTES..i].to_vec();
    antes.sort_by(f64::total_cmp);
    (caida >= CAIDA_DB && antes[ANTES / 2] > SUELO_DB + 10.0).then(|| {
        // Donde va a la mitad de la caída
        let mitad = antes[ANTES / 2] - caida / 2.0;
        let j = (i..=i + PASO).find(|j| celdas[*j] < mitad).unwrap_or(i);
        j as f64 * CELDA_HZ
    })
}

/// Los que suenan, repartidos por la canción
fn escoger(trozos: Vec<Trozo>) -> Vec<Trozo> {
    let suena = |t: &Trozo| {
        t.izquierdo.len() == marcas::TROZO
            && t.izquierdo.iter().chain(&t.derecho).map(|v| v * v).sum::<f32>() / marcas::TROZO as f32 > 2e-5
    };
    let mut t: Vec<_> = trozos.into_iter().filter(suena).collect();
    let n = t.len();
    if n > marcas::TROZOS {
        let mut i = 0;
        t.retain(|_| {
            i += 1;
            i * marcas::TROZOS / n != (i - 1) * marcas::TROZOS / n
        });
    }
    t
}
