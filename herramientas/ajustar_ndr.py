"""Enseña a la red de restauracion/ a estimar cuánto bajó el limitador. Pide numpy y torch.

    python generar.py <carpeta> ajuste 0 240 limpia
    cargo run --release --example banco -- tramos tramos.f32 <carpeta>/ajuste/*.wav     (desde restauracion/)
    python ajustar_ndr.py tramos.f32 restauracion/src/pesos.bin [segundos]

Aprende con las canciones 0 a 199 y enseña cuánto se equivoca en las demás. La parte «prueba» no se usa aquí.
"""

import sys, time
import numpy as np, torch
import torch.nn as nn, torch.nn.functional as F

archivo, sale, segundos = sys.argv[1], sys.argv[2], float((sys.argv[3:] or [540])[0])
CANALES, LEJOS, LARGO = 16, [1, 2, 4, 8, 16, 32, 64], 1024
CON = ["limpia", "limitador", "limitador fuerte", "recorte y limitador", "compresor y limitador", "compresor"]
torch.manual_seed(1)
azar = np.random.default_rng(0)

# Cada renglón: canción, con qué se aplastó, cuánto bajó (-1 = no se oye), y pico, nivel y 16 bandas en dBFS
datos = np.memmap(archivo, "<f4", "r").reshape(-1, 21)
clave = datos[:, 0] * 10 + datos[:, 1]
cortes = [0, *(np.flatnonzero(np.diff(clave)) + 1), len(datos)]
canciones = []
for a, b in zip(cortes, cortes[1:]):
    q = np.array(datos[a:b])
    x, tope = q[:, 3:], q[:, 3].max()
    pegado = min((q[:, 3] >= tope - 0.5).mean() * 5, 2)
    x = np.c_[np.maximum(x - tope, -60) / 10, np.full(len(x), pegado)].astype("f4")
    canciones.append((int(q[0, 0]), int(q[0, 1]), q[:, 2], x))
# Un compresor sin limitador no deja picos pegados: enseñarlo solo hace que se toque la música limpia
aprende = [c for c in canciones if c[0] < 200 and c[1] < 5]


class Red(nn.Module):
    def __init__(s):
        super().__init__()
        s.entrada = nn.Conv1d(19, CANALES, 3, padding=1)
        s.capas = nn.ModuleList(nn.Conv1d(CANALES, CANALES, 3, padding=k, dilation=k) for k in LEJOS)
        s.salida = nn.Conv1d(CANALES, 1, 1)

    def forward(s, x):
        x = F.relu(s.entrada(x))
        for c in s.capas:
            x = x + F.relu(c(x))
        return F.softplus(s.salida(x))[:, 0] * 2


red = Red()
paso = torch.optim.AdamW(red.parameters(), 3e-3, weight_decay=1e-3)
inicio, n = time.time(), 0
while (va := (time.time() - inicio) / segundos) < 1:
    for g in paso.param_groups:
        g["lr"] = 3e-3 * min(1, n / 100 + 0.05) * (0.5 + 0.5 * np.cos(np.pi * va))
    X, Y = [], []
    for i in azar.integers(len(aprende), size=32):
        _, _, y, x = aprende[i]
        a = azar.integers(max(1, len(x) - LARGO))
        X.append(x[a : a + LARGO] + azar.normal(0, 0.01))
        Y.append(y[a : a + LARGO])
    X, Y = torch.tensor(np.stack(X)).transpose(1, 2).float(), torch.tensor(np.stack(Y))
    oye = (Y >= 0).float()
    cuantos = oye.sum(1).clamp(min=50)
    error = (red(X) - Y) * oye
    media, media_y = error.sum(1) / cuantos, (Y * oye).sum(1) / cuantos
    varia = ((error - media[:, None] * oye) ** 2 * oye).sum(1) / cuantos
    varia_y = ((Y - media_y[:, None]) ** 2 * oye).sum(1) / cuantos
    # El volumen general casi no importa: se vuelve a emparejar. Y sin dividir, las muy aplastadas pesarían más que todas
    costo = ((varia + 0.05 * media**2) / (varia_y + 0.1).sqrt()).mean()
    paso.zero_grad()
    costo.backward()
    nn.utils.clip_grad_norm_(red.parameters(), 1.0)
    paso.step()
    n += 1

with open(sale, "wb") as f:
    for p in red.parameters():
        f.write(p.detach().numpy().astype("<f4").tobytes())
with torch.no_grad():
    for k, nombre in enumerate(CON):
        r = []
        for c, con, y, x in canciones:
            if c >= 200 and con == k:
                p = red(torch.tensor(x).T[None])[0].numpy()[y >= 0]
                r.append((y[y >= 0].std(), (y[y >= 0] - p).std()))
        print(f"{nombre}: el error pasa de {np.mean(r, 0)[0]:.2f} a {np.mean(r, 0)[1]:.2f} dB")
