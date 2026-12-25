//! Dónde cae cada golpe, si el tempo es constante: una rejilla con un origen y un paso.

use crate::fft::Fft;

/// Tramas por segundo, aproximadas. Con 100, como en `ritmo`, el error pasaría de lo que se oye al juntar dos canciones
const TRAMAS: f64 = 400.0;
/// Bordes de las bandas, en Hz: bombo y bajo, caja y voces, platillos
const BORDES: [f64; 4] = [40.0, 250.0, 2_500.0, 11_000.0];
const BANDAS: usize = 3;

pub(crate) struct Ataques {
    fft: Fft,
    n: usize,
    salto: usize,
    por_segundo: f64,
    rangos: [(usize, usize); BANDAS],
    antes: [[f32; BANDAS]; 2],
    cola: Vec<f32>,
    mag: Vec<f32>,
    golpes: Vec<[f32; BANDAS]>,
}

/// Lo que se puede correr el BPM que llega: el de una etiqueta suele venir redondeado
const HOLGURA: f64 = 0.006;
/// De una grabación más larga se mira el centro: buscar cuesta el cuadrado de lo que dura
const SEGUNDOS: f64 = 900.0;
/// Hasta aquí, un golpe «cae donde dice la rejilla»
const CERCA_S: f64 = 0.025;
/// Cuánto puede cambiar el tempo de una parte a otra y seguir buscándose ahí un ritmo
const OTRO_TEMPO: f64 = 0.03;
/// Golpes que se miran juntos para decir que ya entró el ritmo: cuatro compases de cuatro
const ENTRADA: usize = 16;

/// En segundos: el origen, el paso y el golpe en que entra el ritmo. Al final, la confianza
type Rejilla = (f64, f64, f64, f64);

impl Ataques {
    pub(crate) fn nuevo(frecuencia: u32) -> Self {
        let f = frecuencia as f64;
        // De 6 a 12 ms: el ataque queda bien puesto, y todavía se separa el bombo
        let n = ((f * 0.0085) as usize).next_power_of_two().max(32);
        let salto = ((f / TRAMAS).round() as usize).max(1);
        let raya = |hz: f64| ((hz * n as f64 / f).round() as usize).clamp(1, n / 2);
        let rangos = std::array::from_fn(|b| (raya(BORDES[b]), raya(BORDES[b + 1]).max(raya(BORDES[b]) + 1)));
        Self {
            fft: Fft::nueva(n),
            n,
            salto,
            por_segundo: f / salto as f64,
            rangos,
            antes: [[f32::NAN; BANDAS]; 2],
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
            let e: [f32; BANDAS] = std::array::from_fn(|b| {
                let (i, j) = self.rangos[b];
                (self.mag[i.min(self.n / 2)..=j.min(self.n / 2)].iter().map(|v| v * v).sum::<f32>().sqrt() * 100.0)
                    .ln_1p()
            });
            // Contra dos tramas antes: el ataque queda en la de en medio
            let g = std::array::from_fn(|b| (e[b] - self.antes[0][b]).max(0.0));
            self.golpes.push(g.map(|v: f32| if v.is_finite() { v } else { 0.0 }));
            self.antes = [self.antes[1], e];
            desde += self.salto;
        }
        self.cola.drain(..desde.min(self.cola.len()));
    }

