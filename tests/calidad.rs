//! La revisión de calidad: el espectro, el corte de los agudos y las marcas de compresión.

use nepantla_cuiclatl::{BuscaCalidad, Calidad, Codec, Marcas, MOMENTOS, TONOS};
use std::f64::consts::PI;

const F: u32 = 44_100;

struct Azar(u32);

impl Azar {
    fn uno(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / 8_388_608.0 - 1.0
    }
}

fn medir(x: &[f32], frecuencia: u32, canales: usize) -> Option<Calidad> {
    let mut b = BuscaCalidad::nuevo(frecuencia, canales, true).unwrap();
    // En pedazos disparejos, como los entrega un decodificador
    for t in x.chunks(1_234 * canales) {
        b.agregar(t);
    }
    b.terminar()
}

fn ruido(segundos: usize, semilla: u32) -> Vec<f32> {
    let mut a = Azar(semilla);
    (0..segundos * F as usize).map(|_| 0.2 * a.uno()).collect()
}

fn a_16_bits(x: &[f32]) -> Vec<f32> {
    x.iter().map(|v| (v * 32_768.0).round() / 32_768.0).collect()
}

/// Lo que hace un códec como AAC o Vorbis: a frecuencias en bloques de 2048, redondear, y de vuelta. `corre`: con qué muestra empieza
fn comprimir(x: &[f32], paso: f64, corre: usize, ventana: impl Fn(f64) -> f64) -> Vec<f32> {
    const M: usize = 1_024;
    let w: Vec<f64> = (0..2 * M).map(|i| ventana((PI * (i as f64 + 0.5) / (2 * M) as f64).sin())).collect();
    // El coseno se repite cada 8M: con una tabla basta
    let cosenos: Vec<f64> = (0..8 * M).map(|i| (PI * i as f64 / (4 * M) as f64).cos()).collect();
    let coseno = |n: usize, k: usize| cosenos[(2 * n + 1 + M) * (2 * k + 1) % (8 * M)];
    let mut y = vec![0.0f64; x.len()];
    let mut desde = corre;
    while desde + 2 * M <= x.len() {
        let trozo: Vec<f64> = (0..2 * M).map(|n| x[desde + n] as f64 * w[n]).collect();
        for k in 0..M {
            let c: f64 = trozo.iter().enumerate().map(|(n, v)| v * coseno(n, k)).sum();
            let c = (c / paso).round() * paso;
            if c != 0.0 {
                for n in 0..2 * M {
                    y[desde + n] += c * coseno(n, k) * w[n] * 2.0 / M as f64;
                }
            }
        }
        desde += M;
    }
    y[corre + M..desde].iter().map(|v| (v / 2.0) as f32).collect()
}

#[test]
fn el_ruido_llega_hasta_arriba_y_no_tiene_marcas() {
    for semilla in [1, 2] {
        let c = medir(&a_16_bits(&ruido(30, semilla)), F, 1).unwrap();
        assert_eq!((c.marcas, c.corte), (Marcas::Ninguna, None));
        assert!(c.llega > 21_900.0, "{}", c.llega);
        // Parejo en todo el espectro
        assert!(c.tonos[4..].iter().all(|v| (v - c.tonos[20]).abs() < 1.5), "{:?}", c.tonos);
        assert_eq!(c.momentos.len(), MOMENTOS);
    }
}

#[test]
fn lo_redondeado_en_bloques_se_nota_aunque_se_corte_el_principio() {
    let x = ruido(12, 3);
    // Vorbis: seno del cuadrado del seno. AAC: el seno
    let vorbis = comprimir(&x, 8.0, 0, |s| (PI / 2.0 * s * s).sin());
    let aac = comprimir(&x, 8.0, 0, |s| s);
    assert_eq!(medir(&a_16_bits(&vorbis[777..]), F, 1).unwrap().marcas, Marcas::De(Codec::Vorbis));
    assert_eq!(medir(&a_16_bits(&aac[333..]), F, 1).unwrap().marcas, Marcas::De(Codec::Aac));
    // Sin pedir que se busquen
    let mut b = BuscaCalidad::nuevo(F, 1, false).unwrap();
    b.agregar(&aac);
    assert_eq!(b.terminar().unwrap().marcas, Marcas::SinBuscar);
}

