"""Genera canciones de tempo y tonalidad conocidos: corales de Bach, bailes tradicionales y pop inventado.

    python generar.py <carpeta> <ajuste|prueba> <desde> <hasta> [limpia]

Con «limpia» son las mismas canciones, en estéreo, en flotante y sin saturar: las pide `restauracion/`, que necesita el antes.

Los de «prueba» usan otras partituras y otros instrumentos que los de «ajuste». Pide fluidsynth con los bancos FluidR3 y
TimGM6mb (paquetes fluid-soundfont-gm y timgm6mb-soundfont), y numpy, soundfile, mido y music21. Las partituras son las
que trae music21. El audio que sale no se sube al repositorio. Deja las respuestas en <carpeta>/<ajuste|prueba>.csv:
archivo, BPM, tonalidad, tónica, menor, estilo, afinación y si el tempo es fijo o se mueve un poco, como tocado a mano.
"""

import sys, random, os, glob, subprocess, csv, warnings
from multiprocessing import Pool

warnings.filterwarnings("ignore")
import mido, numpy as np, soundfile as sf, music21
from music21 import converter, meter

P = os.path.dirname(music21.__file__) + "/corpus"
SF = {"ajuste": "/usr/share/sounds/sf2/FluidR3_GM.sf2", "prueba": "/usr/share/sounds/sf2/TimGM6mb.sf2"}
N = "C Db D Eb E F F# G Ab A Bb B".split()
DUR = 45
LIMPIA = sys.argv[5:] == ["limpia"]
# batería: (nota, posiciones en semicorcheas), compás de 16 o 12
D = {
    "casa": (16, {36: [0, 4, 8, 12], 42: [2, 6, 10, 14], 39: [4, 12]}, (115, 135)),
    "rock": (16, {36: [0, 8, 10], 38: [4, 12], 42: [0, 2, 4, 6, 8, 10, 12, 14]}, (80, 170)),
    "pop": (16, {36: [0, 6, 8], 38: [4, 12], 42: [0, 2, 4, 6, 8, 10, 12, 14]}, (70, 130)),
    "hiphop": (16, {36: [0, 3, 7, 10], 38: [4, 12], 42: [0, 2, 4, 6, 8, 10, 12, 14]}, (75, 105)),
    "trap": (16, {36: [0, 7, 10], 38: [8], 42: list(range(16))}, (125, 155)),
    "dembow": (16, {36: [0, 4, 8, 12], 38: [3, 6, 11, 14]}, (84, 102)),
    "dnb": (16, {36: [0, 10], 38: [4, 12], 42: [0, 2, 4, 6, 8, 10, 12, 14]}, (165, 178)),
    "cumbia": (16, {36: [0, 8], 75: [0, 4, 6, 8, 12, 14], 70: [0, 2, 3, 4, 6, 7, 8, 10, 11, 12, 14, 15]}, (80, 110)),
    "bossa": (16, {36: [0, 6, 8, 14], 37: [0, 3, 6, 10, 13], 42: list(range(0, 16, 2))}, (110, 150)),
    "disco": (16, {36: [0, 4, 8, 12], 38: [4, 12], 46: [2, 6, 10, 14]}, (105, 128)),
    "vals": (12, {36: [0], 38: [4, 8], 42: [0, 4, 8]}, (85, 180)),
    "metal": (16, {36: list(range(0, 16, 2)), 38: [4, 12], 49: [0], 42: [0, 4, 8, 12]}, (120, 180)),
    "swing": (12, {51: [0, 3, 5, 6, 9, 11], 44: [3, 9], 36: [0, 6]}, (100, 180)),
    "seis8": (12, {36: [0, 6], 38: [6], 42: [0, 2, 4, 6, 8, 10]}, (60, 120)),
}


def tune(cents):
    b = int(8192 + cents / 100 * 8192)
    b = max(0, min(16383, b))
    return [(101, 0), (100, 1), (6, b >> 7), (38, b & 127)]


class S:
    def __init__(s, r):
        s.r = r
        s.ev = []

    def n(s, t, d, ch, p, v):
        if 0 <= p < 128 and 0 <= t < DUR:
            v = int(max(20, min(127, v + s.r.gauss(0, 8))))
            s.ev += [(t, 1, ch, p, v), (min(t + max(d * 0.93, 0.03), DUR), 0, ch, p, 0)]


