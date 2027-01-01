# <img src="assets/icon.svg" width="40" align="top" alt=""> TFT Live Overlay

Un compañero para Teamfight Tactics que sigue la partida por sí solo. Un único `.exe` nativo escrito en Rust: sin pulsar teclas, sin anuncios, sin Overwolf y sin navegador integrado.

[English](README.md) · [Deutsch](README.de.md) · **Español** · [Français](README.fr.md) · [Italiano](README.it.md) · [Polski](README.pl.md) · [Português](README.pt.md)

![Plan de una composición sobre el tablero, consejos en la tienda y el panel](docs/plan.png)

![Tres vistas del panel y la guía de una composición](docs/panels.png)

<sub>Imágenes de la prueba automática, que juega una partida simulada sobre un fondo vacío.</sub>

## Qué hace

- **Plan en el tablero** - dónde va cada campeón de tu composición y qué lleva, en pequeño para que se vea el tablero. Desaparece durante el combate y vuelve justo después. También salen el ídolo de Rock y los instrumentos de Beach Pop, si la guía los coloca
- **Aumentos** - una nota de la S a la D bajo cada carta. Si trata de un atributo que no juegas, lo dice en su lugar
- **Elección de objetos** - notas bajo las cartas de un yunque o un cofre, con los campeones de tu composición que quieren cada objeto
- **Aumentos que mueven campeones** - con Twin Guardians, Find Your Center o Strange Duet, el plan del tablero cambia los sitios
- **Composiciones** - los atributos principales con su número, objetos, sustitutos, emblemas, aumentos, el inicio y qué cambian otras variantes. Fija tus favoritas con la estrella
- **Final de partida** - quién entra en los niveles 9 y 10 y a quién sustituye cada uno
- **Desbloqueos** - la regla de cada campeón bloqueado, tu progreso cuando el tablero lo muestra y a quién poner para lograrlo. Con Smeech, también a quién cambiar durante un combate
- **Encounter** - lo especial de esta partida, leído de la pantalla. En Tocker's Trials no hay, así que allí no pregunta
- **Team Planner** - el código de tu composición se copia al elegirla, listo para pegarlo en el juego
- **Double Up** - una lista propia de composiciones, según el puesto medio en ese modo. Durante una partida así, las notas también lo siguen
- **Chuletas** - probabilidades de la tienda, manos de Twisted Fate, orbes, trucos ocultos e historial de la partida, en pestañas y con imágenes
- **Cuatro vistas** - tres que van sobre el juego: Completa con todos los motivos, Compacta con los tres próximos pasos y tu plan, o una Barra que solo dice el próximo paso. Ancha es una ventana para un segundo monitor, con todo lado a lado. La flecha de la esquina pliega el panel en la barra y lo despliega
- **Actualizaciones** - la nueva versión se instala sola y se abre la próxima vez

Inglés, alemán, español, francés, italiano, polaco y portugués de Brasil. Pensado para Tocker's Trials, clasificatorias y Double Up.

### Apagado al principio

Riot no permite que otros programas aconsejen según el estado de la partida ni que muestren a los rivales. Estas funciones lo hacen, así que están apagadas hasta que las actives en los ajustes, por tu cuenta y riesgo.

**Consejos**

- **Qué va primero** - el panel ordena los consejos por lo que no puede esperar: una elección abierta, luego la tienda, el tablero, los objetos y el oro. El primer paso destaca y lo que tiene tiempo queda abajo. Durante el combate, los cambios del tablero esperan a que termine, y antes de un carrusel suben los componentes
- **Tienda** - una etiqueta sobre las cartas que merece la pena comprar, con el motivo: en el plan, pareja, estrella, desbloquea a otro
- **Objetos** - qué construir y para quién, varias opciones buenas si la mejor no es posible y qué componente buscar. No recomienda dos veces reducir curación, armadura o resistencia mágica. También señala los objetos que lleva quien no debe, y un limpiador magnético de tu banquillo va antes que vender
- **Artefactos, objetos radiantes y emblemas** - a quién dar lo que tienes en el banquillo, según cómo acabaron las partidas con ello. Un emblema también puede liberar un sitio: el panel dice quién ya no hace falta y quién es mejor
- **Tablero** - quién del banquillo o de la tienda lo mejoraría: para el siguiente nivel de un atributo, para el plan o como coste 5 al final
- **Oro** - cuándo subir de nivel, cuándo y por quién tirar, hasta tres campeones a la vez, y la probabilidad de la próxima copia y de todas las que faltan
- **Tres estrellas de un campeón de 4 o 5 de oro** - cuántas copias faltan, cuántas tienen otros y la probabilidad con todo tu oro. Contra otros, solo cuando la mayoría de la sala está en el nivel 7 u 8
- **Composiciones que encajan** - según campeones, objetos, artefactos, emblemas y encounter, con un plan B
- **Aumentos y elección de objetos** - lo mejor para tu composición. Con Pandora's Items cuentan más los aumentos que dan objetos, y el panel dice qué componente guardar

