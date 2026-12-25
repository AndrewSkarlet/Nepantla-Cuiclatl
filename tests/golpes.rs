//! Dónde caen los golpes, con canciones hechas aquí mismo: bombo en cada golpe y algo más suave en medio.

use nepantla_cuiclatl::{golpes, BuscaGolpes};
use std::f64::consts::TAU;

/// El golpe `n` cae en `cuando(n)` segundos
fn cancion(frecuencia: u32, segundos: f64, cuando: impl Fn(f64) -> f64) -> Vec<f32> {
    let f = frecuencia as f64;
    let mut x: Vec<f32> =
        (0..(f * segundos) as usize).map(|i| 0.05 * (TAU * 220.0 * i as f64 / f).sin() as f32).collect();
    let mut azar = 1u32;
    for n in 0.. {
        let t = cuando(n as f64 / 2.0);
        if t >= segundos {
            break;
        }
        let fuerza = if n % 2 == 0 { 0.6 } else { 0.1 };
        let desde = (t * f).ceil() as usize;
        for (i, v) in x[desde..].iter_mut().take((0.15 * f) as usize).enumerate() {
            let s = (desde + i) as f64 / f - t;
            azar = azar.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let chasquido = (azar as f64 / u32::MAX as f64 - 0.5) * (-s * 200.0).exp();
            *v += (fuerza * ((TAU * 60.0 * s).cos() * (-s * 25.0).exp() + chasquido)) as f32;
        }
    }
    x
}

/// Cuánto se equivoca en el primer golpe y en el del segundo `fin`
fn error(g: nepantla_cuiclatl::Golpes, primero: f64, cada: f64, fin: f64) -> f64 {
    let de = |t: f64| {
        let real = primero + ((t - primero) / cada).round() * cada;
        let d = g.falta(real);
        d.min(g.cada - d)
    };
    de(0.0).max(de(fin))
}

#[test]
fn acierta_al_principio_y_al_final() {
    for (f, bpm, primero) in
        [(8_000, 90.0, 0.41), (22_050, 174.0, 0.2), (44_100, 128.0, 0.013), (48_000, 97.31, 0.5), (192_000, 120.0, 0.3)]
    {
        let cada = 60.0 / bpm;
        let x = cancion(f, 60.0, |n| primero + n * cada);
        // El que llega, redondeado como en una etiqueta
        let d = golpes(&x, f, bpm * 1.004).unwrap();
        let e = error(d.valor, primero, cada, 60.0);
        assert!(e < 0.008, "{f} Hz, {bpm} BPM: {:.1} ms, {d:?}", e * 1e3);
        assert!(d.confianza > 0.85 && (d.valor.bpm() / bpm - 1.0).abs() < 1e-4, "{f} Hz: {d:?}");
    }
}

#[test]
fn en_una_cancion_larga_no_se_corre() {
    let (primero, cada) = (0.123, 60.0 / 103.7);
    let x = cancion(11_025, 1_100.0, |n| primero + n * cada);
    let d = golpes(&x, 11_025, 103.7).unwrap();
    assert!(error(d.valor, primero, cada, 1_100.0) < 0.008, "{d:?}");
}

#[test]
fn si_el_tempo_se_mueve_lo_dice() {
    let x = cancion(22_050, 90.0, |n| 0.2 + n * 0.5 + 0.25 * (n / 15.0).sin());
    let d = golpes(&x, 22_050, 120.0);
    assert!(d.map_or(true, |d| d.confianza < 0.6), "{d:?}");
}

#[test]
fn da_igual_en_que_trozos_llegue() {
    let x = cancion(44_100, 20.0, |n| 0.1 + n * 0.5);
    let bien = golpes(&x, 44_100, 120.0);
    for largo in [1, 441, 100_003] {
        let mut b = BuscaGolpes::nuevo(44_100).unwrap();
        x.chunks(largo).for_each(|t| b.agregar(t));
        assert_eq!(b.terminar(120.0), bien);
    }
}

#[test]
fn sin_golpes_no_se_inventan() {
    for x in [vec![], vec![0.0; 441_000], vec![f32::NAN; 441_000], vec![1.0; 100]] {
        assert_eq!(golpes(&x, 44_100, 120.0), None);
    }
    let x = cancion(8_000, 12.0, |n| n * 0.5);
    for bpm in [0.0, -120.0, f64::NAN, f64::INFINITY, 1e9] {
        assert_eq!(golpes(&x, 8_000, bpm), None, "{bpm}");
    }
    assert!(BuscaGolpes::nuevo(0).is_none());
    let mut azar = 3u32;
    let ruido: Vec<f32> = (0..22_050 * 60)
        .map(|_| {
            azar = azar.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (azar >> 8) as f32 / 8_388_608.0 - 1.0
        })
        .collect();
    assert!(golpes(&ruido, 22_050, 120.0).map_or(true, |d| d.confianza < 0.3));
}

/// Igual que `cancion`, pero hasta el segundo `calla` solo queda el tono, y sube desde el silencio
fn con_entrada(calla: f64, segundos: f64, cuando: impl Fn(f64) -> f64) -> Vec<f32> {
    let f = 22_050.0;
    let mut x = cancion(22_050, segundos, cuando);
    for (i, v) in x[..(calla * f) as usize].iter_mut().enumerate() {
        let t = i as f64 / f;
        *v = (0.1 * (t / calla).powi(2) * (TAU * 330.0 * t).sin()) as f32;
    }
    x
}

#[test]
fn dice_en_que_segundo_entra_el_ritmo() {
    let (primero, cada) = (0.2, 60.0 / 128.0);
    for calla in [0.0, 6.0, 18.0, 45.0] {
        let x = con_entrada(calla, 90.0, |n| primero + n * cada);
        let d = golpes(&x, 22_050, 128.0).unwrap();
        let real = primero + ((calla - primero) / cada).ceil() * cada;
        assert!((d.valor.entra - real).abs() < 0.02, "calla {calla}: {real} y {d:?}");
        // La rejilla se cuenta hacia atrás hasta el principio, y una entrada tranquila no la hace dudosa
        assert!(d.valor.primero < cada && d.confianza > 0.85, "calla {calla}: {d:?}");
    }
}

#[test]
fn una_parte_a_otro_tempo_si_quita_confianza() {
    // Como un remate más rápido: 75 segundos a 95 BPM y 25 a 97
    let (a, b) = (60.0 / 95.0, 60.0 / 97.0);
    let x = cancion(22_050, 100.0, |n| if n * a < 75.0 { n * a } else { 75.0 + (n - (75.0 / a).ceil()) * b });
    let d = golpes(&x, 22_050, 95.0);
    assert!(d.map_or(true, |d| d.confianza < 0.6), "{d:?}");
}
