//! El banco de pruebas: aplasta canciones limpias y mide cuánto de lo aplastado se devuelve.
//!
//!     cargo run --release --example banco -- tramos <salida.f32> <canción.wav>...
//!     cargo run --release --example banco -- medir <propios|ajenos> <canción.wav>...
//!
//! «propios» son los limitadores de aquí, con los que se ajusta. «ajenos» son los de ffmpeg, que se ejecuta como programa
//! aparte y no se usa para ajustar: si no, solo se sabría deshacer lo propio. Lee los WAV de `generar.py … limpia`.

use nepantla_restauracion::Escucha;
use std::collections::VecDeque;
use std::error::Error;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

type Res<T> = Result<T, Box<dyn Error + Send + Sync>>;
const FS: u32 = 44_100;
/// El tramo de la biblioteca a 44,1 kHz, en frames
const TRAMO: usize = 221;
const PROPIOS: [&str; 6] =
    ["limpia", "limitador", "limitador fuerte", "recorte y limitador", "compresor y limitador", "compresor"];
const AJENOS: [(&str, &str); 6] = [
    ("limpia", ""),
    ("limitador", "alimiter=level_in={g}:limit=0.97:attack=5:release=50:level=0:latency=1"),
    ("limitador lento", "alimiter=level_in={g}:limit=0.97:attack=2:release=200:level=0:latency=1"),
    (
        "compresor y limitador",
        "acompressor=threshold=0.1:ratio=3:attack=15:release=120,alimiter=level_in={g}:limit=0.97:level=0:latency=1",
    ),
    (
        "saturación y limitador",
        "volume={g},asoftclip=type=tanh,alimiter=limit=0.9:attack=5:release=80:level=0:latency=1",
    ),
    (
        "tres bandas y limitador",
        "acrossover=split=200 3000[a][b][c];[a]acompressor=threshold=0.08:ratio=4:attack=20:release=150[a];\
         [b]acompressor=threshold=0.08:ratio=3:attack=10:release=100[b];[c]acompressor=threshold=0.04:ratio=3:attack=5:\
         release=60[c];[a][b][c]amix=inputs=3:normalize=0,alimiter=level_in={g}:limit=0.97:level=0:latency=1",
    ),
];

/// Separar en bandas y volver a juntar corre la fase aunque no se comprima nada: ese caso se compara con esto
const TRES_BANDAS: &str = "acrossover=split=200 3000[a][b][c];[a][b][c]amix=inputs=3:normalize=0";

fn leer(ruta: &str) -> Res<Vec<f64>> {
    let b = std::fs::read(ruta)?;
    let i = b.windows(4).position(|w| w == b"data").ok_or("sin datos")? + 8;
    Ok(b[i..].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64).collect())
}

fn a_db(x: f64) -> f64 {
    20.0 * x.max(1e-9).log10()
}
fn de_db(x: f64) -> f64 {
    10f64.powf(x / 20.0)
}

/// Con anticipación: la ganancia ya bajó cuando llega el pico
fn limitar(x: &mut [f64], antes_ms: f64, soltar_ms: f64) {
    let n = (FS as f64 * antes_ms / 1_000.0) as usize;
    let sube = 1.0 - (-1.0 / (FS as f64 * soltar_ms / 1_000.0)).exp();
    let pide: Vec<f64> = x.chunks_exact(2).map(|f| (0.97 / f[0].abs().max(f[1].abs()).max(1e-9)).min(1.0)).collect();
    let mut cola: VecDeque<usize> = VecDeque::new();
    let (mut g, mut suma) = (1.0, n as f64);
    let mut ultimas: VecDeque<f64> = vec![1.0; n].into();
    for i in 0..pide.len() + n {
        if i < pide.len() {
            while cola.back().is_some_and(|j| pide[*j] >= pide[i]) {
                cola.pop_back();
            }
            cola.push_back(i);
        }
        while cola.front().is_some_and(|j| j + n < i) {
            cola.pop_front();
        }
        let m = cola.front().map_or(1.0, |j| pide[*j]);
        g = if m < g { m } else { g + sube * (m - g) };
        suma += g - ultimas.pop_front().unwrap_or(1.0);
        ultimas.push_back(g);
        if i >= n {
            let k = (suma / n as f64).min(pide[i - n]);
            x[2 * (i - n)] *= k;
            x[2 * (i - n) + 1] *= k;
        }
    }
}

fn comprimir(x: &mut [f64], sobre: f64, razon: f64, ataque_ms: f64, soltar_ms: f64) {
    let c = |ms: f64| 1.0 - (-1.0 / (FS as f64 * ms / 1_000.0)).exp();
    let (ataque, soltar, ventana) = (c(ataque_ms), c(soltar_ms), c(5.0));
    let desde = a_db((x.iter().map(|x| x * x).sum::<f64>() / x.len() as f64).sqrt()) + sobre;
    let (mut p, mut baja) = (0.0, 0.0);
    for f in x.chunks_exact_mut(2) {
        p += ventana * ((f[0] * f[0] + f[1] * f[1]) / 2.0 - p);
        let meta = (a_db(p.sqrt()) - desde).max(0.0) * (1.0 - 1.0 / razon);
        baja += if meta > baja { ataque } else { soltar } * (meta - baja);
        let g = de_db(-baja);
        f[0] *= g;
        f[1] *= g;
    }
}

