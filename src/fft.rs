//! Transformada rápida de Fourier de una señal real, de tamaño potencia de dos.
//!
//! La señal de N muestras se pliega en una compleja de N/2, se transforma con mariposas de base 2 y se separa al final.

use std::f64::consts::PI;

pub(crate) struct Fft {
    n: usize,
    ventana: Vec<f32>,
    /// e^(-2πik/n), con k de 0 a n/2
    giros: Vec<(f32, f32)>,
    inverso: Vec<u32>,
    z: Vec<(f32, f32)>,
}

impl Fft {
    /// `n`: potencia de dos, de 4 en adelante. La ventana es la de Hann
    pub(crate) fn nueva(n: usize) -> Self {
        assert!(n.is_power_of_two() && n >= 4);
        let m = n / 2;
        let bits = m.trailing_zeros();
        Self {
            n,
            ventana: (0..n).map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / n as f64).cos()) as f32).collect(),
            giros: (0..=m)
                .map(|k| (-2.0 * PI * k as f64 / n as f64).sin_cos())
                .map(|(s, c)| (c as f32, s as f32))
                .collect(),
            inverso: (0..m as u32).map(|i| i.reverse_bits() >> (32 - bits)).collect(),
            z: vec![(0.0, 0.0); m],
        }
    }

    /// Magnitudes de 0 a n/2 (n/2 + 1 valores). Un seno de amplitud 1 da cerca de 1
    pub(crate) fn magnitudes(&mut self, x: &[f32], salida: &mut Vec<f32>) {
        let m = self.n / 2;
        assert_eq!(x.len(), self.n);
        for (i, &j) in self.inverso.iter().enumerate() {
            let k = 2 * i;
            self.z[j as usize] = (x[k] * self.ventana[k], x[k + 1] * self.ventana[k + 1]);
        }
        mariposas(&mut self.z, &self.giros, self.n);
        // Hann deja la mitad de la amplitud, y la otra mitad está en las frecuencias negativas
        let escala = 4.0 / self.n as f32;
        salida.clear();
        for k in 0..=m {
            let (a, b) = (self.z[k % m], self.z[(m - k) % m]);
            let par = (0.5 * (a.0 + b.0), 0.5 * (a.1 - b.1));
            let impar = (0.5 * (a.1 + b.1), 0.5 * (b.0 - a.0));
            let (c, s) = self.giros[k];
            let re = par.0 + impar.0 * c - impar.1 * s;
            let im = par.1 + impar.0 * s + impar.1 * c;
            salida.push(re.hypot(im) * escala);
        }
    }
}

/// Transformada compleja en su sitio, con la entrada ya en orden de bits invertido. `giros[k]` = e^(-2πik/n), y `z` cabe en n
fn mariposas(z: &mut [(f32, f32)], giros: &[(f32, f32)], n: usize) {
    let mut largo = 2;
    while largo <= z.len() {
        let (mitad, salto) = (largo / 2, n / largo);
        for grupo in z.chunks_exact_mut(largo) {
            let (a, b) = grupo.split_at_mut(mitad);
            for (k, (p, q)) in a.iter_mut().zip(b).enumerate() {
                let (c, s) = giros[k * salto];
                let t = (q.0 * c - q.1 * s, q.0 * s + q.1 * c);
                *q = (p.0 - t.0, p.1 - t.1);
                *p = (p.0 + t.0, p.1 + t.1);
            }
        }
        largo *= 2;
    }
}

/// La transformada de los códecs con pérdida (MDCT): de 2m muestras salen m coeficientes. Se pliega y se hace una DCT-IV con una
/// transformada compleja de m/2
pub(crate) struct Mdct {
    m: usize,
    /// e^(-iπ(8n+1)/(8m))
    giro: Vec<(f32, f32)>,
    giros: Vec<(f32, f32)>,
    inverso: Vec<u32>,
    plegado: Vec<f32>,
    z: Vec<(f32, f32)>,
}

