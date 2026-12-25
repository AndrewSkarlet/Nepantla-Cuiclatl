//! Lo que no tiene ritmo da poca confianza, y lo que sí lo tiene, bastante: Nepantla descarta por debajo de 0,3.

use nepantla_cuiclatl::analizar;

fn azar(semilla: &mut u32) -> f32 {
    *semilla = semilla.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*semilla >> 8) as f32 / 8_388_608.0 - 1.0
}

#[test]
fn el_ruido_no_tiene_ritmo() {
    for vuelta in 1..=4 {
        let mut s = vuelta;
        let x: Vec<f32> = (0..22_050 * 60).map(|_| 0.2 * azar(&mut s)).collect();
        let b = analizar(&x, 22_050).bpm;
        assert!(b.map_or(true, |b| b.confianza < 0.3), "ruido {vuelta}: {b:?}");
    }
}

#[test]
fn unos_golpes_suaves_sobre_ruido_se_notan() {
    let mut s = 5;
    let x: Vec<f32> = (0..22_050 * 60)
        .map(|i| {
            let t = i as f32 / 22_050.0;
            azar(&mut s) * (0.03 + 0.08 * (-(t % 0.5) * 30.0).exp())
        })
        .collect();
    let b = analizar(&x, 22_050).bpm.unwrap();
    assert!((b.valor - 120.0).abs() < 0.5 && b.confianza > 0.3, "{b:?}");
}
