# Plan: NDR y NPR, para la música aplastada en el mastering

Idea de Andrew, 31 de diciembre de 2026. Los umbrales son metas puestas a mano.

**Cómo va:** están las etapas 0, 1 y 2, en `restauracion/`. La 2 llegó a la meta con limitadores conocidos y, de los ajenos, solo con uno; falta que Andrew la
oiga. Una curva hecha a mano no se intentó: la regresión y las redes sin memoria se quedaron cortas, y se usó una red pequeña desde ahora.

| | Qué busca | Cómo se sabe si sirve |
|---|---|---|
| **NDR**, Nepantla Dynamic Recovery | Calcular cuánto bajó el limitador cada instante, y devolverlo | Se compara con el audio de antes de comprimir |
| **NPR**, Nepantla Psychoacoustic Restoration | Que se sienta como antes, sin decir que es lo de antes | Solo oyendo, a ciegas y al mismo volumen |
| **Medidor** (PAR por partes) | Decir qué tan aplastada está una canción, y dónde | Con señales de resultado conocido |

## Qué se puede recuperar y qué no

- Lo que se aplasta es sobre todo la **dinámica** (la diferencia entre lo fuerte y lo suave), no el espectro. El espectro cambia si se comprimió por
  bandas o si la distorsión agregó armónicos.
- Un limitador multiplica cada muestra por una ganancia. Con esa ganancia se podría deshacer, pero el archivo no la trae: hay que **estimarla**. Varias
  mezclas distintas pueden terminar en el mismo master, así que nunca se sabrá con certeza cuál era.
- Si se conocen los ajustes del compresor, se puede invertir con mucha exactitud (Gorlow y Reiss, 2013). Sin conocerlos es un problema abierto.
- Lo recortado en seco se perdió. Se puede rellenar con algo creíble (Záviška y otros, 2021), no recuperar.
- Por eso la app diría «dinámica estimada», nunca «original» ni «sin comprimir».

## Dónde va

- **En este repositorio, en una biblioteca aparte** (`restauracion/`). Cuiclatl solo mide, y al subir su versión Nepantla vuelve a analizar la
  biblioteca de música: un cambio de sonido no debe provocar eso.
- Rust puro, sin dependencias ni `unsafe`, a 64 bits, en estéreo y por trozos, como la cadena de Nepantla.
- **En dos pasos**: se analiza la canción una vez y se guarda un perfil; al tocar, solo se aplica. Así no se adivina al vuelo.
- El medidor sí es análisis, y va en Cuiclatl.

## Cuidados

1. **El volumen engaña**: lo que suena más fuerte parece mejor. Toda comparación va al mismo volumen.
2. **Los picos necesitan espacio.** Devolverlos pasa de 0 dBFS y el limitador de Nepantla los volvería a aplastar: antes hay que bajar todo. El usuario
   lo notará como menos volumen.
3. **No tocar lo que está bien.** Una canción sin aplastar sale idéntica, bit por bit.
4. **Hay compresión que es parte de la canción**: la de una batería o la de una voz. Se busca deshacer la del master, con un tope de dB.
5. Encendido, la pista deja de ser bit-perfect. Apagado de fábrica.

## Etapas

Cada una termina con algo que oír o un número, y ahí Andrew decide si se sigue.

**0. El banco de pruebas.** Primero cómo saber si funciona. Las canciones de `herramientas/generar.py` se pasan por limitadores y compresores
nuestros, suaves y fuertes, y se guardan las dos versiones y la ganancia. «Ajuste» y «prueba» van separadas, y en «prueba» hay compresores que no
estén en «ajuste»: si no, solo se aprendería a deshacer los propios.

**1. El medidor.** PAR por partes, y cuánto se pega la canción a su tope. Un seno debe dar 3,01 dB, y al comprimir más, el número nunca debe subir. Se
compara con el DR y el LRA que Nepantla ya mide: si no dice nada nuevo, se usan esos.

**2. NDR mínimo.** Deshacer un limitador que actúa sobre todo el sonido a la vez: se buscan los ataques que llegan pegados al tope, se estima cuánto
les falta y se devuelve con una curva suave, con tope de 6 dB. Sale en WAV desde el programa, al mismo volumen que la entrada.
*Se sigue si* el error de la ganancia baja al menos 30 % contra no hacer nada, y las canciones sin comprimir no cambian.

**3. NPR mínimo.** Ataques más marcados, y después espacio entre los canales con los graves al centro, uno por uno. Nepantla ya tiene «sonido más
abierto», reverberación y crossfeed: se reutiliza la idea y se ajusta a cada canción según el medidor. La suma en mono no debe perder nada.
*Se sigue si* Andrew lo prefiere a ciegas en al menos 12 de 16 intentos (por azar pasa el 4 % de las veces).

**4. Lo difícil de NDR.** Rellenar lo recortado, y después compresión por bandas.

**5. A Nepantla.** Primero medir en un teléfono lo que gasta. Un botón con cantidad, y otro para comparar al mismo volumen.

**Solo si la etapa 2 se queda corta: una red neuronal.** Jeon y Lee (2023) estiman la ganancia muestra por muestra con una, y reportan 24,0 dB de SI-SDR.
Pide miles de canciones para entrenar y pesa más en un teléfono. No se abre su código sin revisar antes la licencia.

## Lo que decide Andrew

1. Si le gusta cómo suena el NDR, y con qué cantidad.
2. Si se lleva a Nepantla, o si antes se mejora.
3. Cómo se junta con Cuiclatl, donde caben el PAR y «al tope».

## Referencias

De estas solo se leyeron resúmenes:

- Gorlow y Reiss, *Model-Based Inversion of Dynamic Range Compression*, IEEE TASLP, 2013.
- Sun, Fourer y Maaref, inversión sin conocer los ajustes, [arXiv 2411.04337](https://arxiv.org/abs/2411.04337).
- Jeon y Lee, *Music De-limiter Networks via Sample-wise Gain Inversion*, [arXiv 2308.01187](https://arxiv.org/abs/2308.01187).
- Záviška, Rajmic, Ozerov y Rencker, comparación de métodos contra el recorte, [arXiv 2007.07663](https://arxiv.org/abs/2007.07663).