#[test]
fn un_corte_seco_se_nota_y_una_bajada_suave_no() {
    // Suma de senos: hasta 16 kHz parejos, o cada vez más suaves
    let senos = |nivel: &dyn Fn(f64) -> f64| -> Vec<f32> {
        let mut a = Azar(9);
        let mut x = vec![0.0f64; 6 * F as usize];
        for i in 1..440 {
            let f = i as f64 * 50.0;
            let (g, fase) = (nivel(f), a.uno() as f64 * PI);
            if g > 0.0 {
                let paso = 2.0 * PI * f / F as f64;
                x.iter_mut().enumerate().for_each(|(n, v)| *v += g * (paso * n as f64 + fase).sin());
            }
        }
        a_16_bits(&x.iter().map(|v| *v as f32).collect::<Vec<_>>())
    };
    let seco = medir(&senos(&|f| if f <= 16_000.0 { 0.003 } else { 0.0 }), F, 1).unwrap();
    assert!(seco.corte.is_some_and(|c| (c - 16_000.0).abs() <= 200.0), "{:?}", seco.corte);
    assert_eq!(seco.llega, seco.corte.unwrap());
    let suave = medir(&senos(&|f| 0.02 * 10f64.powf(-f / 5_000.0)), F, 1).unwrap();
    assert_eq!(suave.corte, None);
}

#[test]
fn cada_tono_cae_en_su_parte() {
    for hz in [60.0, 440.0, 3_000.0, 12_000.0] {
        let x: Vec<f32> = (0..3 * F).map(|i| (0.5 * (2.0 * PI * hz * i as f64 / F as f64).sin()) as f32).collect();
        let c = medir(&x, F, 1).unwrap();
        let i = (0..TONOS).max_by(|a, b| c.tonos[*a].total_cmp(&c.tonos[*b])).unwrap();
        // Los primeros son más angostos que un punto del espectro
        assert!(c.tono_hz(i) - 30.0 <= hz && hz <= c.tono_hz(i + 1) + 30.0, "{hz} cayó en {i}");
        let banda = if hz < 250.0 {
            0
        } else if hz < 4_000.0 {
            1
        } else {
            2
        };
        assert!(c.momentos.iter().all(|m| (0..3).all(|b| b == banda || m[b] < m[banda] - 20.0)), "{hz}");
    }
}

#[test]
fn lo_raro_no_rompe_nada() {
    assert!(BuscaCalidad::nuevo(F, 0, true).is_none() && BuscaCalidad::nuevo(100, 2, true).is_none());
    assert!(medir(&[], F, 2).is_none());
    assert!(medir(&vec![0.0; 20 * F as usize], F, 2).is_none());
    assert!(medir(&[0.1; 501], F, 2).is_none());
    let malo: Vec<f32> = (0..20 * F as usize).map(|i| [f32::NAN, f32::INFINITY, -1e30, 0.0, 1.0][i % 5]).collect();
    for canales in [1, 2, 6] {
        let c = medir(&malo, F, canales).unwrap();
        assert!(c.tonos.iter().chain(c.momentos.iter().flatten()).all(|v| v.is_finite()));
    }
    // Muy corta para buscar marcas, y a más de 48 kHz no se buscan
    assert_eq!(medir(&ruido(3, 4), F, 1).unwrap().marcas, Marcas::SinBuscar);
    let alta = medir(&ruido(20, 5), 96_000, 2).unwrap();
    assert_eq!((alta.marcas, alta.corte), (Marcas::SinBuscar, None));
    assert!(alta.llega > 47_800.0);
}
