//! Las marcas que deja un códec con pérdida, aunque después el audio se guarde en un FLAC.
//!
//! MP3, AAC y Ogg Vorbis parten la canción en bloques, los pasan a frecuencias y redondean: muchas quedan en cero. Si se repite esa
//! transformada **justo donde empezaba cada bloque**, los ceros vuelven a aparecer; una muestra antes o después, no. Así que se
//! prueban todos los comienzos posibles en varias partes de la canción. En un audio que nunca se comprimió, cada parte prefiere uno
//! al azar; en uno que sí, todas prefieren el mismo. Eso es lo que se mira, y no cuánto se parece el sonido al de un MP3: que
//! coincidan por casualidad es muy raro, y por eso casi no acusa a una canción buena.
//!
//! La idea es conocida (buscar el «decodificador inverso»). Las transformadas salen de las normas: ISO/IEC 11172-3 (MP3), ISO/IEC
//! 14496-3 (AAC) y la especificación de Vorbis I. La ventana del MP3 está medida: ver `herramientas/ventana_mp3.py`.

use crate::fft::Mdct;
use std::f64::consts::PI;

/// De dónde parecen venir las marcas
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    /// MPEG-1 y 2, capa III
    Mp3,
    /// AAC, el de los M4A
    Aac,
    /// Ogg Vorbis
    Vorbis,
}

/// Muestras de cada trozo: los 1024 comienzos posibles de un bloque de 2048
pub(crate) const TROZO: usize = 3 * M;
/// Lo que avanza cada bloque de AAC y de Vorbis
const M: usize = 1024;
/// Lo que avanza cada bloque de MP3: 18 pasos de 32 bandas
const G: usize = 576;
/// Potencia del redondeo a 16 bits: lo más chico que eso no se distingue de un cero
const REDONDEO: f32 = 1.0 / (32_768.0 * 32_768.0 * 12.0);

/// La mitad de la ventana del banco de filtros de MPEG-1, por 65536; la otra mitad es su espejo. Medida con ffmpeg
#[rustfmt::skip]
const VENTANA_MP3: [i32; 257] = [
    0, -1, -1, -1, -1, -1, -1, -2, -2, -2, -2, -3, -3, -4, -4, -5, -5, -6, -7, -7, -8, -9, -10, -11, -13, -14, -16,
    -17, -19, -21, -24, -26, -29, -31, -35, -38, -41, -45, -49, -53, -58, -63, -68, -73, -79, -85, -91, -97, -104,
    -111, -117, -125, -132, -139, -147, -154, -161, -169, -176, -183, -190, -196, -202, -208, -213, -218, -222, -225,
    -227, -228, -228, -227, -224, -221, -215, -208, -200, -189, -177, -163, -146, -127, -106, -83, -57, -29, 2, 36,
    72, 111, 153, 197, 244, 294, 347, 401, 459, 519, 581, 645, 711, 779, 848, 919, 991, 1064, 1137, 1210, 1283, 1356,
    1428, 1498, 1567, 1634, 1698, 1759, 1817, 1870, 1919, 1962, 2001, 2032, 2057, 2075, 2085, 2087, 2080, 2063, 2037,
    2000, 1952, 1893, 1822, 1739, 1644, 1535, 1414, 1280, 1131, 970, 794, 605, 402, 185, -45, -288, -545, -814, -1095,
    -1388, -1692, -2006, -2330, -2663, -3004, -3351, -3705, -4063, -4425, -4788, -5153, -5517, -5879, -6237, -6589,
    -6935, -7271, -7597, -7910, -8209, -8491, -8755, -8998, -9219, -9416, -9585, -9727, -9838, -9916, -9959, -9966,
    -9935, -9863, -9750, -9592, -9389, -9139, -8840, -8492, -8092, -7640, -7134, -6574, -5959, -5288, -4561, -3776,
    -2935, -2037, -1082, -70, 998, 2122, 3300, 4533, 5818, 7154, 8540, 9975, 11455, 12980, 14548, 16155, 17799, 19478,
    21189, 22929, 24694, 26482, 28289, 30112, 31947, 33791, 35640, 37489, 39336, 41176, 43006, 44821, 46617, 48390,
    50137, 51853, 53534, 55178, 56778, 58333, 59838, 61289, 62684, 64019, 65290, 66494, 67629, 68692, 69679, 70590,
    71420, 72169, 72835, 73415, 73908, 74313, 74630, 74856, 74992, 75038,
];

