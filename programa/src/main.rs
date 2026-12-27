//! Dice el BPM y la tonalidad de una canción, o de todas las de una carpeta. No cambia ningún archivo ni usa internet.

use nepantla_cuiclatl::{golpes, Analisis, Analizador, Dato, Tonalidad};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as ErrorSym;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{RawValue, StandardTag};

const AYUDA: &str = "\
Dice el BPM y la tonalidad de tus canciones. No cambia los archivos ni usa internet.

  cuiclatl [opciones] <canción o carpeta>...

  --comparar   Compara con el BPM y la tonalidad que ya traen las etiquetas, y dice cuántos coinciden
  --csv        Una línea por canción, para abrirla en una hoja de cálculo
  --entera     Analiza la canción completa, y no solo los 2 minutos del centro
  --golpes     Escribe en esta carpeta una copia en WAV de cada canción, con un clic donde cree que cae cada golpe, para
               oír si acierta, y dice cuándo entra el ritmo. Sirve si el tempo es constante

La confianza va de 0 a 100. Con menos de 60, la tonalidad es dudosa. La del BPM dice qué tan marcado está el ritmo; la de la
cuenta, si contó bien. Si no, el BPM bueno suele ser el otro: el doble, la mitad, o tres por cada dos.";

const EXTENSIONES: [&str; 17] = [
    "aac", "adts", "aif", "aiff", "caf", "flac", "m4a", "m4b", "mka", "mkv", "mp1", "mp2", "mp3", "mp4", "oga", "ogg",
    "wav",
];
/// Los mismos que mira Nepantla: sin la entrada ni el final
const SEGUNDOS: u64 = 120;
/// Errores seguidos de decodificación antes de rendirse
const ERRORES: u32 = 100;

#[derive(Default)]
struct Cancion {
    analisis: Analisis,
    bpm: Option<f64>,
    tonalidad: Option<Tonalidad>,
}

