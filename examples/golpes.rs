//! Para `herramientas/medir_golpes.py`: repite cada línea del CSV de `generar.py` y le agrega cuánto se cortó del principio,
//! el BPM y el primer golpe encontrados, y la confianza.

use nepantla_cuiclatl::{analizar, golpes};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let csv = std::env::args().nth(1).ok_or("falta el CSV")?;
    for (i, linea) in std::fs::read_to_string(csv)?.lines().enumerate() {
        let wav = std::fs::read(linea.split(',').next().unwrap_or_default())?;
        // Todas empiezan en un golpe: sin cortarlas, contestar siempre 0 estaría bien
        let corte = i * 7_919 % 100_000;
        let muestras = wav.get(44..).ok_or("WAV cortado")?.chunks_exact(2).skip(corte);
        let x: Vec<f32> = muestras.map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32_768.0).collect();
        let g = analizar(&x, 44_100).bpm.and_then(|b| golpes(&x, 44_100, b.valor));
        let (bpm, primero, confianza) = g.map_or((1.0, 0.0, 0.0), |g| (g.valor.bpm(), g.valor.primero, g.confianza));
        println!("{linea},{:.6},{bpm:.6},{primero:.6},{confianza:.3}", corte as f64 / 44_100.0);
    }
    Ok(())
}