struct BancoMp3 {
    /// Por banda, sus 512 pesos, de la muestra más vieja a la más nueva
    filtros: Vec<[f32; 512]>,
    /// Por coeficiente, sus 36 pesos
    mdct: [[f32; 36]; 18],
    alias: [(f32, f32); 8],
}

impl BancoMp3 {
    fn nuevo() -> Self {
        let p = |n: usize| VENTANA_MP3[n.min(512 - n)] as f64 / 65_536.0 / 32.0;
        let filtros = (0..32)
            .map(|k| {
                std::array::from_fn(|i| {
                    let n = 511 - i;
                    (p(n) * ((2 * k + 1) as f64 * (n as f64 - 16.0) * PI / 64.0).cos()) as f32
                })
            })
            .collect();
        let mdct = std::array::from_fn(|m| {
            std::array::from_fn(|n| {
                let ventana = (PI / 36.0 * (n as f64 + 0.5)).sin();
                (ventana * (PI / 72.0 * ((2 * n + 19) * (2 * m + 1)) as f64).cos() / 9.0) as f32
            })
        });
        // Tabla B.9 de la norma
        let alias = [-0.6f64, -0.535, -0.33, -0.185, -0.095, -0.041, -0.0142, -0.0037].map(|c| {
            let r = (1.0 + c * c).sqrt();
            ((1.0 / r) as f32, (c / r) as f32)
        });
        Self { filtros, mdct, alias }
    }

    /// Para cada uno de los 576 comienzos, cuánto suman los logaritmos de sus coeficientes: menos, si hay ceros
    fn notas(&self, x: &[f32], notas: &mut [f32]) {
        const PASOS: usize = 18 + 36;
        let mut bandas = vec![[0.0f32; 32]; PASOS];
        for fase in 0..32 {
            for (t, b) in bandas.iter_mut().enumerate() {
                let trozo = &x[fase + 32 * t..][..512];
                for (v, f) in b.iter_mut().zip(&self.filtros) {
                    *v = punto(trozo, f);
                }
            }
            for paso in 0..18 {
                let mut c = [[0.0f32; 18]; 32];
                for (k, c) in c.iter_mut().enumerate() {
                    let z: [f32; 36] = std::array::from_fn(|n| {
                        let v = bandas[paso + n][k];
                        // Las bandas impares van al revés
                        if n & k & 1 == 1 {
                            -v
                        } else {
                            v
                        }
                    });
                    for (v, w) in c.iter_mut().zip(&self.mdct) {
                        *v = punto(&z, w);
                    }
                }
                for k in 0..31 {
                    for (i, (cs, ca)) in self.alias.iter().enumerate() {
                        let (u, d) = (c[k][17 - i], c[k + 1][i]);
                        c[k][17 - i] = u * cs + d * ca;
                        c[k + 1][i] = d * cs - u * ca;
                    }
                }
                notas[fase + 32 * paso] = logaritmos(&c.as_flattened()[DESDE_MP3..HASTA_MP3]);
            }
        }
    }
}

const DESDE_MP3: usize = 18;
const HASTA_MP3: usize = 400;
const DESDE: usize = 32;
const HASTA: usize = 711;

fn punto(a: &[f32], b: &[f32]) -> f32 {
    let mut s = [0.0f32; 8];
    let (ca, cb) = (a.chunks_exact(8), b.chunks_exact(8));
    let resto: f32 = ca.remainder().iter().zip(cb.remainder()).map(|(x, y)| x * y).sum();
    for (x, y) in ca.zip(cb) {
        for i in 0..8 {
            s[i] += x[i] * y[i];
        }
    }
    s.iter().sum::<f32>() + resto
}

/// La media de log2 de la potencia. De 16 en 16 se multiplican antes, para sacar menos logaritmos
fn logaritmos(c: &[f32]) -> f32 {
    let mut suma = 0.0;
    for g in c.chunks(16) {
        suma += g.iter().map(|v| (v * v + REDONDEO) as f64).product::<f64>().log2();
    }
    (suma / c.len() as f64) as f32
}

