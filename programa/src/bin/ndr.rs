//! Para oír el experimento NDR: escribe dos copias de cada canción al mismo volumen, la de antes y la de la dinámica estimada.

use nepantla_restauracion::{Escucha, Perfil, Sonoridad};
use std::error::Error;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as ErrorSym;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::TrackType;
use symphonia::core::io::MediaSourceStream;

const AYUDA: &str = "\
Experimento: le devuelve la dinámica a una canción que se aplastó para que sonara más fuerte. No cambia tus archivos ni usa
internet. Es una estimación: no recupera la mezcla original.

  ndr [opciones] <canción>...

  --medir          Solo dice qué tan aplastada está, sin escribir nada
  --cantidad <n>   De 0 a 100, cuánto de lo estimado se devuelve. De fábrica, 100

Deja en esta carpeta «… (antes).wav» y «… (NDR).wav», las dos al mismo volumen: si una sonara más fuerte, parecería mejor.

PAR es cuánto sobresalen los picos sobre el promedio, en dB: menos es más aplastada. «Al tope» dice cada cuánto los picos
llegan al límite.";

/// Errores seguidos de decodificación antes de rendirse
const ERRORES: u32 = 100;
/// Muestras de cada trozo: par, para no partir un frame estéreo
const TROZO: usize = 1 << 16;

struct Audio {
    /// En estéreo o en mono, entrelazado
    muestras: Vec<f32>,
    frecuencia: u32,
    canales: usize,
}