def drums(s, name, q, start=0, vol=95):
    L, pat, _ = D[name]
    st = q / 6 if name == "seis8" else q / 3 if name == "swing" else q / 4
    if name == "swing":
        st = q / 3
    bar = L * st
    t = start
    if name == "vals":
        bar = 12 * st
    while t < DUR:
        for p, xs in pat.items():
            for x in xs:
                if s.r.random() < 0.96:
                    s.n(t + x * st, 0.1, 9, p, vol - (20 if p in (42, 51, 70) else 0) - (12 if x % 4 else 0))
        t += bar


def warp(r, kind):
    if kind == "fijo":
        return lambda t: t
    a = r.uniform(0.003, 0.012)
    w = r.uniform(0.1, 0.35)
    ph = r.random() * 6
    return lambda t: t + a / w * (np.sin(w * t + ph) - np.sin(ph))


def coral(r, f):
    sc = converter.parse(f)
    ks = sc.recurse().getElementsByClass("KeySignature")
    sh = ks[0].sharps
    if any(k.sharps != sh for k in ks):
        return None
    b = [n for n in sc.parts[-1].flatten().notes]
    root = b[-1].pitch.pitchClass
    M = (sh * 7) % 12
    if root == M:
        men = 0
    elif root == (M + 9) % 12:
        men = 1
    else:
        return None
    return (
        [
            (float(n.offset), float(n.quarterLength), p.midi, i)
            for i, pt in enumerate(sc.parts)
            for n in pt.flatten().notes
            for p in n.pitches
        ],
        root,
        men,
    )


def abc(r, f):
    tx = open(f, encoding="latin1").read()
    blocks = ["X:" + b for b in tx.split("X:")[1:]]
    b = r.choice(blocks)
    k = [l for l in b.splitlines() if l.startswith("K:")]
    if len(k) != 1:
        return None
    import re

    m = re.fullmatch(r"([A-G])([#b]?)\s*(m|min|minor|maj|major|)", k[0][2:].split("%")[0].strip(), re.I)
    if not m:
        return None
    ton = (
        {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}[m[1].upper()] + {"#": 1, "b": -1, "": 0}[m[2]]
    ) % 12
    men = int(m[3].lower().startswith("m") and not m[3].lower().startswith("maj"))
    sc = converter.parse(b, format="abc")
    sc = sc if hasattr(sc, "flatten") else sc[0]
    ns = [(float(n.offset), float(n.quarterLength), p.midi) for n in sc.flatten().notes for p in n.pitches]
    if len(ns) < 20:
        return None
    # la etiqueta K: a veces es un modo: exige que acabe en la tónica
    if ns[-1][2] % 12 != ton:
        return None
    ts = list(sc.recurse().getElementsByClass("TimeSignature"))
    return ns, ton, men, (ts[0].ratioString if ts else "4/4")