/// Azar repetible, de 0 a 1
struct Azar(u64);
impl Azar {
    fn entre(&mut self, a: f64, b: f64) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        a + (b - a) * (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }
}

fn escalar(x: &mut [f64], g: f64) {
    x.iter_mut().for_each(|x| *x *= g);
}

fn pico(x: &[f64]) -> f64 {
    x.iter().fold(1e-9, |a, x| a.max(x.abs()))
}

fn aplastar(limpia: &[f64], cual: usize, propios: bool, r: &mut Azar) -> Res<Vec<f64>> {
    let mut x = limpia.to_vec();
    escalar(&mut x, 0.97 / pico(limpia));
    if !propios {
        let filtro = AJENOS[cual].1.replace("{g}", &format!("{:.3}", de_db(r.entre(5.0, 12.0))));
        return if filtro.is_empty() { Ok(x) } else { ffmpeg(&x, &filtro) };
    }
    let soltar = 20.0 * 15f64.powf(r.entre(0.0, 1.0));
    let antes = r.entre(1.0, 6.0);
    match cual {
        0 => escalar(&mut x, r.entre(0.3, 1.0)),
        1 => escalar(&mut x, de_db(r.entre(2.0, 8.0))),
        2 => escalar(&mut x, de_db(r.entre(8.0, 15.0))),
        3 => {
            escalar(&mut x, de_db(r.entre(3.0, 10.0)));
            let corte = de_db(r.entre(0.5, 4.0));
            x.iter_mut().for_each(|x| *x = x.clamp(-corte, corte));
        }
        _ => {
            let (sobre, razon) = (r.entre(-8.0, 4.0), r.entre(1.5, 5.0));
            let (ataque, suelta) = (r.entre(3.0, 40.0), r.entre(50.0, 300.0));
            comprimir(&mut x, sobre, razon, ataque, suelta);
            let g = if cual == 4 { de_db(r.entre(2.0, 10.0)) } else { 1.0 };
            let p = pico(&x);
            escalar(&mut x, 0.97 / p * g);
        }
    }
    if (1..5).contains(&cual) {
        limitar(&mut x, antes, soltar);
        // No todos los discos llegan al mismo tope
        let g = r.entre(0.7, 1.0);
        escalar(&mut x, g);
    }
    Ok(x)
}

fn ffmpeg(x: &[f64], filtro: &str) -> Res<Vec<f64>> {
    let formato = ["-f", "f64le", "-ar", "44100", "-ac", "2"];
    let mut p = Command::new("ffmpeg")
        .args(["-v", "error"])
        .args(formato)
        .args(["-i", "-", "-filter_complex", filtro])
        .args(formato)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut entra = p.stdin.take().ok_or("sin entrada")?;
    let bytes: Vec<u8> = x.iter().flat_map(|x| x.to_le_bytes()).collect();
    let mut sale = Vec::new();
    std::thread::scope(|s| {
        s.spawn(move || entra.write_all(&bytes));
        p.stdout.take().map(|mut o| o.read_to_end(&mut sale))
    });
    p.wait()?;
    let mut y: Vec<f64> = sale.chunks_exact(8).filter_map(|b| Some(f64::from_le_bytes(b.try_into().ok()?))).collect();
    if y.len() < x.len() * 9 / 10 {
        return Err("ffmpeg no devolvió la canción".into());
    }
    y.resize(x.len(), 0.0);
    Ok(y)
}

/// Por tramo: la ganancia que de verdad llevó, en dB, y si se oye
fn ganancia(antes: &[f64], despues: &[f64]) -> Vec<(f64, bool)> {
    let techo = pico(antes);
    let largo = 2 * TRAMO;
    let v: Vec<(f64, f64)> = antes
        .chunks(largo)
        .zip(despues.chunks(largo))
        .map(|(a, b)| (a.iter().zip(b).map(|(a, b)| a * b).sum(), a.iter().map(|a| a * a).sum()))
        .collect();
    (0..v.len())
        .map(|i| {
            let (xy, xx) =
                v[i.saturating_sub(1)..(i + 2).min(v.len())].iter().fold((0.0, 0.0), |s, v| (s.0 + v.0, s.1 + v.1));
            let oye = xx / (3 * largo) as f64 > (techo * 0.004).powi(2) && xy > 0.0;
            (if oye { a_db(xy / xx) } else { 0.0 }, oye)
        })
        .collect()
}

