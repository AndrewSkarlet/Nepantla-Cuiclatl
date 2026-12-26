//! Canciones generadas aquí mismo, de tempo y tonalidad conocidos. No dicen qué tan bien va con música de verdad.

use nepantla_cuiclatl::{analizar, Analisis, Analizador, Tonalidad};
use std::f64::consts::TAU;

/// Bombo, caja, platillo, bajo y acordes: I–V–vi–IV en mayor, i–iv–v–i en menor
fn cancion(frecuencia: u32, segundos: f64, bpm: f64, t: Tonalidad, centesimas: f64) -> Vec<f32> {
    let f = frecuencia as f64;
    let golpe = 60.0 / bpm;
    let hz = |n: f64| 440.0 * 2f64.powf((n - 69.0 + centesimas / 100.0) / 12.0);
    let grados: [(i32, i32); 4] =
        if t.menor { [(0, 3), (5, 3), (7, 3), (0, 3)] } else { [(0, 4), (7, 4), (9, 3), (5, 4)] };
    let mut azar = 1u32;
    (0..(f * segundos) as usize)
        .map(|i| {
            let s = i as f64 / f;
            let nota = |n: i32| {
                let fase = TAU * hz(n as f64) * s;
                fase.sin() + 0.4 * (2.0 * fase).sin() + 0.2 * (3.0 * fase).sin()
            };
            let pulso = s / golpe;
            let (raiz, tercera) = grados[(pulso / 4.0) as usize % 4];
            let raiz = 48 + (t.tonica as i32 + raiz) % 12;
            let acorde = nota(raiz + 12) + nota(raiz + 12 + tercera) + nota(raiz + 19);
            azar = azar.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let ruido = azar as f64 / u32::MAX as f64 * 2.0 - 1.0;
            let desde = |fraccion: f64| (pulso + fraccion).fract() * golpe;
            let bombo = (-desde(0.0) * 18.0).exp() * (TAU * 55.0 * desde(0.0)).sin();
            let caja = if pulso as usize % 2 == 1 { (-desde(0.0) * 25.0).exp() * ruido } else { 0.0 };
            let platillo = (-desde(0.5) * 40.0).exp() * ruido;
            (0.4 * bombo + 0.2 * caja + 0.1 * platillo + 0.06 * acorde + 0.12 * nota(raiz - 12)) as f32
        })
        .collect()
}

fn comprobar(a: &Analisis, bpm: f64, t: Tonalidad, que: &str) {
    let b = a.bpm.unwrap_or_else(|| panic!("{que}: sin BPM"));
    assert!((b.valor / bpm - 1.0).abs() < 0.003, "{que}: {} BPM en lugar de {bpm}", b.valor);
    let d = a.tonalidad.unwrap_or_else(|| panic!("{que}: sin tonalidad"));
    assert_eq!(d.valor, t, "{que}: {} en lugar de {t}", d.valor);
    assert!((0.0..=1.0).contains(&b.confianza) && (0.0..=1.0).contains(&d.confianza), "{que}: {a:?}");
}

#[test]
fn las_24_tonalidades_a_distintos_tempos() {
    for (i, t) in Tonalidad::todas().enumerate() {
        let bpm = 84.0 + 3.37 * i as f64;
        comprobar(&analizar(&cancion(22_050, 30.0, bpm, t, 0.0), 22_050), bpm, t, &format!("{t} a {bpm}"));
    }
}

#[test]
fn da_lo_mismo_a_cualquier_frecuencia_de_muestreo() {
    let t = Tonalidad { tonica: 9, menor: true };
    for f in [8_000, 11_025, 32_000, 44_100, 48_000, 88_200, 96_000, 192_000] {
        comprobar(&analizar(&cancion(f, 24.0, 97.3, t, 0.0), f), 97.3, t, &format!("{f} Hz"));
    }
}

#[test]
fn nota_la_afinacion_y_no_se_confunde() {
    let t = Tonalidad { tonica: 4, menor: false };
    // -31,8 es La = 432 Hz
    for c in [-40.0, -31.8, 0.0, 25.0, 40.0] {
        let a = analizar(&cancion(44_100, 24.0, 120.0, t, c), 44_100);
        comprobar(&a, 120.0, t, &format!("{c} centésimas"));
        assert!((a.afinacion.unwrap() - c).abs() < 4.0, "{:?} en lugar de {c}", a.afinacion);
    }
}

