//! Mide la calidad de un audio que llega por la entrada, en `f32` y estéreo. Lo usa `herramientas/medir_calidad.py`:
//!
//! ```sh
//! ffmpeg -i cancion.flac -ac 2 -f f32le - | cargo run --release --example calidad 44100
//! ```
use nepantla_cuiclatl::BuscaCalidad;
use std::io::Read;

fn main() {
    let frecuencia = std::env::args().nth(1).and_then(|f| f.parse().ok()).expect("falta la frecuencia de muestreo");
    let mut bytes = Vec::new();
    std::io::stdin().read_to_end(&mut bytes).expect("no se pudo leer la entrada");
    let x: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let t = std::time::Instant::now();
    let mut b = BuscaCalidad::nuevo(frecuencia, 2, true).expect("frecuencia que no se acepta");
    for trozo in x.chunks(8_192) {
        b.agregar(trozo);
    }
    let antes = t.elapsed().as_millis();
    match b.terminar() {
        Some(c) => {
            println!("{:?};{:?};{};{antes};{}", c.marcas, c.corte.unwrap_or(0.0), c.llega, t.elapsed().as_millis());
            if std::env::args().nth(2).is_some() {
                println!("{:.0?}", c.tonos);
                println!("{:.0?}", c.momentos);
            }
        }
        None => println!("silencio"),
    }
}