/// Cuánto se mueve, sin contar el volumen general
fn desviacion(x: impl Iterator<Item = f64> + Clone) -> f64 {
    let n = x.clone().count().max(1) as f64;
    let m = x.clone().sum::<f64>() / n;
    (x.map(|x| (x - m) * (x - m)).sum::<f64>() / n).sqrt()
}

/// Señal contra error, en dB, con el volumen que mejor las empareje
fn si_sdr(real: &[f64], x: &[f64]) -> f64 {
    let (xy, yy, xx) = real.iter().zip(x).fold((0.0, 0.0, 0.0), |s, (r, x)| (s.0 + r * x, s.1 + r * r, s.2 + x * x));
    let s = xy * xy / yy;
    10.0 * (s / (xx - s).max(1e-12 * xx)).log10()
}

fn perfil(x: &[f64]) -> Res<nepantla_restauracion::Perfil> {
    let mut e = Escucha::nueva(FS, 2).ok_or("frecuencia")?;
    e.agregar(x);
    e.terminar().ok_or_else(|| "silencio".into())
}

/// Un renglón por tramo: canción, con qué se aplastó, cuánto bajó (-1 = no se oye), y lo que anota la biblioteca
fn tramos(limpia: &[f64], cual: usize, r: &mut Azar, sale: &Mutex<std::fs::File>, cancion: usize) -> Res<()> {
    let y = aplastar(limpia, cual, true, r)?;
    let g = ganancia(limpia, &y);
    let mut oidas: Vec<f64> = g.iter().filter(|g| g.1).map(|g| g.0).collect();
    oidas.sort_by(f64::total_cmp);
    let arriba = oidas.get(oidas.len() * 98 / 100).copied().ok_or("silencio")?;
    let mut e = Escucha::nueva(FS, 2).ok_or("frecuencia")?;
    e.agregar(&y);
    let mut b = Vec::new();
    for (t, g) in e.tramos().iter().zip(&g) {
        let baja = if g.1 { (arriba - g.0).clamp(0.0, 20.0) } else { -1.0 };
        for v in [cancion as f32, cual as f32, baja as f32].iter().chain(t) {
            b.extend(v.to_le_bytes());
        }
    }
    sale.lock().map_err(|_| "candado")?.write_all(&b)?;
    Ok(())
}

fn medir(limpia: &[f64], par_limpia: f64, cual: usize, propios: bool, r: &mut Azar) -> Res<String> {
    let y = aplastar(limpia, cual, propios, r)?;
    let juntas = if propios || cual != 5 { None } else { Some(ffmpeg(limpia, TRES_BANDAS)?) };
    let limpia = juntas.as_deref().unwrap_or(limpia);
    let p = perfil(&y)?;
    let mut z = y.clone();
    p.aplicar(0, 1.0, 0.0, &mut z);
    let (g, h) = (ganancia(limpia, &y), ganancia(limpia, &z));
    let error = |g: &[(f64, bool)]| desviacion(g.iter().filter(|g| g.1).map(|g| g.0));
    let igual = z.iter().zip(&y).all(|(a, b)| a.to_bits() == b.to_bits());
    Ok(format!(
        "{},{:.3},{:.3},{:.2},{:.2},{:.2},{:.2},{:.2},{:.4},{:.2},{}",
        if propios { PROPIOS[cual] } else { AJENOS[cual].0 },
        error(&g),
        error(&h),
        si_sdr(limpia, &y),
        si_sdr(limpia, &z),
        par_limpia,
        p.medida.par_tipico,
        perfil(&z)?.medida.par_tipico,
        p.medida.pegado,
        p.maximo(),
        igual as u8,
    ))
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [modo, segundo, canciones @ ..] = &a[..] else {
        return Err("falta decir qué hacer: mira el principio del archivo".into());
    };
    let sale = match &modo[..] {
        "tramos" => Some(Mutex::new(std::fs::File::create(segundo)?)),
        "medir" => None,
        _ => return Err("es «tramos» o «medir»".into()),
    };
    let propios = segundo != "ajenos";
    if sale.is_none() {
        println!("cancion,con,error_antes,error_despues,sdr_antes,sdr_despues,par_limpia,par_aplastada,par_devuelta,pegado,maximo,intacta");
    }
    let toca = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
            s.spawn(|| loop {
                let i = toca.fetch_add(1, Ordering::Relaxed);
                let Some(c) = canciones.get(i) else { break };
                let hecho = leer(c).and_then(|x| {
                    let par = perfil(&x)?.medida.par_tipico;
                    for cual in 0..6 {
                        let mut r = Azar((i * 6 + cual) as u64 * 7_919 + 1);
                        r.entre(0.0, 1.0);
                        match &sale {
                            Some(f) => tramos(&x, cual, &mut r, f, i)?,
                            None => println!("{i},{}", medir(&x, par, cual, propios, &mut r)?),
                        }
                    }
                    Ok(())
                });
                if let Err(e) = hecho {
                    eprintln!("{c}: {e}");
                }
            });
        }
    });
    Ok(())
}
