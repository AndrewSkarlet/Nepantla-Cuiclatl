//! Estima cuánto bajó cada tramo el limitador. El archivo no lo dice, pero deja huellas: los picos se amontonan en el mismo
//! tope, y lo que ya sonaba (un bajo, un acorde) se hunde justo cuando entra un golpe.
//!
//! Eso lo aprendió una red pequeña (`herramientas/ajustar_ndr.py`) con canciones generadas, comparando el antes y el después. Ve
//! 0,6 s para cada lado, porque un limitador tarda en soltar.

use crate::oido::{Tramo, BANDAS, TRAMO_S};
use crate::par::{self, Medida};
use crate::TOPE_DB;

/// Con menos picos pegados al tope, la canción no parece limitada y no se toca. Medido con 480 generadas sin comprimir: la que
/// más tuvo llegó a 0,0028
const PEGADO_MINIMO: f64 = 0.004;

/// El pico, el nivel, las bandas, y qué tan pegada al tope está la canción entera
const ENTRADA: usize = BANDAS + 3;
const CANALES: usize = 16;
/// Cada capa mira más lejos que la anterior, en tramos
const LEJOS: [usize; 7] = [1, 2, 4, 8, 16, 32, 64];
/// Lo que alcanza a ver toda la red hacia cada lado
const ALCANCE: usize = 128;
/// De cuánto en cuánto se calcula, para que un disco de dos horas no pida más memoria que una canción
const BLOQUE: usize = 4_096;

const PESOS: usize = CANALES * (3 * ENTRADA + 1) + LEJOS.len() * CANALES * (3 * CANALES + 1) + CANALES + 1;
/// `f32`, del byte menos al más importante, capa por capa: los pesos y luego lo que se suma
static BYTES: &[u8; PESOS * 4] = include_bytes!("pesos.bin");

const _: () = assert!(TRAMO_S == 0.005, "la red se ajustó con tramos de 5 ms");

struct Capa {
    entran: usize,
    lejos: usize,
    /// Por canal que sale, por canal que entra, y las tres posiciones
    pesos: Vec<f32>,
    suma: Vec<f32>,
}

impl Capa {
    /// Suma a `sale` lo que da la capa, ya sin lo negativo. Los dos van por canal, y cada canal seguido
    fn pasar(&self, entra: &[f32], n: usize, sale: &mut [f32], z: &mut Vec<f32>) {
        for (c, sale) in sale.chunks_exact_mut(n).enumerate() {
            z.clear();
            z.resize(n, self.suma[c]);
            for (e, entra) in entra.chunks_exact(n).enumerate() {
                let w = &self.pesos[(c * self.entran + e) * 3..][..3];
                let k = self.lejos.min(n);
                z[k..].iter_mut().zip(entra).for_each(|(z, x)| *z += w[0] * x);
                z.iter_mut().zip(entra).for_each(|(z, x)| *z += w[1] * x);
                z.iter_mut().zip(&entra[k..]).for_each(|(z, x)| *z += w[2] * x);
            }
            sale.iter_mut().zip(&*z).for_each(|(s, z)| *s += z.max(0.0));
        }
    }
}

struct Red {
    entrada: Capa,
    capas: Vec<Capa>,
    salida: Vec<f32>,
}

impl Red {
    fn nueva() -> Self {
        let mut p = BYTES.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let mut capa = |entran: usize, lejos: usize| Capa {
            entran,
            lejos,
            pesos: p.by_ref().take(CANALES * entran * 3).collect(),
            suma: p.by_ref().take(CANALES).collect(),
        };
        let entrada = capa(ENTRADA, 1);
        let capas = LEJOS.iter().map(|l| capa(CANALES, *l)).collect();
        Self { entrada, capas, salida: p.collect() }
    }

    fn pasar(&self, entra: &[f32], n: usize) -> Vec<f32> {
        let mut z = Vec::new();
        let mut x = vec![0.0; CANALES * n];
        self.entrada.pasar(entra, n, &mut x, &mut z);
        for c in &self.capas {
            let antes = x.clone();
            c.pasar(&antes, n, &mut x, &mut z);
        }
        let mut y = vec![self.salida[CANALES]; n];
        for (x, w) in x.chunks_exact(n).zip(&self.salida) {
            y.iter_mut().zip(x).for_each(|(y, x)| *y += w * x);
        }
        // Lo que se devuelve nunca es negativo, y así baja a 0 poco a poco
        y.iter_mut().for_each(|y| *y = 2.0 * (y.max(0.0) + (-y.abs()).exp().ln_1p()));
        y
    }
}

/// dB por devolver en cada tramo. Vacío = no parece limitada, y no se toca
pub fn devolver(t: &[Tramo], m: &Medida) -> Vec<f32> {
    if m.pegado < PEGADO_MINIMO {
        return Vec::new();
    }
    let red = Red::nueva();
    let tope = par::tope(t);
    let mut todo = Vec::with_capacity(t.len());
    let mut entra = Vec::new();
    for desde in (0..t.len()).step_by(BLOQUE) {
        let hasta = (desde + BLOQUE).min(t.len());
        let (a, b) = (desde.saturating_sub(ALCANCE), (hasta + ALCANCE).min(t.len()));
        entra.clear();
        // Todo va contra el tope de la canción: subirle el volumen no cambia nada
        let mut pon = |f: &dyn Fn(&Tramo) -> f32| entra.extend(t[a..b].iter().map(|t| (f(t) - tope).max(-60.0) / 10.0));
        pon(&|t| t.pico);
        pon(&|t| t.nivel);
        (0..BANDAS).for_each(|k| pon(&|t| t.bandas[k]));
        entra.resize(ENTRADA * (b - a), (m.pegado as f32 * 5.0).min(2.0));
        let y = red.pasar(&entra, b - a);
        todo.extend(y[desde - a..hasta - a].iter().map(|d| d.min(TOPE_DB as f32)));
    }
    todo
}
