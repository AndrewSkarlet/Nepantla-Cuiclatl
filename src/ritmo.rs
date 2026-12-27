//! Cómo se busca el BPM: dónde empiezan los sonidos, y cada cuánto se repiten.

use crate::fft::Fft;

/// Tramas por segundo, aproximadas
const TRAMAS: f64 = 100.0;
/// Bordes de las bandas, en Hz: bombo, bajo y caja, voces, y dos de platillos
const BORDES: [f64; 6] = [30.0, 130.0, 400.0, 1_600.0, 5_000.0, 11_000.0];
const BANDAS: usize = BORDES.len() - 1;
const SUB: usize = 6;

const BPM_MIN: f64 = 50.0;
const BPM_MAX: f64 = 220.0;
/// A cuántos pulsos se mira si la canción se repite, y cuánto cuenta cada uno. El 3 es para los compases de tres
const PESOS: [(f64, f64); 4] = [(1.0, 0.3), (2.0, 0.3), (3.0, 0.1), (4.0, 0.3)];
/// El doble y la mitad de un tempo se repiten igual de bien: se prefiere el más cercano a este. Medido con las
/// canciones de `herramientas/`, igual que el ancho, en octavas
const CENTRO: f64 = 125.0;
const ANCHO: f64 = 0.9;
/// Lo que se repite una canción cuyo ritmo merece media confianza. En música de verdad casi nada pasa de 0,5, y desde
/// 0,08 ya acertaba: medido con 16 canciones con etiqueta. El ruido queda por debajo de 0,04 (tests/ruido.rs)
const MEDIA: f64 = 0.1;

/// Con qué se puede confundir: cuántas veces el BPM elegido, y cuánto se le resta por raro
const OTROS: [(f64, f64); 4] = [(2.0, 0.0), (0.5, 0.0), (1.5, 0.92), (2.0 / 3.0, 0.92)];
/// Hasta dónde puede llegar el otro. Un poco más allá que el elegido, que viene sin afinar
const OTRO_BPM: std::ops::RangeInclusive<f64> = 48.0..=225.0;
/// Lo que cuenta repetirse más que el elegido, y estar lejos de `CENTRO` (el cuadrado de las octavas, y las octavas). Son
/// **medidos**, como `OTROS`: una regresión con las 720 canciones de «ajuste» y 100 lentas o en compás de tres
const PESA_REPETIRSE: f64 = 7.95;
const PESA_LEJOS: (f64, f64) = (-2.51, 0.42);

/// Lo que se encontró
pub(crate) struct Hallado {
    pub(crate) bpm: f64,
    /// Qué tan marcado está el ritmo, de 0 a 1
    pub(crate) marcado: f64,
    /// El otro BPM que mejor encaja, y qué tan probable es que el bueno sea `bpm` y no algún otro
    pub(crate) otro: Option<(f64, f64)>,
}

pub(crate) struct Pulso {
    fft: Fft,
    n: usize,
    salto: usize,
    por_segundo: f64,
    /// Qué parte de la transformada toca a cada sub-banda
    rangos: Vec<(usize, usize)>,
    antes: Vec<f32>,
    cola: Vec<f32>,
    mag: Vec<f32>,
    golpes: Vec<[f32; BANDAS]>,
}

impl Pulso {
    pub(crate) fn nuevo(frecuencia: u32) -> Self {
        let f = frecuencia as f64;
        let n = ((f * 0.033) as usize).next_power_of_two().max(64);
        let salto = ((f / TRAMAS).round() as usize).max(1);
        let ultimo = n / 2;
        let mut rangos = Vec::new();
        for w in BORDES.windows(2) {
            let hz = |i: usize| w[0] * (w[1] / w[0]).powf(i as f64 / SUB as f64);
            for s in 0..SUB {
                let a = ((hz(s) * n as f64 / f).round() as usize).min(ultimo);
                let b = ((hz(s + 1) * n as f64 / f).round() as usize).clamp(a, ultimo);
                rangos.push((a, b));
            }
        }
        Self {
            fft: Fft::nueva(n),
            n,
            salto,
            por_segundo: f / salto as f64,
            antes: vec![f32::NAN; rangos.len()],
            rangos,
            cola: Vec::new(),
            mag: Vec::new(),
            golpes: Vec::new(),
        }
    }

    pub(crate) fn agregar(&mut self, x: &[f32]) {
        self.cola.extend_from_slice(x);
        let mut desde = 0;
        while self.cola.len() >= desde + self.n {
            self.fft.magnitudes(&self.cola[desde..desde + self.n], &mut self.mag);
            let mut g = [0f32; BANDAS];
            for (i, &(a, b)) in self.rangos.iter().enumerate() {
                if a == b {
                    continue;
                }
                let e = (self.mag[a..b].iter().map(|v| v * v).sum::<f32>().sqrt() * 300.0).ln_1p();
                if self.antes[i].is_finite() {
                    g[i / SUB] += (e - self.antes[i]).max(0.0);
                }
                self.antes[i] = e;
            }
            self.golpes.push(g);
            desde += self.salto;
        }
        self.cola.drain(..desde.min(self.cola.len()));
    }

    /// Cada banda sin su nivel medio local, y con la misma fuerza
    fn curvas(&self) -> Vec<Vec<f64>> {
        let n = self.golpes.len();
        let r = (0.5 * self.por_segundo) as usize;
        (0..BANDAS)
            .filter_map(|b| {
                let mut suma = vec![0f64; n + 1];
                for i in 0..n {
                    suma[i + 1] = suma[i] + self.golpes[i][b] as f64;
                }
                let c: Vec<f64> = (0..n)
                    .map(|i| {
                        let (a, z) = (i.saturating_sub(r), (i + r + 1).min(n));
                        (self.golpes[i][b] as f64 - (suma[z] - suma[a]) / (z - a) as f64).max(0.0)
                    })
                    .collect();
                let m = c.iter().sum::<f64>() / n as f64;
                let e = (c.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / n as f64).sqrt();
                (e > 1e-4).then(|| c.iter().map(|v| (v - m) / e).collect())
            })
            .collect()
    }

