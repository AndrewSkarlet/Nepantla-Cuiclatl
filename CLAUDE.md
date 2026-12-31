# Nepantla Cuiclatl: guía para trabajar aquí

BPM y tonalidad para [Nepantla](https://github.com/AndrewSkarlet/Nepantla). Qué hace, cuánto acierta y qué falla, en `README.md`.

## Reglas

- Se habla y se escribe en español: código, comentarios, mensajes y commits. El comentario dice por qué.
- Sin merge, PR ni publicación si Andrew no los pide. **La licencia la escoge él.**
- Todo se escribe como en un repositorio público (Andrew decidió abrirlo el 25 de diciembre de 2026): ni música ajena, ni nombres de las canciones de Andrew, ni datos personales, ni rutas de una máquina. Lo que genera `herramientas/` tampoco se sube.
- Nada copiado ni adaptado de GPL, LGPL ni AGPL (aubio, Essentia, libKeyFinder, BTrack y QM lo son). La biblioteca, sin dependencias.
- Un número medido se marca como medido, y dice con qué.
- Un archivo malo nunca provoca un `panic` ni un ciclo sin fin. Lo que no se sabe es `None`, nunca 0.

## Cómo se prueba

```sh
export RUSTFLAGS='-D warnings' RUSTDOCFLAGS='-D warnings'
cargo +1.100 fmt --check && cargo +1.100 clippy --all-targets && cargo +1.100 test && cargo +1.100 doc --no-deps && cargo +1.80 build
cd programa && cargo +1.100 fmt --check -- --config-path .. && cargo +1.100 clippy --locked
cd ../restauracion && cargo +1.100 fmt --check -- --config-path .. && cargo +1.100 clippy --all-targets && cargo +1.100 test && cargo +1.100 doc --no-deps && cargo +1.80 build
```

Si cambia algo del análisis, se vuelve a medir con `herramientas/medir.py` y se actualiza la tabla del README. **La parte «prueba» no se usa
para ajustar**: solo para el número final.

## Procedencia

Escrito desde cero, sin abrir el código de otros detectores. `stratum-dsp` solo se ejecutó, para comparar. Las ideas son las conocidas:
autocorrelación de los ataques, y comparar las notas con un perfil por tonalidad. Los pesos salen de `herramientas/ajustar.py`. Lo escribió un
modelo de IA, y no puede asegurar que en su entrenamiento no hubiera código parecido.

**Calidad (0.5.0):** las transformadas, desde las fórmulas de las normas (ISO 11172-3, ISO 14496-3 y Vorbis I). La ventana del banco de filtros de MP3 está medida
con ffmpeg como programa aparte (`herramientas/ventana_mp3.py`), no copiada. La idea de buscar en qué comienzo quedan más ceros es conocida en
los estudios sobre audio comprimido dos veces. No se abrió código.

**NDR (`restauracion/`):** la red se entrenó aquí, con canciones generadas y limitadores nuestros (`herramientas/ajustar_ndr.py`). La sonoridad sale
de los coeficientes de la norma ITU-R BS.1770. ffmpeg solo se ejecutó, para aplastar las de «prueba». No se abrió el código de otros.

## Pendientes

1. Medir más con música de verdad: hasta ahora, 16 canciones con BPM y 8 con tonalidad (README). Para buscar la publicada sirven Hooktheory y
   Karaoke Version; songbpm no: no dice de dónde sale la suya, y en una de las ocho contradice a Karaoke Version. Faltan canciones en mayor.
2. Nepantla la usará como biblioteca (decisión de Andrew, 25 de diciembre de 2026), para las playlists inteligentes, la cola infinita y una
   consola de DJ. El adaptador está en `motor/src/analisis/cuiclatl.rs`. La fija por hash: aquí no se reescribe el historial.
   Para la consola está `golpes` (0.2.0; desde la 0.3.0 dice cuándo entra el ritmo), un **experimento sin aprobar por Andrew**. Medido con 23
   canciones suyas (README); falta que las oiga (`cuiclatl --golpes`).
   Se probó elegir entre el golpe y el contratiempo con una regresión sobre lo que suena en cada cuarto de golpe: no mejoró. Tampoco dice cuál
   abre el compás.
3. Decidir el doble o la mitad. Se probó premiar que la caja suene cada dos pulsos, y empeoró. También elegir con la regresión de `otro_bpm`: en
   «prueba» subía de 90 a 92 %, pero en «ajuste» bajaba de 91 a 90 %, y se dejó la elección de antes. Esa regresión se hizo con guiones que no
   están aquí: las 720 de «ajuste», 60 lentas (50 a 76 BPM) y 40 en compás de tres.
   **Tonalidad del inicio y del final**, medida y no puesta: en 120 generadas que suben uno o dos semitonos a la mitad, los primeros y los últimos
   30 s dan la buena en 82 y 75 %, y la canción entera da una que no es ninguna de las dos en 55 %. Pero en 23 canciones de verdad, los primeros
   30 s coinciden con la entera en 14, y no se sabe cuál tiene razón. Se puede hacer ya, analizando esos trozos.
4. El programa no lee Opus, APE, WavPack, DSD ni los formatos de Nepantla Codecs.
5. No se ha probado en un teléfono.
6. **Calidad**: probarla con música de verdad sin comprimir. Andrew la pidió el 28 de diciembre de 2026, y lo principal es no acusar a una buena: si se
   cambia un umbral de `src/marcas.rs`, se repite `herramientas/medir_calidad.py` y «Sin comprimir» tiene que seguir en 0.
7. **NDR y NPR** (idea de Andrew, 31 de diciembre de 2026): devolverle la dinámica a la música aplastada en el mastering. También el PAR por partes, que
   Andrew pidió apuntar. Plan: `docs/PLAN-restauracion.md`. Andrew pidió probarlo como módulo para Nepantla, y ver después cómo se junta con Cuiclatl.
   Están el banco, el PAR y un NDR sencillo, en `restauracion/` (ahí, lo medido). **Falta que Andrew lo oiga** con su música (`ndr`) antes de
   llevarlo a Nepantla o de empezar NPR. Para mejorarlo: enseñarle más clases de limitadores; con los ajenos rinde menos. Se probaron una regresión
   lineal y redes que miran cada tramo con sus vecinos: se quedan cerca de 20 %, contra más de 30 % de la que ve la secuencia.
