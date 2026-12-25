//! Las 24 tonalidades, y cómo se busca la de una canción.

use crate::fft::Fft;
use std::fmt;

/// Una de las 24 tonalidades mayores y menores
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tonalidad {
    /// 0 = Do … 11 = Si
    pub tonica: u8,
    /// Menor, o mayor
    pub menor: bool,
}

const MAYORES: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
const MENORES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B"];
const PALABRAS: [&str; 12] =
    ["Do", "Do sostenido", "Re", "Mi bemol", "Mi", "Fa", "Fa sostenido", "Sol", "La bemol", "La", "Si bemol", "Si"];

impl Tonalidad {
    /// Las 24: primero las mayores, desde Do
    pub fn todas() -> impl Iterator<Item = Self> {
        (0..24).map(|i| Self { tonica: i % 12, menor: i >= 12 })
    }

    /// «Am», «F#», «Bb»: igual que la guarda Nepantla
    pub fn nombre(self) -> String {
        let t = self.tonica as usize % 12;
        if self.menor {
            format!("{}m", MENORES[t])
        } else {
            MAYORES[t].to_string()
        }
    }

    /// Lo que se escribe en las etiquetas: «Am», «A minor», «G♯m», «Bbmaj», «8A» (Camelot) o «1m» (Open
    /// Key). `None` = no se entiende
    pub fn de_texto(texto: &str) -> Option<Self> {
        let s = texto.trim().replace('♯', "#").replace('♭', "b");
        let letras = s.trim_start_matches(|c: char| c.is_ascii_digit());
        if letras.len() < s.len() {
            let n: i32 = s[..s.len() - letras.len()].parse().ok().filter(|n| (1..=12).contains(n))?;
            // Cada paso de la rueda es una quinta. 8B y 1d son Do mayor; 8A y 1m, La menor
            let (quintas, menor) = match letras.trim().to_ascii_lowercase().as_str() {
                "a" => (n - 8, true),
                "b" => (n - 8, false),
                "m" => (n - 1, true),
                "d" => (n - 1, false),
                _ => return None,
            };
            return Some(Self { tonica: (quintas * 7 + if menor { 9 } else { 0 }).rem_euclid(12) as u8, menor });
        }
        let mut c = s.chars();
        let nota: i32 = match c.next()?.to_ascii_uppercase() {
            'C' => 0,
            'D' => 2,
            'E' => 4,
            'F' => 5,
            'G' => 7,
            'A' => 9,
            'B' => 11,
            _ => return None,
        };
        let resto = c.as_str();
        let (altera, resto) = match resto.as_bytes().first() {
            Some(b'#') => (1, &resto[1..]),
            Some(b'b') => (-1, &resto[1..]),
            _ => (0, resto),
        };
        // «M» sola es mayor y «m», menor: antes de pasar a minúsculas
        let menor = match resto.trim_matches([' ', '-']) {
            "" | "M" => false,
            "m" => true,
            r => match r.to_ascii_lowercase().as_str() {
                "maj" | "major" | "mayor" => false,
                "min" | "minor" | "menor" => true,
                _ => return None,
            },
        };
        Some(Self { tonica: (nota + altera).rem_euclid(12) as u8, menor })
    }

    /// «La menor», «Fa sostenido mayor»
    pub fn en_palabras(self) -> String {
        let nota = match (self.tonica % 12, self.menor) {
            (1, false) => "Re bemol",
            (8, true) => "Sol sostenido",
            (t, _) => PALABRAS[t as usize],
        };
        format!("{nota} {}", if self.menor { "menor" } else { "mayor" })
    }

    /// Su lugar en la rueda Camelot: «8A» es La menor, y «8B», Do mayor. Las vecinas suenan bien juntas
    pub fn camelot(self) -> String {
        // La relativa mayor comparte número, y cada quinta (7 semitonos) suma uno
        let mayor = self.tonica as u32 % 12 + if self.menor { 3 } else { 0 };
        format!("{}{}", (mayor * 7 + 7) % 12 + 1, if self.menor { 'A' } else { 'B' })
    }
}

impl fmt::Display for Tonalidad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.nombre())
    }
}

/// Partes en que se divide la octava al escuchar: 10 centésimas de semitono cada una
const PARTES: usize = 120;
const GRAVE_HZ: f64 = 40.0;
/// Hasta aquí es bajo: dice la raíz de los acordes, y se cuenta aparte
const BAJO_HZ: f64 = 170.0;
const AGUDO_HZ: f64 = 2_100.0;
/// Con menos de 1, los sonidos suaves cuentan más de lo que suenan
const EXPONENTE: f32 = 0.5;
/// Cuántas veces la media de alrededor tiene que sonar una punta
const SOBRESALE: f32 = 2.0;