    pub(crate) fn terminar(self) -> Option<Hallado> {
        let n = self.golpes.len();
        if n < 2 * self.por_segundo as usize {
            return None;
        }
        let curvas = self.curvas();
        if curvas.is_empty() {
            return None;
        }
        let max = (((4.5 * 60.0 / BPM_MIN) * self.por_segundo) as usize).min(n * 2 / 3);
        // Cuánto se parece la canción a sí misma, movida ese tiempo
        let mut ac = vec![0f64; max + 1];
        for c in &curvas {
            for (d, v) in ac.iter_mut().enumerate() {
                *v += c[d..].iter().zip(c).map(|(a, b)| a * b).sum::<f64>() / (n - d) as f64;
            }
        }
        let cero = ac[0];
        ac.iter_mut().for_each(|v| *v /= cero);
        let en = |d: f64| {
            let i = d as usize;
            if i + 1 < ac.len() {
                ac[i] + (ac[i + 1] - ac[i]) * (d - i as f64)
            } else {
                0.0
            }
        };
        // El máximo cerca, porque nadie toca exacto
        let cerca = |d: f64| (-2..=2).map(|k| en((d + k as f64 * 0.5).max(0.0))).fold(f64::MIN, f64::max);
        // Cuánto se repite a los pulsos de ese tempo
        let repite = |bpm: f64| -> f64 {
            let t = 60.0 / bpm * self.por_segundo;
            PESOS.iter().map(|(k, p)| p * cerca(t * k)).sum()
        };
        let mut mejor = (f64::MIN, 0.0);
        let mut bpm = BPM_MIN;
        while bpm <= BPM_MAX {
            let s = repite(bpm) * (-0.5 * ((bpm / CENTRO).log2() / ANCHO).powi(2)).exp();
            if s > mejor.0 {
                mejor = (s, bpm);
            }
            bpm *= 1.005;
        }
        if mejor.0 <= 0.0 {
            return None;
        }
        let elegido = mejor.1;
        // El elegido viene en pasos de 0,5 %: el máximo de alrededor
        let maximo = |bpm: f64| (-4..=4).map(|k| repite(bpm * 1.005f64.powi(k))).fold(1e-3, f64::max);
        let base = maximo(elegido);
        let encaja = |veces: f64| {
            let octavas = (elegido * veces / CENTRO).log2();
            PESA_REPETIRSE * (maximo(elegido * veces) / base).max(0.05).ln()
                + PESA_LEJOS.0 * octavas * octavas
                + PESA_LEJOS.1 * octavas
        };
        let suyo = encaja(1.0);
        // Cuántas veces más probable es cada uno que el elegido
        let otros: Vec<(f64, f64)> = OTROS
            .iter()
            .filter(|(veces, _)| OTRO_BPM.contains(&(elegido * veces)))
            .map(|(veces, raro)| (*veces, (encaja(*veces) - raro - suyo).exp()))
            .collect();
        let bpm = afinar(&curvas, self.por_segundo, elegido);
        let seguro = 1.0 / (1.0 + otros.iter().map(|o| o.1).sum::<f64>());
        let otro = otros.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|o| (bpm * o.0, seguro));
        Some(Hallado { bpm, marcado: mejor.0 / (mejor.0 + MEDIA), otro })
    }
}

/// Busca el valor exacto alrededor de `cerca`, con la canción entera
fn afinar(curvas: &[Vec<f64>], por_segundo: f64, cerca: f64) -> f64 {
    let n = curvas[0].len();
    let total: Vec<f64> = (0..n).map(|i| curvas.iter().map(|c| c[i]).sum()).collect();
    // Cuánto laten los golpes a ese tempo, sumando trozos por separado: entre uno y otro el pulso puede correrse
    let fuerza = |bpm: f64, largo: usize| -> f64 {
        let trozos = total.chunks(largo).filter(|c| c.len() * 2 > largo);
        trozos
            .map(|c| {
                let latido = |h: f64| {
                    let paso = std::f64::consts::TAU * bpm * h / 60.0 / por_segundo;
                    let (mut re, mut im) = (0.0, 0.0);
                    for (i, v) in c.iter().enumerate() {
                        let (s, co) = (paso * i as f64).sin_cos();
                        re += v * co;
                        im += v * s;
                    }
                    re.hypot(im)
                };
                latido(1.0) + latido(2.0) + latido(4.0)
            })
            .sum()
    };
    let mut centro = cerca;
    for (segundos, ancho) in [(12.0, 0.025), (40.0, 0.006)] {
        let largo = ((segundos * por_segundo) as usize).min(n);
        let paso = ancho / 12.0;
        let v: Vec<f64> = (-12..=12).map(|k| fuerza(centro * (1.0 + k as f64 * paso), largo)).collect();
        let i = (0..v.len()).max_by(|&a, &b| v[a].total_cmp(&v[b])).unwrap_or(12);
        let mut d = 0.0;
        if i > 0 && i + 1 < v.len() {
            let c = v[i - 1] - 2.0 * v[i] + v[i + 1];
            if c < 0.0 {
                d = 0.5 * (v[i - 1] - v[i + 1]) / c;
            }
        }
        centro *= 1.0 + (i as f64 - 12.0 + d) * paso;
    }
    centro
}