fn main() -> ExitCode {
    let (mut comparar, mut csv, mut entera, mut clics, mut rutas) = (false, false, false, false, Vec::new());
    for a in std::env::args_os().skip(1) {
        match a.to_str() {
            Some("--comparar") => comparar = true,
            Some("--csv") => csv = true,
            Some("--entera") => entera = true,
            Some("--golpes") => clics = true,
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
    let mut archivos = Vec::new();
    for r in &rutas {
        // Lo que se nombra se intenta abrir, tenga la extensión que tenga
        if r.is_dir() {
            buscar(r, &mut archivos);
        } else {
            archivos.push(r.clone());
        }
    }
    if archivos.is_empty() {
        eprintln!("No encontré canciones ahí");
        return ExitCode::FAILURE;
    }

    if csv {
        println!("archivo,bpm,confianza_bpm,otro_bpm,confianza_cuenta,tonalidad,camelot,confianza_tonalidad,afinacion,bpm_etiqueta,tonalidad_etiqueta,error");
    } else {
        println!(
            "{:>6} {:>5} {:>6} {:>6}  {:<20} {:>4} {:>5}  Canción",
            "BPM", "conf.", "u otro", "cuenta", "Tonalidad", "", "conf."
        );
    }
    let mut cuenta = Cuenta::default();
    let siguiente = AtomicUsize::new(0);
    let hilos = std::thread::available_parallelism().map_or(1, |n| n.get()).min(archivos.len());
    let (envia, recibe) = mpsc::channel();
    std::thread::scope(|s| {
        for _ in 0..hilos {
            let (envia, siguiente, archivos) = (envia.clone(), &siguiente, &archivos);
            s.spawn(move || {
                loop {
                    let i = siguiente.fetch_add(1, Ordering::Relaxed);
                    let Some(a) = archivos.get(i) else { break };
                    // Un error interno en un archivo no detiene a los demás
                    let r = std::panic::catch_unwind(|| leer(a, entera, clics).map_err(|e| e.to_string()));
                    if envia.send((i, r.unwrap_or_else(|_| Err("error interno".into())))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(envia);
        // Terminan en desorden, y se escriben en el orden de la carpeta
        let (mut listas, mut toca) = (BTreeMap::new(), 0);
        for (i, r) in recibe {
            listas.insert(i, r);
            while let Some(r) = listas.remove(&toca) {
                let a = &archivos[toca];
                let l = if csv { linea_csv(a, &r) } else { linea(a, &r, comparar) };
                // Quien leía la salida la cerró: ya no hay a quién contarle
                if writeln!(std::io::stdout(), "{l}").is_err() {
                    std::process::exit(0);
                }
                cuenta.sumar(&r);
                toca += 1;
            }
        }
    });
    if comparar {
        // Con --csv, el resumen no se mezcla con los datos
        if csv {
            eprintln!("\n{}", cuenta.resumen());
        } else {
            println!("\n{}", cuenta.resumen());
        }
    }
    if cuenta.fallaron > 0 {
        eprintln!("No se pudieron analizar {} de {}", cuenta.fallaron, archivos.len());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Las canciones de una carpeta y de las que tiene dentro, en orden
fn buscar(carpeta: &Path, archivos: &mut Vec<PathBuf>) {
    let Ok(lista) = std::fs::read_dir(carpeta) else {
        eprintln!("No se pudo leer la carpeta {}", carpeta.display());
        return;
    };
    let mut lista: Vec<_> = lista.flatten().collect();
    lista.sort_by_key(|e| e.file_name());
    for e in lista {
        // `file_type` no sigue los enlaces: uno que apunte a su propia carpeta no da vueltas sin fin
        let Ok(tipo) = e.file_type() else { continue };
        let ruta = e.path();
        if tipo.is_dir() {
            buscar(&ruta, archivos);
        } else if ruta.extension().is_some_and(|x| EXTENSIONES.iter().any(|y| x.eq_ignore_ascii_case(y))) {
            archivos.push(ruta);
        }
    }
}

fn leer(ruta: &Path, entera: bool, clics: bool) -> Result<Cancion, Box<dyn Error>> {
    let mut pista = Hint::new();
    if let Some(x) = ruta.extension().and_then(|x| x.to_str()) {
        pista.with_extension(x);
    }
    let flujo = MediaSourceStream::new(Box::new(File::open(ruta)?), Default::default());
    let mut formato = symphonia::default::get_probe()
        .probe(&pista, flujo, Default::default(), Default::default())
        .map_err(|e| format!("formato no reconocido: {e}"))?;
    let mut cancion = Cancion::default();
    etiquetas(&mut *formato, &mut cancion);

    let elegida = formato.default_track(TrackType::Audio).ok_or("no tiene audio")?.clone();
    let parametros = elegida.codec_params.as_ref().and_then(|c| c.audio()).ok_or("no tiene audio")?;
    let mut decodificador = symphonia::default::get_codecs()
        .make_audio_decoder(parametros, &AudioDecoderOptions::default())
        .map_err(|e| format!("formato aún no compatible: {e}"))?;

    let mut analizador: Option<(Analizador, u32)> = None;
    let (mut tramo, mut van, mut fallos) = (0..u64::MAX, 0u64, 0);
    let (mut muestras, mut mono, mut todo) = (Vec::<f32>::new(), Vec::<f32>::new(), Vec::<f32>::new());
    // Un archivo cortado se analiza hasta donde llegue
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
        let (frecuencia, canales) = (audio.spec().rate(), audio.num_planes().max(1));
        if analizador.is_none() {
            let a = Analizador::nuevo(frecuencia).ok_or_else(|| format!("no se puede analizar a {frecuencia} Hz"))?;
            analizador = Some((a, frecuencia));
            if let Some(n) = elegida.num_frames.filter(|_| !entera) {
                let largo = SEGUNDOS * frecuencia as u64;
                let desde = n.saturating_sub(largo) / 2;
                tramo = desde..desde + largo;
            }
        }
        let Some((a, f)) = analizador.as_mut() else { break };
        if *f != frecuencia {
            break;
        }
        muestras.clear();
        audio.copy_to_vec_interleaved(&mut muestras);
        mono.clear();
        mono.extend(muestras.chunks_exact(canales).map(|c| c.iter().sum::<f32>() / canales as f32));
        if clics {
            todo.extend(&mono);
        }
        let fin = van + mono.len() as u64;
        let (i, j) = (tramo.start.clamp(van, fin) - van, tramo.end.clamp(van, fin) - van);
        a.agregar(&mono[i as usize..j as usize]);
        van = fin;
        if van >= tramo.end && !clics {
            break;
        }
    }
    // Las etiquetas del final del archivo aparecen al terminar de leerlo
    etiquetas(&mut *formato, &mut cancion);
    let (analizador, frecuencia) = analizador.ok_or("no se pudo decodificar nada")?;
    cancion.analisis = analizador.terminar();
    if cancion.analisis == Analisis::default() {
        return Err("muy corta o en silencio".into());
    }
    if clics {
        con_clics(ruta, &mut todo, frecuencia, &cancion)?;
    }
    Ok(cancion)
}

/// La canción en mono y más baja, con un clic en cada golpe
fn con_clics(ruta: &Path, mono: &mut [f32], frecuencia: u32, c: &Cancion) -> Result<(), Box<dyn Error>> {
    let bpm = c.analisis.bpm.ok_or("no se encontró el ritmo")?.valor;
    let g = golpes(mono, frecuencia, bpm).ok_or("no se encontraron los golpes")?;
    let f = frecuencia as f64;
    mono.iter_mut().for_each(|v| *v *= 0.5);
    for n in 0.. {
        let desde = (g.valor.golpe(n) * f).round() as usize;
        if desde >= mono.len() {
            break;
        }
        for (i, v) in mono[desde..].iter_mut().take((0.03 * f) as usize).enumerate() {
            let t = i as f64 / f;
            *v += 0.4 * ((-t * 150.0).exp() * (std::f64::consts::TAU * 1_500.0 * t).sin()) as f32;
        }
    }
    let nombre = format!("{} (golpes).wav", ruta.file_stem().unwrap_or_default().to_string_lossy());
    // `create_new`: nunca encima de un archivo que ya esté
    let archivo = File::create_new(&nombre).map_err(|e| format!("no se pudo escribir «{nombre}»: {e}"))?;
    let largo = u32::try_from(mono.len() * 2).ok().filter(|n| *n < u32::MAX - 36).ok_or("es demasiado larga")?;
    let mut w = BufWriter::new(archivo);
    w.write_all(b"RIFF")?;
    w.write_all(&(largo + 36).to_le_bytes())?;
    w.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x01\0")?;
    w.write_all(&frecuencia.to_le_bytes())?;
    w.write_all(&(frecuencia * 2).to_le_bytes())?;
    w.write_all(b"\x02\0\x10\0data")?;
    w.write_all(&largo.to_le_bytes())?;
    for v in mono.iter() {
        w.write_all(&((v.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes())?;
    }
    w.flush()?;
    eprintln!(
        "«{nombre}»: {:.3} BPM, el ritmo entra en el segundo {:.2}, confianza {:.0}",
        g.valor.bpm(),
        g.valor.entra,
        g.confianza * 100.0
    );
    Ok(())
}

/// El BPM y la tonalidad que ya trae el archivo
fn etiquetas(formato: &mut dyn FormatReader, c: &mut Cancion) {
    let mut m = formato.metadata();
    loop {
        if let Some(r) = m.current() {
            let todas = r.media.tags.iter().chain(r.per_track.iter().flat_map(|p| &p.metadata.tags));
            for t in todas {
                let texto = match (&t.raw.value, &t.std) {
                    (_, Some(StandardTag::InitialKey(s))) => s.to_string(),
                    (RawValue::String(s), _) => s.to_string(),
                    (v, _) => v.to_string(),
                };
                let clave = t.raw.key.to_ascii_uppercase();
                if matches!(t.std, Some(StandardTag::Bpm(_))) || ["BPM", "TEMPO"].contains(&clave.as_str()) {
                    let v = texto.trim().replace(',', ".").parse().ok();
                    c.bpm = c.bpm.or(v.filter(|v| (20.0..=400.0).contains(v)));
                } else if matches!(t.std, Some(StandardTag::InitialKey(_)))
                    || ["KEY", "INITIALKEY", "INITIAL KEY"].iter().any(|k| clave.ends_with(k))
                {
                    c.tonalidad = c.tonalidad.or_else(|| Tonalidad::de_texto(&texto));
                }
            }
        }
        if m.pop().is_none() {
            break;
        }
    }
}

fn cien<T>(d: Option<Dato<T>>) -> String {
    d.map_or(String::new(), |d| format!("{:.0}", d.confianza * 100.0))
}

fn linea(a: &Path, r: &Result<Cancion, String>, comparar: bool) -> String {
    let nombre = a.file_name().unwrap_or(a.as_os_str()).to_string_lossy();
    let c = match r {
        Ok(c) => c,
        Err(e) => {
            return format!("{:>6} {:>5} {:>6} {:>6}  {:<20} {:>4} {:>5}  {nombre}: {e}", "-", "", "", "", "-", "", "")
        }
    };
    let (b, t, otro) = (c.analisis.bpm, c.analisis.tonalidad, c.analisis.otro_bpm);
    let mut l = format!(
        "{:>6} {:>5} {:>6} {:>6}  {:<20} {:>4} {:>5}  {nombre}",
        b.map_or("-".into(), |b| format!("{:.1}", b.valor)),
        cien(b),
        otro.map_or(String::new(), |x| format!("{:.1}", x.valor)),
        otro.map_or(String::new(), |x| format!("{:.0}", x.confianza_en_el_elegido * 100.0)),
        t.map_or("-".into(), |t| t.valor.en_palabras()),
        t.map_or(String::new(), |t| t.valor.camelot()),
        cien(t),
    );
    if comparar {
        let bpm = c.bpm.map_or("sin BPM".into(), |b| format!("{b} BPM"));
        l += &format!("   [etiqueta: {bpm}, {}]", c.tonalidad.map_or("sin tonalidad".into(), |t| t.nombre()));
    }
    l
}

fn linea_csv(a: &Path, r: &Result<Cancion, String>) -> String {
    let entre = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let nada = Cancion::default();
    let (c, error) = match r {
        Ok(c) => (c, String::new()),
        Err(e) => (&nada, entre(e)),
    };
    let (b, t) = (c.analisis.bpm, c.analisis.tonalidad);
    let o = |v: Option<String>| v.unwrap_or_default();
    [
        entre(&a.to_string_lossy()),
        o(b.map(|b| format!("{:.2}", b.valor))),
        cien(b),
        o(c.analisis.otro_bpm.map(|x| format!("{:.2}", x.valor))),
        o(c.analisis.otro_bpm.map(|x| format!("{:.0}", x.confianza_en_el_elegido * 100.0))),
        o(t.map(|t| t.valor.nombre())),
        o(t.map(|t| t.valor.camelot())),
        cien(t),
        o(c.analisis.afinacion.map(|v| format!("{v:.0}"))),
        o(c.bpm.map(|v| v.to_string())),
        o(c.tonalidad.map(|t| t.nombre())),
        error,
    ]
    .join(",")
}

/// Cuántos coinciden con sus etiquetas
#[derive(Default)]
struct Cuenta {
    fallaron: usize,
    con_bpm: usize,
    bpm: usize,
    bpm_doble: usize,
    con_tonalidad: usize,
    tonalidad: usize,
    vecina: usize,
}

impl Cuenta {
    fn sumar(&mut self, r: &Result<Cancion, String>) {
        let Ok(c) = r else {
            self.fallaron += 1;
            return;
        };
        if let Some(e) = c.bpm {
            self.con_bpm += 1;
            if let Some(b) = c.analisis.bpm {
                // El 4 % es la tolerancia de siempre al medir detectores
                let cerca = |v: f64| (b.valor / v - 1.0).abs() < 0.04;
                self.bpm += cerca(e) as usize;
                self.bpm_doble += (!cerca(e) && [2.0, 0.5, 3.0, 1.0 / 3.0].iter().any(|k| cerca(e * k))) as usize;
            }
        }
        if let Some(e) = c.tonalidad {
            self.con_tonalidad += 1;
            if let Some(t) = c.analisis.tonalidad.map(|t| t.valor) {
                self.tonalidad += (t == e) as usize;
                self.vecina += (t != e && vecinas(t, e)) as usize;
            }
        }
    }

    fn resumen(&self) -> String {
        let p = |n: usize, de: usize| format!("{n} de {de} ({:.0} %)", 100.0 * n as f64 / de.max(1) as f64);
        let bpm = match self.con_bpm {
            0 => "BPM: ninguna canción lo trae en sus etiquetas".into(),
            n => format!(
                "BPM igual al de la etiqueta: {}. Otras {} dan el doble, la mitad o el triple",
                p(self.bpm, n),
                self.bpm_doble
            ),
        };
        let tono = match self.con_tonalidad {
            0 => "Tonalidad: ninguna canción la trae en sus etiquetas".into(),
            n => format!(
                "Tonalidad igual a la de la etiqueta: {}. Otras {} dan una vecina en la rueda",
                p(self.tonalidad, n),
                self.vecina
            ),
        };
        format!("{bpm}\n{tono}")
    }
}

/// Relativas, o a una quinta: se confunden porque comparten casi todas las notas
fn vecinas(a: Tonalidad, b: Tonalidad) -> bool {
    let d = (a.tonica + 12 - b.tonica) % 12;
    if a.menor == b.menor {
        d == 5 || d == 7
    } else {
        d == if a.menor { 9 } else { 3 }
    }
}