/// Las ventanas de 2048: la seno y la de Kaiser-Bessel (AAC), y la de Vorbis
fn ventanas() -> [(Codec, Vec<f32>); 3] {
    let n = 2 * M;
    let seno = |i: usize| (PI * (i as f64 + 0.5) / n as f64).sin();
    // Función de Bessel I0, por su serie
    let bessel = |x: f64| {
        let (mut t, mut s) = (1.0, 1.0);
        for k in 1..60 {
            t *= (x / 2.0 / k as f64).powi(2);
            s += t;
        }
        s
    };
    let kaiser: Vec<f64> =
        (0..=M).map(|i| bessel(4.0 * PI * (1.0 - (2.0 * i as f64 / M as f64 - 1.0).powi(2)).max(0.0).sqrt())).collect();
    let total: f64 = kaiser.iter().sum();
    let mut va = 0.0;
    let sube: Vec<f64> = kaiser[..M]
        .iter()
        .map(|v| {
            va += v;
            (va / total).sqrt()
        })
        .collect();
    [
        (Codec::Aac, (0..n).map(|i| seno(i) as f32).collect()),
        (Codec::Aac, (0..n).map(|i| sube[i.min(n - 1 - i)] as f32).collect()),
        (Codec::Vorbis, (0..n).map(|i| (PI / 2.0 * seno(i).powi(2)).sin() as f32).collect()),
    ]
}

/// Un trozo de la canción: en qué muestra empieza, y sus dos canales
pub(crate) struct Trozo {
    pub(crate) desde: u64,
    pub(crate) izquierdo: Vec<f32>,
    pub(crate) derecho: Vec<f32>,
}

/// Con menos trozos no se puede decir nada
pub(crate) const TROZOS_MINIMOS: usize = 9;
/// Los que se miran, repartidos por toda la canción
pub(crate) const TROZOS: usize = 24;

/// Los comienzos se suman por separado en tres grupos de trozos: si es casualidad, cada grupo prefiere uno distinto
const GRUPOS: usize = 3;
/// Cuántas veces mejor que el segundo tiene que ser el comienzo preferido. Medido con 60 canciones generadas que nunca se
/// comprimieron: lo más que llegó por casualidad fue 1,7, y sin que los tres grupos coincidieran
const VECES_TODOS: f64 = 1.6;
/// Si solo coinciden dos de los tres
const VECES_DOS: f64 = 2.5;
/// Vorbis cambia entre bloques de 2048 y de 256, y con cada cambio su comienzo se corre un múltiplo de 128
const PASO_VORBIS: usize = 128;

/// Qué comienzo prefiere cada grupo, para una de las transformadas
struct Suma(Vec<Vec<f64>>);

impl Suma {
    fn nueva(comienzos: usize) -> Self {
        Self(vec![vec![0.0; comienzos]; GRUPOS])
    }

    /// `notas`: de cada comienzo dentro del trozo. Se suman por su lugar en la canción
    fn agregar(&mut self, grupo: usize, desde: u64, notas: &[f32]) {
        let n = self.0[0].len();
        let mut mejor = vec![f32::MAX; n];
        for (i, v) in notas.iter().enumerate() {
            let k = ((desde + i as u64) % n as u64) as usize;
            mejor[k] = mejor[k].min(*v);
        }
        let mut orden = mejor.clone();
        orden.sort_by(f32::total_cmp);
        let medio = orden[n / 2];
        // Un trozo donde todo da casi lo mismo no debe pesar más por eso
        let ancho = (medio - orden[n / 6]).max(0.02);
        for (a, v) in self.0[grupo].iter_mut().zip(&mejor) {
            *a += ((v - medio) / ancho) as f64;
        }
    }

