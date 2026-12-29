"""Mide la ventana del banco de filtros de MPEG-1, la de src/marcas.rs.

    python ventana_mp3.py

Escribe un archivo de capa I, que usa el mismo banco que el MP3 y es muy simple, con un solo pulso por banda; ffmpeg, como
programa aparte, lo decodifica, y al dividir entre los cosenos de la norma queda la ventana. Pide ffmpeg y numpy. Imprime la
primera mitad, por 65536; la otra es su espejo.
"""

import subprocess
import numpy as np

BITS = 15
CERO = (1 << (BITS - 1)) - 1
BANDAS = [0, 1, 2, 3, 5, 8, 13]
PULSO = 16000


def trama(banda, pulso):
    bits = []

    def poner(v, n):
        bits.extend((v >> (n - 1 - i)) & 1 for i in range(n))

    # Cabecera: capa I, sin CRC, 448 kbps, 48 kHz y mono
    for v, n in [(0xFFF, 12), (1, 1), (3, 2), (1, 1), (14, 4), (1, 2), (0, 2), (3, 2), (0, 6)]:
        poner(v, n)
    for k in range(32):
        poner(BITS - 1 if k == banda else 0, 4)
    # Factor de escala 1.0
    poner(3, 6)
    for i in range(12):
        poner(CERO + (PULSO if pulso and i == 0 else 0), BITS)
    bits += [0] * (448 * 8 - len(bits))
    return np.packbits(bits).tobytes()


datos = b"".join(trama(b, True) + trama(b, False) * 3 for b in BANDAS) + trama(0, False) * 3
orden = "ffmpeg -v error -f mp3 -c:a mp1float -i - -f f32le -".split()
x = np.frombuffer(subprocess.run(orden, input=datos, capture_output=True, check=True).stdout, "<f4").astype(float)
n = np.arange(512)
arriba, abajo = np.zeros(512), np.zeros(512)
for j, b in enumerate(BANDAS):
    respuesta = x[j * 4 * 384 :][:512] / (PULSO * 2 / ((1 << BITS) - 1))
    coseno = np.cos((2 * b + 1) * (n + 16) * np.pi / 64)
    arriba += respuesta * coseno
    abajo += coseno**2
# Donde todos los cosenos son cero no se oye nada: sale de su espejo
visible = abajo > 1e-9
ventana = np.where(visible, np.round(arriba / np.where(visible, abajo, 1) * 65536), 0)
for i in np.flatnonzero(~visible):
    ventana[i] = ventana[512 - i]
assert abs(ventana[1:] - ventana[1:][::-1]).max() == 0
print(ventana[:257].astype(int).tolist())