/// Cuánto pesa cada nota, contada desde la tónica, en una tonalidad mayor y en una menor. Son **medidos**: salen de
/// ajustar una regresión con las canciones de `herramientas/`, y no de ningún libro ni programa
const NOTAS_MAYOR: [f64; 12] = [5.15, -1.84, -0.15, -2.93, 3.05, -0.87, -1.46, 2.52, -1.72, -0.34, -3.31, 1.90];
const NOTAS_MENOR: [f64; 12] = [3.92, -3.54, -0.09, 2.65, -1.78, -1.06, -1.00, 2.09, -1.01, -2.04, 1.46, 0.41];
/// Lo mismo, para las notas del bajo
const BAJO_MAYOR: [f64; 12] = [2.63, -0.11, -1.04, -0.40, -0.27, 0.57, 0.22, 0.29, -0.07, -0.06, -0.78, -0.99];
const BAJO_MENOR: [f64; 12] = [3.36, -1.63, -1.52, 0.36, -0.76, -0.26, -0.50, 1.67, 1.02, -0.84, -0.28, -0.61];
const VENTAJA_MENOR: f64 = 0.32;

pub(crate) struct Oido {
    fft: Fft,
    frecuencia: f64,
    n: usize,
    cola: Vec<f32>,
    mag: Vec<f32>,
    /// Cuánto suena cada parte de la octava, en toda la canción
    suma: [f64; PARTES],
    /// Lo mismo, solo del bajo
    bajo: [f64; PARTES],
}

impl Oido {
    pub(crate) fn nuevo(frecuencia: u32) -> Self {
        // Unos 0,37 s: basta para separar dos semitonos en el La de 110 Hz
        let n = ((frecuencia as f64 * 0.27) as usize).next_power_of_two().max(64);
        let fft = Fft::nueva(n);
        Self {
            fft,
            frecuencia: frecuencia as f64,
            n,
            cola: Vec::new(),
            mag: Vec::new(),
            suma: [0.0; PARTES],
            bajo: [0.0; PARTES],
        }
    }

    pub(crate) fn agregar(&mut self, x: &[f32]) {
        self.cola.extend_from_slice(x);
        let mut desde = 0;
        while self.cola.len() - desde >= self.n {
            self.fft.magnitudes(&self.cola[desde..desde + self.n], &mut self.mag);
            self.trama();
            desde += self.n / 2;
        }
        self.cola.drain(..desde);
    }

    fn trama(&mut self) {
        let paso = self.frecuencia / self.n as f64;
        let (a, b) = ((GRAVE_HZ / paso) as usize, ((AGUDO_HZ / paso) as usize).min(self.mag.len() - 1));
        let (mut t, mut g) = ([0f32; PARTES], [0f32; PARTES]);
        let m = &self.mag;
        for k in a.max(1)..b {
            if !(m[k] > m[k - 1] && m[k] >= m[k + 1] && m[k] > 1e-4) {
                continue;
            }
            // El ruido y la batería no tienen puntas: se pide que sobresalga de lo que la rodea
            let r = (k / 24).max(4);
            let alrededor = &m[k.saturating_sub(r)..(k + r + 1).min(m.len())];
            if m[k] * (alrededor.len() as f32) < SOBRESALE * alrededor.iter().sum::<f32>() {
                continue;
            }
            let (x, y, z) = (m[k - 1].max(1e-9).ln(), m[k].ln(), m[k + 1].max(1e-9).ln());
            let curva = x - 2.0 * y + z;
            let d = if curva < 0.0 { (0.5 * (x - z) / curva).clamp(-0.5, 0.5) } else { 0.0 };
            let hz = (k as f64 + d as f64) * paso;
            let nota = 12.0 * (hz / 440.0).log2() + 69.0;
            let parte = ((nota * PARTES as f64 / 12.0).round() as i64).rem_euclid(PARTES as i64) as usize;
            t[parte] += m[k].powf(EXPONENTE);
            if hz < BAJO_HZ {
                g[parte] += m[k];
            }
        }
        // Cada momento cuenta casi igual: un estribillo fuerte no tapa lo demás
        for (suma, t) in [(&mut self.suma, t), (&mut self.bajo, g)] {
            let total: f32 = t.iter().sum();
            if total > 0.0 {
                let f = total.powf(-0.8);
                suma.iter_mut().zip(t).for_each(|(s, v)| *s += (v * f) as f64);
            }
        }
    }

