"""Compara lo que dice el programa con las respuestas de generar.py.

python medir.py <carpeta> <ajuste|prueba> <programa cuiclatl>
"""

import collections, csv, os, subprocess, sys

carpeta, parte, programa = sys.argv[1:]
verdad = {r[0]: r for r in csv.reader(open(f"{carpeta}/{parte}.csv"))}
salida = subprocess.run(
    [os.path.abspath(programa), "--csv", parte], cwd=carpeta, stdout=subprocess.PIPE, text=True
).stdout
NOTAS = {n: i % 12 for i, n in enumerate("C Db D Eb E F F# G Ab A Bb B C C#".split())} | {"G#": 8}
grupos = collections.defaultdict(collections.Counter)
for d in csv.DictReader(salida.splitlines()):
    v = verdad.get(d["archivo"].replace("\\", "/"))
    if v is None:
        continue
    veces = float(d["bpm"] or 0) / float(v[1])
    es = lambda k: abs(veces / k - 1) < 0.04
    tono, menor = d["tonalidad"], d["tonalidad"].endswith("m")
    bien = tono != "" and (NOTAS[tono.removesuffix("m")], int(menor)) == (int(v[3]), int(v[4]))
    segura = int(d["confianza_tonalidad"] or 0) >= 60
    for g in ("todo", v[5].split("+")[0][:5]):
        c = grupos[g]
        c["n"] += 1
        c["bpm"] += es(1)
        c["bpm_o_multiplo"] += any(map(es, (1, 2, 1 / 2, 3, 1 / 3)))
        c["bpm_o_el_otro"] += es(1) or abs(float(d["otro_bpm"] or 0) / float(v[1]) - 1) < 0.04
        c["tonalidad"] += bien
        c["seguras"] += segura
        c["seguras_bien"] += segura and bien
for g, c in grupos.items():
    p = lambda k, de="n": f"{100 * c[k] / max(1, c[de]):.0f} %"
    print(
        f"{g:6} n={c['n']}  BPM {p('bpm')} (o múltiplo {p('bpm_o_multiplo')}; ese o el otro {p('bpm_o_el_otro')})  tonalidad {p('tonalidad')};"
        f" con confianza de 60 o más ({p('seguras')} de las canciones), {p('seguras_bien', 'seguras')}"
    )
# Qué tan de fiar es la confianza en la cuenta: de cada grupo, cuántas veces era el BPM elegido
tramos = collections.defaultdict(list)
for d in csv.DictReader(salida.splitlines()):
    v = verdad.get(d["archivo"].replace("\\", "/"))
    if v and d["confianza_cuenta"]:
        tramos[min(int(d["confianza_cuenta"]) // 20, 4)].append(abs(float(d["bpm"]) / float(v[1]) - 1) < 0.04)
for t, b in sorted(tramos.items()):
    print(f"confianza en la cuenta de {20 * t} a {20 * t + 20}: n={len(b)}, bien {100 * sum(b) / len(b):.0f} %")