    /// `bpm`: el que se cree que tiene
    pub(crate) fn terminar(self, bpm: f64) -> Option<Rejilla> {
        let paso = 60.0 / bpm * self.por_segundo;
        let cabe = (SEGUNDOS * self.por_segundo) as usize;
        let sobra = self.golpes.len().saturating_sub(cabe) / 2;
        let golpes = &self.golpes[sobra..self.golpes.len() - sobra];
        let n = golpes.len();
        // Con menos de 8 golpes no hay de dónde sacar un paso
        if !(paso.is_finite() && paso > 1.0 && n as f64 > 8.0 * paso) {
            return None;
        }
        // Las bandas con la misma fuerza, y suavizado: nadie toca exacto
        let mut s = vec![0f64; n];
        for b in 0..BANDAS {
            let m = golpes.iter().map(|g| g[b] as f64).sum::<f64>() / n as f64;
            let e = (golpes.iter().map(|g| (g[b] as f64 - m).powi(2)).sum::<f64>() / n as f64).sqrt();
            if e > 1e-6 {
                s.iter_mut().zip(golpes).for_each(|(v, g)| *v += (g[b] as f64 - m) / e);
            }
        }
        let suave: Vec<f64> = (0..n)
            .map(|i| {
                let en = |d: usize| s[i.saturating_sub(d)] + s[(i + d).min(n - 1)];
                0.5 * en(0) + 0.8 * en(1) + 0.4 * en(2) + 0.1 * en(3)
            })
            .collect();
        // Cuánto suena, en promedio, donde caen los golpes de esa rejilla entre dos tramas
        let suma = |origen: f64, paso: f64, a: usize, b: usize| -> f64 {
            let mut t = origen + ((a as f64 - origen) / paso).ceil() * paso;
            let (mut total, mut c) = (0.0, 0);
            while t < b as f64 - 1.0 {
                let i = t as usize;
                total += suave[i] + (suave[i + 1] - suave[i]) * (t - i as f64);
                c += 1;
                t += paso;
            }
            total / c.max(1) as f64
        };
        // El paso gira sobre el centro: así, mover uno casi no mueve al otro. Cada prueba corre los extremos 2 tramas
        let centro = n as f64 / 2.0;
        let fino = 2.0 * paso / centro;
        let cuantos = (HOLGURA * paso / fino).ceil() as i64;
        let (mut mejor, mut o, mut p) = (f64::MIN, centro, paso);
        for k in -cuantos..=cuantos {
            let q = paso + k as f64 * fino;
            for i in 0..(q / 2.0) as usize {
                let v = suma(centro + 2.0 * i as f64, q, 0, n);
                if v > mejor {
                    (mejor, o, p) = (v, centro + 2.0 * i as f64, q);
                }
            }
        }
        for _ in 0..3 {
            o = cima(o, 1.0, |x| suma(x, p, 0, n));
            p = cima(p, fino / 2.0, |x| suma(o, x, 0, n));
        }
        let fuerza = suma(o, p, 0, n);
        if fuerza <= 0.0 {
            return None;
        }
        // En cuántas partes de la canción los golpes caen donde dice la rejilla: si el tempo se mueve, son pocas
        let partes = ((n as f64 / p / 16.0) as usize).clamp(1, 24);
        let largo = n / partes;
        let (medio, cerca) = ((p / 2.0) as i64, (CERCA_S * self.por_segundo) as i64);
        let vistas: Vec<(f64, bool)> = (0..partes)
            .map(|i| {
                let (a, b) = (i * largo, (i + 1) * largo);
                let en = |d: i64| suma(o + d as f64, p, a, b);
                let d = (-medio..=medio).max_by(|a, b| en(*a).total_cmp(&en(*b))).unwrap_or(0);
                // Un contratiempo que en un trozo suena apenas más que el golpe no quiere decir que la rejilla se perdió
                let cae = d.abs() <= cerca || (en(0) > 0.0 && en(0) >= 0.75 * en(d));
                // Cuánto ritmo hay aquí, aunque sea a otro tempo
                let (centro, fino) = ((a + b) as f64 / 2.0, 4.0 * p / largo as f64);
                let cuantos = (OTRO_TEMPO * p / fino).ceil() as i64;
                let ritmo = (-cuantos..=cuantos)
                    .map(|k| p + k as f64 * fino)
                    .flat_map(|q| (0..(q / 2.0) as usize).map(move |j| (q, j)))
                    .map(|(q, j)| suma(centro + 2.0 * j as f64, q, a, b))
                    .fold(f64::MIN, f64::max);
                (ritmo, cae)
            })
            .collect();
        // Una entrada o un puente sin ritmo no dicen nada de la rejilla: no cuentan. Una parte con ritmo a otro tempo, sí
        let mut ritmos: Vec<f64> = vistas.iter().map(|v| v.0).collect();
        ritmos.sort_by(f64::total_cmp);
        let bastante = 0.5 * ritmos[(partes - 1) * 3 / 4];
        let (caen, con_ritmo) =
            vistas.iter().filter(|v| v.0 >= bastante).fold((0, 0), |(c, t), v| (c + v.1 as usize, t + 1));
        let parte = caen as f64 / con_ritmo.max(1) as f64;
        // El error más común es el contratiempo: cuanto más se parece a los golpes, menos confianza. Los números hacen que se
        // parezca a cuántas veces acierta, medido con las canciones de «ajuste»
        let margen = 1.0 - (suma(o + p / 2.0, p, 0, n) / fuerza).clamp(0.0, 1.0);
        let confianza = parte.powi(4) * (0.7 + 0.25 * margen);

        // El ritmo entra en el primer golpe que suena como los demás, y al que le siguen otros
        let inicio = o.rem_euclid(p);
        let golpe: Vec<f64> = (0..)
            .map(|k| inicio + k as f64 * p)
            .take_while(|t| *t < n as f64 - 1.0)
            .map(|t| suave[t as usize].max(suave[t as usize + 1]))
            .collect();
        let entra = golpe
            .windows(ENTRADA)
            .position(|g| g[0] >= fuerza && g.iter().sum::<f64>() >= 0.5 * fuerza * ENTRADA as f64)
            .or_else(|| golpe.iter().position(|g| *g >= fuerza))
            .unwrap_or(0);

        // Una trama habla de su centro, y la resta contra dos antes corre el ataque una trama
        let trama = 1.0 / self.por_segundo;
        let medio = self.n as f64 / 2.0 / (self.por_segundo * self.salto as f64);
        let segundo = |t: f64| (t + sobra as f64 - 1.0) * trama + medio;
        let (primero, cada) = (segundo(o).rem_euclid(p * trama), p * trama);
        // Contado desde el origen, para que sea exactamente uno de los golpes
        let cual = ((segundo(inicio + entra as f64 * p) - primero) / cada).round().max(0.0);
        Some((primero, cada, primero + cual * cada, confianza))
    }
}

/// El máximo de `f` cerca de `x`, con una parábola por tres puntos
fn cima(x: f64, d: f64, f: impl Fn(f64) -> f64) -> f64 {
    let (a, b, c) = (f(x - d), f(x), f(x + d));
    let curva = a - 2.0 * b + c;
    if curva < 0.0 {
        x + (0.5 * (a - c) / curva).clamp(-1.0, 1.0) * d
    } else if a > c {
        x - d
    } else {
        x + d
    }
}
