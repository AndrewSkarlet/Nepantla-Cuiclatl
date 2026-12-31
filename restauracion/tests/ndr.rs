//! Con sonidos hechos aquí, que se sabe cómo deben salir

use nepantla_restauracion::{Escucha, Perfil, Sonoridad};

const FS: u32 = 44_100;

fn oir(x: &[f64], fs: u32, canales: usize) -> Option<Perfil> {
    let mut e = Escucha::nueva(fs, canales).unwrap();
    e.agregar(x);
    e.terminar()
}

fn seno(hz: f64, volumen: f64, fs: u32, segundos: f64) -> Vec<f64> {
    let n = (fs as f64 * segundos) as usize;
    (0..n).flat_map(|i| [volumen * (std::f64::consts::TAU * hz * i as f64 / fs as f64).sin(); 2]).collect()
}

/// Un acorde suave con un golpe de tambor cada medio segundo
fn musica(segundos: f64) -> Vec<f64> {
    let mut azar = 1u32;
    (0..(FS as f64 * segundos) as usize)
        .flat_map(|i| {
            let t = i as f64 / FS as f64;
            let acorde: f64 = [220.0, 277.2, 329.6].iter().map(|f| (std::f64::consts::TAU * f * t).sin()).sum();
            azar = azar.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let ruido = azar as f64 / u32::MAX as f64 * 2.0 - 1.0;
            // No todos los golpes son iguales, como en la música: si no, llegarían al mismo tope sin limitador
            let fuerza = 0.5 + 0.1 * ((t * 2.0).floor() * 2.4).sin();
            let golpe =
                (-(t % 0.5) * 30.0).exp() * (0.6 * (std::f64::consts::TAU * 80.0 * (t % 0.5)).sin() + 0.4 * ruido);
            [0.03 * acorde + fuerza * golpe, 0.028 * acorde + fuerza * golpe]
        })
        .collect()
}

/// Limitador sencillo: baja de golpe y suelta en 80 ms
fn limitar(x: &[f64], db: f64) -> Vec<f64> {
    let g = 10f64.powf(db / 20.0);
    let mut k = 1.0f64;
    let suelta = 1.0 - (-1.0 / (0.08 * FS as f64)).exp();
    x.chunks_exact(2)
        .flat_map(|f| {
            let p = f[0].abs().max(f[1].abs()) * g;
            k = (k + suelta * (1.0 - k)).min(0.98 / p.max(1e-9));
            [f[0] * g * k, f[1] * g * k]
        })
        .collect()
}

#[test]
fn un_seno_da_3_01() {
    for fs in [44_100, 96_000] {
        let m = oir(&seno(1_000.0, 0.5, fs, 10.0), fs, 2).unwrap().medida;
        assert!((m.par - 3.01).abs() < 0.01 && (m.par_tipico - 3.01).abs() < 0.01, "{m:?}");
        assert_eq!(m.partes.len(), 3);
    }
}

#[test]
fn mas_aplastada_da_menos_par() {
    let x = musica(12.0);
    let par: Vec<f64> = [0.0, 6.0, 10.0, 14.0, 18.0]
        .iter()
        .map(|db| oir(&limitar(&x, *db), FS, 2).unwrap().medida.par_tipico)
        .collect();
    assert!(par.windows(2).all(|p| p[1] <= p[0] + 0.01) && par[4] < par[0] - 3.0, "{par:?}");
}

#[test]
fn lo_que_no_esta_limitado_sale_identico() {
    let x = musica(12.0);
    let p = oir(&x, FS, 2).unwrap();
    assert!(!p.cambia(), "{:?}", p.medida.pegado);
    let mut y = x.clone();
    p.aplicar(0, 1.0, p.espacio(1.0), &mut y);
    assert!(x.iter().zip(&y).all(|(a, b)| a.to_bits() == b.to_bits()));
}