**Rivales y probabilidad**

- La probabilidad de ganar a cada rival, qué juega, con retratos y estrellas, AD o AP, y quién tiene tus campeones
- Un aviso cuando alguien está cerca de tres estrellas en un campeón de 4 o 5 de oro, y cuántas copias debes guardar para impedirlo

**Quién está en la sala**

- Rango, puesto medio y últimos puestos, carries favoritos con retratos, one-tricks y su puesto con ese campeón, todo al empezar la partida, y quién querrá seguramente tus campeones. Para ello, los nombres de los otros jugadores van a [tactics.tools](https://tactics.tools/), que tiene sus perfiles públicos

## Consumo mínimo

| | Un núcleo de CPU | |
|---|---|---|
| Esperando al juego | 0,01 % | |
| Parte tranquila de una partida | 2,0 % | |
| El oro y la tienda cambian sin parar | 3,7 % | |
| Toda la pantalla parpadea | 11 % | |
| Memoria | | 48 MB |
| Descarga | | 1,4 MB |

Medido en la prueba automática en una máquina de GitHub, a 1920x1080. El programa mira unas pocas zonas pequeñas de la pantalla y solo lee una cuando ha cambiado. Las animaciones, la transparencia y las transiciones se apagan por separado.

## Primeros pasos

1. Descarga `TFT-Live.zip` de [Releases](https://github.com/enviGit/tft-live-overlay/releases) y descomprímelo.
2. Pon el juego en **ventana sin bordes**.
3. Abre `TFT Live.exe`. No está firmado, así que Windows puede avisarte. Déjalo en una carpeta propia: ahí van los ajustes, las imágenes y las actualizaciones.
4. Elige una composición en el panel y juega. Arrastra el panel por su parte superior adonde quieras: el programa lee el juego que hay detrás.

Necesita Windows 10 u 11 de 64 bits; para leer detrás del panel, la versión 2004 o posterior. Las imágenes y las composiciones se descargan la primera vez. Las actualizaciones salen de este repositorio y se pueden desactivar. El español se elige en los ajustes.

**F8** oculta y muestra todo.

El programa toma la tecla de venta de los atajos del juego, así que ve las ventas al instante. También puedes elegirla en los ajustes. Solo mira esa tecla, durante la partida.

## Estado

Es una versión temprana. Se ha probado con partidas grabadas y con una partida simulada; las pruebas en partidas reales acaban de empezar. Si algo falla, abre un issue con una captura. Con «Visible en capturas» en los ajustes, el panel saldrá en ella.

Un `?` significa que no se pudo leer un valor. Los encounters solo se reconocen con el juego en inglés o polaco; en otros idiomas, elige el tuyo en la lista. Los consejos de las guías quedan en el idioma de su fuente, casi siempre inglés.

## Cómo funciona

El programa lee tres archivos que el cliente de TFT escribe por sí mismo, tu región de los ajustes del cliente de Riot y unas pocas zonas pequeñas de la pantalla. No toca la memoria del juego, no inyecta nada, no intercepta la red y no envía acciones al juego. No recoge nada: ni informes, ni estadísticas, ni cuentas. Nada de una partida sale de tu ordenador, salvo los nombres de los demás si activas la sala. Los detalles, en inglés: [How it works](docs/how-it-works.md).

## Compilar

Requiere Rust y las herramientas de compilación de MSVC.

```sh
cargo build --release
cargo test
```

Para añadir un idioma, copia un archivo de [data/lang](data/lang), tradúcelo y añade una línea a `LANGUAGES` en `src/lang.rs`. `python tools/check_texts.py` muestra lo que falta.

## Licencia y aviso

El código se puede usar con la [licencia MIT](LICENSE). Los nombres, imágenes y números del juego y los consejos de las guías son de otros, y la licencia no los incluye: [lo que es de otros](THIRD-PARTY.md) (en inglés).

Proyecto de fans no oficial. Tampoco está afiliado, respaldado ni patrocinado por ninguna de las fuentes de sus datos.

TFT Live isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