    /// Si hay un comienzo que sobresale
    fn marcado(&self) -> bool {
        let menor = |v: &[f64]| (0..v.len()).min_by(|a, b| v[*a].total_cmp(&v[*b])).unwrap_or(0);
        let n = self.0[0].len();
        let total: Vec<f64> = (0..n).map(|i| self.0.iter().map(|g| g[i]).sum()).collect();
        let i = menor(&total);
        let coinciden = self.0.iter().filter(|g| menor(g) == i).count();
        // Los de al lado del bueno también salen algo mejor
        let lejos = |j: usize| j.abs_diff(i).min(n - j.abs_diff(i)) > 3;
        let segundo = (0..n).filter(|j| lejos(*j)).map(|j| total[j]).fold(0.0, f64::min);
        // Sin segundo no hubo con qué comparar
        let veces = if segundo < 0.0 { total[i] / segundo } else { 0.0 };
        coinciden == GRUPOS && veces >= VECES_TODOS || coinciden + 1 == GRUPOS && veces >= VECES_DOS
    }
}

/// `None` = no hay con qué saberlo; `Some(None)` = no se encontraron marcas
pub(crate) fn buscar(trozos: &[Trozo]) -> Option<Option<Codec>> {
    if trozos.len() < TROZOS_MINIMOS {
        return None;
    }
    // Los códecs guardan los dos canales, o su suma y su diferencia: con uno de cada forma basta
    let izquierdo: Vec<_> = trozos.iter().map(|t| (t.desde, t.izquierdo.clone())).collect();
    let diferencia: Vec<(u64, Vec<f32>)> = trozos
        .iter()
        .map(|t| (t.desde, t.izquierdo.iter().zip(&t.derecho).map(|(i, d)| (i - d) / 2.0).collect()))
        .collect();
    let mut buscador = Buscador { banco: BancoMp3::nuevo(), mdct: Mdct::nueva(M), ventanas: ventanas() };
    [izquierdo, diferencia]
        .into_iter()
        .map(|mut canal| {
            // En mono no hay diferencia, y en el silencio nada que buscar
            canal.retain(|(_, x)| x.iter().map(|v| v * v).sum::<f32>() > 1e-7 * x.len() as f32);
            canal
        })
        .filter(|canal| canal.len() >= TROZOS_MINIMOS)
        .find_map(|canal| buscador.en(&canal))
        .map_or(Some(None), |c| Some(Some(c)))
}

struct Buscador {
    banco: BancoMp3,
    mdct: Mdct,
    ventanas: [(Codec, Vec<f32>); 3],
}

impl Buscador {
    fn en(&mut self, canal: &[(u64, Vec<f32>)]) -> Option<Codec> {
        let mut mp3 = Suma::nueva(G);
        let mut otros =
            self.ventanas.each_ref().map(|(c, _)| Suma::nueva(if *c == Codec::Vorbis { PASO_VORBIS } else { M }));
        // Cuánto bajó, en cada trozo, el mejor comienzo: para distinguir una ventana de otra
        let mut baja = [0.0f64; 3];
        let (mut notas, mut c) = (vec![0.0f32; M], Vec::new());
        for (i, (desde, x)) in canal.iter().enumerate() {
            self.banco.notas(x, &mut notas[..G]);
            mp3.agregar(i % GRUPOS, *desde, &notas[..G]);
            for (((_, ventana), suma), baja) in self.ventanas.iter().zip(&mut otros).zip(&mut baja) {
                for (k, v) in notas.iter_mut().enumerate() {
                    self.mdct.pasar(&x[k..], ventana, &mut c);
                    *v = logaritmos(&c[DESDE..HASTA]);
                }
                suma.agregar(i % GRUPOS, *desde, &notas);
                *baja += (notas.iter().sum::<f32>() / M as f32 - notas.iter().copied().fold(f32::MAX, f32::min)) as f64;
            }
        }
        if mp3.marcado() {
            return Some(Codec::Mp3);
        }
        // Las ventanas se parecen, y las marcas de una se notan con las otras: es la que baja más. Pero en AAC el comienzo no se
        // corre, y si solo se encontró contando de 128 en 128, es Vorbis
        let aac = otros[0].marcado() || otros[1].marcado();
        match (aac, otros[2].marcado()) {
            (false, false) => None,
            (true, false) => Some(Codec::Aac),
            (false, true) => Some(Codec::Vorbis),
            (true, true) => (0..3).max_by(|a, b| baja[*a].total_cmp(&baja[*b])).map(|i| self.ventanas[i].0),
        }
    }
}