#[test]
fn lo_limitado_recupera_golpe_y_cabe() {
    let x = limitar(&musica(12.0), 14.0);
    let p = oir(&x, FS, 2).unwrap();
    assert!(p.cambia());
    assert!((0.5..=6.0).contains(&p.maximo()), "{}", p.maximo());
    for cantidad in [0.3, 1.0] {
        let mut y = x.clone();
        p.aplicar(0, cantidad, p.espacio(cantidad), &mut y);
        assert!(y.iter().all(|y| y.abs() <= 1.0 + 1e-6));
        assert!(oir(&y, FS, 2).unwrap().medida.par > p.medida.par);
    }
    // Con la cantidad en 0, ni un bit
    let mut y = x.clone();
    p.aplicar(0, 0.0, p.espacio(0.0), &mut y);
    assert_eq!(p.espacio(0.0), 0.0);
    assert_eq!(x, y);
}

#[test]
fn por_trozos_o_saltando_da_lo_mismo() {
    let x = limitar(&musica(8.0), 12.0);
    let mut e = Escucha::nueva(FS, 2).unwrap();
    x.chunks(2 * 777).for_each(|t| e.agregar(t));
    let p = e.terminar().unwrap();
    assert_eq!(Some(&p), oir(&x, FS, 2).as_ref());
    let (mut entera, mut partes) = (x.clone(), x.clone());
    p.aplicar(0, 0.8, -3.0, &mut entera);
    for (i, t) in partes.chunks_mut(2 * 1_234).enumerate() {
        p.aplicar(i as u64 * 1_234, 0.8, -3.0, t);
    }
    assert_eq!(entera, partes);
}

#[test]
fn el_volumen_no_cambia_lo_que_se_estima() {
    let x = limitar(&musica(8.0), 12.0);
    let baja: Vec<f64> = x.iter().map(|x| x * 0.25).collect();
    let (a, b) = (oir(&x, FS, 2).unwrap(), oir(&baja, FS, 2).unwrap());
    assert!((a.maximo() - b.maximo()).abs() < 0.01, "{} {}", a.maximo(), b.maximo());
}

#[test]
fn la_sonoridad_es_la_de_la_norma() {
    // BS.1770: un seno de 997 Hz a tope en un solo canal da -3,01
    for fs in [44_100, 48_000, 96_000] {
        let x: Vec<f64> = seno(997.0, 1.0, fs, 5.0).chunks_exact(2).flat_map(|f| [f[0], 0.0]).collect();
        let mut s = Sonoridad::nueva(fs, 2).unwrap();
        s.agregar(&x);
        let l = s.terminar().unwrap();
        assert!((l + 3.01).abs() < 0.03, "{fs}: {l}");
    }
}

#[test]
fn nada_de_esto_lo_tira() {
    assert!(Escucha::nueva(0, 2).is_none() && Escucha::nueva(FS, 0).is_none() && Sonoridad::nueva(1, 1).is_none());
    assert!(oir(&[], FS, 2).is_none());
    assert!(oir(&vec![0.0; 100_000], FS, 2).is_none());
    let raros = [f64::NAN, f64::INFINITY, -f64::INFINITY, 1e300, -1.0, 0.0, 1e-310];
    for (fs, canales, largo) in [(8_000, 1, 1), (8_000, 6, 50_000), (768_000, 2, 500_000), (FS, 2, 3), (FS, 1, 100_001)]
    {
        let x: Vec<f64> = (0..largo).map(|i| raros[i * i % 7]).collect();
        if let Some(p) = oir(&x, fs, canales) {
            let mut y = x.clone();
            p.aplicar(0, 1.0, p.espacio(1.0), &mut y);
            // Más allá del final tampoco
            p.aplicar(u64::MAX - 5, 2.0, 0.0, &mut [0.5; 4]);
            p.aplicar(1 << 40, f64::NAN, 0.0, &mut [0.5; 5]);
        }
    }
    // Todo a tope: lo más limitado que puede haber
    let p = oir(&vec![1.0; 200_000], FS, 2).unwrap();
    assert!(p.maximo().is_finite() && p.espacio(1.0) >= -6.0);
}
