# Nepantla Cuiclatl: guía para trabajar aquí

BPM y tonalidad para [Nepantla](https://github.com/AndrewSkarlet/Nepantla). Qué hace, cuánto acierta y qué falla, en `README.md`.

## Reglas

- Se habla y se escribe en español: código, comentarios, mensajes y commits. El comentario dice por qué.
- Sin merge, PR ni publicación si Andrew no los pide. **La licencia la escoge él.**
- El repositorio es público: ni música ajena, ni datos personales, ni rutas de una máquina. Lo que genera `herramientas/` tampoco se sube.
- Nada copiado ni adaptado de GPL, LGPL ni AGPL (aubio, Essentia, libKeyFinder, BTrack y QM lo son). La biblioteca, sin dependencias.
- Un número medido se marca como medido, y dice con qué.
- Un archivo malo nunca provoca un `panic` ni un ciclo sin fin. Lo que no se sabe es `None`, nunca 0.

## Cómo se prueba

```sh
export RUSTFLAGS='-D warnings' RUSTDOCFLAGS='-D warnings'
cargo +1.100 fmt --check && cargo +1.100 clippy --all-targets && cargo +1.100 test && cargo +1.100 doc --no-deps && cargo +1.80 build
cd programa && cargo +1.100 fmt --check -- --config-path .. && cargo +1.100 clippy --locked
```

Si cambia algo del análisis, se vuelve a medir con `herramientas/medir.py` y se actualiza la tabla del README. **La parte «prueba» no se usa
para ajustar**: solo para el número final.

## Procedencia

Escrito desde cero, sin abrir el código de otros detectores. `stratum-dsp` solo se ejecutó, para comparar. Las ideas son las conocidas:
autocorrelación de los ataques, y comparar las notas con un perfil por tonalidad. Los pesos salen de `herramientas/ajustar.py`. Lo escribió un
modelo de IA, y no puede asegurar que en su entrenamiento no hubiera código parecido.

## Pendientes

1. Medir con música de verdad: `cuiclatl --comparar` sobre una carpeta con etiquetas de confianza.
2. Usarla en Nepantla, en vez de `stratum-dsp`: otro `DetectorMusical` en `motor/src/analisis/`, y subir la versión de `BPM` y `TONALIDAD`
   en `ClaseAnalisis`, que vuelve a analizar la biblioteca. Falta el OK de Andrew. Los de menos de 70 se siguen doblando ahí.
3. Decidir el doble o la mitad en lo rápido. Se probó premiar que la caja suene cada dos pulsos, y empeoró.
4. El programa no lee Opus, APE, WavPack, DSD ni los formatos de Nepantla Codecs.
5. No se ha probado en un teléfono.
