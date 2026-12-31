//! Lo que se anota de la canción mientras pasa: cinco milésimas a la vez, los dos canales juntos.

/// Segundos de cada tramo
pub const TRAMO_S: f64 = 0.005;
/// Bandas de casi media octava, de 100 Hz a 14 kHz
pub const BANDAS: usize = 16;
/// Qué tan angostas. Más, y los graves tardarían tanto en apagarse que taparían el hundimiento
const Q: f64 = 2.5;

fn centro(k: usize) -> f64 {
    100.0 * 140f64.powf(k as f64 / (BANDAS - 1) as f64)
}
/// Lo más bajo que se anota, en dBFS: el silencio no tiene decibeles
pub const PISO: f32 = -100.0;

/// Un tramo, en dBFS
#[derive(Clone, Copy, Debug)]
pub struct Tramo {
    pub pico: f32,
    pub nivel: f32,
    pub bandas: [f32; BANDAS],
}

pub fn db(potencia: f64) -> f32 {
    ((10.0 * (potencia + 1e-12).log10()) as f32).max(PISO)
}

/// Deja pasar una banda: b0, a1 y a2
fn pasabanda(f: f64, fs: f64) -> [f64; 3] {
    let w = (std::f64::consts::PI * f / fs).tan();
    let n = 1.0 + w / Q + w * w;
    [w / Q / n, 2.0 * (w * w - 1.0) / n, (1.0 - w / Q + w * w) / n]
}

pub struct Oido {
    canales: usize,
    pub largo: usize,
    /// Con poca frecuencia de muestreo, las bandas más agudas no existen
    filtros: Vec<[f64; 3]>,
    /// Por canal y por banda
    memoria: Vec<[f64; 2]>,
    van: usize,
    pico: f64,
    suma: f64,
    sumas: [f64; BANDAS],
    pub tramos: Vec<Tramo>,
}

impl Oido {
    pub fn nuevo(frecuencia: u32, canales: usize) -> Self {
        let fs = frecuencia as f64;
        let filtros: Vec<_> = (0..BANDAS).map(centro).filter(|f| *f < 0.4 * fs).map(|f| pasabanda(f, fs)).collect();
        Self {
            canales,
            largo: (fs * TRAMO_S).round() as usize,
            memoria: vec![[0.0; 2]; canales * filtros.len()],
            filtros,
            van: 0,
            pico: 0.0,
            suma: 0.0,
            sumas: [0.0; BANDAS],
            tramos: Vec::new(),
        }
    }

    pub fn agregar(&mut self, frames: &[f64]) {
        for f in frames.chunks_exact(self.canales) {
            for (x, m) in f.iter().zip(self.memoria.chunks_exact_mut(self.filtros.len())) {
                let x = crate::limpio(*x);
                self.pico = self.pico.max(x.abs());
                self.suma += x * x;
                for ((f, z), s) in self.filtros.iter().zip(m).zip(&mut self.sumas) {
                    let y = f[0] * x + z[0];
                    // Sin el número chiquito, en silencio quedarían subnormales, que son muy lentos
                    z[0] = z[1] - f[1] * y + 1e-30;
                    z[1] = -f[0] * x - f[2] * y;
                    *s += y * y;
                }
            }
            self.van += 1;
            if self.van == self.largo {
                self.cerrar();
            }
        }
    }

    /// El último tramo casi nunca llega completo, y también se oye
    pub fn cerrar(&mut self) {
        if self.van == 0 {
            return;
        }
        let n = (self.van * self.canales) as f64;
        self.tramos.push(Tramo {
            pico: db(self.pico * self.pico),
            nivel: db(self.suma / n),
            bandas: self.sumas.map(|s| db(s / n)),
        });
        (self.van, self.pico, self.suma, self.sumas) = (0, 0.0, 0.0, [0.0; BANDAS]);
    }
}
