//! Sonoridad integrada, con el método de ITU-R BS.1770: para comparar dos versiones al mismo volumen. Lo que suena más fuerte
//! parece mejor, y así empezó el problema.

/// Un filtro de segundo orden
#[derive(Clone, Copy)]
struct Filtro {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Filtro {
    fn pasar(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// Los coeficientes de la norma, que son para 48 kHz: numerador, denominador y la frecuencia en Hz donde más importan
type Norma = ([f64; 3], [f64; 3], f64);
const AGUDOS: Norma =
    ([1.53512485958697, -2.69169618940638, 1.19839281085285], [1.0, -1.69065929318241, 0.73248077421585], 1_700.0);
const GRAVES: Norma = ([1.0, -2.0, 1.0], [1.0, -1.99004745483398, 0.99007225036621], 38.0);

/// El mismo filtro a otra frecuencia de muestreo: se regresa a su forma analógica y se vuelve a pasar a digital
fn filtro((b, a, f): Norma, fs: f64) -> Filtro {
    let tan = |fs: f64| (std::f64::consts::PI * f / fs).tan();
    let r = tan(48_000.0) / tan(fs);
    let analogo = |c: [f64; 3]| [c[0] + c[1] + c[2], 2.0 * (c[0] - c[2]) * r, (c[0] - c[1] + c[2]) * r * r];
    let digital = |c: [f64; 3]| [c[0] + c[1] + c[2], 2.0 * (c[0] - c[2]), c[0] - c[1] + c[2]];
    let (b, a) = (digital(analogo(b)), digital(analogo(a)));
    Filtro { b: b.map(|x| x / a[0]), a: [a[1] / a[0], a[2] / a[0]], z: [0.0; 2] }
}

/// En LUFS, conforme llega el audio
pub struct Sonoridad {
    canales: usize,
    filtros: Vec<[Filtro; 2]>,
    /// Muestras de cada paso de 100 ms
    paso: usize,
    van: usize,
    suma: f64,
    pasos: Vec<f64>,
}

impl Sonoridad {
    /// Cada canal pesa igual: es para mono y estéreo. `None` si la frecuencia no se acepta o no hay canales
    pub fn nueva(frecuencia: u32, canales: usize) -> Option<Self> {
        (crate::FRECUENCIAS.contains(&frecuencia) && canales > 0).then(|| Self {
            canales,
            filtros: vec![[AGUDOS, GRAVES].map(|n| filtro(n, frecuencia as f64)); canales],
            paso: frecuencia as usize / 10,
            van: 0,
            suma: 0.0,
            pasos: Vec::new(),
        })
    }

    /// Muestras entrelazadas
    pub fn agregar(&mut self, frames: &[f64]) {
        for f in frames.chunks_exact(self.canales) {
            for (x, [agudos, graves]) in f.iter().zip(&mut self.filtros) {
                let y = graves.pasar(agudos.pasar(crate::limpio(*x)));
                self.suma += y * y;
            }
            self.van += 1;
            if self.van == self.paso {
                self.pasos.push(self.suma / self.paso as f64);
                (self.van, self.suma) = (0, 0.0);
            }
        }
    }

    /// `None` = silencio, o menos de 0,4 s
    pub fn terminar(self) -> Option<f64> {
        let bloques: Vec<f64> = self.pasos.windows(4).map(|p| p.iter().sum::<f64>() / 4.0).collect();
        let lufs = |p: f64| -0.691 + 10.0 * p.log10();
        let media = |desde: f64| {
            let (n, s) = bloques.iter().filter(|p| lufs(**p) > desde).fold((0, 0.0), |(n, s), p| (n + 1, s + p));
            (n > 0).then(|| lufs(s / n as f64))
        };
        media(media(-70.0)?.max(-60.0) - 10.0)
    }
}
