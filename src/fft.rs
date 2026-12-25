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
        let mut largo = 2;
        while largo <= m {
            let (mitad, salto) = (largo / 2, self.n / largo);
            for grupo in self.z.chunks_exact_mut(largo) {
                let (a, b) = grupo.split_at_mut(mitad);
                for (k, (p, q)) in a.iter_mut().zip(b).enumerate() {
                    let (c, s) = self.giros[k * salto];
                    let t = (q.0 * c - q.1 * s, q.0 * s + q.1 * c);
                    *q = (p.0 - t.0, p.1 - t.1);
                    *p = (p.0 + t.0, p.1 + t.1);
                }
            }
            largo *= 2;
        }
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
}