fn main() -> ExitCode {
    let (mut solo_medir, mut cantidad, mut rutas) = (false, 1.0, Vec::new());
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--medir") => solo_medir = true,
            Some("--cantidad") => {
                let n = args.next().and_then(|n| n.to_str()?.parse::<f64>().ok()).filter(|n| (0.0..=100.0).contains(n));
                let Some(n) = n else {
                    eprintln!("--cantidad va de 0 a 100");
                    return ExitCode::from(2);
                };
                cantidad = n / 100.0;
            }
            Some("-h" | "--help" | "--ayuda") => {
                println!("{AYUDA}");
                return ExitCode::SUCCESS;
            }
            Some(o) if o.starts_with("--") => {
                eprintln!("No conozco la opción {o}\n\n{AYUDA}");
                return ExitCode::from(2);
            }
            _ => rutas.push(PathBuf::from(a)),
        }
    }
    if rutas.is_empty() {
        eprintln!("{AYUDA}");
        return ExitCode::from(2);
    }
    let mut bien = true;
    for r in &rutas {
        let nombre = r.file_name().unwrap_or(r.as_os_str()).to_string_lossy();
        match una(r, solo_medir, cantidad) {
            Ok(l) => println!("{nombre}: {l}"),
            Err(e) => {
                eprintln!("{nombre}: {e}");
                bien = false;
            }
        }
    }
    if bien {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn una(ruta: &Path, solo_medir: bool, cantidad: f64) -> Result<String, Box<dyn Error>> {
    let a = leer(ruta)?;
    let mut e = Escucha::nueva(a.frecuencia, a.canales).ok_or("no se puede analizar a esa frecuencia")?;
    por_trozos(&a, |_, t| e.agregar(t));
    let p = e.terminar().ok_or("está en silencio")?;
    let mut l = format!("PAR {:.1} dB, al tope {:.1} %", p.medida.par_tipico, p.medida.pegado * 100.0);
    if !p.cambia() {
        return Ok(l + ". No parece limitada: se queda como está");
    }
    l += &format!(", se devuelven hasta {:.1} dB", p.maximo() * cantidad);
    if solo_medir {
        return Ok(l);
    }
    let espacio = p.espacio(cantidad);
    let sonoridad = |cantidad: f64, volumen: f64| {
        let mut s = Sonoridad::nueva(a.frecuencia, a.canales)?;
        por_trozos(&a, |desde, t| {
            p.aplicar(desde, cantidad, volumen, t);
            s.agregar(t);
        });
        s.terminar()
    };
    let corta = "es demasiado corta";
    let (antes, despues) = (sonoridad(0.0, 0.0).ok_or(corta)?, sonoridad(cantidad, espacio).ok_or(corta)?);
    let nombre = ruta.file_stem().unwrap_or_default().to_string_lossy();
    // La de antes baja al volumen de la otra, que necesita el espacio
    escribir(&format!("{nombre} (antes).wav"), &a, &p, 0.0, despues - antes)?;
    escribir(&format!("{nombre} (NDR).wav"), &a, &p, cantidad, espacio)?;
    Ok(l + &format!(". Las dos copias quedaron en {despues:.1} LUFS"))
}

/// La canción por trozos, con el frame en que empieza cada uno
fn por_trozos(a: &Audio, mut hacer: impl FnMut(u64, &mut [f64])) {
    let mut t = Vec::new();
    for (i, x) in a.muestras.chunks(TROZO).enumerate() {
        t.clear();
        t.extend(x.iter().map(|x| *x as f64));
        hacer((i * TROZO / a.canales) as u64, &mut t);
    }
}

fn leer(ruta: &Path) -> Result<Audio, Box<dyn Error>> {
    let mut pista = Hint::new();
    if let Some(x) = ruta.extension().and_then(|x| x.to_str()) {
        pista.with_extension(x);
    }
    let flujo = MediaSourceStream::new(Box::new(File::open(ruta)?), Default::default());
    let mut formato = symphonia::default::get_probe()
        .probe(&pista, flujo, Default::default(), Default::default())
        .map_err(|e| format!("formato no reconocido: {e}"))?;
    let elegida = formato.default_track(TrackType::Audio).ok_or("no tiene audio")?.clone();
    let parametros = elegida.codec_params.as_ref().and_then(|c| c.audio()).ok_or("no tiene audio")?;
    let mut decodificador = symphonia::default::get_codecs()
        .make_audio_decoder(parametros, &AudioDecoderOptions::default())
        .map_err(|e| format!("formato aún no compatible: {e}"))?;
    let mut a = Audio { muestras: Vec::new(), frecuencia: 0, canales: 0 };
    let (mut fallos, mut trozo) = (0, Vec::<f32>::new());
    // Un archivo cortado se usa hasta donde llegue
    while let Ok(Some(paquete)) = formato.next_packet() {
        if paquete.track_id != elegida.id {
            continue;
        }
        let audio = match decodificador.decode(&paquete) {
            Ok(a) => a,
            Err(ErrorSym::DecodeError(_)) if fallos < ERRORES => {
                fallos += 1;
                continue;
            }
            Err(_) => break,
        };
        fallos = 0;
        let (frecuencia, canales) = (audio.spec().rate(), audio.num_planes());
        if a.canales == 0 {
            if !(1..=2).contains(&canales) {
                return Err(format!("tiene {canales} canales, y solo se prueba en mono y estéreo").into());
            }
            (a.frecuencia, a.canales) = (frecuencia, canales);
        }
        if (a.frecuencia, a.canales) != (frecuencia, canales) {
            break;
        }
        audio.copy_to_vec_interleaved(&mut trozo);
        a.muestras.extend(&trozo);
    }
    if a.muestras.is_empty() {
        return Err("no se pudo decodificar nada".into());
    }
    Ok(a)
}

/// WAV de 24 bits: a 16, lo que se bajó de volumen perdería detalle y la comparación no sería justa
fn escribir(nombre: &str, a: &Audio, p: &Perfil, cantidad: f64, volumen: f64) -> Result<(), Box<dyn Error>> {
    let largo = u32::try_from(a.muestras.len() * 3).ok().filter(|n| *n < u32::MAX - 37).ok_or("es demasiado larga")?;
    // `create_new`: nunca encima de un archivo que ya esté
    let archivo = File::create_new(nombre).map_err(|e| format!("no se pudo escribir «{nombre}»: {e}"))?;
    let (canales, frame) = (a.canales as u16, a.canales as u16 * 3);
    let mut w = BufWriter::new(archivo);
    w.write_all(b"RIFF")?;
    // Un número impar de bytes lleva uno de relleno
    w.write_all(&(largo + largo % 2 + 36).to_le_bytes())?;
    w.write_all(b"WAVEfmt \x10\0\0\0\x01\0")?;
    w.write_all(&canales.to_le_bytes())?;
    w.write_all(&a.frecuencia.to_le_bytes())?;
    w.write_all(&(a.frecuencia * frame as u32).to_le_bytes())?;
    w.write_all(&frame.to_le_bytes())?;
    w.write_all(b"\x18\0data")?;
    w.write_all(&largo.to_le_bytes())?;
    let mut fallo = Ok(());
    por_trozos(a, |desde, t| {
        p.aplicar(desde, cantidad, volumen, t);
        for x in t {
            let x = if x.is_finite() { (x.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32 } else { 0 };
            if fallo.is_ok() {
                fallo = w.write_all(&x.to_le_bytes()[..3]);
            }
        }
    });
    fallo?;
    w.write_all(&[0][..(largo % 2) as usize])?;
    w.flush()?;
    Ok(())
}