impl Mdct {
    /// `m`: potencia de dos, de 4 en adelante
    pub(crate) fn nueva(m: usize) -> Self {
        assert!(m.is_power_of_two() && m >= 4);
        let h = m / 2;
        let bits = h.trailing_zeros();
        let e = |a: f64| (a.cos() as f32, a.sin() as f32);
        Self {
            m,
            giro: (0..h).map(|n| e(-PI * (8 * n + 1) as f64 / (8 * m) as f64)).collect(),
            giros: (0..h).map(|k| e(-2.0 * PI * k as f64 / h as f64)).collect(),
            inverso: (0..h as u32).map(|i| i.reverse_bits() >> (32 - bits)).collect(),
            plegado: vec![0.0; m],
            z: vec![(0.0, 0.0); h],
        }
    }

    /// `x` y `ventana`: 2m valores. Un seno de amplitud 1 da cerca de 1
    pub(crate) fn pasar(&mut self, x: &[f32], ventana: &[f32], salida: &mut Vec<f32>) {
        let (m, h) = (self.m, self.m / 2);
        let (x, w) = (&x[..2 * m], &ventana[..2 * m]);
        for n in 0..h {
            self.plegado[n] = -x[3 * h - 1 - n] * w[3 * h - 1 - n] - x[3 * h + n] * w[3 * h + n];
            self.plegado[h + n] = x[n] * w[n] - x[m - 1 - n] * w[m - 1 - n];
        }
        for (n, (&j, g)) in self.inverso.iter().zip(&self.giro).enumerate() {
            let (a, b) = (self.plegado[2 * n], self.plegado[m - 1 - 2 * n]);
            self.z[j as usize] = (a * g.0 - b * g.1, a * g.1 + b * g.0);
        }
        mariposas(&mut self.z, &self.giros, h);
        let escala = 2.0 / m as f32;
        salida.clear();
        salida.resize(m, 0.0);
        for (k, (z, g)) in self.z.iter().zip(&self.giro).enumerate() {
            salida[2 * k] = (z.0 * g.0 - z.1 * g.1) * escala;
            salida[m - 1 - 2 * k] = -(z.0 * g.1 + z.1 * g.0) * escala;
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn es_la_misma_que_la_definicion() {
        let n = 64;
        let x: Vec<f32> = (0..n).map(|i| ((i * i * 7 + 3 * i) % 23) as f32 / 23.0 - 0.4).collect();
        let mut m = Vec::new();
        Fft::nueva(n).magnitudes(&x, &mut m);
        assert_eq!(m.len(), n / 2 + 1);
        for (k, dado) in m.iter().enumerate() {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, v) in x.iter().enumerate() {
                let w = 0.5 - 0.5 * (2.0 * PI * i as f64 / n as f64).cos();
                let (s, c) = (-2.0 * PI * (i * k) as f64 / n as f64).sin_cos();
                re += *v as f64 * w * c;
                im += *v as f64 * w * s;
            }
            let bien = re.hypot(im) * 4.0 / n as f64;
            assert!((*dado as f64 - bien).abs() < 1e-5, "{k}: {dado} en lugar de {bien}");
        }
    }

    #[test]
    fn un_seno_da_su_amplitud() {
        let x: Vec<f32> = (0..1024).map(|i| 0.5 * (2.0 * PI * 37.0 * i as f64 / 1024.0).sin() as f32).collect();
        let mut m = Vec::new();
        Fft::nueva(1024).magnitudes(&x, &mut m);
        assert!((m[37] - 0.5).abs() < 1e-3 && m[60] < 1e-4);
    }

    #[test]
    fn la_mdct_es_la_de_la_definicion() {
        let m = 32;
        let x: Vec<f32> = (0..2 * m).map(|i| ((i * i * 7 + 3 * i) % 23) as f32 / 23.0 - 0.4).collect();
        let w: Vec<f32> = (0..2 * m).map(|i| (PI * (i as f64 + 0.5) / (2 * m) as f64).sin() as f32).collect();
        let mut dado = Vec::new();
        Mdct::nueva(m).pasar(&x, &w, &mut dado);
        for (k, d) in dado.iter().enumerate() {
            let suma: f64 = (0..2 * m)
                .map(|n| {
                    let a = PI / m as f64 * (n as f64 + 0.5 + m as f64 / 2.0) * (k as f64 + 0.5);
                    x[n] as f64 * w[n] as f64 * a.cos()
                })
                .sum();
            let bien = suma * 2.0 / m as f64;
            assert!((*d as f64 - bien).abs() < 1e-5, "{k}: {d} en lugar de {bien}");
        }
    }
}
