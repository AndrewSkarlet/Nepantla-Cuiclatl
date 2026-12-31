# NDR: devolver la dinámica (experimento)

Estima cuánto bajó el limitador cada instante de una canción que se aplastó para que sonara más fuerte, y se lo devuelve. **No recupera la
mezcla original**: el archivo no trae ese dato, y aquí se calcula. Idea de Andrew; el plan completo, en `docs/PLAN-restauracion.md`.

Rust puro, sin dependencias ni `unsafe`. Falta oírlo con música de verdad y probarlo en un teléfono.

## Oírlo

```sh
cd programa
cargo build --release
target/release/ndr --medir "Mi canción.flac"
target/release/ndr "Mi canción.flac"
```

Deja «(antes).wav» y «(NDR).wav», **las dos al mismo volumen**. `--cantidad 50` devuelve la mitad. GitHub lo compila para Windows y Linux en cada
push, junto a `cuiclatl`.

## Usarlo en Nepantla

```rust
let mut e = Escucha::nueva(frecuencia, canales)?; // una vez, al analizar la canción
e.agregar(&trozo);                                // f64 entrelazado, como en el motor
let perfil = e.terminar()?;                       // perfil.medida trae el PAR, entero y por partes
perfil.aplicar(frame, cantidad, perfil.espacio(cantidad), &mut trozo); // al tocar, y se puede saltar
```

- Va **antes** del remuestreo y del ecualizador: el perfil cuenta en frames del archivo.
- `espacio` son los dB que hay que bajar todo. Sin eso, el limitador de Nepantla volvería a aplastar los picos.
- Si `perfil.cambia()` es falso, `aplicar` no toca ni un bit cuando `espacio` es 0.
- No hay rampa al encenderlo ni al mover la cantidad: la pone quien lo use.
- Una extensión en APK aparte no puede cambiar el sonido (`docs/EXTENSIONES.md` de Nepantla): va dentro del motor, como los efectos.

## Qué tan bien va

Medido el 31 de diciembre de 2026 con las 240 canciones generadas de «prueba», que no se usaron para ajustar, en versión limpia. Las aplastó
ffmpeg, entre 5 y 12 dB de más, y la red solo había visto los limitadores de `examples/banco.rs`. El error es cuánto se aleja la ganancia de la de
la canción limpia, sin contar el volumen general:

| Aplastada con | Error, antes y después | Mejoran | SI-SDR | PAR: limpia, aplastada, devuelta |
|---|---|---|---|---|
| Nada | 0 | Las 240 salen idénticas | | 14,9 |
| Limitador | 1,32 → 1,05 dB (−20 %) | 200 de 240 | 15,3 → 16,6 | 14,9 · 10,1 · 12,5 |
| Limitador lento | 1,47 → 1,04 dB (−30 %) | 237 de 240 | 14,6 → 17,0 | 14,9 · 10,6 · 13,2 |
| Compresor y limitador | 1,83 → 1,65 dB (−10 %) | 130; las otras 110 no se tocaron | 13,8 → 14,6 | 14,9 · 12,5 · 13,6 |
| Saturación y limitador | 0,71 → 0,61 dB (−13 %) | 170 de 232 | 17,7 → 17,8 | 14,9 · 9,0 · 10,8 |
| Tres bandas y limitador | 1,75 → 1,57 dB (−11 %) | 166 de 170 | 12,4 → 12,9 | 14,9 · 12,4 · 13,8 |

La meta era bajar el error 30 %. Con los limitadores que ya conoce, y canciones que no, baja entre 30 y 34 % (18 % si hubo recorte en seco); con los ajenos solo llega con uno.

**Lo que falla:**

- Lo que se saturó o se recortó en seco: devuelve volumen, pero la distorsión se queda.
- Lo que solo pasó por un compresor, sin limitador, no deja picos pegados al tope: no se nota, y no se toca.
- Lo que tiene pocos golpes, como los corales: con saturación, la mitad queda un poco peor.
- Casi todo lo que se midió es de instrumentos generados. Una mezcla de verdad ya trae compresión en cada instrumento.

**PAR y «al tope».** PAR es el pico contra el promedio, en dB; un seno da 3,01. «Al tope» (`pegado`) es en cuántos tramos de 5 ms el pico
queda a menos de 0,5 dB del máximo. En 480 canciones sin comprimir no pasó de 0,28 %; con menos de 0,4 % no se toca nada.

## Qué música sirve para probar

- **La mejor pareja: la edición vieja en CD contra la remasterizada.** Muchas remasterizaciones suben el volumen, y el CD viejo sirve de «antes».
  No es perfecto: también pueden cambiar la ecualización o hasta la mezcla.
- **Las que dicen «Remastered» en una plataforma** sirven para aplicarles el NDR. No todas están aplastadas: primero, `--medir`.
- **Un vinilo digitalizado no sirve para medir.** La aguja y los filtros mueven los picos, y puede dar más PAR aunque venga del mismo master
  aplastado; además trae ruido y otra velocidad. Para comparar de oído, sí.
- Mejor sin pérdida: un MP3 también funciona, pero emborrona los picos y se le devuelve menos.

## Cómo funciona

Cada 5 ms se anota el pico, el nivel y 16 bandas. Una red de 6433 pesos (`src/pesos.bin`) ve 0,6 s para cada lado y dice cuántos dB bajó. Las
huellas que tiene a la vista son los picos amontonados en el mismo tope y lo que se hunde con cada golpe; cuáles usa de verdad no se midió. Se devuelven 6 dB como máximo, igual en los dos
canales, para no mover el estéreo.

Para repetirlo: `herramientas/generar.py … limpia`, `examples/banco.rs`, `herramientas/ajustar_ndr.py` y `herramientas/medir_ndr.py`.
