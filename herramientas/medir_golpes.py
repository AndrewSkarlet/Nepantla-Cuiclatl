"""Cuánto se equivocan los golpes, al principio y al final de las canciones de generar.py.

    cargo run --release --example golpes -- prueba.csv > golpes.csv     (desde <carpeta>)
    python medir_golpes.py golpes.csv
"""

import csv, sys

filas = list(csv.reader(open(sys.argv[1])))
for tempo in ("fijo", "humano"):
    grupo = [f for f in filas if f[7] == tempo]
    seguras, corridas, errores = 0, 0, []
    for f in grupo:
        real, corte, bpm, primero, confianza = map(float, (f[1], *f[8:12]))
        if confianza < 0.6:
            continue
        seguras += 1
        veces = min((1, 2, 0.5), key=lambda m: abs(bpm / real / m - 1))
        cada = 60 / real / (2 if veces == 2 else 1)
        ultimo = primero + int((43 - corte) * bpm / 60) * 60 / bpm
        lejos = [min((t + corte) % cada, -(t + corte) % cada) for t in (primero, ultimo)]
        if abs(bpm / real / veces - 1) > 0.01:
            continue
        if max(lejos) < 0.02:
            errores.append(max(lejos) * 1000)
        elif abs(max(lejos) - cada / 2) < 0.02:
            corridas += 1
    errores.sort()
    print(
        f"{tempo}: {len(grupo)}; con confianza de 60 o más, {seguras}; bien {len(errores)}, medio golpe corridas {corridas};"
        f" error {errores[len(errores) // 2]:.1f} ms la mitad, {errores[int(0.95 * len(errores))]:.1f} ms el 95 %"
    )
