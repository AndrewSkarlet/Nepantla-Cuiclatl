//! Para `herramientas/ajustar.py`: repite cada línea del CSV de `generar.py` y le agrega cuánto suena cada nota.

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let csv = std::env::args().nth(1).ok_or("falta el CSV")?;
    for linea in std::fs::read_to_string(csv)?.lines() {
        let wav = std::fs::read(linea.split(',').next().unwrap_or_default())?;
        // Los WAV de generar.py: mono, 16 bits, 44,1 kHz y 44 bytes de cabecera
        let muestras = wav.get(44..).ok_or("WAV cortado")?.chunks_exact(2);
        let x: Vec<f32> = muestras.map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32_768.0).collect();
        let notas = nepantla_cuiclatl::notas(&x, 44_100).unwrap_or_default();
        println!("{linea},{}", notas.concat().iter().map(|v| format!("{v:.6}")).collect::<Vec<_>>().join(" "));
    }
    Ok(())
}
