"""Resume lo que escribe `banco -- medir`: cuánto de lo aplastado se devuelve.

    cargo run --release --example banco -- medir ajenos <carpeta>/prueba/*.wav > ndr.csv     (desde restauracion/)
    python medir_ndr.py ndr.csv
"""

import csv, sys
import numpy as np

grupos = {}
for f in csv.DictReader(open(sys.argv[1])):
    grupos.setdefault(f.pop("con"), []).append({k: float(v) for k, v in f.items()})
print("con | canciones | intactas | error antes>después (dB) | mejoran | SI-SDR antes>después | PAR limpia>aplastada>devuelta")
for con, g in grupos.items():
    m = {k: np.mean([f[k] for f in g]) for k in g[0]}
    toca = [f for f in g if not f["intacta"]]
    mejor = sum(f["error_despues"] < f["error_antes"] for f in toca)
    print(
        f"{con} | {len(g)} | {len(g) - len(toca)} | {m['error_antes']:.2f}>{m['error_despues']:.2f}"
        f" ({100 * (m['error_despues'] / max(m['error_antes'], 1e-9) - 1):+.0f} %) | {mejor} de {len(toca)}"
        f" | {m['sdr_antes']:.1f}>{m['sdr_despues']:.1f} | {m['par_limpia']:.1f}>{m['par_aplastada']:.1f}>{m['par_devuelta']:.1f}"
        f" | pegado {np.percentile([f['pegado'] for f in g], [0, 5, 50, 100]).round(4)}"
    )