    /// Cuánto suena cada nota, de Do a Si, y la afinación en centésimas de semitono respecto a La = 440 Hz
    pub(crate) fn notas(&self) -> Option<([[f64; 12]; 2], f64)> {
        let por_nota = PARTES / 12;
        // La afinación es el ángulo medio dentro del semitono
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in self.suma.iter().enumerate() {
            let (s, c) = (std::f64::consts::TAU * (i % por_nota) as f64 / por_nota as f64).sin_cos();
            re += v * c;
            im += v * s;
        }
        let corre = im.atan2(re) / std::f64::consts::TAU;
        let doblar = |suma: &[f64; PARTES]| {
            let mut notas = [0f64; 12];
            for (i, v) in suma.iter().enumerate() {
                let nota = i as f64 / por_nota as f64 - corre;
                let cerca = nota.round();
                notas[(cerca as i64).rem_euclid(12) as usize] += v * (1.0 - 1.2 * (nota - cerca).abs());
            }
            let total: f64 = notas.iter().sum();
            notas.map(|v| if total > 0.0 { v / total } else { 0.0 })
        };
        let notas = [doblar(&self.suma), doblar(&self.bajo)];
        (notas[0].iter().sum::<f64>() > 0.0).then_some((notas, corre * 100.0))
    }

    /// La que mejor encaja, su confianza de 0 a 1, y la afinación
    pub(crate) fn terminar(self) -> Option<(Tonalidad, f64, f64)> {
        let (notas, afinacion) = self.notas()?;
        let notas = notas.map(centrar);
        let puntos: Vec<(f64, Tonalidad)> = Tonalidad::todas().map(|t| (encaja(&notas, t), t)).collect();
        let mejor = puntos.iter().copied().max_by(|a, b| a.0.total_cmp(&b.0))?;
        // Qué parte se lleva la mejor entre las 24, como en la regresión de la que salen los pesos
        let total: f64 = puntos.iter().map(|p| (p.0 - mejor.0).exp()).sum();
        Some((mejor.1, 1.0 / total, afinacion))
    }
}

/// Raíz, sin la media, y de largo 1
fn centrar(notas: [f64; 12]) -> [f64; 12] {
    let r = notas.map(|v| v.max(0.0).sqrt());
    let media = r.iter().sum::<f64>() / 12.0;
    let r = r.map(|v| v - media);
    let largo = r.iter().map(|v| v * v).sum::<f64>().sqrt();
    r.map(|v| if largo > 1e-9 { v / largo } else { 0.0 })
}

fn encaja(notas: &[[f64; 12]; 2], t: Tonalidad) -> f64 {
    let (pesos, ventaja) =
        if t.menor { ([NOTAS_MENOR, BAJO_MENOR], VENTAJA_MENOR) } else { ([NOTAS_MAYOR, BAJO_MAYOR], 0.0) };
    let suma = |n: &[f64; 12], p: &[f64; 12]| (0..12).map(|i| n[(i + t.tonica as usize) % 12] * p[i]).sum::<f64>();
    suma(&notas[0], &pesos[0]) + suma(&notas[1], &pesos[1]) + ventaja
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn nombres_y_camelot() {
        let de = |tonica, menor| Tonalidad { tonica, menor };
        for (t, nombre, camelot, palabras) in [
            (de(9, true), "Am", "8A", "La menor"),
            (de(0, false), "C", "8B", "Do mayor"),
            (de(7, false), "G", "9B", "Sol mayor"),
            (de(6, false), "F#", "2B", "Fa sostenido mayor"),
            (de(1, false), "Db", "3B", "Re bemol mayor"),
            (de(1, true), "C#m", "12A", "Do sostenido menor"),
            (de(8, true), "G#m", "1A", "Sol sostenido menor"),
            (de(5, true), "Fm", "4A", "Fa menor"),
            (de(11, false), "B", "1B", "Si mayor"),
        ] {
            assert_eq!(
                (t.to_string().as_str(), t.camelot().as_str(), t.en_palabras().as_str()),
                (nombre, camelot, palabras)
            );
        }
        for t in Tonalidad::todas() {
            assert_eq!(Tonalidad::de_texto(&t.nombre()), Some(t));
            assert_eq!(Tonalidad::de_texto(&t.camelot()), Some(t));
        }
        let distintas: std::collections::HashSet<_> = Tonalidad::todas().map(Tonalidad::camelot).collect();
        assert_eq!(distintas.len(), 24);
    }

    #[test]
    fn lo_que_dicen_las_etiquetas() {
        for (texto, nombre) in [
            ("A minor", "Am"),
            ("a min", "Am"),
            ("CM", "C"),
            ("Cmaj", "C"),
            ("Bb major", "Bb"),
            ("A#", "Bb"),
            ("G♯m", "G#m"),
            ("Abm", "G#m"),
            ("Gb", "F#"),
            ("Cb", "B"),
            ("08B", "C"),
            ("1m", "Am"),
            ("1d", "C"),
            ("5a", "Cm"),
            (" Dm ", "Dm"),
        ] {
            assert_eq!(Tonalidad::de_texto(texto).map(|t| t.nombre()).as_deref(), Some(nombre), "{texto}");
        }
        for malo in ["", "o", "H", "13A", "0A", "8C", "Amarillo", "Cm7", "ñ", "8", "Añ"] {
            assert_eq!(Tonalidad::de_texto(malo), None, "{malo}");
        }
    }
}
