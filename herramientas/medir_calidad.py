"""Mide si se notan las copias comprimidas, y si se acusa a alguna que no lo es.

    cargo build --release --example calidad
    python medir_calidad.py <carpeta con canciones sin comprimir, en WAV o FLAC> [cuántas]

De cada una hace copias en MP3, AAC, Ogg Vorbis y Opus con ffmpeg, las vuelve a pasar a 16 bits y las mide. Empieza cada copia
en otra muestra, como si se le hubiera cortado el principio. No escribe nada en la carpeta. Si las canciones ya venían de un
archivo comprimido, las «sin comprimir» van a salir marcadas, y es verdad.
"""

import collections, glob, os, random, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

AQUI = os.path.dirname(os.path.abspath(__file__))
PROGRAMA = os.path.join(AQUI, "..", "target", "release", "examples", "calidad")
FF = ["ffmpeg", "-v", "error", "-nostdin", "-y"]
COPIAS = {
    "MP3 128": ("mp3", "libmp3lame", "-b:a 128k"),
    "MP3 192": ("mp3", "libmp3lame", "-b:a 192k"),
    "MP3 256": ("mp3", "libmp3lame", "-b:a 256k"),
    "MP3 320": ("mp3", "libmp3lame", "-b:a 320k"),
    "MP3 V0": ("mp3", "libmp3lame", "-q:a 0"),
    "AAC 128": ("m4a", "aac", "-b:a 128k"),
    "AAC 256": ("m4a", "aac", "-b:a 256k"),
    "AAC 320": ("m4a", "aac", "-b:a 320k"),
    "Vorbis q3": ("ogg", "libvorbis", "-q:a 3"),
    "Vorbis q6": ("ogg", "libvorbis", "-q:a 6"),
    "Vorbis q9": ("ogg", "libvorbis", "-q:a 9"),
    "Opus 128": ("opus", "libopus", "-b:a 128k"),
}


def medir(archivo, desde=0.0):
    orden = ["ffprobe", "-v", "error", "-select_streams", "a", "-show_entries", "stream=sample_rate", "-of", "csv=p=0", archivo]
    f = subprocess.run(orden, capture_output=True, text=True, check=True).stdout.strip()
    pcm = subprocess.run(
        FF + ["-i", archivo, "-af", f"atrim=start={desde}", "-ac", "2", "-f", "s16le", "-"], capture_output=True, check=True
    ).stdout
    x = subprocess.run(
        FF + ["-f", "s16le", "-ar", f, "-ac", "2", "-i", "-", "-f", "f32le", "-"], input=pcm, capture_output=True, check=True
    ).stdout
    return subprocess.run([PROGRAMA, f], input=x, capture_output=True, text=True, check=True).stdout.split(";")[0].strip()


def cancion(a):
    r = [("Sin comprimir", medir(a))]
    with tempfile.TemporaryDirectory() as d:
        for nombre, (ext, codec, calidad) in COPIAS.items():
            c = f"{d}/copia.{ext}"
            subprocess.run(FF + ["-i", a, "-vn", "-c:a", codec, *calidad.split(), c], check=True)
            r.append((nombre, medir(c, random.uniform(0.1, 0.9))))
    return r


archivos = sorted(f for e in ("wav", "flac") for f in glob.glob(f"{glob.escape(sys.argv[1])}/**/*.{e}", recursive=True))
archivos = archivos[: int(sys.argv[2])] if len(sys.argv) > 2 else archivos
cuentas = collections.defaultdict(collections.Counter)
with ThreadPoolExecutor(os.cpu_count()) as grupo:
    for r in grupo.map(cancion, archivos):
        for nombre, dice in r:
            cuentas[nombre][dice] += 1
for nombre, c in cuentas.items():
    print(f"{nombre:14}", ", ".join(f"{k}: {v}" for k, v in c.most_common()))