#[test]
fn da_igual_en_que_trozos_llegue() {
    let x = cancion(44_100, 15.0, 128.0, Tonalidad { tonica: 2, menor: true }, 0.0);
    let bien = analizar(&x, 44_100);
    for largo in [1, 441, 4_096, 100_003] {
        let mut a = Analizador::nuevo(44_100).unwrap();
        x.chunks(largo).for_each(|t| a.agregar(t));
        assert_eq!(a.terminar(), bien, "de {largo} en {largo}");
    }
}

#[test]
fn lo_que_no_se_sabe_es_none() {
    let t = Tonalidad { tonica: 0, menor: false };
    assert_eq!(analizar(&[], 44_100), Analisis::default());
    assert_eq!(analizar(&vec![0.0; 44_100 * 20], 44_100), Analisis::default());
    assert_eq!(analizar(&vec![f32::NAN; 44_100 * 20], 44_100), Analisis::default());
    assert_eq!(analizar(&cancion(44_100, 9.0, 120.0, t, 0.0), 44_100), Analisis::default());
    for f in [0, 1, 7_999, u32::MAX] {
        assert!(Analizador::nuevo(f).is_none() && analizar(&[0.1; 100], f) == Analisis::default(), "{f} Hz");
    }
}

#[test]
fn la_basura_no_lo_tira() {
    let mut azar = 7u32;
    for vuelta in 0..12 {
        let x: Vec<f32> = (0..8_000 * 12)
            .map(|i| {
                azar = azar.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                match vuelta % 4 {
                    0 => f32::from_bits(azar),
                    1 => (azar >> 8) as f32 / 8_388_608.0 - 1.0,
                    2 if i % 997 == 0 => f32::INFINITY,
                    2 => 1.0,
                    _ => ((i / 50) % 2) as f32 * f32::MAX,
                }
            })
            .collect();
        let a = analizar(&x, 8_000);
        let datos = [a.bpm.map(|b| b.valor), a.bpm.map(|b| b.confianza), a.tonalidad.map(|t| t.confianza), a.afinacion];
        assert!(datos.iter().flatten().all(|v| v.is_finite()), "{vuelta}: {a:?}");
        assert!(a.bpm.map_or(true, |b| (45.0..=230.0).contains(&b.valor)), "{vuelta}: {a:?}");
    }
}

#[test]
fn da_la_segunda_opcion_del_bpm() {
    let t = Tonalidad { tonica: 9, menor: true };
    // Rápida y lenta: elija la que elija, la otra es el doble o la mitad
    for bpm in [66.0, 84.0, 128.0, 172.0] {
        let a = analizar(&cancion(22_050, 30.0, bpm, t, 0.0), 22_050);
        let (b, o) = (a.bpm.unwrap().valor, a.otro_bpm.unwrap());
        assert!([b, o.valor].iter().any(|v| (v / bpm - 1.0).abs() < 0.003), "{bpm}: {a:?}");
        assert!((o.valor / b - 1.0).abs() > 0.3 && (0.0..=1.0).contains(&o.confianza_en_el_elegido), "{bpm}: {a:?}");
    }
}

#[test]
fn la_confianza_en_la_cuenta_va_aparte_de_la_del_ritmo() {
    let t = Tonalidad { tonica: 9, menor: true };
    // A 172, una canción se puede contar también a 86. El ritmo está igual de marcado en las dos
    let (dudosa, clara) = (
        analizar(&cancion(22_050, 30.0, 172.0, t, 0.0), 22_050),
        analizar(&cancion(22_050, 30.0, 120.0, t, 0.0), 22_050),
    );
    println!("{dudosa:?}\n{clara:?}");
    assert!(dudosa.bpm.unwrap().confianza > 0.7 && clara.bpm.unwrap().confianza > 0.7);
    let de = |a: &Analisis| a.otro_bpm.unwrap().confianza_en_el_elegido;
    assert!(de(&dudosa) + 0.1 < de(&clara), "{dudosa:?} {clara:?}");
}
