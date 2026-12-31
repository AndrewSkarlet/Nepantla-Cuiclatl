# Nepantla Cuiclatl

Dice el **BPM** y la **tonalidad** de una canción, y revisa su **calidad**: hasta dónde llegan los agudos y si parece venir de un archivo
comprimido. Es parte de [Nepantla](https://github.com/AndrewSkarlet/Nepantla).

- **La biblioteca** (`src/`): Rust puro, sin dependencias y sin `unsafe`. Recibe el audio ya decodificado y devuelve el resultado. No sabe
  de archivos ni de pantallas, así que sirve para una app o dentro del motor.
- **El programa** (`programa/`): para la PC, en una terminal. Lee MP3, FLAC, M4A (AAC y ALAC), Ogg Vorbis, WAV, AIFF, CAF y MKA. No cambia
  los archivos ni usa internet.
- **La restauración** (`restauracion/`): un **experimento** aparte, para devolverle la dinámica a la música muy comprimida. Tiene su propio README.

Estado: 0.5.0, en desarrollo. Nepantla usa la 0.4.0; la 0.5.0 está en una rama.

## El programa

```sh
cd programa
cargo build --release
target/release/cuiclatl "Mi canción.flac"
target/release/cuiclatl --comparar "Carpeta de música"
```

GitHub también lo compila para Windows y Linux en cada push: está en los artefactos de la ejecución.

```
   BPM conf. u otro cuenta  Tonalidad                 conf.  Canción
  98.8    88  197.5     89  Do menor               5A    84  c1.mp3   [etiqueta: 98 BPM, Cm]
```

«u otro» es el BPM que sigue si se contó mal: el doble, la mitad, o tres por cada dos. «cuenta» dice qué tan seguro es que no.

«5A» es su lugar en la rueda Camelot: las canciones con el mismo número, o con el de al lado, suelen sonar bien juntas. `--comparar`
cuenta cuántas coinciden con sus etiquetas; `--csv` sirve para una hoja de cálculo, y `--entera` analiza toda la canción y no solo los 2
minutos del centro. `--golpes` escribe en la carpeta donde estás una copia en WAV con un clic en cada golpe, para oír si acierta.

## La biblioteca

```rust
let a = nepantla_cuiclatl::analizar(&muestras_mono, 44_100);
```

O por partes, sin guardar la canción: `Analizador::nuevo`, `agregar` y `terminar`. Lo que no se sabe es `None`.

`a.bpm` trae qué tan marcado está el ritmo, y `a.otro_bpm`, la segunda opción y qué tan seguro es que el elegido sea el bueno.

### Los golpes, para juntar dos canciones (experimento)

```rust
let g = nepantla_cuiclatl::golpes(&cancion_entera, 44_100, bpm)?;
g.valor.primero; // segundo en que empieza la cuenta: siempre cerca de 0, aunque la canción siga en silencio
g.valor.cada;    // segundos entre un golpe y otro
g.valor.entra;   // segundo en que entra el ritmo
```

- **Pide la canción entera**, desde la muestra que suena primero: los segundos se cuentan desde ahí. Por partes, `BuscaGolpes`.
- **Para igualar el tempo, usa `g.valor.bpm()`** y no el del análisis: es más exacto.
- **Sirve si el tempo es constante.** Con confianza menor de 0,6, no se debe alinear solo.
- **Antes de `entra`, los golpes son solo la cuenta hacia atrás.** Ahí la canción puede no tener ritmo, o llevar otro.
- **No sabe cuál golpe abre el compás**, y a veces los pone todos medio golpe tarde. Hay que dejar correrlos medio golpe, y de uno en uno.

### La calidad (0.5.0)

```rust
let mut b = nepantla_cuiclatl::BuscaCalidad::nuevo(44_100, 2, true); // true = buscar también las marcas de compresión
b.agregar(&muestras_intercaladas);
let c = b.terminar()?;
c.tonos;    // 32 barras, del grave al agudo, en dB
c.momentos; // graves, voces y agudos a lo largo de la canción
c.llega;    // lo más agudo que suena, en Hz
c.corte;    // dónde se acaban de golpe los agudos, si pasa
c.marcas;   // SinBuscar, Ninguna, o De(Mp3 | Aac | Vorbis)
```

- **Un corte solo no prueba nada**: también lo tienen grabaciones viejas y muchos conversores. Las marcas dicen mucho más.
- **`Ninguna` tampoco asegura nada**: a más de 256 kbps se escapan varias, y Opus no deja marcas.
- Las marcas se buscan hasta 48 kHz, y no en una canción de otra frecuencia que se convirtió: la conversión las borra.

## Qué tan bien va

### Con música de verdad

Andrew la corrió sobre 89 canciones suyas (25 de diciembre de 2026). Solo 16 traían el BPM en su etiqueta, y ninguna la tonalidad:

- **BPM:** 11 de 16 iguales a la etiqueta, y otras 4 al doble o a la mitad. La que falta dio dos tercios: va en 6/8, y es el doble del pulso
  que publica Hooktheory.
- **Tonalidad:** 7 de 8 iguales a la que publican Hooktheory (transcripciones hechas a mano) o Karaoke Version. La que falló salió a una quinta,
  y era la única de las ocho con confianza menor de 60.
- Las versiones de una misma canción (en vivo, instrumental, remix) salen en la misma tonalidad.

Son pocas, casi todas en menor, y no se han comparado con `stratum-dsp`.

### Con canciones generadas

Son 240 de 45 segundos, con tempo y tonalidad conocidos: corales de
Bach, bailes tradicionales y pop inventado, con otras partituras y otros instrumentos que las 720 con que se ajustó. El pop sale del mismo
generador en las dos partes, y eso favorece a Cuiclatl.

| | Cuiclatl | `stratum-dsp` 2.2.0, el que usa Nepantla |
|---|---|---|
| BPM correcto (±4 %) | **90 %** | 79 % |
| BPM correcto, o su doble, mitad, triple o tercio | **99 %** | 94 % |
| BPM correcto, o el de `otro_bpm` | **239 de 240** | No lo da |
| Tonalidad exacta | **83 %** | 75 % |
| Tiempo para 2 minutos de audio, en la PC | 0,4 s | 2,2 s |
| Memoria de ese proceso | 34 MB | 278 MB |

A `stratum-dsp` se le dobla lo que da menos de 70 BPM, como hace Nepantla. Con música de verdad se espera menos en los dos.

**La confianza en la cuenta**, con las mismas 240. Va aparte de la del ritmo, que es alta también cuando cuenta el doble o la mitad:

| Dice | Canciones | El BPM elegido era el bueno |
|---|---|---|
| Menos de 0,6 | 23 | 57 % |
| De 0,6 a 0,8 | 53 | 85 % |
| 0,8 o más | 164 | 97 % |

**En las lentas no sirve.** Con 60 de pop, rock y hip hop a entre 50 y 76 BPM contó el doble en 56, y en 28 de ellas con confianza de 0,8 o más. El
bueno era el otro en casi todas. En 40 en compás de tres acertó 32, y en otras 5 era el otro. Con las 89 canciones de Andrew no cambia el BPM elegido:
se comprobó con 24, y falta saber cuántas veces el otro es el bueno.

- **La confianza de la tonalidad** sirve: con 60 o más (dos de cada tres canciones) acertó el 95 %.
- **La del BPM** dice qué tan marcado está el ritmo, y no si contó el doble o la mitad. Con menos de 30, casi no se nota ninguno.

### Los golpes

Con las mismas 240 generadas, cortadas al azar al principio. Bien quiere decir a menos de 20 ms, al principio y al final:

| | De tempo fijo (180) | Con el tempo que se mueve (60) |
|---|---|---|
| Con confianza de 60 o más | 168 | 15 |
| De esas, bien | 150 (89 %) | 6 |
| De esas, medio golpe corridas | 12 | 0 |
| Error de las que están bien | 1,9 ms la mitad; 9 ms el 95 % | 11 ms la mitad; 16 ms el 95 % |

Con 23 canciones de Andrew (25 de diciembre de 2026), comparando la rejilla por partes con los ataques, medidos aparte con otro programa. Doce
sirvieron para ajustar la confianza; las otras once, no:

- **16 con confianza de 60 o más**, y en todas la rejilla sigue a los ataques, casi siempre a menos de 15 ms. En dos, alguna parte suena más
  fuerte en el contratiempo: ahí no es seguro cuál es el golpe.
- **7 con menos.** Dos cambian de tempo a la mitad (de 95 a 97, y de 115 a 118 BPM), otra varias veces, y en dos no se encontró una rejilla
  buena. En las otras dos la rejilla parece bien, y la confianza salió corta.
- Falta que alguien las oiga con los clics.

### La calidad

Con 60 canciones generadas sin comprimir y 12 copias de cada una (28 de diciembre de 2026), hechas con ffmpeg, cortadas del principio y vueltas a
pasar a 16 bits. Falta probarla con música de verdad:

| | Con marcas |
|---|---|
| **Sin comprimir** | **0 de 60** |
| MP3 a 128, 192 y 256 kbps | 180 de 180 |
| MP3 V0 y a 320 kbps | 58 y 47 de 60 |
| AAC a 128, 256 y 320 kbps | 60, 59 y 38 de 60 |
| Vorbis q3, q6 y q9 | 60, 60 y 52 de 60 |
| Opus a 128 kbps | 0 de 60: no se puede |

De las 614 encontradas, 2 en AAC salieron como Vorbis. Cuatro de las 60 sin comprimir tienen un corte seco, y ninguna viene de un archivo
comprimido: por eso el corte solo no basta. Tarda más o menos un segundo por canción en la PC.

### Lo que falla

- El BPM a la mitad en lo muy rápido: un drum and bass de 174 puede salir de 87. Y al doble en las baladas: una de 60 suele salir de 120.
- La tonalidad relativa, que tiene las mismas notas: La menor en lugar de Do mayor.
- Si la canción cambia de tempo o de tonalidad, da un solo valor. Los golpes, entonces, solo sirven en una parte, y la confianza baja.

## Cómo funciona

**BPM.** Se mide cuándo empieza cada sonido en cinco bandas, del bombo a los platillos. Después se busca cada cuánto se repite eso a 1, 2, 3
y 4 pulsos, prefiriendo lo cercano a 125, y se afina el valor con la canción entera. La segunda opción es, entre el doble, la mitad y tres por
cada dos o al revés, la que mejor se repite.

**Tonalidad.** Se buscan las notas que suenan, se corrige la afinación si no es La = 440 Hz, y se compara cuánto suena cada una, y cuánto en
el bajo, con lo que se espera en las 24 tonalidades. Esos pesos están medidos (`herramientas/ajustar.py`).

**Golpes.** Se vuelve a medir dónde empiezan los sonidos, cuatro veces más fino, y se prueban todas las rejillas parecidas al BPM dado. Gana
la que cae sobre más ataques en toda la canción. La confianza sale de en cuántas partes con ritmo
coincide: una entrada o un puente tranquilos no cuentan. El ritmo entra en el primer golpe que suena como los demás y al que le siguen otros.

**Calidad.** El espectro sale de la canción entera. Para las marcas se repite la transformada de cada códec desde todos los comienzos posibles, en
24 trozos: si el audio pasó por él, en uno de esos comienzos muchos valores quedan casi en cero, y siempre en el mismo. En lo que no se comprimió
gana uno al azar. Solo se dice que hay marcas si las partes de la canción coinciden.

## Repetir las medidas

`herramientas/generar.py` hace las canciones, `medir.py`, `medir_golpes.py` y `medir_calidad.py` comparan, y `ajustar.py` calcula los pesos. Cada una dice cómo se usa.

## Licencia

Todavía no tiene: la decide Andrew. El programa usa [Symphonia](https://github.com/pdeljanov/Symphonia) 0.6.1 (MPL-2.0) para leer los
archivos; la biblioteca, nada.
