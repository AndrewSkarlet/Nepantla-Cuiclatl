"""Saca los pesos de las notas de src/tonalidad.rs con una regresión sobre las canciones de «ajuste».

cargo run --release --example notas -- <carpeta>/ajuste.csv > notas.csv     (desde <carpeta>)
python ajustar.py notas.csv
"""

import csv, sys
import numpy as np
from scipy.optimize import minimize

filas = list(csv.reader(open(sys.argv[1])))
notas = np.array([[float(v) for v in f[-1].split()] for f in filas]).reshape(-1, 2, 12)
verdad = np.array([int(f[3]) + 12 * int(f[4]) for f in filas])
x = np.sqrt(notas)
x -= x.mean(2, keepdims=True)
x /= np.linalg.norm(x, axis=2, keepdims=True) + 1e-9
# Por canción y tónica: las 12 notas y las 12 del bajo, contadas desde la tónica
x = np.stack([np.roll(x, -t, 2).reshape(-1, 24) for t in range(12)], 1)
n, freno = len(x), 1e-3


def costo(w):
    p = np.concatenate([x @ w[:24], x @ w[24:48] + w[48]], 1)
    p = np.exp(p - p.max(1, keepdims=True))
    p /= p.sum(1, keepdims=True)
    c = -np.log(p[np.arange(n), verdad] + 1e-30).mean() + freno * (w[:48] ** 2).sum()
    p[np.arange(n), verdad] -= 1
    g = [np.einsum("nt,ntk->k", q, x) / n for q in (p[:, :12], p[:, 12:])]
    return c, np.concatenate([*g, [p[:, 12:].sum() / n]]) + 2 * freno * np.append(w[:48], 0)


w = minimize(costo, np.zeros(49), jac=True, method="L-BFGS-B").x
for nombre, fila in zip(("NOTAS_MAYOR", "BAJO_MAYOR", "NOTAS_MENOR", "BAJO_MENOR"), w[:48].reshape(4, 12)):
    print(nombre, [round(float(v), 2) for v in fila - fila.mean()])
print("VENTAJA_MENOR", round(float(w[48]), 2))