def song(a):
    sp, i = a
    r = random.Random(f"{ {'ajuste':'dev','prueba':'test'}[sp]}-{i}")
    s = S(r)
    kind = ["coral", "baile", "pop", "pop"][i % 4]
    lab = {}
    tr = r.randint(-5, 6)
    cents = r.choice([0, 0, 0, r.uniform(-35, 35)])
    if kind == "coral":
        fs = sorted(glob.glob(P + "/bach/*.mxl"))
        fs = [f for j, f in enumerate(fs) if (j % 2 == 0) == (sp == "ajuste")]
        while 1:
            f = r.choice(fs)
            try:
                x = coral(r, f)
            except Exception:
                x = None
            if x and max(o + d for o, d, _, _ in x[0]) > 24:
                break
        ns, root, men = x
        dr = r.choice([None, "casa", "rock", "pop", "hiphop", "disco"])
        bpm = r.uniform(*(D[dr][2] if dr else (65, 110)))
        q = 60 / bpm
        L = max(o + d for o, d, _, _ in ns)
        L = np.ceil(L / 4) * 4
        prog = r.choice([[19] * 4, [0] * 4, [48] * 4, [24] * 4, [52, 52, 52, 52], [73, 71, 60, 70], [80, 4, 4, 33]])
        t = 0
        while t < DUR / q:
            for o, d, p, v in ns:
                s.n((t + o) * q, d * q, v % 4, p + tr, 80)
            t += L
        if dr:
            drums(s, dr, q)
        style = "coral+" + (dr or "nada")
    elif kind == "baile":
        fs = sorted(glob.glob(P + "/ryansMammoth/*.abc") + glob.glob(P + "/oneills1850/*.abc"))
        fs = [f for j, f in enumerate(fs) if (j % 2 == 0) == (sp == "ajuste")]
        while 1:
            try:
                x = abc(r, r.choice(fs))
            except Exception:
                x = None
            if x and x[3] in ("4/4", "2/4", "6/8", "3/4"):
                break
        ns, root, men, ts = x
        beat = 1.5 if ts == "6/8" else 1
        bar = {"4/4": 4, "2/4": 2, "6/8": 3, "3/4": 3}[ts]
        bpm = r.uniform(80, 130) if ts != "3/4" else r.uniform(90, 170)
        q = 60 / bpm / beat
        L = np.ceil(max(o + d for o, d, _ in ns) / bar) * bar
        prog = r.choice([[40, 24, 32], [73, 0, 32], [22, 24, 43], [21, 25, 33]])
        acc = r.random() < 0.85
        T = [(root, men)]
        deg = [(0, men), (5, men), (7, 0), (9 if not men else 8, 1 - men)] + ([(10, 0)] if men else [(2, 1)])
        t = 0
        while t < DUR / q:
            for o, d, p in ns:
                s.n((t + o) * q, d * q, 0, p + tr, 95)
            t += L
        if acc:
            for b in np.arange(0, DUR / q, bar):
                w = np.zeros(12)
                for o, d, p in ns:
                    if b % L <= o < b % L + bar:
                        w[p % 12] += d
                sc = [
                    (
                        w[(root + g) % 12] * 1.1
                        + w[(root + g + (3 if m else 4)) % 12]
                        + w[(root + g + 7) % 12]
                        + (0.4 if g == 0 else 0),
                        -j,
                    )
                    for j, (g, m) in enumerate(deg)
                ]
                g, m = deg[-max(sc)[1]]
                c = (root + g) % 12
                s.n(b * q, bar * q * 0.5, 2, 36 + (c + tr) % 12, 90)
                for bb in np.arange(beat if bar > beat else 0, bar, beat):
                    for z in (0, 3 if m else 4, 7):
                        s.n((b + bb) * q, 0.3 * q, 1, 55 + (c + z + tr - 7) % 12, 70)
        dr = None
        if r.random() < 0.5:
            dr = {"4/4": "rock", "2/4": "pop", "6/8": "seis8", "3/4": "vals"}[ts]
            drums(s, dr, 60 / bpm)
        style = "baile" + ts + ("+" + dr if dr else "")
    else:
        dr = r.choice(list(D))
        bpm = r.uniform(*D[dr][2])
        q = 60 / bpm
        men = int(r.random() < 0.55)
        root = r.randrange(12)
        tr = 0
        prs = (
            [
                [(0, 1), (8, 0), (3, 0), (10, 0)],
                [(0, 1), (10, 0), (8, 0), (10, 0)],
                [(0, 1), (5, 1), (7, 0), (0, 1)],
                [(0, 1), (5, 1), (10, 0), (3, 0)],
                [(0, 1), (3, 0), (8, 0), (7, 0)],
                [(0, 1), (0, 1), (5, 1), (7, 1)],
                [(0, 1), (10, 0), (8, 0), (7, 0)],
                [(0, 1)] * 4,
            ]
            if men
            else [
                [(0, 0), (7, 0), (9, 1), (5, 0)],
                [(0, 0), (5, 0), (7, 0), (0, 0)],
                [(0, 0), (9, 1), (5, 0), (7, 0)],
                [(0, 0), (5, 0), (0, 0), (7, 0)],
                [(0, 0), (9, 1), (2, 1), (7, 0)],
                [(0, 0), (10, 0), (5, 0), (0, 0)],
                [(0, 0), (4, 1), (5, 0), (7, 0)],
                [(0, 0), (0, 0), (5, 0), (5, 0)],
            ]
        )
        pr = r.choice(prs)
        bar = 3 if dr == "vals" else 4
        if dr == "seis8":
            bar = 2
        prog = [r.choice([80, 81, 73, 65, 0, 11]), r.choice([0, 4, 89, 48, 27, 16, 62, 30]), r.choice([33, 38, 39, 35])]
        sca = [0, 2, 3, 5, 7, 8, 10] if men else [0, 2, 4, 5, 7, 9, 11]
        pen = [0, 3, 5, 7, 10] if men else [0, 2, 4, 7, 9]
        mel = [
            (r.choice([0, 0.5, 1, 1.5, 2, 2.5, 3, 3.5]), r.choice(pen if r.random() < 0.75 else sca))
            for _ in range(r.randint(3, 14))
        ]
        bassp = r.choice([[0], [0, 2], [0, 1, 2, 3], [0.5, 1.5, 2.5, 3.5], [0, 0.75, 1.5, 2, 2.75, 3.5], [0, 1.5, 3]])
        chp = r.choice([[0], [0, 2], [0.5, 1.5, 2.5, 3.5], [0, 1.5, 3], [0, 0.5, 1, 1.5, 2, 2.5, 3, 3.5], [1, 3]])
        arp = r.random() < 0.35
        for k, b in enumerate(np.arange(0, DUR / q, bar)):
            g, m = pr[k % 4]
            c = root + g
            tri = [0, 3 if m else 4, 7] + ([10 if m else 11] if r.random() < 0.15 and g != 7 else [])
            for x in bassp:
                if x < bar:
                    s.n((b + x) * q, 0.7 * q, 2, 28 + (c - 4) % 12 + (12 if r.random() < 0.1 else 0), 100)
            for j, x in enumerate(chp):
                if x < bar:
                    for z in ([tri[j % len(tri)]] if arp else tri):
                        s.n((b + x) * q, (bar if len(chp) == 1 else 0.6) * q, 1, 52 + (c + z - 4) % 12, 72)
            if (k // 8) % 2 or k < 4:
                for x, p in mel:
                    if x < bar:
                        s.n((b + x) * q, 0.45 * q, 0, 67 + (root + p - 7) % 12, 85)
        drums(s, dr, q)
        style = "pop+" + dr
    root = (root + tr) % 12
    w = warp(r, r.choice(["fijo", "fijo", "fijo", "humano"]))
    jit = r.choice([0, 0.004, 0.01])
    mf = mido.MidiFile(ticks_per_beat=1000)
    tk = mido.MidiTrack()
    mf.tracks.append(tk)
    tk.append(mido.MetaMessage("set_tempo", tempo=1000000))
    for ch, p in enumerate(prog):
        tk.append(mido.Message("program_change", channel=ch, program=p))
    for ch in range(4):
        for cc, v in tune(cents):
            tk.append(mido.Message("control_change", channel=ch, control=cc, value=v))
    out = []
    for t, on, ch, p, v in s.ev:
        out.append((max(0, w(t) + (r.gauss(0, jit) if on and jit else 0)), on, ch, p, v))
    out.sort()
    last = 0
    for t, on, ch, p, v in out:
        k = int(round(t * 1000))
        tk.append(mido.Message("note_on", channel=ch, note=p, velocity=v, time=k - last))
        last = k
    m = f"{sp}/{i:04}.mid"
    mf.save(m)
    wv = f"{sp}/{i:04}.wav"
    subprocess.run(
        ["fluidsynth", "-niq", *(["-g", ".2", "-O", "float"] if LIMPIA else ["-g", ".6"]), "-r", "44100", "-F", os.path.abspath(wv) + ".tmp.wav", SF[sp], m],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    x, _ = sf.read(wv + ".tmp.wav", dtype="float32")
    os.remove(wv + ".tmp.wav")
    x = (x if LIMPIA else x.mean(1))[: DUR * 44100]
    x /= max(1e-6, abs(x).max())
    if LIMPIA:
        sf.write(wv, x * 0.5, 44100, subtype="FLOAT")
    else:
        g = r.choice([1, 1, 2, 4])
        x = np.tanh(x * g) * 0.9
        sf.write(wv, x, 44100, subtype="PCM_16")
    os.remove(m)
    return [
        wv,
        round(bpm, 3),
        (N[root] + ("m" if men else "")),
        root,
        men,
        style,
        round(cents, 1),
        "fijo" if abs(w(10) - 10) < 1e-9 else "humano",
    ]


if __name__ == "__main__":
    os.makedirs(sys.argv[1], exist_ok=True)
    os.chdir(sys.argv[1])
    sp, desde, hasta = sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
    os.makedirs(sp, exist_ok=True)
    with Pool() as p, open(sp + ".csv", "w") as f:
        csv.writer(f, lineterminator="\n").writerows(p.imap(song, [(sp, i) for i in range(desde, hasta)], 2))
