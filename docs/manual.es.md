# Manual de KeyTune

KeyTune es un reproductor de medios pensado para usarse con el teclado, con la accesibilidad en primer lugar. Funciona bien con playlists, con la navegación por carpetas y con la vuelta al punto en el que lo dejaste la última vez.

Este proyecto se desarrolló con asistencia de IA, incluidos GitHub Copilot, Codex de OpenAI y Claude Code de Anthropic.

Aquí encontrarás las funciones de la aplicación y el paso a paso de las tareas más comunes. Si solo quieres empezar a escuchar, lee [Primeros pasos](#primeros-pasos) y [Cómo abrir medios](#como-abrir-medios). El resto sirve de consulta.

## Qué ofrece KeyTune

- Reproducción de audio y vídeo controlada con el teclado
- Playlists en pestañas, con una cola de reproducción independiente
- Explorador de carpetas junto a las pestañas
- Búsqueda en la playlist o en la carpeta actual, con navegación entre los resultados
- Biblioteca inteligente: búsqueda global, favoritos, valoraciones, historial y reanudación por archivo
- Temporizador con duraciones predefinidas o pausa al final de la pista
- Capítulos, marcadores y repetición A-B dentro de la pista, para audiolibros, pódcasts, vídeos y práctica
- Ecualizador para todas las pestañas o solo para una, con preajustes y presets propios
- Panel de letras con búsqueda automática y letra sincronizada, que sigue la canción
- Pestaña KeyTube, con YouTube Music y YouTube (`Ctrl+Shift+Y`)
- Transmisiones en vivo de YouTube, con audio y vídeo opcional
- Radios en línea de todo el mundo (`Ctrl+Shift+N`)
- Podcasts, con búsqueda en el directorio de Apple, suscripciones y reanudación (`Ctrl+Shift+P`)
- Descarga de canciones y vídeos de YouTube (`Ctrl+Shift+B`)
- Conversión de audio y vídeo entre formatos (`Ctrl+Shift+K`)
- Editor de etiquetas: título, artista, álbum, número de pista y portada, de un archivo o de varios (`Ctrl+I`)
- ReplayGain, que reproduce cada pista con el volumen guardado en sus etiquetas
- AutoDJ, que mezcla las pistas de la playlist
- Plugins y marketplace
- Restauración de lo que estaba abierto en la última sesión
- Anuncios para lectores de pantalla

## Primeros pasos

1. Descarga el `KeyTune-Setup.exe` más reciente desde la página de [releases](https://github.com/ed-fe/KeyTune/releases).
2. Ejecuta el instalador y sigue los pasos. En la página de tareas adicionales puedes crear un acceso directo en el escritorio y elegir qué formatos de audio, vídeo y playlist asociar a KeyTune. Todo es opcional y viene sin marcar. Asociar un formato ofrece **Abrir con KeyTune** en el Explorador. Para formatos de audio y vídeo asociados, **Añadir a la lista de KeyTune** aparece aunque otro reproductor sea el predeterminado. Para que abra esos archivos por sí solo, aún hay que definirlo como predeterminado en la configuración de Windows.
3. A partir de ahí, cuando haya una versión nueva, KeyTune muestra las novedades y pide confirmación antes de descargar e instalar (consulta [Actualizaciones](#actualizaciones)).

KeyTune reproduce los medios con el runtime de MPV, y el instalador ya lo incluye. Si el reproductor se abre pero no reproduce nada, consulta [Solución de problemas](#solucion-de-problemas).

Para usarlo sin instalador, consulta [Versión portátil](#version-portatil).

## Versión portátil

`KeyTune-Portable.zip` es KeyTune sin instalador. Extrae el zip en una carpeta o en un pendrive y abre `KeyTune.exe`. El archivo `portable.ini` en esa misma carpeta, aunque esté vacío, activa el modo portátil. Sin él, KeyTune guarda los datos en Windows, como la versión instalada.

La configuración, la sesión, la biblioteca, los registros, los plugins, la cuenta de YouTube y los recursos descargados quedan en la carpeta `data`, junto al ejecutable. Borrar `data` empieza de cero. Si llevas la carpeta entera a otro equipo, esos datos van con ella.

Si la carpeta portátil es de solo lectura, KeyTune avisa al abrirse y guarda los datos en este equipo, en `%APPDATA%\KeyTune`. Cada carpeta portátil se abre en su propia instancia, aunque la versión instalada esté abierta.

Para actualizar, usa **Ayuda > Comprobar actualizaciones**. KeyTune comprueba la integridad de `KeyTune-Portable.zip` y que incluya el ejecutable antes de cerrarse. `KeyTuneUpdater.exe` sustituye los archivos del programa, conserva `portable.ini` y `data`, y vuelve a abrir KeyTune. Si la sustitución falla, el actualizador intenta restaurar los archivos y volver a abrir la versión anterior. Si algún archivo no se puede restaurar, el actualizador indica dónde guardó la copia de seguridad en `data`. El registro está en `data/portable-update.log`.

El modo portátil no registra KeyTune como reproductor predeterminado por sí solo. Si lo pides en **Configuración > Preferencias > General > Asociación de archivos**, en **Registrar como reproductor predeterminado** o **Anular registro de asociaciones**, KeyTune avisa que la opción se guarda en el Windows de este equipo. Las asociaciones de la copia portátil se registran por separado de las de la versión instalada. Los atajos globales y los controles de multimedia de Windows siguen funcionando.

## Interfaz

La primera vez que lo abres, la ventana muestra una pestaña de playlist vacía. Tiene estas áreas:

- **Barra de menús**, arriba: **Archivo**, **Reproducción**, **Ver**, **Biblioteca**, **Pestañas**, **Configuración** y **Ayuda**.
- **Área de pestañas**, que ocupa casi toda la ventana. Cada pestaña es una playlist (consulta [Playlists, carpetas y pestañas](#playlists-carpetas-y-pestanas)) y se divide en dos partes lado a lado: a la izquierda, el navegador de elementos, que es la lista de la playlist; a la derecha, el área del reproductor. Para un vídeo, el área del reproductor muestra el cuadro de vídeo. Para audio, o sin nada cargado, muestra un texto de apoyo en letra grande con los atajos más usados. `Alt+Enter`, o **Ver > Vídeo a pantalla completa**, deja solo el área del reproductor ocupando toda la pantalla; `Alt+Enter` o `Esc` vuelven.
- **Explorador de carpetas**, a la izquierda de las pestañas cuando se abre con `Ctrl+E`. Muestra las carpetas y los archivos de medios del equipo (consulta [Explorador de carpetas](#explorador-de-carpetas)).
- **Panel de tiempo**, debajo de las pestañas: tiempo transcurrido, duración, barra de progreso y un resumen de los atajos principales.
- **Barra de estado**, en el borde inferior: el resultado de la última acción.

`Tab` o `Ctrl+B` alternan el foco entre el navegador de elementos y el reproductor (con el explorador abierto, `Tab` también pasa por él). `F1`, en cualquier momento, abre la ayuda rápida de atajos.

En Preferencias y en los diálogos, la etiqueta de cada campo tiene una letra subrayada: `Alt` con esa letra lleva el foco directo al campo, sin pasar por los demás con `Tab`.

## Cómo abrir medios

Hay tres formas de poner medios en KeyTune: abrir, pegar y usar el explorador de carpetas. Las tres funcionan igual: lo que entra va a la **playlist actual** y empieza a sonar. La excepción es `Enter` sobre un archivo del explorador de carpetas, que reproduce el archivo sin ponerlo en la playlist, en la pestaña **Fuera de la playlist** (consulta [Explorador de carpetas](#explorador-de-carpetas)). Lo mismo vale para un archivo abierto desde el Explorador de archivos de Windows. Con `Shift`, entra **sin reproducir**, al final de la lista, y lo que sonaba continúa.

| Para | Reproduciendo | Sin reproducir |
| --- | --- | --- |
| Elegir archivos | `Ctrl+O` (**Archivo > Abrir...**) | `Ctrl+Shift+O` (**Archivo > Abrir sin reproducir...**) |
| Pegar del portapapeles | `Ctrl+V` | `Ctrl+Shift+V` |
| Usar el explorador de carpetas | `Enter` | `Shift+Enter` |

- Un archivo `.m3u` o `.m3u8` abierto con `Ctrl+O` se convierte en una playlist.
- `Ctrl+V` acepta enlaces, rutas en texto y archivos o carpetas copiados en el Explorador de archivos de Windows. De una carpeta entran todos los medios, incluidos los de las subcarpetas. Los enlaces de playlist de YouTube Music se reconocen por el parámetro `list=` y se abren como la playlist completa.

Para empezar una lista aparte, crea una playlist nueva con `Ctrl+T` y abre o pega en ella. Para abrir un enlace, cópialo y usa `Ctrl+V`.

Formatos de medios compatibles directamente:

- Audio: `.mp3`, `.wav`, `.flac`, `.aac`, `.ogg`, `.oga`, `.m4a`, `.opus`, `.wma`, `.aiff`, `.aif`, `.ac3`, `.mka`, `.wv`, `.ape`.
- Vídeo: `.mp4`, `.m4v`, `.mkv`, `.avi`, `.mov`, `.webm`, `.flv`, `.wmv`, `.mpg`, `.mpeg`, `.3gp`, `.ts`, `.m2ts`, `.mts`, `.ogv`.

**Archivo > Recientes** guarda, en listas separadas, los últimos archivos, carpetas y playlists que usaste.

### Escuchar un archivo directamente desde el Explorador de archivos de Windows

Con KeyTune definido como reproductor predeterminado, `Enter` sobre un archivo de audio en el Explorador de archivos abre el **reproductor rápido**: una ventana pequeña que reproduce el archivo al momento, sin cargar pestañas, playlists ni la sesión anterior.

1. En el Explorador de archivos, selecciona el archivo y pulsa `Enter`.
2. Escucha. El lector de pantalla anuncia el nombre del archivo en el título de la ventana.
3. Pulsa `Esc` o `Alt+F4` para cerrar.

`Enter` sobre otro archivo, con el reproductor rápido abierto, cambia lo que suena por el archivo nuevo, en la misma ventana. El foco sigue en el Explorador de archivos, y KeyTune no anuncia nada: oyes empezar el archivo nuevo.

En el menú contextual de un archivo de audio o vídeo asociado (`Shift+F10` en el Explorador), elige **Añadir a la lista de KeyTune**. La opción aparece aunque otro reproductor sea el predeterminado. Con KeyTune abierto, los archivos seleccionados entran al final de la lista, del mismo modo que `Ctrl+Shift+V`: la música sigue, la pestaña no cambia y la ventana no pasa al frente. Se pueden seleccionar varios a la vez, y el lector de pantalla dice cuántos entraron. Si KeyTune está cerrado, los archivos se abren como con **Abrir con KeyTune**.

| Acción | Atajo |
| --- | --- |
| Reproducir o pausar | `Espacio` |
| Retroceder o avanzar | `Flecha izquierda` / `Flecha derecha` |
| Retroceder o avanzar 1 minuto | `Shift+Flecha izquierda` / `Shift+Flecha derecha` |
| Volumen | `Flecha arriba` / `Flecha abajo` |
| Ir al inicio o al final | `Home` / `End` |
| Velocidad | `]` aumenta, `[` disminuye, `\` vuelve a la normal |
| Oír el tiempo, el volumen o el estado | `T` / `V` / `S` |
| Continuar en KeyTune completo | `Ctrl+Enter` (o el botón **Continuar en KeyTune completo**) |
| Cerrar | `Esc` o `Alt+F4` |

Las teclas y los anuncios son los mismos del reproductor de la ventana principal: cambiar el volumen o avanzar no dice nada, y `V` y `T` dicen el volumen y el tiempo cuando quieras.

`Ctrl+Enter` abre la ventana principal y lleva el medio a una playlist nueva. El sonido no se interrumpe: el medio sigue sonando desde donde estaba, con el mismo volumen y la misma velocidad, mientras vuelven las pestañas de la última sesión. Abrir KeyTune desde el menú Inicio con el reproductor rápido abierto hace lo mismo.

El reproductor rápido no guarda nada: el archivo no entra en los recientes, en el historial ni en la sesión, y el volumen cambiado en él vale solo hasta cerrarlo o hasta continuar en KeyTune completo, que lo mantiene. Empieza con el volumen de la última sesión, o con el volumen predeterminado si la sesión no se restaura.

Se abren directamente en la ventana principal, como antes: playlists `.m3u` y `.m3u8`, vídeos cuando la salida de vídeo está activada, y cualquier archivo cuando KeyTune completo ya está abierto. Con KeyTune completo abierto, el archivo suena en la pestaña **Fuera de la playlist**, la misma de `Enter` en el explorador de carpetas: se reemplaza con cada archivo abierto, la reproducción se detiene cuando termina y tus playlists quedan como están. Para juntar archivos en una playlist, usa **Añadir a la lista de KeyTune**. Para que el archivo entre en la playlist actual, como antes, desmarca **Reproducir archivos abiertos sin ponerlos en la playlist** en `Ctrl+,` > **Reproducción**. Para usar siempre la ventana principal, desmarca **Usar el reproductor rápido al abrir archivos desde Windows** en `Ctrl+,` > **General**.

## Reproducción

### Atajos de reproducción

| Tecla | Qué hace |
| --- | --- |
| `Espacio` | Reproducir o pausar |
| `Enter` | Con el foco en el reproductor, reproducir la playlist de la pestaña a la vista, desde donde se detuvo |
| `Flecha izquierda` / `Flecha derecha` | Retroceder o avanzar en el medio (el paso se configura en **Preferencias > Reproducción**) |
| `Shift+Flecha izquierda` / `Shift+Flecha derecha` | Retroceder o avanzar 1 minuto |
| `Inicio` / `Fin` | Ir al principio o al final del medio |
| `Re Pág` / `Av Pág` | Capítulo anterior o siguiente, cuando el medio tiene capítulos |
| `Ctrl+Alt+P` | Lista de capítulos del medio actual |
| `Ctrl+M` | Crear un marcador en la posición actual |
| `Shift+Re Pág` / `Shift+Av Pág` | Marcador anterior o siguiente |
| `Ctrl+Alt+M` | Lista de marcadores del medio actual |
| `L` | Repetición A-B: marcar el inicio del tramo, luego el final, luego desactivar |
| `Shift+L` | Repetir desde el marcador actual hasta el siguiente |
| `Flecha arriba` / `Flecha abajo` | Subir o bajar el volumen del monitoreo, si está activo, o de la reproducción |
| Sin atajo predeterminado | **Subir el volumen de la transmisión** / **Bajar el volumen de la transmisión**, con el monitoreo activo |
| `Ctrl+.` | Detener |
| `Ctrl+RePág` / `Ctrl+AvPág` | Pista anterior o siguiente |
| `Alt+Flecha izquierda` / `Alt+Flecha derecha` | Lo mismo, como alternativa |
| `Alt+Flecha arriba` / `Alt+Flecha abajo` | Mover el elemento actual hacia arriba o hacia abajo en la playlist |
| `Alt+Inicio` / `Alt+Fin` | Ir al primer o al último elemento de la playlist |
| `E` | Alternar el modo aleatorio |
| `R` | Alternar el modo de repetición |
| `]` / `[` | Subir o bajar la velocidad |
| `\` | Volver a la velocidad normal |
| `Shift+]` / `Shift+[` | Subir o bajar el tono, en semitonos |
| `Shift+\` | Volver al tono original |
| `Ctrl+Alt+S` | Guardar una copia del medio actual con el tono, la velocidad y los efectos activos |
| `Alt+D` | Elegir la salida de audio |
| `Ctrl+Alt+L` | Mostrar u ocultar el panel de letras |
| `Ctrl+Alt+V` | Activar o desactivar la salida de vídeo |
| `Ctrl+Alt+G` | Leer o dejar de leer los subtítulos de un archivo local |
| `Alt+Enter` | Vídeo a pantalla completa (`Esc` también sale) |
| `Ctrl+Shift+F` | Poner el elemento seleccionado en la cola |
| `Ctrl+Shift+Q` | Gestionar la cola |
| `Ctrl+Shift+D` | Configurar el temporizador |
| `T`, `V`, `S` | Anunciar el tiempo, el volumen y el estado |

Los atajos de YouTube Music, de descargar, de convertir y de editar etiquetas están en [KeyTube](#keytube-youtube-y-youtube-music), [Descargar de internet](#descargar-de-internet), [Convertir medios](#convertir-medios) y [Editar etiquetas](#editar-etiquetas).

`Ctrl+W` cierra la pestaña activa. `Ctrl+Shift+W` cierra, o descarga de memoria, solo el medio actual.

### Escuchar por auriculares mientras transmites

En Windows, KeyTune puede copiar el sonido de la salida principal a otro dispositivo. La copia incluye el audio de otros programas que usan esa salida de Windows y llega a los auriculares con un pequeño retraso. La opción viene desactivada y funciona en la ventana principal.

1. Pulsa `Ctrl+,` (o abre **Configuración > Preferencias**) y ve a la pestaña **Reproducción**.
2. En **Dispositivo de audio**, elige la tarjeta que alimenta RadioBOSS.
3. En el grupo **Salida de monitoreo**, marca **Activar monitoreo**.
4. En **Dispositivo de monitoreo**, elige los auriculares o altavoces en otra salida de Windows.
5. Ajusta el **Volumen del monitoreo** y el **Volumen de la transmisión**. El volumen de la transmisión empieza al 100 %.
6. Pulsa **Guardar**.

Las flechas de volumen, incluidos los atajos globales `Ctrl+Alt+Shift+Flecha arriba` y `Ctrl+Alt+Shift+Flecha abajo`, pasan a ajustar los auriculares. Los avisos de monitoreo siguen la categoría **Reproducción** en **Avisos que hablan**. `V` y `S` anuncian los dos volúmenes. Para ajustar desde el teclado el nivel que llega a RadioBOSS, asigna teclas a **Subir el volumen de la transmisión** y **Bajar el volumen de la transmisión** en [Personalizar el teclado](#personalizar-el-teclado).

Si se desconectan los auriculares, KeyTune avisa y la transmisión continúa. Para que las flechas vuelvan a controlar la salida principal, desmarca **Activar monitoreo** y guarda. KeyTune anuncia el volumen recuperado para esa salida.

### Cola de reproducción

La cola define qué suena después de la pista actual, sin depender del orden de la playlist que estás viendo. Siempre pertenece a la playlist que está sonando.

`Ctrl+Shift+F` (o **Reproducción > Cola de reproducción > Agregar a la cola de reproducción**) pone un elemento en la cola o lo quita. `Ctrl+Shift+Q` (o **Reproducción > Cola de reproducción > Gestionar cola de reproducción**) muestra la cola y deja quitar, reordenar o vaciar.

### Temporizador

El temporizador pausa la reproducción pasado un tiempo acordado, útil para escuchar algo antes de dormir. **Pausa** en lugar de detener: la posición queda guardada y `Espacio` continúa desde donde se quedó.

Ábrelo con `Ctrl+Shift+D` o **Reproducción > Temporizador**. Las opciones:

- **Duraciones predefinidas**: 5, 10, 15, 30, 45, 60, 90 o 120 minutos, directamente en el submenú.
- **Tiempo personalizado**: de 1 a 720 minutos, en el cuadro de configuración.
- **Al final de la pista actual**: la reproducción termina cuando acabe la pista, sin avanzar, sin repetir y sin traer contenido relacionado. No vale para transmisiones en vivo.
- **No usar temporizador**: cancela la programación.

El submenú también tiene **Tiempo restante** y **Cancelar temporizador**. El reproductor avisa cuando faltan 5 minutos y cuando falta 1.

### Letras

`Ctrl+Alt+L`, o la casilla **Letras** del panel de tiempo, muestra u oculta el panel de letras. Al cambiar de pista, KeyTune busca la letra por sí solo, primero en LRCLIB y después en YouTube Music. En LRCLIB, la búsqueda usa el artista, el título y la duración de la pista, lo que ayuda a encontrar la versión correcta de la canción; los adornos de los títulos de video, como *(Official Video)*, quedan fuera.

Cuando LRCLIB tiene la letra sincronizada, el encabezado del panel dice *LRCLIB, sincronizada* y la letra sigue la canción:

- **Línea actual**, justo debajo de la letra, muestra la parte que está sonando.
- Con el foco fuera del campo de la letra, el cursor va solo a la línea que está sonando, y al abrir el panel caes directamente en ella. Mientras lees con las flechas, el cursor se queda donde lo dejaste.
- **Leer en voz la línea actual** (`Alt+O`) hace que el lector de pantalla diga cada línea cuando empieza. La opción se guarda y solo habla con el panel abierto y los anuncios de accesibilidad activados.

Sin letra sincronizada, el panel muestra la letra simple, de LRCLIB o de YouTube Music, y **Línea actual** avisa que la letra no sigue la canción.

Sin internet, el panel avisa que no pudo buscar la letra. KeyTune lo intenta de nuevo cuando vuelves a abrir el panel con `Ctrl+Alt+L`.

En el campo de la letra, `Flecha abajo` en la última línea lleva a **Leer en voz la línea actual** y de ahí al botón **Copiar letra completa** (`Alt+C`), que lleva el texto al portapapeles; `Flecha arriba` vuelve. `Esc` cierra el panel desde cualquiera de ellos.

### Capítulos

Los audiolibros en M4B, los pódcasts en MP3 y muchos vídeos dividen el medio en capítulos. `Re Pág` y `Av Pág` (o **Reproducción > Capítulos, marcadores y repetición A-B**) van al capítulo anterior o al siguiente, y KeyTune dice el nombre del capítulo y su posición, como "Entrevista, capítulo 3 de 8". Pasados 3 segundos dentro de un capítulo, `Re Pág` vuelve a su comienzo; pulsada justo al principio, va al de atrás. Estas teclas valen con el foco en el reproductor; en una lista de elementos, `Re Pág` y `Av Pág` siguen desplazando la lista, y lo mismo vale para los marcadores con `Shift`.

`Ctrl+Alt+P` (o **Ver capítulos del medio actual...**) abre la lista con el nombre y el comienzo de cada capítulo, ya en el capítulo que suena. `Enter` va directo al elegido.

Mientras el medio suena, KeyTune dice el nombre de cada capítulo que empieza. Este aviso tiene su propia categoría en **Avisos que hablan**, **Capítulo que empezó durante la reproducción**, para desactivar solo ese.

Los capítulos vienen del propio archivo: M4B y M4A, MP3 con capítulos, MKV, OGG y lo demás que lee MPV. En los vídeos de YouTube sin capítulos en el archivo, KeyTune busca los de la página del vídeo. Con el resolvedor YouTube.js activado, esa búsqueda se hace sola cuando empieza el vídeo; sin él, solo cuando lo pides, porque es más lenta, y KeyTune dice "Cargando los capítulos" hasta que termina. Las transmisiones en vivo no tienen capítulos.

### Marcadores

Un marcador guarda un punto de la pista para que vuelvas a él después: la página del audiolibro donde te quedaste, la pregunta de la entrevista, el pasaje para estudiar.

- `Ctrl+M` (o **Reproducción > Capítulos, marcadores y repetición A-B > Crear marcador en la posición actual**) crea un marcador donde está el medio. A menos de 1 segundo de un marcador que ya existe, KeyTune avisa y no crea otro.
- `Shift+Av Pág` y `Shift+Re Pág` van al marcador siguiente y al anterior, y KeyTune dice su nombre y su tiempo.
- `Ctrl+Alt+M` (o **Ver todos los marcadores...**) abre la lista de marcadores del medio actual. En ella, `Enter` o **Ir al marcador** va al elegido, **Nuevo marcador aquí** crea uno en la posición actual, **Renombrar...** (o `F2`) le da un nombre y **Eliminar** (o `Supr`) lo quita.

Sin nombre, el marcador se llama "Marcador 1", "Marcador 2" y así sucesivamente, por su orden en la pista. Para volver al nombre automático, renómbralo con el campo vacío.

Los marcadores se guardan en el archivo `bookmarks.json`, en la carpeta de datos de KeyTune, para cada archivo o enlace. Los de un vídeo de YouTube sirven para cualquier enlace del mismo vídeo, también en YouTube Music. Un archivo que cambia de carpeta o de nombre pierde sus marcadores. Las transmisiones en vivo no admiten marcadores.

### Repetición A-B

La repetición A-B reproduce un tramo de la pista una y otra vez, hasta que la desactives: el estribillo para aprender la letra, el solo para sacarlo con el instrumento, una frase de un curso de idiomas. La tecla es `L`, con el foco en el reproductor, y los mismos comandos están en **Reproducción > Capítulos, marcadores y repetición A-B**.

1. Al principio del tramo, pulsa `L`. KeyTune dice la posición y pide el final.
2. Al final del tramo, pulsa `L` otra vez. El medio vuelve al principio del tramo y lo repite.
3. Para desactivarla, pulsa `L` una vez más (o **Desactivar la repetición A-B**). El medio sigue sonando desde ahí.

El tramo debe durar al menos medio segundo. Si marcas el final antes del inicio, KeyTune los intercambia.

Con marcadores, `Shift+L` (o **Repetir entre los marcadores**) repite desde el marcador en que está el medio hasta el siguiente. Antes del primer marcador, repite desde el principio de la pista hasta él. Consulta [Marcadores](#marcadores).

- Mientras el tramo se repite, la pista no llega al final: la siguiente no empieza, y ni el crossfade ni el AutoDJ entran.
- Cambiar de pista desactiva la repetición y olvida el inicio marcado.
- `S` (anunciar el estado) dice el tramo que se repite, o el inicio ya marcado.
- Las transmisiones en vivo no admiten repetición A-B.

## Playlists, carpetas y pestañas

Cada playlist vive en una pestaña, lo que ayuda a separar contextos: una lista para escuchar ahora, una colección organizada, una de pruebas. La pestaña a la vista decide qué aparece en el navegador de elementos.

Cambiar de pestaña no toca lo que está sonando: puedes recorrer las playlists, o crear una nueva con `Ctrl+T`, sin interrumpir la música. Una playlist solo asume la reproducción cuando reproduces algo en ella.

- `Enter` sobre un elemento lo reproduce, y su playlist pasa a ser la que suena.
- Cada playlist guarda la pista y la posición en que se detuvo. `Enter` sobre esa pista, en una playlist que no es la que suena, retoma desde ese punto en vez de empezar de nuevo.
- `Espacio`, las flechas de avance y de volumen, **Siguiente** y **Anterior** actúan siempre sobre lo que está sonando, sea cual sea la pestaña a la vista. Si no hay nada cargado, `Espacio` retoma la playlist a la vista.
- `Enter`, con el foco en el reproductor, pasa la reproducción a la playlist a la vista: vuelve a sonar desde donde se había detenido, y la que sonaba guarda su posición.
- Aleatorio y repetición también valen para la playlist que está sonando. Si no hay nada cargado, valen para la playlist a la vista. El modo de repetición tiene cuatro opciones: desactivada, repetir la pista actual, repetir la playlist y **Reproducir solo esta pista**, que reproduce la pista o el vídeo actual hasta el final y se detiene. Con la **Reproducción automática** desactivada (Preferencias, o el menú Reproducción), lo que eliges suena hasta el final y se detiene, sin reproducir la siguiente.
- El título de la ventana y el estado (`S`) dicen qué está sonando. `S` también dice la pestaña a la vista cuando es otra.

### Atajos de pestañas y elementos

- `Ctrl+T`: nueva pestaña de playlist
- `Ctrl+W`: cerrar la pestaña actual
- `Ctrl+Tab` / `Ctrl+Shift+Tab`: pestaña siguiente o anterior
- `Ctrl+Shift+E`: ecualizador
- `Ctrl+Alt+.` y `Ctrl+Alt+,`: preset siguiente y anterior del ecualizador, como quien gira el dial
- `Ctrl+C`: copiar la selección como texto y, en el caso de archivos del equipo, también como archivos. Se puede pegar en otra playlist, en un campo de texto o en el Explorador de Windows
- `Ctrl+Shift+C`: copiar el enlace o la ruta del medio actual (en el explorador de carpetas, la ruta de la selección)
- `Ctrl+Shift+S`: guardar la playlist actual
- `Ctrl+B`: alternar el foco entre el navegador de elementos y el reproductor
- `Ctrl+F`: buscar un elemento en la playlist o en la carpeta actual
- `Ctrl+G`: buscar en toda la biblioteca
- `Ctrl+D`: marcar o desmarcar como favorita la selección
- `Ctrl+0` a `Ctrl+5`: valorar la selección de cero a cinco estrellas
- `Ctrl+Shift+H`: historial de reproducción
- `Ctrl+Shift+R`: seguir escuchando lo que quedó a medias
- `F3` / `Shift+F3`: resultado siguiente o anterior de la búsqueda

### Navegador de elementos

El navegador está a la izquierda de cada pestaña y lista los elementos de la playlist. Lo que está sonando lleva `▶` al principio de la línea.

- `Enter`: reproduce el elemento seleccionado.
- `Delete`: quita el elemento de la playlist.
- `Shift+F10`: abre el menú contextual del elemento o de la selección. Además de copiar, pegar (reproduciendo o no) y quitar, el menú trae las acciones de YouTube cuando la selección tiene elementos de ese origen: **Me gusta**, **No me gusta**, **Ver detalles**, **Ver comentarios** y **Agregar a la playlist de YouTube Music...**. Cuando la pestaña es una playlist tuya de YouTube Music, también aparece **Quitar de la playlist de YouTube Music**. Consulta [Gestionar playlists de YouTube Music](#gestionar-playlists-de-youtube-music).
- `Tab` o `Esc`: devuelve el foco al reproductor.

### Cómo funcionan las listas

El explorador de carpetas, KeyTube, las radios en línea y los podcasts se recorren del mismo modo: entras en los elementos, ves lo que hay dentro y vuelves. Las teclas son las mismas en todos.

- `Enter`: entra en el elemento cuando contiene otros elementos (una carpeta, un canal, un artista, un país) y **reproduce** cuando es algo que suena (un archivo, una pista, un vídeo, una radio). Los álbumes y las playlists entran completos en la playlist actual.
- `Shift+Enter`: añade a la playlist actual **sin reproducir**.
- `Flecha derecha`: muestra lo que hay dentro del elemento, en la misma lista, incluso cuando `Enter` reproduciría.
- `Retroceso`: vuelve a la lista anterior, con la selección en el elemento que habías abierto. En KeyTube, en las radios y en los podcasts, `Flecha izquierda` y `Alt+Flecha izquierda` también vuelven.
- `Flecha abajo` o `AvPág` en el último elemento: carga más, en KeyTube, en las radios y en los podcasts.
- Letras: saltan al elemento que empieza por ellas.
- `Shift+F10`, la tecla Aplicaciones o el botón derecho del ratón: abren el menú de acciones del elemento.
- Selección múltiple: `Shift+Flechas` seleccionan un intervalo y `Ctrl+Flechas` mueven el foco sin cambiar la selección. `Ctrl+Espacio` marca o desmarca el elemento con el foco (en el explorador, `Ctrl+Espacio` abre la ordenación).

### Explorador de carpetas

`Ctrl+E` (o **Archivo > Explorador de carpetas**) abre, a la izquierda de las pestañas, la lista de carpetas y de archivos de medios del equipo. No ocupa una pestaña: se queda junto a cualquier playlist y sirve para montarla poco a poco, sin interrumpir lo que suena. Con el foco en él, `Ctrl+E` cierra la lista; con el foco en otro sitio, lleva el foco hasta ella.

Empieza en **Este equipo**, con las carpetas Música, Vídeos, Descargas, Escritorio y Documentos y las unidades de disco. La carpeta en la que te quedaste y la ordenación elegida quedan guardadas para la próxima vez, y las carpetas de **Archivo > Recientes > Carpetas recientes** también se abren aquí.

Además de las teclas de [Cómo funcionan las listas](#como-funcionan-las-listas):

- `Enter` entra en la carpeta o reproduce el archivo. El archivo suena en la pestaña **Fuera de la playlist**, sin entrar en la playlist actual: cada `Enter` reemplaza esa pestaña por el archivo nuevo, así que cuando termina la reproducción se detiene en lugar de seguir por los que escuchaste antes. La pestaña visible y el foco siguen en el explorador. Con la salida de vídeo activada, un vídeo entra en la playlist actual, como antes, para que se vea la imagen. `Ctrl+Shift+W` cierra el archivo que suena en **Fuera de la playlist** sin tocar la playlist visible. Si cambias la pestaña **Fuera de la playlist** (añadir, quitar o cargar otra cosa en ella), se convierte en una playlist común y el próximo `Enter` crea otra.
- `Shift+Enter` pone el archivo, o todos los medios de una carpeta, incluidos los de las subcarpetas, al final de la playlist actual, sin reproducir. Para armar una playlist desde el explorador, usa `Shift+Enter`. Si prefieres que `Enter` ponga el archivo en la playlist actual y lo reproduzca, como antes, desmarca **Reproducir archivos abiertos sin ponerlos en la playlist** en `Ctrl+,` > **Reproducción**.
- `Ctrl+Shift+F` añade la selección a la cola, `Ctrl+Shift+K` convierte los archivos seleccionados (consulta [Convertir medios](#convertir-medios)) y `Ctrl+I` edita sus etiquetas (consulta [Editar etiquetas](#editar-etiquetas)).
- `Retroceso` sube a la carpeta superior.
- `Ctrl+C` copia los archivos o carpetas seleccionados, para pegar en una playlist o en el Explorador de Windows. `Ctrl+Shift+C` copia las rutas como texto.
- `Ctrl+Espacio` abre el menú de ordenación: por nombre, fecha de modificación, fecha de creación, tipo o tamaño, en orden ascendente o descendente.
- `F5` actualiza la carpeta.
- `Shift+F10` abre el menú con todas las acciones: **Reproducir ahora**, **Añadir a la playlist sin reproducir**, **Añadir a la cola de reproducción**, **Abrir en una playlist nueva**, **Añadir toda la carpeta actual a la playlist**, **Convertir selección...**, **Editar etiquetas...**, **Indexar carpeta en la biblioteca**, **Copiar**, **Copiar ruta**, **Mostrar en el Explorador de archivos de Windows**, la ordenación, **Actualizar** y **Cerrar explorador**.
- `Esc` devuelve el foco a donde estaba antes de que abrieras el explorador.

### Buscar elementos

**Escritura rápida.** En la playlist y en el explorador, escribir letras o números lleva la selección al primer elemento cuyo nombre empieza por lo que escribiste. La búsqueda ignora los acentos y las mayúsculas. Tras un segundo sin escribir, la siguiente letra empieza una búsqueda nueva.

**Búsqueda completa.** Para listas grandes, usa `Ctrl+F` (o **Ver > Localizar elemento...**), que encuentra el texto en **cualquier parte** del nombre, y no solo al principio.

- `Ctrl+F` abre el cuadro **Localizar elemento**. Escribe el texto y confirma con `Enter` o con el botón **Localizar**.
- `F3` va al resultado siguiente y `Shift+F3`, al anterior. El menú **Ver** tiene los mismos comandos.
- La búsqueda recorre los elementos de la pestaña activa: playlists, carpetas y listas de KeyTube.
- `F3` repite la última búsqueda sin abrir el cuadro. Si todavía no hubo ninguna búsqueda, abre el cuadro.

## Descargar y convertir

### Descargar de internet

`Ctrl+Shift+B` descarga canciones y vídeos de YouTube, de YouTube Music y de otros sitios que KeyTune reproduce. Sigue la misma regla que `Ctrl+Shift+K` (convertir): con el foco en una lista (la playlist o los resultados de KeyTube), descarga la **selección**; con el foco en el reproductor, descarga el **medio actual**. Los mismos comandos están en **Archivo > Descargar de internet**: **Descargar medio actual**, **Descargar selección** y **Descargar playlist completa**. La descarga usa `yt-dlp`, el mismo que ya reproduce esos medios, y ocurre en segundo plano: la reproducción continúa con normalidad.

1. Selecciona lo que quieres descargar, o deja el foco en el reproductor para descargar el medio actual.
2. Pulsa `Ctrl+Shift+B`.
3. En el diálogo, elige **Audio** o **Vídeo**, la calidad, la frecuencia de muestreo (solo para audio convertido) y la carpeta. Tu última elección pasa a ser el valor predeterminado de las Preferencias.
4. Confirma.

Cosas que conviene saber:

- **Sin diálogo.** Desmarca **Mostrar siempre este diálogo al descargar** para que las próximas descargas empiecen directamente, con las opciones de la pestaña **Descarga** de las Preferencias.
- **Calidad no disponible.** Si la calidad elegida no existe para ese medio, KeyTune descarga en la original y te avisa.
- **Nombre del archivo.** En el diálogo de descarga, marca **Numerar en el orden de la lista** para poner la posición original al principio del nombre, como en `01 - Artista - Canción.mp3`. Está activado al descargar toda la lista. Para cambiar el orden de los campos, marca **Personalizar nombre del archivo** y usa **Insertar campo** o escribe una plantilla como `{number} - {title}`. Consulta la **Vista previa** antes de descargar. KeyTune añade la extensión del formato final. Sin estas opciones, el archivo recibe el mismo nombre que KeyTune muestra para la pista (`Artista — Título.mp3`). Una descarga nunca reemplaza un archivo que ya está en la carpeta: si el nombre existe, el nuevo recibe « (2)», « (3)» y así sucesivamente.
- **Progreso.** Pulsa `Ctrl+Shift+B` otra vez durante una descarga para oír el progreso o cancelar.
- **FFmpeg.** Convertir el audio (MP3, FLAC, M4A de un sitio que no lo tenga listo, u otra frecuencia de muestreo) y descargar vídeo en alta resolución exigen FFmpeg. Si no se encuentra, KeyTune pregunta si puede descargarlo (unos 90 MB). Si lo rechazas, la descarga continúa en la calidad original, sin conversión. También se usa un FFmpeg ya instalado en el sistema.

**Varios elementos a la vez.** **Descargar selección** descarga los elementos seleccionados, y **Descargar playlist completa** descarga todos los de la pestaña en una subcarpeta con el nombre de la playlist. Los dos están en **Archivo > Descargar de internet** y en el menú contextual de la lista. KeyTune pide confirmación antes de empezar.

Los elementos se descargan de tres en tres, con las mismas opciones, y la barra de estado muestra la posición en la cola. Al final, el reproductor resume cuántos salieron bien y cuántos fallaron, y `Ctrl+Shift+B` informa de la posición y permite cancelar. Un elemento que falla no interrumpe a los demás, y KeyTune ofrece una lista con cada fallo y su motivo, con el botón **Copiar lista**.

**Otros sitios.** Una dirección de otro sitio que KeyTune reproduce también se puede descargar, igual que el enlace directo a un archivo de audio o video. Las radios y las transmisiones en vivo quedan fuera, porque no terminan. Si la dirección es de una lista, solo se descarga el primer elemento. La cuenta de YouTube no se usa en otros sitios.

### Convertir medios

KeyTune convierte archivos de audio y de vídeo del equipo sin salir del reproductor. `Ctrl+Shift+K` sigue la misma regla que `Ctrl+Shift+B`: con el foco en una lista (la playlist o el explorador de carpetas), convierte la **selección**; con el foco en el reproductor, convierte el **medio actual**. Los mismos comandos están en **Archivo > Convertir** (**Convertir medio actual** y **Convertir selección**) y en el menú contextual de las listas.

KeyTune pregunta qué hacer y muestra solo las opciones que sirven para el tipo de archivo:

- **Audio a vídeo**: genera un vídeo a partir del audio, con una imagen fija. Elige MP4, MKV o WebM y la resolución (480p, 720p o 1080p). Si el audio tiene una carátula de álbum incrustada, esta se convierte en la imagen; sin carátula, el fondo es negro.
- **Vídeo a audio**: extrae el sonido del vídeo a MP3, M4A (AAC), OGG (Vorbis), Opus, FLAC o WAV.
- **Audio a otro formato de audio**: convierte entre MP3, M4A (AAC), OGG (Vorbis), Opus, FLAC y WAV. La carátula y la información de la pista acompañan la conversión a MP3, M4A y FLAC.
- **Vídeo a otro formato de vídeo**: cambia solo el formato (MP4, MKV, WebM, AVI o MOV). Las pistas compatibles con el nuevo formato se copian sin recodificar, lo cual es rápido y no pierde calidad; las incompatibles se recodifican. Los subtítulos solo se conservan en MKV.

En el diálogo, además del formato, defines:

- la calidad de los formatos con pérdida (128, 192, 256 o 320 kbps);
- la frecuencia de muestreo (original, 44100 o 48000 Hz; Opus siempre usa 48000 Hz);
- dónde guardar: **Misma carpeta del archivo original** (el valor predeterminado) u **Otra carpeta**, que habilita el campo de la carpeta y el botón **Elegir carpeta**.

El diálogo recuerda tus últimas elecciones. El archivo original nunca se modifica ni se sobrescribe: si ya existe un archivo con el mismo nombre, el nuevo recibe « (1)», « (2)» y así sucesivamente.

**Varios archivos.** Selecciónalos en la playlist o en el explorador y pulsa `Ctrl+Shift+K`. KeyTune pregunta el modo y muestra a cuántos archivos se aplica cada uno. Solo se convierten los del tipo correcto. Las opciones valen para todos. Con **Misma carpeta del archivo original**, cada archivo va a la carpeta de su propio original; con **Otra carpeta**, todos van a la carpeta elegida. Los archivos se convierten de uno en uno, con un resumen al final. Un error en un archivo no interrumpe a los demás, y la lista de fallos se puede abrir y copiar, como en las descargas.

La conversión se ejecuta en segundo plano, y la reproducción continúa. Pulsa `Ctrl+Shift+K` durante una conversión para oír el progreso o cancelar; nunca se deja un archivo incompleto.

La conversión usa FFmpeg, el mismo de la descarga. Si no se encuentra, KeyTune pregunta si puede descargarlo, como se describe en [Descargar de internet](#descargar-de-internet). Solo se convierten archivos del equipo; para medios de internet, usa `Ctrl+Shift+B`.

### Guardar una copia con los efectos

¿Encontraste el tono o la velocidad justa para una canción? `Ctrl+Alt+S` (o **Reproducción > Velocidad y tono > Guardar copia con los efectos actuales**) guarda una copia del archivo que suena con el sonido que estás escuchando: tono, velocidad, el ecualizador de la pestaña, efecto especial, normalización de volumen, compresor y ReplayGain. Quedan fuera: crossfade, mezcla del AutoDJ, saltar silencio, el volumen del reproductor y el locutor.

1. Reproduce el archivo y ajusta el tono (`Shift+]` / `Shift+[`), la velocidad (`]` / `[`) o los efectos.
2. Pulsa `Ctrl+Alt+S`. El diálogo **Guardar copia** se abre en el grupo **Efectos de la copia**. El primer campo es **Tono en semitonos**, de -12 a +12, que empieza en el tono del reproductor. Cámbialo para guardar la copia en otro tono sin tocar el reproductor; 0 mantiene el tono original. Debajo viene una casilla marcada por cada otro efecto activo, como **Velocidad: 1,25x** o **Ecualizador: Rock**. Desmarca lo que no quieras en la copia; el reproductor sigue igual.
3. En **Guardar en**, elige **Misma carpeta que el original** u **Otra carpeta...** y usa **Elegir carpeta...**.
4. Pulsa **Guardar**. KeyTune anuncia "Copia guardada" con el nombre del archivo.

La copia mantiene el formato y la calidad del original: un FLAC sigue sin pérdidas y un MP3 conserva su tasa de bits. Un audio sin pérdidas en un formato que no se puede volver a grabar así, como WMA Lossless, pasa a FLAC. La carátula y las etiquetas van con ella, y el nombre y el título reciben lo que cambió, como `Canción (tono +2, 1,25x).mp3`; los demás efectos aparecen como "efectos". El original nunca se modifica ni se reemplaza. En un video, la imagen se copia sin pérdida salvo que cambie la velocidad: entonces el video se vuelve a codificar al nuevo ritmo, lo que tarda más, y los subtítulos quedan fuera. Solo la primera pista de audio entra en la copia.

El diálogo se abre aunque no haya ningún efecto activo, para guardar solo con otro tono. Pulsa `Ctrl+Alt+S` otra vez durante la copia para oír el progreso o cancelar. Solo se pueden copiar así archivos del equipo; para medios de internet, descárgalos primero con `Ctrl+Shift+B`.

La copia usa FFmpeg, como la conversión. El FFmpeg que instala KeyTune tiene todo lo necesario. Un FFmpeg del sistema sin el filtro rubberband no cambia el tono ni la velocidad, y **Audio 8D** y **Cine inmersivo** necesitan FFmpeg 7 o más reciente; en esos casos KeyTune explica lo que falta.

## Editar etiquetas

Las etiquetas son la información guardada dentro del archivo de música: título, artista, álbum, número de pista y portada. Otros reproductores, el móvil y el coche muestran la pista por ellas. KeyTune edita estas cinco en archivos MP3, FLAC, Ogg, Opus y M4A (también M4B y MP4).

`Ctrl+I` sigue la misma regla que `Ctrl+Shift+K`: con el foco en una lista (la playlist o el explorador de carpetas), edita la **selección**; con el foco en el reproductor, edita el **medio actual**. El comando también está en **Archivo > Editar etiquetas...** y en el menú contextual de las listas.

1. Selecciona un archivo o varios y pulsa `Ctrl+I`.
2. Cambia los campos **Título**, **Artista**, **Álbum** y **Número de pista**. El número puede ser solo la pista, como `3`, o la pista y el total, como `3/12`.
3. En **Portada**, deja **Dejar como está**, elige **Quitar la portada** o usa **Elegir imagen...** para poner una imagen JPEG o PNG de hasta 10 MB.
4. Pulsa **Guardar** (o `Enter`). `Esc` cancela sin guardar nada.

Solo se guarda lo que cambiaste. Dejar un campo vacío mantiene esa etiqueta. Para borrarla, marca **Borrar** junto a ese campo. Cambiar o quitar la portada se aplica a todas las imágenes guardadas en el archivo. Las etiquetas van al propio archivo, no a una copia.

**Varios archivos.** En **Aplicar a**, elige una pista por nombre para editar solo su archivo. Cada campo muestra el valor que todos comparten. Cuando los valores difieren, el campo se abre vacío y el lector de pantalla lo avisa; si lo dejas vacío, cada archivo conserva el suyo. Un valor escrito vale para todos. **Numerar las pistas en el orden de la lista** da a cada archivo el número de su posición en la selección: el primero pasa a ser la pista 1, el segundo la 2, y así sucesivamente. El total que ya tenía el archivo, como el 12 de `3/12`, se mantiene. Los archivos de otros formatos quedan fuera, y KeyTune dice cuántos. Si algún archivo no se puede guardar, los demás se guardan igualmente, y la lista de fallos se puede abrir y copiar, como en las conversiones.

**El archivo que está sonando.** KeyTune lo suelta antes de guardar y luego vuelve a reproducirlo desde el mismo punto, en pausa si estaba en pausa. La playlist pasa a mostrar el título y el artista nuevos.

Solo los archivos del equipo tienen etiquetas editables: los enlaces de YouTube, las radios y los episodios de pódcast quedan fuera. Un archivo protegido contra escritura, o abierto en otro programa, no se guarda, y KeyTune dice el motivo.

## Biblioteca inteligente

Mientras `Ctrl+F` busca en la lista que está abierta, la **biblioteca inteligente** recuerda lo que ya abriste y escuchaste y lo deja todo disponible para buscar de una vez. También guarda favoritos, valoraciones, el historial de reproducción y el punto en el que se quedó cada medio largo.

Todo queda en una base de datos local (`smart_library.db`), en la misma carpeta de datos de las preferencias. Nada sale de tu equipo, y la función entera se puede desactivar en `Ctrl+,` > **Biblioteca**. El menú **Biblioteca** reúne los comandos.

### Qué entra en el índice

- Los medios de cualquier playlist o carpeta que abres entran en el índice, en segundo plano.
- **Biblioteca > Indexar una carpeta en la biblioteca...** recorre una carpeta y sus subcarpetas.
- **Biblioteca > Actualizar las carpetas indexadas** vuelve a recorrer las carpetas ya indexadas y descarta los archivos que ya no existen.
- **Biblioteca > Resumen de la biblioteca** anuncia cuántos medios, carpetas, favoritos y reproducciones hay guardados.
- **Biblioteca > Vaciar la biblioteca...** borra todo (índice, favoritos, valoraciones, historial y reanudación), con confirmación.

Si prefieres que solo las carpetas que elijas entren en el índice, desactiva **Indexar automáticamente las carpetas abiertas en el navegador** en las preferencias. Navegar por el explorador no indexa nada por sí solo: entran en el índice las carpetas abiertas desde Recientes y las que indexes desde el menú contextual del explorador.

### Búsqueda global

`Ctrl+G` abre el cuadro **Buscar en la biblioteca**. Escribe el texto y confirma con `Enter` o con el botón **Buscar**.

- La búsqueda ignora los acentos y las mayúsculas, y cada palabra escrita debe aparecer en algún lugar del nombre del elemento o de la carpeta.
- El campo **Filtrar** limita la búsqueda a **Todo en la biblioteca**, **Solo favoritos**, **Solo valorados** o **Solo ya reproducidos**. Los tres últimos funcionan incluso con el texto vacío.
- Los resultados llegan en una lista con columnas de elemento, valoración y carpeta.
- La búsqueda es instantánea incluso con decenas de miles de archivos. Coincide con el principio de cada palabra («estrad» encuentra «Estrada») y, si no aparece nada, también busca en medio de la palabra («onita» encuentra «Bonita»).
- `Enter` (o el botón **Reproducir**) abre **todos** los resultados en una playlist nueva y empieza por la pista seleccionada, de modo que una búsqueda se convierte en una lista utilizable.
- **Agregar a la cola** pone en cola solo el elemento seleccionado, en la playlist que está sonando.

### Favoritos y valoraciones

Los comandos actúan sobre lo que esté seleccionado en la lista; sin selección, actúan sobre el medio que está sonando.

- `Ctrl+D`: marca o desmarca como favorito.
- `Ctrl+0` a `Ctrl+5`: da de cero a cinco estrellas.
- **Biblioteca > Anunciar las marcas de la selección**: lee el favorito, la valoración y el número de reproducciones del elemento.
- **Biblioteca > Abrir favoritos en una lista nueva**: monta una playlist con todo lo que marcaste como favorito.

Los mismos comandos están en el menú contextual de la lista (`Shift+F10`).

El favorito y la valoración aparecen junto al nombre, en la propia lista, por ejemplo `Estrada — favorito, 5 estrellas`, tanto en las playlists como en el explorador de carpetas. Así el lector de pantalla dice la marca junto con el elemento.

### Historial de reproducción

El historial muestra lo que escuchaste y viste en KeyTune, de lo más reciente a lo más antiguo, como el historial de YouTube. Entran la música y los vídeos de la biblioteca, YouTube y YouTube Music, los episodios de podcast y las radios.

Pulsa `Ctrl+Shift+H` (o **Biblioteca > Historial de reproducción...**). El cuadro se abre en **Recientes**, con el foco en el elemento más nuevo. El campo **Ver** elige entre tres vistas, y las columnas cambian con ella:

- **Recientes**: una línea por elemento. Volver a escucharlo lo lleva arriba en vez de repetir la línea. Las columnas son **Cuándo**, **Tipo** y **Reproducciones**.
- **Todas las reproducciones**: una línea por cada vez que sonó el elemento, con **Cuándo**, **Se detuvo en** y **Tipo**.
- **Más reproducidas**: una línea por elemento, del más reproducido al menos reproducido, con las **Reproducciones**, la **Última vez** y las **Marcas**.

**Cuándo** dice el día con palabras hasta una semana atrás, por ejemplo "hoy, 14:32", "ayer, 09:10" o "lunes, 20:15"; después, la fecha. **Tipo** es archivo local, vídeo de YouTube, YouTube Music, podcast, radio o enlace.

**Filtrar por texto** reduce la lista. `Enter` (o **Reproducir**) vuelve a reproducir, y **Añadir a la cola** pone en cola. En **Recientes** y **Más reproducidas**, **Quitar del historial** borra todas las reproducciones de ese elemento; en **Todas las reproducciones** el botón pasa a ser **Quitar la entrada** y saca solo la reproducción seleccionada. Ninguno borra el medio del índice. **Vaciar el historial** borra todo, con confirmación.

Un elemento solo entra en el historial después de sonar lo bastante para contar como escuchado (20 segundos o un cuarto de su duración, lo que llegue antes), y las entradas más antiguas salen cuando el historial supera el límite de las preferencias.

Este historial es local y no tiene relación con **Guardar lo que escuché y vi en el historial de YouTube**, que se registra en tu cuenta de YouTube.

### Retrospectiva del año

**Biblioteca > Retrospectiva del año...** arma un resumen del año a partir del historial de reproducción: cuántas reproducciones, el tiempo estimado de escucha, las 10 pistas y los 5 artistas más escuchados, el mes y el día de la semana con más música y la primera pista del año. Si hay historial de otros años, KeyTune pregunta qué año mostrar. El texto se abre en el lector de KeyTune, en secciones cortas. Los artistas salen de títulos con el formato "Artista - Pista", y el tiempo solo cuenta las pistas con duración conocida.

### Reanudar donde lo dejaste

Los podcasts, audiolibros y vídeos largos vuelven a sonar desde el punto en el que se detuvieron. La regla es conservadora a propósito:

- vale solo para archivos locales y episodios de podcast, porque los streams no tienen una línea de tiempo estable entre sesiones;
- vale solo para medios que superan la **duración mínima** configurada (5 minutos, por defecto);
- detenerse dentro del **margen** configurado (30 segundos, por defecto) del principio o del final no crea un punto de reanudación;
- llegar al final de la pista borra la marca, y la próxima vez empieza desde el principio.

**Biblioteca > Continuar escuchando** (`Ctrl+Shift+R`) abre una playlist con todo lo que quedó a medias, del más reciente al más antiguo, y cada elemento muestra dónde se detuvo. **Biblioteca > Borrar las posiciones de reanudación** las borra todas de una vez.

### Listas inteligentes

Una lista inteligente es una regla guardada, no una lista fija. Se monta cada vez que la abres, así que sigue los cambios de valoración y de historial: «cinco estrellas que no escucho desde hace 30 días» sigue siendo correcta un mes después, por sí sola.

**Biblioteca > Listas inteligentes** muestra las reglas guardadas, para abrir con un solo comando, y **Gestionar listas inteligentes...** crea, edita y elimina. En el editor, todo son campos de teclado, sin constructor visual:

- **Solo favoritos** y **Valoración mínima** filtran por tus marcas.
- **Sin reproducir desde hace al menos (días)** encuentra lo que anda olvidado, e **Incluir medios nunca reproducidos** decide si lo que nunca sonó entra también.
- **Reproducciones mínimas** va por el otro lado: solo lo que ya escuchaste mucho.
- **Limitar a la carpeta** restringe a una carpeta y a todo lo que está debajo de ella.
- **Incluir medios remotos** trae también enlaces de YouTube Music y radios, que por defecto quedan fuera.
- **Ordenar por** y **Número máximo de elementos** definen qué sale y en qué orden.

Cada cambio actualiza el **Resumen de la regla**, al final del cuadro, en una frase: la forma más rápida de comprobar qué reunirá la regla antes de guardar.

## KeyTube: YouTube y YouTube Music

KeyTube es la central de KeyTune para YouTube Music y el YouTube normal. En las versiones hasta la 2.0.6 se llamaba YouTube Music y se ocupaba solo de la música; hoy reúne también vídeos, canales, suscripciones y comentarios de YouTube. Ábrela con `Ctrl+Shift+Y` (o **Ver > KeyTube por pestaña**). Es una pestaña aparte, así que puedes dejar la biblioteca local en una y KeyTube en otra.

Para que la pestaña funcione, activa la integración en `Ctrl+,` > **Recursos adicionales** y conecta una cuenta de YouTube. La misma cuenta sirve para YouTube y para YouTube Music.

La integración depende de cómo cambia el sitio y de cómo `yt-dlp` lee esas páginas. Por eso pueden producirse errores, fallos temporales y paradas sin explicación aparente. Cuando ocurre, normalmente basta con actualizar las dependencias o intentarlo más tarde.

### Cuenta y biblioteca

La pestaña tiene dos partes. Arriba, la sección **Cuenta y biblioteca**; abajo, el campo de búsqueda y **una sola lista**, por la que pasa todo lo demás: tu biblioteca, la búsqueda y lo que hay dentro de cada elemento.

**Cuenta y biblioteca** muestra la cuenta conectada, el resumen de la biblioteca cargada y el último mensaje de operación. Los botones:

- **Conectar cuenta...**: abre el diálogo para conectar una cuenta o renovar la autenticación guardada.
- **Desconectar cuenta**: quita la autenticación guardada en esta instalación.
- **Actualizar biblioteca**: vuelve a buscar las playlists y mixes de la cuenta y actualiza las valoraciones de canciones visibles en la cuenta.
- **Nueva playlist...**: crea una playlist en tu cuenta. El reproductor pide el nombre y la privacidad (consulta [Gestionar playlists de YouTube Music](#gestionar-playlists-de-youtube-music)).

**Me gusta** y **No me gusta** se envían a la cuenta conectada, así que aparecen también en YouTube Music del móvil y de otros dispositivos. KeyTune quita las pistas marcadas como «no me gusta» de las playlists y radios de la cuenta. Una valoración hecha fuera de KeyTune solo se detecta cuando la pista vuelve a aparecer; **Actualizar biblioteca** fuerza la comprobación.

### La lista

La lista funciona como el explorador de carpetas (consulta [Cómo funcionan las listas](#como-funcionan-las-listas)) y empieza en **Inicio**, con cuatro elementos: las carpetas **YouTube** y **YouTube Music**, más **Tendencias** y **Estados de ánimo y géneros**. **YouTube** reúne Recomendados de YouTube, Ver más tarde, Vídeos que te gustan de YouTube, Historial de YouTube, Vídeos de las suscripciones, Canales suscritos, Shorts y Notificaciones; sin una cuenta conectada, solo muestra **Conectar cuenta de YouTube...**, que abre la conexión, y las carpetas ocupan el lugar de esa línea en cuanto la cuenta se conecta. **YouTube Music** reúne Para ti en YouTube Music, Tus playlists y mixes, Me gusta e Historial de YouTube Music; sin la cuenta, las tres carpetas de la cuenta dejan su lugar a la misma línea **Conectar cuenta de YouTube...**. Cada uno de ellos:

- **Tus playlists y mixes**: las de la cuenta conectada. `Enter` abre la playlist en una pestaña propia, desde donde se puede editar en la cuenta; `Flecha derecha` muestra las pistas en la propia lista. Requiere cuenta conectada.
- **Me gusta**: las pistas con «me gusta» (la playlist *Me gusta* de tu cuenta). Requiere cuenta conectada.
- **Historial de YouTube Music**: tu historial de reproducción de YouTube Music. Requiere cuenta conectada.
- **Historial de YouTube**: los vídeos que viste en YouTube, del más reciente al más antiguo. Requiere cuenta conectada y YouTube.js activado. Al pulsar `Enter` en un vídeo largo que dejaste a medias, KeyTune empieza donde la cuenta lo dejó.
- **Recomendados de YouTube**: lo que YouTube te sugiere en el inicio, como en el sitio. Requiere cuenta conectada y YouTube.js activado.
- **Para ti en YouTube Music**: las filas del inicio de YouTube Music (*Selecciones rápidas*, mixes, novedades...). Cada fila se abre como una carpeta. Con la cuenta conectada, son personalizadas.
- **Ver más tarde**: la lista *Ver más tarde* de la cuenta. En el menú **Acciones...** de un vídeo, **Guardar en Ver más tarde** lo añade a ella, y **Quitar de Ver más tarde** lo elimina cuando estás en esta lista. Requiere cuenta conectada y YouTube.js activado.
- **Vídeos que te gustan de YouTube**: los vídeos que marcaste con «Me gusta» en YouTube. Requiere cuenta conectada y YouTube.js activado.
- **Shorts**: `Enter` abre una pestaña **Shorts** y reproduce el primer short de la secuencia que YouTube sugiere a la cuenta. Como en el móvil, cada short **se repite hasta que pases**: la tecla de siguiente elemento va al siguiente, y KeyTune busca más shorts cuando la cola se acaba. El lector de pantalla dice el título y el canal de cada uno. Requiere cuenta conectada y YouTube.js activado.
- **Videos de las suscripciones**: los vídeos nuevos de los canales a los que estás suscrito, con duración, visualizaciones y fecha. Requiere cuenta conectada y YouTube.js activado.
- **Canales suscritos**: los canales a los que estás suscrito. Cada uno se abre como cualquier canal, para elegir entre vídeos, Shorts, transmisiones en vivo, playlists y publicaciones. Requiere cuenta conectada y YouTube.js activado. Para suscribirte, cancelar o cambiar lo que avisa un canal, consulta [Suscripción y notificaciones de un canal](#suscripcion-y-notificaciones-de-un-canal).
- **Notificaciones**: la bandeja de notificaciones de tu cuenta de YouTube. Requiere cuenta conectada y YouTube.js activado. Consulta [Notificaciones de YouTube](#notificaciones-de-youtube).
- **Tendencias**: *Global* y los continentes. Entra en un continente, elige el país, y las listas y destacados en tendencia aparecen como playlists que puedes reproducir, abrir o guardar en la biblioteca. No requiere cuenta.
- **Estados de ánimo y géneros**: las categorías de estados de ánimo y géneros de YouTube Music (*Concentración*, *Entrenamiento*, *Pop*, *Rock*...). Entra en una categoría para ver sus playlists. No requiere cuenta.

En KeyTube, además:

- `Retroceso` vuelve un nivel cada vez, hasta **Inicio**. Se puede encadenar: de un artista a un álbum, de un canal a una playlist suya.
- `Esc` cierra la pestaña. Al abrirla de nuevo, la lista vuelve donde estaba, en el mismo elemento. Una búsqueda no vuelve: se borra, con lo que abriste desde ella, y el campo de búsqueda queda vacío. Si el foco estaba en la lista cuando la cerraste, vuelve a la lista y no al campo de búsqueda.
- Cada lista trae una parte de los elementos cada vez (25, o lo que esté en **Elementos cargados por vez**, en las preferencias). Al llegar al final, bajar más trae la parte siguiente. **Cargar la lista completa**, en el menú **Acciones...**, trae de una vez lo que falta; en una búsqueda o en un canal, que no tienen un final conocido, se detiene en 1000 elementos cada vez.
- El botón **Acciones...** (o `Shift+F10`) abre el menú del elemento, solo con lo que vale para él, en bloques. Primero, lo que hacen `Enter` y las flechas: **Reproducir** y **Añadir sin reproducir** en un vídeo, una pista o una playlist; **Abrir** en una carpeta, un canal o un artista; **Ver contenido** en una playlist o un álbum. Después, lo demás que se puede hacer con el elemento: **Ver comentarios**, **Ver detalles** e **Ir al canal** (o **Ir al artista**, seguido del nombre) en un vídeo o una pista; **Suscripción y notificaciones del canal...** y **Acerca del canal** en un canal de YouTube; las acciones de un comentario, una publicación o una notificación, descritas más abajo. A continuación, adónde llevar la selección: **Agregar selección...** (a una playlist nueva o a una abierta), **Descargar selección...**, **Guardar en YouTube Music** (playlists o pistas compatibles) y, en una playlist que creaste, **Eliminar playlist de YouTube Music...**, con confirmación. Por último, lo que vale para la lista en pantalla: **Escribir un comentario...** en una lista de comentarios, **Cargar la lista completa** cuando aún quedan elementos por traer y **Volver a la lista anterior**.
- `Shift+Enter` en una de tus playlists añade las pistas a la playlist actual sin reproducir.
- `Ctrl+Shift+B` (o **Descargar selección...**) descarga lo que está seleccionado. Con una **playlist o un álbum**, KeyTune busca todas las pistas de dentro y lo descarga todo. Tú eliges la carpeta de destino; cada playlist o álbum se convierte en una **subcarpeta con su nombre**, y las pistas y vídeos sueltos quedan en la propia carpeta, incluso en una selección mixta. Dos listas con el mismo nombre reciben carpetas separadas (*Mix* y *Mix (2)*), y una pista que está en dos playlists se descarga en las dos, para que cada carpeta quede completa.

Justo encima de la lista, una línea indica dónde estás y cuántos elementos hay (por ejemplo, *Tendencias — Europa: 24 elementos*).

### Buscar y abrir enlaces

- **Buscar o pegar un enlace** (`Alt+U`): escribe lo que buscas y pulsa `Enter`. Los resultados entran encima de **Inicio**, y `Retroceso` vuelve a él.
- **Pegar un enlace**: un enlace de playlist, mix o vídeo de YouTube Music o de YouTube pegado en ese campo se abre con `Enter`, en lugar de buscarse.
- **Buscar en** (`Alt+E`) y **Tipo** (`Alt+T`): dos cuadros junto al campo. **Buscar en** elige dónde buscar (*YouTube Music* o *YouTube*) y **Tipo**, qué buscar allí. En ambos, la primera letra salta a la opción.
    - En *YouTube Music*: *Canciones* (pistas del catálogo), *Vídeos* (videoclips y vídeos de YouTube Music), *Álbumes* (álbumes, sencillos y EP), *Artistas* y *Playlists* (del catálogo de YouTube Music).
    - En *YouTube*: *Vídeos* (en general, sin exigir cuenta), *Canales* y *Playlists*.
- **Dentro de un canal o artista**: al entrar, la lista muestra primero lo que hay para ver. En un canal de YouTube: *Vídeos*, *Shorts*, *En vivo*, *Playlists* y *Publicaciones*, seguidos de **Buscar en este canal...**, **Suscripción y notificaciones del canal...** y **Acerca del canal**. **Buscar en este canal...** pide un texto y muestra los vídeos del canal que coinciden con él. En un artista de YouTube Music: *Canciones*, *Álbumes*, *Sencillos y EP*, *Vídeos* y *Artistas similares*. Entra en lo que quieras; `Retroceso` vuelve para elegir otro.

### Abrir en KeyTune los enlaces de YouTube pulsados en otros programas

En Windows, KeyTune puede abrir los enlaces de YouTube y YouTube Music que pulsas en WhatsApp, en el correo o en cualquier otro programa: el vídeo empieza a sonar en el reproductor, sin pasar por el navegador.

Ten en cuenta que esto es un apaño. Windows no permite que un programa abra solo los enlaces de un sitio: o recibe todos los enlaces `http` y `https`, o ninguno. Por eso KeyTune se registra como navegador. Cuando es el navegador predeterminado, todo enlace pasa por él, y KeyTune se queda solo con los de YouTube. Todos los demás enlaces siguen yendo, como siempre, al navegador que usabas antes, o al que elijas en **Navegador para los otros enlaces**. La diferencia que puedes notar es una fracción de segundo más para que se abra el navegador.

KeyTune reproduce enlaces de vídeo (`watch`, `youtu.be`, Shorts, en directo) y de lista (`playlist?list=`). Un vídeo abierto desde dentro de una lista reproduce solo el vídeo. Los canales, las búsquedas y la página de inicio de YouTube se abren en el navegador.

Para activarlo:

1. Abre las preferencias con `Ctrl+,` y quédate en la pestaña **General**.
2. En **Enlaces de YouTube**, elige en **Navegador para los otros enlaces** quién recibe el resto. **El navegador predeterminado anterior** es el que era el predeterminado antes de KeyTune.
3. Pulsa **Hacer de KeyTune el navegador predeterminado...** y confirma. La configuración de **Aplicaciones predeterminadas** de Windows se abre en la página de KeyTune.
4. Elige KeyTune para **HTTP** y **HTTPS**.
5. Vuelve a KeyTune y pulsa **Guardar**.

En el instalador, la opción **Ofrecer KeyTune como navegador** hace el registro durante la instalación; viene desmarcada. Aunque la marques, KeyTune solo pasa a ser el predeterminado cuando lo eliges en Windows.

Para deshacerlo, elige otro navegador como predeterminado en **Configuración > Aplicaciones > Aplicaciones predeterminadas** de Windows. Para quitar también a KeyTune de la lista de navegadores, usa **Dejar de recibir enlaces** en **Preferencias > General**.

Si ningún navegador acepta un enlace que no es de YouTube, KeyTune avisa y pide que elijas otro navegador predeterminado.

### Detalles de vídeos y canciones

**Ver detalles**, en el menú **Acciones...** (o en el menú contextual de la playlist, para un elemento de YouTube), abre un cuadro de lectura con título, canal y suscriptores, duración, visualizaciones, «me gusta», fecha de publicación y la descripción completa. Para el medio que está sonando, usa `Ctrl+Shift+I` (**Reproducción > YouTube > Ver detalles del medio actual**). El botón **Ir al canal**, o **Ir al artista** en una pista de YouTube Music, abre el canal o el artista en KeyTube; el mismo comando está en el menú **Acciones...**.

### Comentarios

**Ver comentarios**, en el menú **Acciones...** de un vídeo o de una canción, abre los comentarios en la propia lista, encima de lo que veías; `Retroceso` vuelve. Para el medio que está sonando, usa `Ctrl+Shift+M` (**Reproducción > YouTube > Ver comentarios del contenido actual**), que abre la pestaña ya en los comentarios.

- Cada línea trae el autor, el texto, la fecha, los «me gusta» y cuántas respuestas hay. El comentario fijado por el canal aparece marcado como *fijado*.
- `Enter` abre el comentario completo en un cuadro de lectura; `Esc` lo cierra.
- `Flecha derecha`, en un comentario con respuestas, abre las respuestas.

Con YouTube.js activado (**Preferencias > Recursos adicionales**), los comentarios llegan en menos de un segundo, en el idioma del contenido, con paginación y respuestas. Sin él, KeyTune usa yt-dlp, que es más lento, trae solo los 20 primeros comentarios, sin respuestas, y con las fechas en inglés.

### Escribir, responder y valorar comentarios

Con la cuenta conectada y YouTube.js activado, los comentarios llegan por tu cuenta y el menú **Acciones...** gana lo que se puede hacer con ella. Lo que escribes se publica en YouTube con tu nombre.

- **Escribir un comentario...**: es la primera línea de la lista de comentarios. `Enter` abre un cuadro para el texto y lo publica en el vídeo, la canción o la publicación de la que trata la lista. El mismo comando está al final del menú **Acciones...**, para cuando ya bajaste en la lista. La línea solo aparece donde tu cuenta puede comentar.
- **Responder...**: publica una respuesta al comentario seleccionado.
- **Me gusta el comentario** y **No me gusta el comentario**: valoran el comentario. Después, la línea dice *te gustó* o *no te gustó*, y el menú pasa a ofrecer **Quitar el me gusta** o **Quitar el no me gusta**.
- **Editar mi comentario...** y **Eliminar mi comentario...**: aparecen solo en los comentarios que YouTube reconoce como tuyos, marcados con *tu comentario*. Eliminar pide confirmación y no se puede deshacer.

En el cuadro de texto, `Enter` hace un salto de línea; ve con `Tab` hasta **OK** para enviar, o pulsa `Esc` para desistir. Algunos comentarios no aceptan respuestas, y en ellos **Responder...** no aparece. Sin la cuenta, o cuando YouTube rechaza la cuenta, los comentarios siguen apareciendo, solo para lectura.

**Ordenar por los más recientes**, al final del menú **Acciones...** de una lista de comentarios, cambia los comentarios principales por los más recientes; **Ordenar por los principales** vuelve. Solo funciona con YouTube.js activado.

### Notificaciones de YouTube

**Notificaciones**, en el **Inicio** de KeyTube (o **Ver > Notificaciones de YouTube**), muestra la bandeja de notificaciones de tu cuenta: vídeos nuevos de los canales con la campana activada, respuestas a tus comentarios y lo demás que YouTube avise. Requiere cuenta conectada y YouTube.js activado.

- Cada línea trae el texto de la notificación, cuándo llegó y *no leída*, si es el caso.
- `Enter` reproduce el vídeo del que habla la notificación y la marca como leída. `Shift+Enter` añade el vídeo a la playlist sin reproducirlo.
- `Flecha derecha`, en la notificación de un comentario o de una respuesta, abre los comentarios del vídeo empezando por la conversación de la que habla.
- En el menú **Acciones...**: **Marcar como leída**, **Ocultar esta notificación** (que la quita de tu bandeja en YouTube), **Ver comentarios** y **Ver detalles**.

KeyTune también avisa cuando llega una notificación nueva: consulta la bandeja cada 15 minutos y dice lo que llegó, por ejemplo *Nueva notificación de YouTube: Canal subió el vídeo...*. El intervalo está en **Preferencias > KeyTube > Avisar de las notificaciones nuevas**, donde también se puede desactivar el aviso. YouTube no entrega las notificaciones a KeyTune en el momento, así que el aviso puede tardar hasta el intervalo elegido. En la primera consulta, solo toma nota de lo que ya estaba en la bandeja, sin decir nada. Con KeyTune minimizado, en la bandeja o detrás de otra ventana, el aviso sale como notificación de Windows: queda en el centro de notificaciones, el lector de pantalla lo lee desde allí, y activarlo abre la lista de notificaciones. Para oírlo siempre desde KeyTune, desactiva **Usar la notificación de Windows con KeyTune en segundo plano**.

El comando **Notificaciones de YouTube** no tiene atajo de fábrica; para darle uno, usa **Configuración > Personalizar teclado**.

### Suscripción y notificaciones de un canal

**Suscripción y notificaciones del canal...** consulta tu suscripción a un canal de YouTube y permite cambiarla. El comando es una de las líneas de dentro del canal, después de **Publicaciones**, y también está en el menú **Acciones...** del canal, en una búsqueda o en **Canales suscritos**. Desde un vídeo, usa **Ir al canal** y elige la línea. Requiere cuenta conectada y YouTube.js activado.

- Si no estás suscrito, KeyTune pregunta si quieres suscribirte.
- Si ya lo estás, muestra lo que avisa el canal y permite elegir entre **Recibir todas las notificaciones**, **Recibir notificaciones personalizadas**, **No recibir notificaciones** y **Cancelar la suscripción**.

**Acerca del canal**, en los mismos lugares, abre un cuadro de lectura con la descripción del canal, los suscriptores, la cantidad de vídeos, las visualizaciones, el país, la fecha de alta y los enlaces.

### Publicaciones de los canales

Dentro de un canal de YouTube, **Publicaciones** muestra lo que el canal publicó en su pestaña de publicaciones (la antigua comunidad). No requiere cuenta, solo YouTube.js activado.

- Cada línea trae el canal, el texto, la fecha, los «me gusta» y cuántos comentarios hay. Una publicación con vídeo, encuesta o imagen lo dice en la línea.
- `Enter` abre la publicación completa en un cuadro de lectura, con los botones **Ver comentarios** y, cuando hay vídeo, **Reproducir el vídeo de la publicación**.
- `Flecha derecha` abre los comentarios de la publicación, que funcionan como los de un vídeo.

Con la cuenta conectada, una publicación con encuesta trae **Votar en la encuesta...**, en el menú **Acciones...** y en el cuadro de lectura de la publicación: elige la opción y confirma. Votar por otra opción cambia el voto. Las imágenes de las publicaciones no se muestran.

### Capítulos y transcripción

En el menú **Acciones...** de un vídeo de YouTube, **Ver capítulos** abre sus capítulos en la propia lista; `Enter` en un capítulo reproduce el vídeo desde ese punto. **Ver transcripción** abre los subtítulos del vídeo como texto, con el tiempo de cada frase, en un cuadro de lectura. KeyTune usa los subtítulos del autor en tu idioma y, sin ellos, los generados en el idioma original del vídeo.

Para el vídeo que se está reproduciendo, `Ctrl+Alt+P` (o **Reproducción > Capítulos, marcadores y repetición A-B > Ver capítulos del medio actual...**) abre la lista de capítulos sin salir del reproductor; consulta [Capítulos](#capitulos). **Reproducción > YouTube > Ver transcripción del medio actual** no tiene atajo de fábrica; para darle uno, usa **Configuración > Personalizar teclado**.

Los vídeos largos de YouTube también vuelven desde donde los dejaste, como los pódcast: la posición se guarda entre sesiones, y **Continuar escuchando** los lista. Un vídeo que la cuenta dejó a medias, en cualquier lista de YouTube, empieza donde la cuenta lo dejó y KeyTune anuncia la posición. Esto sigue las reglas de [Reanudar donde lo dejaste](#reanudar-donde-lo-dejaste): el vídeo tiene que superar la duración mínima y la posición tiene que quedar fuera del margen del principio y del final, así que una canción escuchada a medias en el navegador empieza desde el principio. Cuando el vídeo suena en KeyTune, vale la posición guardada aquí. Con la cuenta conectada, YouTube.js activado y **Guardar lo que escuché y vi en el historial de YouTube** activado, también informa a YouTube hasta dónde lo viste, cada medio minuto y cuando el vídeo sale. Un vídeo que llegó al margen del final cuenta como visto hasta el final. El teléfono, la tele y el sitio muestran el vídeo en el mismo punto.

### Chat en vivo

En una transmisión que está en el aire, **Ver el chat en vivo**, en el menú **Acciones...**, abre el chat en la propia lista. Para la transmisión que está sonando, usa **Reproducción > YouTube > Ver chat en vivo del contenido actual**. Requiere YouTube.js activado.

- La lista trae los mensajes más recientes y crece sola: KeyTune busca los nuevos cada 4 segundos y los pone al final, guardando los últimos 500.
- Los mensajes que llegan se dicen, como máximo tres cada vez en un chat con mucho movimiento. **Dejar de decir los mensajes del chat**, en el menú **Acciones...**, apaga la voz; la lista sigue creciendo.
- `Enter` abre el mensaje completo en un cuadro de lectura.
- **Enviar un mensaje...**, la última línea de la lista, después de los mensajes más nuevos, envía un mensaje con tu cuenta. La lista se abre en ella: `Flecha arriba` lee el mensaje más reciente, sin tener que bajar hasta el final. Solo aparece con la cuenta conectada. Cuando el chat no acepta mensajes de tu cuenta (solo para suscriptores o solo para miembros, por ejemplo), la línea dice **No puedes escribir en este chat** y el motivo que da YouTube.
- `Retroceso` sale del chat y deja de seguirlo. Cuando la transmisión termina, KeyTune avisa.

El comando **Ver chat en vivo del contenido actual** no tiene atajo de fábrica; para darle uno, usa **Configuración > Personalizar teclado**.

### Idioma del audio

**Reproducción > Audio y subtítulos > Elegir pista de audio...** cambia el audio en el punto actual. En archivos locales, la lista muestra el título, el idioma y los canales cuando están disponibles, como **Portugués · 2.0** o **Inglés · 5.1**. En YouTube, muestra el audio original y los doblajes, y la elección se aplica al vídeo hasta que cierres KeyTune. Para definir el idioma preferido de los vídeos, usa **Audio de los vídeos doblados** en las preferencias.

### Transmisiones en vivo

Pega el enlace de una transmisión en vivo de YouTube en el campo **Buscar o pegar un enlace** (o usa `Ctrl+V`, como con cualquier enlace). KeyTune reconoce la transmisión por sí solo.

- Suena en el momento actual, sin reanudar desde una posición guardada. La barra de tiempo muestra una etiqueta fija en lugar de la duración, y `T` informa de cuánto tiempo llevas viéndola.
- Con la salida de vídeo activada, la imagen aparece en el área del reproductor, limitada a 720p. Con **Desactivar salida de video** marcado, la transmisión suena solo en audio, en la variante más ligera. `Ctrl+Alt+V` alterna la salida de vídeo y reinicia la transmisión en el nuevo modo.
- No se puede avanzar, retroceder ni ir al principio o al final. Pausar y reanudar continúa desde donde se quedó.
- Si la conexión se corta, el reproductor intenta reconectar hasta tres veces y te avisa. Si la transmisión ya terminó, el reproductor avisa en lugar de reproducir la grabación desde el principio.
- Una transmisión programada que aún no empezó avisa; inténtalo de nuevo cuando empiece.
- Las transmisiones en vivo quedan fuera de AutoDJ y del crossfade, no tienen letra y no generan punto de reanudación.

### Radio a partir de la pista actual

Con una canción de YouTube Music sonando, pulsa `Ctrl+R` (o usa **Reproducción > YouTube > Iniciar radio desde esta pista**). KeyTune abre una pestaña nueva, mantiene la posición de la reproducción y pone la pista actual como elemento 1, sin continuar la cola de la radio anterior. En un vídeo de YouTube normal, la radio y la reproducción de relacionados usan los vídeos que el propio YouTube sugiere después de él.

KeyTune evita repetir pistas de la playlist de origen y de las últimas radios que abriste. Como quien elige los candidatos es YouTube Music, no hay garantía de canciones distintas; si no hay novedades, la pestaña nueva se queda solo con la pista inicial.

No lo confundas con las [radios en línea](#radios-en-linea), que son emisoras de radio de verdad.

### Gestionar playlists de YouTube Music

Además de abrir y guardar playlists, KeyTune edita tus playlists directamente en la cuenta conectada. Todo esto requiere cuenta conectada y cambia la playlist **en tu cuenta de YouTube Music**. Eliminar no se puede deshacer desde el reproductor.

**Agregar pistas.** Selecciona una o más pistas de YouTube Music (en la playlist actual o en los resultados de la búsqueda) y usa **Agregar a la playlist de YouTube Music...** en el menú contextual (`Shift+F10`). Para agregar la pista que está sonando, pulsa `Ctrl+Shift+A`. Aparece la lista de tus playlists editables; los mixes y las radios personalizadas no entran porque no admiten edición. Arriba hay **Crear nueva playlist...**, que crea una playlist ya con la selección.

**Quitar pistas.** Con una playlist tuya abierta en la pestaña actual, selecciona las pistas y usa **Quitar de la playlist de YouTube Music** en el menú contextual. El reproductor pide confirmación. La eliminación solo se ofrece en playlists que creaste o en las que eres colaborador.

**Crear una playlist.** Usa **Nueva playlist...** (en la sección *Playlists y mixes*) para crear una vacía, o **Crear nueva playlist...** en el diálogo de agregar pistas para crearla ya con la selección. En ambos casos el reproductor pide el **nombre** y la **privacidad**: *Privada* (solo tú la ves), *No listada* (visible para quien tenga el enlace) o *Pública* (aparece en tu perfil y puede salir en búsquedas). El valor predeterminado es Privada.

**Eliminar una playlist.** Selecciona la playlist en *Playlists y mixes* y usa **Eliminar playlist...**. Solo se pueden eliminar playlists que creaste.

### Conectar tu cuenta

Para usar tu biblioteca (listas guardadas, historial, me gusta y valoraciones), conecta una cuenta. KeyTune no pide tu contraseña: usa las cookies del navegador en el que iniciaste sesión en YouTube.

Abre KeyTube (`Ctrl+Shift+Y`) y, en la sección **Cuenta y biblioteca**, activa **Conectar cuenta...**. El diálogo **Conectar a YouTube** tiene tres modos:

1. **Introducir manualmente (archivo o texto)**: el modo predeterminado y el que dura. Exportas un `cookies.txt` desde una ventana privada y eliges el archivo.
2. **Iniciar sesión con el navegador de KeyTune**: KeyTune abre un navegador en un perfil aparte, inicias sesión en la cuenta y cierras la ventana. No necesita extensión.
3. **Extraer del navegador instalado**: más rápido, pero la conexión se cae cuando vuelves a usar YouTube en ese navegador.

El botón **Cómo exportar las cookies...** abre un resumen de estas instrucciones en un cuadro de lectura.

#### Qué son las cookies

Las cookies son pequeños archivos de texto que los navegadores guardan para recordar preferencias e inicios de sesión. Cuando entras en YouTube Music, el navegador guarda cookies con tu autenticación. Al conectar la cuenta en KeyTune, la aplicación usa esa sesión para acceder a tu biblioteca.

#### Por qué se cae la conexión: el cambio de cookies

Por seguridad, YouTube cambia las cookies de la cuenta con frecuencia mientras usas el sitio. Cuando el navegador recibe las cookies nuevas, las que guardó KeyTune dejan de valer, y la cuenta aparece como desconectada aunque ayer funcionara. No es un fallo de KeyTune ni de tu cuenta.

El cambio solo ocurre en una sesión que se sigue usando. Por eso el camino que dura es exportar las cookies de una sesión que el navegador no volverá a abrir: una ventana privada, cerrada justo después de la exportación.

Cuando las cookies dejan de valer, KeyTune avisa de que YouTube ya no las acepta. Conecta de nuevo con un archivo nuevo; el anterior no vuelve a funcionar.

#### Conectar con un cookies.txt (recomendado)

**Antes de empezar**, instala en el navegador la extensión [Get cookies.txt LOCALLY](https://chromewebstore.google.com/detail/get-cookiestxt-locally/cclelndahbckbenkjhflpdbgdldlbecc).

**1. Activar la extensión en ventanas privadas.**

1. Pulsa `Ctrl+L` para enfocar la barra de direcciones.
2. Pulsa `Escape` para salir del cuadro de edición de la barra de direcciones.
3. Pulsa `Alt+F` para abrir el menú del navegador.
4. Con las flechas, ve a **Extensiones**, abre el submenú con `Enter` y elige **Gestionar extensiones**.
5. Busca **Get cookies.txt LOCALLY** y haz clic en **Detalles** (o "Más información").
6. En la página de detalles, activa **Permitir en pestañas privadas** (o **Permitir en modo incógnito**).
7. Cierra la página y vuelve al navegador.

**2. Iniciar sesión y exportar las cookies.**

1. Abre una ventana privada (`Ctrl+Shift+N` o `Ctrl+Shift+P`). Debe ser la única ventana privada abierta.
2. Ve a [music.youtube.com](https://music.youtube.com/) e inicia sesión con tu cuenta de Google.
3. Abre la extensión **Get cookies.txt LOCALLY** y haz clic en **Exportar** (o **Download**) para guardar el `cookies.txt`.
4. Cierra la ventana privada sin abrir nada más en ella.

Esto suele bastar. Si la cuenta se cae igualmente, repite la exportación con un paso más, recomendado por `yt-dlp`: después de iniciar sesión y antes de exportar, pulsa `Ctrl+L`, escribe `youtube.com/robots.txt` y pulsa `Enter`. Se abre una página solo de texto; no hace falta hacer nada en ella. Exporta las cookies con esa página abierta y cierra la ventana.

**3. Importar en KeyTune.**

1. En el diálogo **Conectar a YouTube**, deja elegido **Introducir manualmente (archivo o texto)**.
2. En **Archivo de conexión**, elige el `cookies.txt` descargado y activa **Conectar**.

En lugar del archivo, también puedes pegar en **Datos copiados del navegador** el contenido del `cookies.txt`, las cabeceras HTTP de una petición de YouTube Music o solo el valor de la cabecera `Cookie`.

#### Iniciar sesión con el navegador de KeyTune (Windows)

Usa este modo si no quieres instalar la extensión, sobre todo si solo tienes Chrome, Edge o Brave: en esos navegadores la exportación directa suele fallar por la protección de las cookies. Inicias sesión en una ventana que abre el propio KeyTune, y él lee las cookies desde ahí.

1. En el diálogo **Conectar a YouTube**, elige **Iniciar sesión con el navegador de KeyTune** y activa **Conectar**.
2. KeyTune abre Chrome o Brave, o Edge si no tienes ninguno de los dos, en un perfil nuevo y separado, ya en **music.youtube.com**. Inicia sesión en tu cuenta.
3. Cierra la ventana del navegador para terminar, por ejemplo con `Alt+F4`.

Entonces KeyTune lee las cookies de ese perfil, sin abrir otra ventana, guarda solo las de YouTube, borra el perfil y vuelve al frente con la cuenta conectada. Si Windows no deja volver a la ventana, el botón de KeyTune parpadea en la barra de tareas. KeyTune espera hasta 10 minutos el inicio de sesión, y cerrar la ventana sin iniciar sesión cancela la conexión.

Como ningún navegador vuelve a usar esa sesión, la conexión dura como un `cookies.txt` de una ventana privada. Aún puede caerse cuando YouTube cambie las cookies, como en [Por qué se cae la conexión](#por-que-se-cae-la-conexion-el-cambio-de-cookies). Si KeyTune avisa de que no pudo abrir el navegador, cierra todas las ventanas de ese navegador e inténtalo de nuevo.

#### Conectar desde el navegador instalado

Usa este modo si no quieres instalar la extensión. Copia la sesión normal del navegador con `yt-dlp`, así que vale lo dicho en [Por qué se cae la conexión](#por-que-se-cae-la-conexion-el-cambio-de-cookies): la conexión dura mientras no uses YouTube en ese navegador. Funciona mejor con un navegador en el que no ves YouTube.

1. Inicia sesión en tu cuenta en [YouTube Music](https://music.youtube.com/) en ese navegador y ciérralo por completo.
2. En el diálogo **Conectar a YouTube**, elige **Extraer del navegador instalado**.
3. Elige el navegador en la lista y activa **Conectar**.

Entre los navegadores instalados, Firefox es el que mejor funciona. En Windows, Chrome, Edge y Brave protegen las cookies de una forma que `yt-dlp` no puede abrir, y la exportación suele fallar; en ese caso usa Firefox o [Iniciar sesión con el navegador de KeyTune](#iniciar-sesion-con-el-navegador-de-keytune-windows).

#### Más de una cuenta de Google

Si la sesión tiene más de una cuenta de Google, KeyTune pregunta cuál usar justo después de conectar. La biblioteca y las suscripciones pasan a ser de esa cuenta. Para cambiarla después, activa **Actualizar acceso...** y conecta de nuevo.

#### Seguridad

El `cookies.txt` guarda la autenticación de tu cuenta. Por eso:

- usa el archivo solo en tu propio equipo;
- no lo compartas con nadie;
- bórralo después de importarlo, si quieres: la copia interna de KeyTune tiene solo las cookies de YouTube necesarias para la conexión;
- al desconectar la cuenta en KeyTune, se eliminan las cookies guardadas.

### Atajos de KeyTube

- `Ctrl+Shift+Y`: abrir KeyTube
- `Ctrl+R`: iniciar una radio a partir de la pista actual
- `Ctrl+Shift+A`: agregar el medio actual a una playlist de YouTube Music
- `Ctrl+Shift+I`: ver los detalles del medio actual
- `Ctrl+Shift+M`: ver los comentarios del medio actual
- `Ctrl+L`: dar «me gusta» al medio actual
- `Ctrl+Shift+L`: marcar el medio actual como «no me gusta» (y pasar a la siguiente pista)
- `Ctrl+J`: saltar el fragmento de SponsorBlock avisado; `Ctrl+Shift+J`: volver al último fragmento saltado
- `Ctrl+[` y `Ctrl+]`: marcar el inicio y el fin de un fragmento para enviarlo a SponsorBlock
- `Ctrl+U` y `Ctrl+Shift+U`: votar que el último fragmento de SponsorBlock es correcto o incorrecto
- `A`: activar o desactivar el contenido relacionado al final de la playlist
- `Enter` en el campo de búsqueda: buscar; con resultados, el foco pasa a la lista
- `Esc`: cerrar la pestaña, cuando tiene el foco

## Radios en línea

`Ctrl+Shift+N` (o **Ver > Radios en línea en una pestaña**) abre una pestaña para escuchar radios de todo el mundo. Las emisoras vienen de [Radio Browser](https://www.radio-browser.info/), un directorio abierto mantenido por la comunidad. No hace falta cuenta ni activar nada en **Recursos adicionales**: las radios suenan directamente, sin pasar por `yt-dlp`.

La pestaña tiene un campo de búsqueda y, debajo, una sola lista que funciona como el explorador de carpetas y como la lista de KeyTube: entras en los elementos y vuelves.

### El inicio

La lista empieza en **Inicio**, con estos elementos:

- **Radios favoritas**: las que marcaste con `Ctrl+D`.
- **Escuchadas recientemente**: las últimas radios que reprodujiste.
- **Radios de tu país**: las del país que KeyTune usa como el tuyo. Por defecto es el de Windows; puedes elegir otro en **Preferencias > Radios y podcasts**, en **País de las radios**, o en el menú de acciones del país, dentro de la pestaña (**Establecer ... como mi país**).
- **Más escuchadas en el mundo**.
- **Países**: elige un país y mira las **Más escuchadas**, **Todas, en orden alfabético** o **Por estado o región**.
- **Géneros**: elige un género para ver sus radios.
- **Idiomas**: elige un idioma para ver todas sus radios en una sola lista, de las más escuchadas a las menos. El directorio escribe el mismo idioma de varias formas ("portuguese", "brazilian portuguese", "português", "pt-br"); KeyTune las junta en un solo elemento, con el nombre en el idioma de la interfaz, así que **Portugués** reúne las radios de Brasil, Portugal y otros países. Un idioma que KeyTune no reconoce aparece tal como lo escribe el directorio.

### Teclas y acciones

Además de las teclas de [Cómo funcionan las listas](#como-funcionan-las-listas):

- `Ctrl+D`: añade la radio a favoritas o la quita. Es el mismo favorito de las playlists, y la lista marca la radio como «favorita».
- `Ctrl+C`: copia la dirección del stream de la radio seleccionada.
- `Esc`: cierra la pestaña. Al abrirla de nuevo, la lista vuelve donde estaba, en el mismo elemento. Si el foco estaba en la lista cuando la cerraste, vuelve a la lista y no al campo de búsqueda.
- El botón **Acciones...** abre el menú con **Reproducir**, **Añadir sin reproducir**, **Ver contenido**, **Volver a la lista anterior**, **Añadir radio manualmente...**, **Añadir radio al directorio...**, **Añadir a favoritas** (o **Quitar de favoritas**), **Ver detalles de la radio**, **Abrir el sitio web de la radio en el navegador**, **Copiar la dirección del stream** y **Votar por esta radio en el directorio**. Con una radio sonando, el menú también permite marcarla como favorita aunque no esté seleccionada.

**Ver detalles de la radio** abre un cuadro de lectura con nombre, país, estado o región, idioma, géneros, calidad (códec y tasa de bits), votos, oyentes en las últimas 24 horas, sitio web y dirección del stream, con un botón para abrir el sitio. **Votar por esta radio en el directorio** registra tu voto en Radio Browser.

### Buscar y pegar direcciones

Escribe el nombre de una radio en el campo **Buscar una radio o pegar una dirección** (`Alt+U`) y pulsa `Enter`. El cuadro **Buscar en** (`Alt+E`) elige dónde buscar: **Todo el mundo** o solo tu país. Si pegas en el campo la dirección de un stream, suena directamente, sin búsqueda.

### Añadir una radio manualmente

Cuando una radio no esté en el directorio de Radio Browser, el botón **Añadir radio manualmente...** (se alcanza con `Tab`, justo después del campo de búsqueda, o desde el menú **Acciones...**) abre un cuadro con dos campos: el **nombre** de la radio y la **dirección del stream o de un archivo M3U**. Al confirmar con **OK**, la radio se guarda y va directo a **Radios favoritas**, y KeyTune avisa con un anuncio de estado. Se queda solo en tus favoritas: el directorio público no recibe este registro.

### Publicar una radio en el directorio

Puedes registrar una radio en el directorio público de Radio Browser, para que otras personas la encuentren. El registro es público, y KeyTune no puede deshacerlo ni editarlo.

1. En la pestaña **Radios en línea**, elige **Añadir radio al directorio...** (el botón junto a **Añadir radio manualmente...**, o el mismo elemento del menú **Acciones...**).
2. Rellena el **nombre** (hasta 400 caracteres) y la **dirección del stream**, que empieza por `http://` o `https://`.
3. Revisa el **código del país**: viene con tu país, y puede quedar en blanco o tener dos letras.
4. Si quieres, rellena **códigos de idioma**, **géneros**, **sitio** y **dirección del icono**. El sitio y el icono, si los rellenas, también empiezan por `http://` o `https://`.
5. Confirma con **OK**. KeyTune abre **Datos a publicar**: lo que se enviará, uno por línea, para releerlo y copiarlo, y el aviso de que el registro es público. La pregunta **¿Publicar en el directorio?** queda con **No** marcado. Enter en ese texto no publica. Elige **Sí** para enviar. **No** o Esc vuelve al formulario con los campos como los dejaste.

KeyTune anuncia que está enviando. Si esa dirección ya está en el directorio, dice el nombre de la radio existente y no envía. Si el directorio rechaza, la comprobación falla o la respuesta no llega después del envío, muestra lo que pasó y pregunta **¿Volver al formulario?**, con **No** marcado. El cuadro se abre de nuevo, con los campos como los dejaste, solo si eliges **Sí**. Cuando la respuesta no llega, no hay forma de saber si la radio quedó grabada: búscala antes de intentarlo de nuevo.

Cuando solo hay una radio seleccionada y todavía no está en el directorio, el nombre y la dirección ya vienen rellenados.

### Cómo suena la radio

La radio entra en la playlist actual con el nombre de la emisora. Suena como una transmisión en vivo solo de audio: no se puede avanzar ni retroceder, y queda fuera de AutoDJ y del crossfade.

La canción que anuncia la emisora aparece en la barra de estado, con el formato *Emisora: título*, y entra en el anuncio de estado (`S`). Las recientes salen del historial de reproducción.

## Podcasts

`Ctrl+Shift+P` (o **Ver > Podcasts en una pestaña**) abre una pestaña para buscar, suscribirte y escuchar podcasts. La búsqueda usa el directorio gratuito de podcasts de Apple, y los episodios vienen directamente del feed de cada podcast. No hace falta cuenta ni activar nada en **Recursos adicionales**.

La pestaña sigue el modelo de las radios en línea: un campo de búsqueda y, debajo, una sola lista en la que entras en los elementos y vuelves.

### El inicio

La lista empieza en **Inicio**, con estos elementos:

- **Mis suscripciones**: los podcasts a los que te suscribiste con `Ctrl+D`, con cuántos son.
- **Episodios nuevos de las suscripciones**: los episodios más nuevos de todas las suscripciones juntos, del más reciente al más antiguo. Si un feed no responde, los demás aparecen igual.
- **Continuar escuchando**: los episodios que quedaron a medias, con cuántos son.
- **Escuchados recientemente**: los últimos episodios que reprodujiste.
- **Más populares en**: los podcasts más escuchados en el país seleccionado en **Preferencias > Radios y podcasts > País de los podcasts**.

Abre **Países** en el inicio de Podcasts y pulsa `Enter` sobre un país para ver sus podcasts más populares. La búsqueda usa el catálogo de ese país mientras navegas por su lista o una vista abierta desde ella. Pulsa `Backspace` para volver. Tu país predeterminado sigue guardado en Preferencias.

Al entrar en un podcast, la lista muestra sus episodios, del más nuevo al más antiguo. Cada episodio dice la fecha y la duración, y la lista avisa cuando se detuvo a medias ("se detuvo en 12:30") o ya se escuchó. Un podcast al que estás suscrito aparece como "suscrito".

### Teclas y acciones

Además de las teclas de [Cómo funcionan las listas](#como-funcionan-las-listas):

- `Enter` en un episodio: lo reproduce. `Shift+Enter` lo añade a la playlist actual sin reproducir. En un podcast, `Enter` muestra los episodios.
- `Ctrl+D`: te suscribe al podcast seleccionado o cancela la suscripción. En un episodio, vale para su podcast.
- `Ctrl+C`: copia la dirección del feed, en un podcast, o la del archivo, en un episodio.
- `F5`: actualiza la lista, leyendo el feed de nuevo. Sin eso, un feed leído hace menos de 15 minutos no se descarga otra vez.
- `Ctrl+Shift+B`: descarga los episodios seleccionados.
- `Esc`: cierra la pestaña. Al abrirla de nuevo, la lista vuelve donde estaba, en el mismo elemento, y el foco vuelve a la lista si estaba en ella cuando la cerraste.
- El botón **Acciones...** (o `Shift+F10` en la lista) abre el menú con **Reproducir**, **Añadir sin reproducir**, **Ver contenido**, **Volver a la lista anterior**, **Actualizar la lista**, **Suscribirse** (o **Cancelar la suscripción**), **Ver detalles**, **Copiar la dirección**, **Descargar los episodios seleccionados**, **Empezar desde el principio los episodios seleccionados**, **Importar suscripciones (OPML)...**, **Exportar suscripciones (OPML)...** y, con un episodio sonando, **Abrir el podcast del episodio que se está reproduciendo**.

**Ver detalles** abre un cuadro de lectura. En un podcast, muestra el nombre, el autor, el género, el número de episodios, el sitio web, la dirección del feed y la descripción, con un botón para abrir el sitio. En un episodio, muestra el podcast, la fecha, la duración, si es audio o vídeo, el tamaño, la página del episodio, la dirección del archivo y la descripción, con un botón para abrir la página.

### Buscar y pegar la dirección de un feed

Escribe el nombre de un podcast en el campo de búsqueda (`Alt+U`) y pulsa `Enter`. El cuadro **Buscar por** (`Alt+S`) elige qué buscar: **Podcasts** o **Episodios**. La búsqueda usa el **País de los podcasts**. **Usar el país de Radios en línea** aplica el país configurado en **Preferencias > Radios y podcasts**.

Un podcast que no está en el directorio de Apple también funciona: pega en el campo la dirección del feed (empieza con `http://` o `https://`) y pulsa `Enter`. La lista abre sus episodios, y puedes suscribirte con `Ctrl+D`.

### Importar y exportar suscripciones

OPML es el formato que usan las aplicaciones de podcasts para llevar las suscripciones de una a otra.

- **Importar suscripciones (OPML)...** (el botón justo después del campo **Buscar por**, o el mismo elemento del menú **Acciones...**) lee un archivo `.opml` o `.xml` y te suscribe a sus podcasts. KeyTune dice a cuántos te suscribió y a cuántos ya estabas suscrito.
- **Exportar suscripciones (OPML)...** guarda todas tus suscripciones en un archivo, `keytune-podcasts.opml` por defecto.

Las suscripciones quedan en la biblioteca de KeyTune, junto con los favoritos y el historial. Con la biblioteca desactivada en **Preferencias > Biblioteca**, no se puede suscribir.

### Cómo suena el episodio

El episodio entra en la playlist actual con su nombre y el del podcast. Suena directamente desde la dirección que da el feed, como un archivo: se puede avanzar y retroceder. Un episodio en vídeo muestra la imagen.

El episodio vuelve desde el punto en que se detuvo, con las mismas reglas de [Reanudar donde lo dejaste](#reanudar-donde-lo-dejaste), y aparece también en **Biblioteca > Continuar escuchando**. **Empezar desde el principio los episodios seleccionados** borra ese punto.

La descarga guarda el archivo del episodio en la carpeta de descargas, dentro de una carpeta con el nombre del podcast.

## Ecualizador

`Ctrl+Shift+E` (o **Ver > Ecualizador**) abre el ecualizador. El ajuste vale para todo lo que KeyTune reproduce: todas las pestañas, las que abras después y el reproductor rápido.

### Cómo usarlo

La casilla **Activar ecualizador** activa o desactiva el efecto.

El campo **Preset** (`Alt+T`) lista todos los presets. Los integrados llevan el sufijo *(integrado)*. Al elegir uno, **Descripción del preset** (`Alt+I`) muestra una nota sobre el perfil sonoro y **Resumen del preset** trae la preamplificación y el valor de cada banda, para que lo compruebes antes de aplicar.

#### Botones de gestión

- **Nuevo...**: crea un preset personalizado desde cero. El editor pide el nombre, la preamplificación y la ganancia de cada banda. Úsalo cuando quieras una curva que no existe entre los integrados.
- **Editar...**: edita un preset personalizado. Solo aparece así cuando el seleccionado es personalizado.
- **Guardar copia...**: cuando el seleccionado es integrado, este es el botón que aparece. Crea una versión editable basada en él, el camino correcto para partir de un preset listo y ajustar.
- **Duplicar...**: copia un preset personalizado con otro nombre, sin tocar el original. No vale para los integrados.
- **Eliminar**: elimina de forma definitiva el preset personalizado seleccionado. No vale para los integrados.

#### Ecualizador solo para una pestaña

Una playlist puede sonar distinta de las demás: audiolibros con la voz realzada, por ejemplo. Con ella sonando, abre el ecualizador y marca **Usar un ecualizador solo para esta pestaña**. El campo **Pestaña destino** muestra de qué playlist se trata.

- Marcada, la pestaña parte del ajuste que ya estaba en uso, y lo que cambies se queda solo en ella.
- Sin marcar, la pestaña vuelve a seguir el ecualizador de todas las pestañas.

#### Editor de presets

El editor tiene el campo del nombre, la **Preamplificación** (`Alt+P`) y un control por banda de frecuencia. Cada banda va de -12,0 dB a +12,0 dB: los valores positivos refuerzan la frecuencia y los negativos la atenúan. La preamplificación ajusta la ganancia general antes de todas las bandas.

### Presets integrados

KeyTune trae 25 presets:

| Preset | Perfil |
|---|---|
| Predeterminado | Curva neutra, mantiene el sonido original |
| Clásica | Realza la definición y el brillo sin exagerar los graves |
| Club | Graves y agudos más animados |
| Dance | Más impacto en el grave y brillo arriba |
| Graves profundos | Prioriza subgraves y graves, para dar peso al ritmo |
| Graves y agudos | Curva en V, con graves fuertes y agudos brillantes |
| Agudos realzados | Destaca detalles, voces y brillo general |
| Auriculares | Equilibrio pensado para auriculares, con sensación de claridad |
| Sala amplia | Crea una sensación más abierta y amplia |
| En vivo | Presencia de escenario y ambiente |
| Fiesta | Curva para volúmenes casuales y música animada |
| Pop | Voz, brillo y graves limpios |
| Reggae | Más cuerpo en los graves, con medios relajados |
| Rock | Ataque de guitarras, caja y presencia general |
| Ska | Bajo firme, con medios y agudos vivos |
| Suave | Escucha tranquila, reduce la agresividad |
| Rock suave | Equilibrio con ligera presencia de voz y brillo |
| Techno | Ritmo, subgrave y brillo electrónico |
| Radio FM | Sonido de radio FM: recorta los graves más profundos y los agudos más altos y comprime la música para que suene fuerte y constante |
| Radio FM con cuerpo | Radio FM más suave, con compresión ligera que conserva el ritmo y más cuerpo en los graves |
| Radio AM | Radio AM antigua: sonido mono, fino y apagado, solo con los medios |
| Teléfono | Como si la música sonara al otro lado de la línea |
| Vinilo antiguo | Sonido cálido de disco antiguo, con graves llenos y sin el brillo de arriba |
| Fiesta del vecino | La música apagada detrás de la pared |
| Equipo de auto | Grave exagerado de auto con parlantes, con la música comprimida |

Los presets de radio y los ambientes (de Radio FM a Equipo de auto) también limitan el rango de frecuencias, comprimen o mezclan el sonido en mono. **Guardar copia...** guarda solo la curva y la preamplificación, así que la copia suena sin esa compresión.

### Dial de presets

`Ctrl+Alt+.` pasa al preset siguiente y `Ctrl+Alt+,` vuelve al anterior, desde cualquier lugar de la ventana, con el nombre del preset hablado. Con el ecualizador desactivado, el primer giro solo lo activa. Los atajos se pueden cambiar en **Configuración > Personalizar teclado**.

### Efecto especial

En el grupo **Efectos**, **Efecto especial** pone un efecto encima de todo. Vale para todas las pestañas y funciona con el ecualizador desactivado.

- **Ninguno**: sin efecto.
- **Audio 8D**: la música da una vuelta a la cabeza cada 12 segundos: delante, derecha, detrás e izquierda. El retardo entre los oídos y la sombra de la cabeza dan el lado; detrás, el sonido se vuelve más oscuro. La música reverbera en una sala, más fuerte cuando está detrás. El grave no gira, para no perder fuerza. Es para auriculares; en altavoces el efecto se pierde. La sensación de delante y detrás varía de una persona a otra.
- **Sala de concierto**: eco de sala grande, como en un show en vivo.
- **Cine inmersivo**: simula una sala de cine con auriculares. En pistas 5.1 y 7.1, el diálogo se mantiene al frente y los canales envolventes simulan altavoces fijos a tu alrededor. En estéreo, el efecto añade sensación de sala y mantiene el diálogo al frente.

Para el estilo *slowed + reverb*, usa **Sala de concierto** con la velocidad y el tono más bajos.

### Compresor

**Compresor**, en el mismo grupo, reduce la diferencia entre las partes suaves y las fuertes. Vale para todas las pestañas y funciona con el ecualizador desactivado.

- **Desactivado**: el sonido conserva su dinámica original.
- **Ligero**: contiene los picos y deja el volumen más uniforme, sin aplastar la música.
- **Fuerte**: sonido denso y fuerte, como el de una radio.
- **Modo nocturno**: para escuchar bajo. Las partes suaves suben y las más fuertes no revientan, ideal para películas de madrugada.

Los presets de radio FM ya traen su propia compresión. Con el compresor activado a la vez, el sonido queda aún más comprimido.

### Normalizar volumen

**Normalizar volumen**, en el grupo **Efectos**, hace que los medios grabados bajo y alto suenen con un volumen parecido, para que no tengas que tocar el volumen en cada pista o episodio. Vale para todas las pestañas, incluido el reproductor rápido, y funciona con el ecualizador desactivado.

El ajuste se hace poco a poco, mirando unos segundos por delante, así que la música no "respira" con cada golpe. Por eso, en radios y otros medios reproducidos por internet, el sonido puede tardar hasta unos 2 segundos más en empezar, mientras llega ese tramo, y lo mismo pasa después de cada salto. En grabaciones con mucho ruido de fondo, el ruido también sube un poco en las partes suaves.

La normalización va antes del compresor: con los dos activados, el compresor trabaja sobre un volumen que ya es uniforme.

### ReplayGain

Muchos programas de música, como foobar2000, MusicBrainz Picard y rsgain, miden el volumen de cada pista una vez y guardan el ajuste en las etiquetas del archivo: eso es ReplayGain. **Usar ReplayGain**, en el grupo **Efectos**, reproduce cada archivo con ese ajuste. Solo cambia el volumen de la pista entera; la dinámica queda como se grabó.

- **Desactivado** (el predeterminado): se ignora el ajuste guardado.
- **Por pista**: cada pista suena al volumen medido para ella, útil para playlists mezcladas.
- **Por álbum**: todo el álbum sube o baja a la vez, sin cambiar la diferencia entre la pista tranquila y la fuerte del mismo disco. Un archivo sin el ajuste del álbum usa el de la pista.

Vale para todas las pestañas, también el reproductor rápido, y funciona con el ecualizador desactivado. No tiene atajo de fábrica; **Cambiar el modo de ReplayGain** puede recibir uno en **Configuración > Personalizar teclado**.

ReplayGain y la normalización nunca actúan juntos sobre el mismo archivo, para que el volumen no se ajuste dos veces. Con los dos activados, un archivo que tiene ReplayGain suena solo con él, y un archivo sin ReplayGain, como una radio o un vídeo de YouTube, sigue con la normalización.

### Saltar silencios

**Saltar silencios**, en el mismo grupo, hace que las pausas largas pasen rápido. Es útil para pódcasts, clases y audiolibros. Las pausas de más de medio segundo, más bajas que un ruido de fondo débil, suenan a 4 veces la velocidad y, cuando vuelve el sonido, la velocidad vuelve a la que elegiste. La posición del medio y el punto de reanudación siguen siendo correctos, porque no se corta nada.

- Las radios y transmisiones en vivo, y otros medios por internet sin duración, suenan normal: no se puede adelantar lo que todavía no se ha transmitido.
- Los videos también suenan normal, para que la imagen no vaya a 4 veces la velocidad. La portada de un álbum no cuenta como video.
- Durante un crossfade o una mezcla del AutoDJ, y al final de una pista que va a tener uno, el silencio no se salta, para que la transición empiece a tiempo.
- Justo después de volver atrás, la pausa de ese punto puede sonar normal una vez.
- Al empezar el habla después de una pausa, un trozo muy corto puede salir acelerado.
- Una pausa con ruido de fondo alto, o con el ruido subido por la normalización o el compresor, puede no saltarse.

Ninguna de las dos opciones tiene atajo de fábrica. Para darles uno, asigna teclas a las acciones **Activar o desactivar la normalización de volumen** y **Activar o desactivar saltar silencios** en **Configuración > Personalizar teclado**. Al activarlas o desactivarlas, KeyTune dice el nuevo estado.

Con la normalización activada, el AutoDJ ya no ajusta el volumen de la siguiente pista en la mezcla, porque las dos ya suenan con un volumen parecido.

### Consejos

- Reduce la preamplificación si el sonido empieza a distorsionar.
- Para ajustar una curva lista, usa **Guardar copia...** sobre el preset integrado. Para experimentar sin perder la versión actual, usa **Duplicar...**.

## AutoDJ

AutoDJ mezcla las pistas de la playlist como lo haría un DJ, en lugar de cortar de una a otra. No forma parte del instalador: KeyTune descarga las bibliotecas de análisis (`librosa`, NumPy, SciPy, Numba y PyAV) después de que confirmes, en **Preferencias > Recursos adicionales**. Una vez instalado, **Reproducción > AutoDJ > Activar AutoDJ** lo activa y desactiva.

Analiza la pista actual y las siguientes opciones en segundo plano y elige la siguiente por la energía, la tonalidad, el volumen y el tempo, evitando repetir artistas recientes. Cuando el ritmo es fiable, alinea los tiempos de las dos pistas durante el solapamiento. La cola manual siempre tiene prioridad. Si el análisis se retrasa, falla o no tiene confianza, el reproductor usa el crossfade normal o pasa a la siguiente pista con normalidad.

**Reproducir playlist con AutoDJ** crea una pestaña aparte, sin tocar la playlist original. La pista actual empieza al instante, y KeyTune mantiene hasta cinco canciones preparadas por delante. La pestaña tiene un campo de lectura con el origen, cuántas pistas están preparadas, la actividad del análisis y la próxima transición: BPM, ajuste de tempo y, cuando hace falta una transición normal, el motivo. Cada elemento aparece como reproducido, sonando, siguiente o preparado.

Los controles de la sesión cambian la siguiente pista, recalculan la secuencia, añaden archivos, pausan o reanudan la preparación y finalizan la sesión conservando el tramo ya preparado. Las mismas acciones están en `Shift+F10`, sobre la lista. La sesión se restaura junto con el reproductor.

### AutoDJ de una sola playlist

Cada playlist puede tener su propio AutoDJ y su propio crossfade. Con la playlist abierta, usa **Reproducción > AutoDJ > AutoDJ de esta lista...** o el mismo elemento en `Shift+F10`, sobre la lista. El diálogo tiene cinco campos: **AutoDJ**, **Perfil**, **Duración de la transición**, **Efectos de DJ** y **Crossfade**. Cada uno empieza en **Seguir las preferencias**, que dice el valor que se usa ahora; solo lo que cambies queda guardado en la playlist. **Perfil**, **Duración de la transición** y **Efectos de DJ** no están disponibles cuando el AutoDJ de esa playlist está desactivado. El crossfade vale incluso sin AutoDJ.

Así puedes tener, por ejemplo, una playlist de fiesta con el AutoDJ activado y una de audiolibros con él desactivado, sin tocar las preferencias. Al cambiar a una pestaña que tiene configuración propia, el lector de pantalla dice lo que usa, como "AutoDJ de esta playlist: desactivado". **Reproducción > AutoDJ > Activar AutoDJ** sigue cambiando el valor predeterminado; si la playlist abierta tiene su propia elección, KeyTune avisa que sigue como está. La configuración se restaura con el reproductor y va incluida cuando guardas la playlist con `Ctrl+Shift+S`. Otros reproductores ignoran esa línea del archivo.

El perfil, las transiciones y los efectos están en **Preferencias > Reproducción > AutoDJ**; la instalación sigue en **Recursos adicionales**; consulta [Configuración](#configuracion).

## Personalizar el teclado

**Configuración > Personalizar teclado** muestra cada acción del reproductor con el atajo vigente. La pantalla tiene dos pestañas: **Atajos del reproductor**, que funcionan con la ventana de KeyTune en primer plano, y **Atajos globales**, que funcionan desde cualquier lugar de Windows.

En cada pestaña:

- **Filtrar acciones** busca por el nombre de la acción, la categoría o el propio atajo. Escribir "volumen" o "Ctrl+Shift" ya reduce la lista.
- `Intro` en la lista (o **Cambiar atajo**) abre un campo que captura la combinación que pulses. `Tab` sale del campo, `Intro` confirma y `Esc` cancela.
- `Supr` en la lista (o **Quitar atajo**) deja la acción sin atajo.
- **Restaurar predeterminado** devuelve el atajo original de la acción; **Restaurar todos** lo hace con toda la pestaña.
- Nada cambia hasta que eliges **Guardar**.

Si el atajo elegido ya pertenece a otra acción, KeyTune dice cuál y pregunta si puede pasarlo a la nueva; la anterior queda sin atajo. Así nunca hay dos acciones con el mismo atajo.

Algunas teclas no se pueden usar porque sirven para navegar y editar: `Tab`, `Shift+Tab`, `Ctrl+Tab`, `Esc`, `Intro`, `Alt+F4`, `Shift+F10`, `Ctrl+A`, `Ctrl+C`, `Ctrl+V`, `Ctrl+X` y `Ctrl+Z`.

Un atajo sin `Ctrl` ni `Alt` (como `Espacio`, `P` o `Shift+Flecha derecha`) se comporta como los predeterminados: solo actúa con el foco en el reproductor. En la lista de elementos y en los campos de texto la tecla sigue siendo del control. Los atajos con `Ctrl` o `Alt` actúan en cualquier parte de la ventana, salvo dentro de un campo de texto.

Los menús muestran el atajo nuevo, y `F1` enumera al final de la ayuda lo que cambiaste.

### Atajos globales

Funcionan con KeyTune minimizado, en la bandeja del sistema o con otro programa en primer plano. Están desactivados hasta que marques **Activar atajos globales** en la pestaña **Atajos globales**. Solo en Windows.

| Atajo predeterminado | Acción |
| --- | --- |
| `Ctrl+Alt+Shift+P` | Reproducir o pausar |
| `Ctrl+Alt+Shift+Flecha derecha` / `Flecha izquierda` | Siguiente pista / pista anterior |
| `Ctrl+Alt+Shift+X` | Detener |
| `Ctrl+Alt+Shift+Flecha arriba` / `Flecha abajo` | Subir / bajar el volumen (se anuncia el volumen nuevo) |
| `Ctrl+Alt+Shift+I` | Anunciar estado |
| `Ctrl+Alt+Shift+T` | Anunciar tiempo |
| `Ctrl+Alt+Shift+K` | Mostrar u ocultar KeyTune en la bandeja del sistema |
| `Ctrl+Alt+Shift+M` | Minimizar o restaurar la ventana |

Avanzar, retroceder, aleatorio, modo de repetición, anunciar volumen y traer KeyTune al frente vienen sin atajo; puedes definir uno en la misma pantalla. Los atajos globales necesitan `Ctrl`, `Alt` o la tecla `Windows`; si no, la tecla dejaría de funcionar en otros programas. Si otro programa ya usa la combinación, KeyTune avisa al guardar y ese atajo no hace nada hasta que elijas otro.

### Bandeja del sistema

**Archivo > Ocultar en la bandeja del sistema** (o `Ctrl+Alt+Shift+K`, con los atajos globales activados) oculta la ventana y deja un icono junto al reloj, y la música sigue sonando. Para llegar al icono con el teclado, usa `Windows+B` y las flechas. `Intro` en el icono vuelve a mostrar la ventana; su menú contextual (`Shift+F10` o la tecla de aplicaciones) tiene **Mostrar KeyTune**, **Reproducir o pausar**, **Pista anterior**, **Siguiente pista**, **Detener**, **Anunciar estado** y **Salir de KeyTune**. Al volver, el foco queda donde estaba.

En **Preferencias > General > Bandeja del sistema**, **Al minimizar, ocultar en la bandeja del sistema** hace lo mismo al minimizar, y **Al cerrar, ocultar en la bandeja del sistema** hace que cerrar la ventana solo la oculte. Con esa opción activada, sal con **Archivo > Salir** o **Salir de KeyTune** en el menú del icono. `Windows+D` y `Windows+M`, con el foco en otro programa, solo minimizan KeyTune; solo va a la bandeja cuando lo minimizas con el foco en él.

## Configuración

Las preferencias se abren con `Ctrl+,` y se dividen en ocho pestañas: **General**, **Reproducción**, **Accesibilidad**, **Biblioteca**, **Descarga**, **KeyTube**, **Radios y podcasts** y **Recursos adicionales**.

### General

**Restaurar sesión al iniciar**, **Abrir KeyTube al iniciar** (viene desmarcada y solo está disponible con la integración con YouTube activada en **Recursos adicionales**; abre la pestaña KeyTube junto con la app), **Recordar tamaño de la ventana**, **Recordar última carpeta usada** y **Confirmar al salir** hacen lo que dice su nombre. **Usar el reproductor rápido al abrir archivos desde Windows** viene marcado y decide si un archivo de audio abierto desde el Explorador de archivos suena en la ventana pequeña o en la ventana principal (consulta [Escuchar un archivo directamente desde el Explorador de archivos de Windows](#escuchar-un-archivo-directamente-desde-el-explorador-de-archivos-de-windows)).

La sección **Bandeja del sistema** tiene **Al minimizar, ocultar en la bandeja del sistema** y **Al cerrar, ocultar en la bandeja del sistema**; consulta [Bandeja del sistema](#bandeja-del-sistema).

La sección **Asociación de archivos** (Windows) tiene el botón **Registrar como reproductor predeterminado**, que añade KeyTune al menú contextual del Explorador para formatos de audio, vídeo y playlists. **Abrir con KeyTune** cambia lo que está sonando. **Añadir a la lista de KeyTune** añade los archivos de audio y vídeo seleccionados sin interrumpir la música, aunque otro reproductor sea el predeterminado. Después de registrar, define la aplicación como predeterminada en la configuración de Windows, si quieres que esos archivos se abran directamente en ella. **Anular registro de asociaciones** deshace el registro, incluidas las dos opciones del menú.

La sección **Enlaces de YouTube** (Windows) hace que KeyTune abra los enlaces de YouTube pulsados en otros programas. Como Windows no permite tomar solo esos enlaces, KeyTune se registra como navegador y pasa todos los demás. **Navegador para los otros enlaces** elige adónde van; **El navegador predeterminado anterior** es el que era el predeterminado antes de KeyTune. **Hacer de KeyTune el navegador predeterminado...** abre las **Aplicaciones predeterminadas** de Windows, y **Dejar de recibir enlaces** quita a KeyTune de la lista de navegadores. Consulta [Abrir en KeyTune los enlaces de YouTube pulsados en otros programas](#abrir-en-keytune-los-enlaces-de-youtube-pulsados-en-otros-programas).

La sección **Actualizaciones** tiene **Canal de actualización**. **Estable**, el predeterminado, recibe solo las versiones normales. **Alfa (versiones de prueba)** recibe también las versiones de prueba, que pueden tener errores; consulta [Recibir versiones de prueba (canal alfa)](#recibir-versiones-de-prueba-canal-alfa).

### Reproducción

- **Reproducir efectos de DJ durante las transiciones**, **Perfil de AutoDJ** y **Duración de la transición de AutoDJ** se aplican cuando AutoDJ está activado.

- **Crossfade (segundos)**: el solapamiento de audio entre pistas en el cambio automático (0 a 12 s). Usa 0 para desactivarlo. Solo vale entre archivos de audio.
- **Aplicar el crossfade al cambiar de pista manualmente**: con la opción activada, el crossfade también se aplica al avanzar o retroceder con los controles; por defecto, solo en el final natural de la pista. Cuando hay una transición de AutoDJ lista, avanzar usa ese plan incluso con la opción desactivada.
- **Dispositivo de audio**: la salida de sonido. *Predeterminado del sistema* sigue el dispositivo principal de Windows.
- **Desactivar salida de video (reproducir solo el audio)**: reproduce solo el audio, incluso de archivos de vídeo y transmisiones en vivo. Evita ventanas externas de vídeo. `Ctrl+Alt+V` la alterna en cualquier momento.
- Grupo **Locutor**: con **Modo locutor: anunciar cada canción sobre el comienzo** marcado, una voz dice el nombre de la pista como en la radio ("Estás escuchando..., en KeyTune FM"). La música entra, baja poco a poco y vuelve poco a poco cuando la voz termina. Con crossfade o AutoDJ, la voz espera a que termine la transición entre las pistas. En un archivo local con el nombre "Artista - Pista", el locutor dice los dos. **Motor de voz** elige entre las voces de Windows 10 y 11 (OneCore) y las SAPI 5, que incluyen las de otros programas de 64 bits. **Voz del locutor** lista las voces del motor; **Automática** sigue el idioma de KeyTune. **Velocidad de la voz**, **Volumen de la voz** y **Escuchar un ejemplo ahora** completan el ajuste. La voz suena en el dispositivo de audio elegido en KeyTune. El aviso de cambio de pista sigue: para no oír el nombre dos veces, desmárcalo en la lista de avisos que se hablan. Viene desactivado.
- **Leer subtítulos**: dice cada línea de los subtítulos de un archivo local en el momento en que aparece. Viene activada. `Ctrl+Alt+G` la alterna durante la reproducción, y **Reproducción > Audio y subtítulos > Leer subtítulos** hace lo mismo. KeyTune carga el archivo de subtítulos con el mismo nombre del vídeo, también `nombre.pt-BR.srt`, y el subtítulo incrustado, como el de un MKV. **Reproducción > Audio y subtítulos > Cargar archivo de subtítulos...** abre un SRT, ASS, SSA o VTT, y **Reproducción > Audio y subtítulos > Elegir subtítulo...** lista las pistas, con idioma y título, incluida **Ninguna**. Cada línea se dice una vez, sin las marcas de formato. Pausar y reanudar no la repite; un salto dice el subtítulo del punto nuevo. Un subtítulo de imagen, como PGS o VobSub, no tiene texto: KeyTune lo avisa. YouTube, la radio y el reproductor rápido quedan fuera.
- **Una línea nueva interrumpe la anterior**: viene activada, así que la línea nueva entra en el lugar de la que todavía se está diciendo. Desactivada, espera a que la anterior termine. No cambia la opción general **Interrumpir la voz del lector de pantalla**. Con **Activar anuncios de accesibilidad** desactivado, los subtítulos también se callan; las categorías de avisos no los afectan.

El **volumen predeterminado**, los pasos de **volumen** y de **búsqueda** (cuánto cambia cada flecha), la **repetición predeterminada** y el **modo aleatorio** de las playlists nuevas completan la pestaña y también hacen lo que dice su nombre. En el grupo **Archivos abiertos**, **Reproducir archivos abiertos sin ponerlos en la playlist** viene marcado y decide si `Enter` sobre un archivo del explorador de carpetas y un archivo abierto desde Windows suenan en una pestaña aparte, **Fuera de la playlist**, o entran en la playlist actual (consulta [Explorador de carpetas](#explorador-de-carpetas) y [Escuchar un archivo directamente desde el Explorador de archivos de Windows](#escuchar-un-archivo-directamente-desde-el-explorador-de-archivos-de-windows)).

Con AutoDJ instalado, hay dos opciones más: **Perfil de AutoDJ** (*Suave* hace una mezcla larga y equilibrada; *Fiesta* concentra el cambio de graves en el centro y sube la energía poco a poco; *Electrónica* usa cortes más fuertes y un cambio más rápido, pensado para ritmos marcados) y **Duración de la transición de AutoDJ** (8, 16 o 32 pulsos, independiente del crossfade normal).

### Accesibilidad

La primera opción es **Activar anuncios de accesibilidad**. Es el interruptor general: desactivada, el reproductor no dice nada por sí solo; activada, vale la elección de cada aviso de la lista **Avisos que hablan**. Consulta [Funciones de accesibilidad](#funciones-de-accesibilidad).

**Interrumpir la voz del lector de pantalla** viene desactivada: el anuncio espera a que el lector termine lo que está diciendo, en lugar de cortarlo. Activada, el anuncio habla al instante, por encima. **Decir los avisos de eventos con KeyTune activo** decide si los avisos que llegan solos hablan mientras estás en la ventana de KeyTune; desactivada, solo hablan con KeyTune en segundo plano (los sonidos siguen sonando). La lista **Avisos que hablan** activa y desactiva cada tipo de aviso por separado: reproducción (pausa, reanudación, inicio y fin del archivo, dispositivo de audio); cambio de pista y SponsorBlock (la pista que empezó y los tramos saltados o silenciados); velocidad y tono al cambiar; modos activados o desactivados (aleatorio, repetición, ecualizador, AutoDJ); navegación (pestañas, inicio y fin de listas, apertura de elementos); progreso (cargando, buscando, iniciando); confirmaciones (copiado, guardado, añadido, quitado); errores y acciones no disponibles; capítulo que empezó durante la reproducción; mensajes nuevos del chat en vivo; mensaje enviado o chat terminado; notificaciones nuevas de YouTube; descarga terminada; y avisos del temporizador. Solo los seis últimos, que llegan solos, obedecen a la opción de hablar con KeyTune activo. Todos vienen activados. Los anuncios que pides con `T` (tiempo), `V` (volumen) y `S` (estado) siguen solo el interruptor general. Con el monitoreo activo, los avisos al cambiar el volumen siguen la categoría **Reproducción**. Los avisos que dan los propios diálogos (por ejemplo, al activar una opción en Preferencias) siguen solo el interruptor general.

El grupo **Sonidos de aviso** tiene **Reproducir sonidos de aviso**, que los activa o desactiva todos a la vez, **Volumen de los sonidos de aviso** y la lista **Sonidos que suenan**, con una casilla por sonido: `Espacio` activa o desactiva el sonido del elemento y, al activarlo, suena para que sepas cuál es. Debajo de la lista, **Escuchar el sonido** (`Alt+O`) reproduce el del elemento seleccionado, **Elegir un archivo para el sonido...** (`Alt+A`) pone un audio de tu equipo en su lugar y **Volver al sonido original** (`Alt+V`) deshace el cambio. El archivo elegido se copia a los datos de KeyTune y se corta a los 5 segundos; con FFmpeg instalado sirve cualquier formato de audio, sin él solo WAV de 16 bits. Son sonidos cortos, cada uno para un suceso:

- **Chat en vivo**: mensaje nuevo, mensaje pagado, mensaje de otra persona que cita tu nombre, mensaje enviado y fin del chat. Cuando llegan varios mensajes juntos, suena uno solo, el del más importante: el que cita tu nombre, después el pagado.
- **Cuenta de YouTube**: notificación nueva, dar me gusta, quitar el me gusta o marcar no me gusta, y acción que salió bien o falló (comentar, suscribirse, votar, marcar una notificación como leída).
- **Listas**: flecha arriba en el primer elemento o flecha abajo en el último, carpeta o lista abierta, vuelta a la anterior y más elementos cargándose.
- **Pantalla de bienvenida**: la primera vez que se abre KeyTune, su sonido suena entero y solo después aparece la pantalla.
- **Reproductor**: KeyTune abierto y KeyTune cerrado (al cerrar, la ventana desaparece al instante y el programa termina cuando acaba el sonido, en cerca de 1 segundo), pantalla de bienvenida, actualización nueva de KeyTune, pestaña abierta o cerrada, elemento puesto en la cola de reproducción o sacado de ella, descarga terminada, aviso del temporizador de que falta poco y pregunta de confirmación hecha por la ventana principal.

Su volumen no depende del volumen del contenido, y suenan incluso con la ventana en segundo plano; la notificación de Windows llega sin sonido extra para no chocar con el sonido de KeyTune.

### Biblioteca

Controla la [biblioteca inteligente](#biblioteca-inteligente). Desactivar **Activar la biblioteca inteligente** desactiva la función entera y deshabilita las demás opciones.

- **Indexar automáticamente las carpetas abiertas en el navegador**: al abrir una carpeta, sus medios entran en el índice en segundo plano.
- **Guardar un historial local de reproducción** y **Reproducciones guardadas en el historial** (50 a 20000): al pasar del límite, salen las más antiguas.
- **Recordar la posición de los medios largos**, **Duración mínima para recordar la posición** (1 a 240 minutos) y **Margen ignorado al principio y al final** (5 a 300 segundos): consulta [Reanudar donde lo dejaste](#reanudar-donde-lo-dejaste).
- **Entradas guardadas en la caché** (100 a 100000): cuántos metadatos y análisis de audio se guardan.

### Descarga

Define los valores predeterminados de `Ctrl+Shift+B`:

- **Tipo de descarga predeterminado**: **Audio** o **Vídeo**.
- **Calidad del audio**: **Original (sin conversión)** mantiene el audio como lo entrega YouTube; **M4A (AAC)** toma el audio que YouTube ya tiene en M4A, sin conversión y sin necesitar FFmpeg, con calidad un poco por debajo de Original (el Opus de YouTube suele tener una tasa mayor); de un sitio sin M4A, el audio se convierte con FFmpeg; **MP3** (128, 192, 256 o 320 kbps) y **FLAC (sin pérdida)** convierten el audio y exigen FFmpeg.
- **Frecuencia de muestreo del audio**: **Original**, 44100 Hz o 48000 Hz. Solo vale cuando el audio se convierte. YouTube entrega 44,1 o 48 kHz, así que frecuencias mayores no aportarían ganancia de calidad.
- **Calidad del vídeo**: **Mejor disponible** o una altura máxima de 2160p a 144p. Si la altura elegida no existe, el vídeo se descarga en la mejor calidad disponible.
- **Carpeta de descarga**: dónde se guardan los archivos. Por defecto, **Descargas\KeyTune**, en la carpeta de tu usuario.
- **Mostrar siempre el diálogo al descargar**: activado (el valor predeterminado), cada descarga abre el diálogo de confirmación; desactivado, la descarga empieza directamente con las opciones de esta pestaña.

### KeyTube

Reúne las opciones de YouTube y de YouTube Music. Solo tienen efecto con la integración activada en **Recursos adicionales**.

**Biblioteca**

- **Elementos cargados por vez**: cuántos elementos trae cada lista de la pestaña en cada carga (5 a 200). Se aplica a las playlists de la biblioteca, los resultados de búsqueda, las pistas de una playlist y los comentarios. Los valores menores abren más rápido; al llegar al final de la lista, el reproductor carga más.
- **Mixes personalizados para descubrir**: el máximo de elementos revisados en el inicio de YouTube Music para encontrar mixes personalizados (5 a 200). Los valores menores hacen la sincronización más rápida.

**Reproducción**

- **Reproducir pistas relacionadas al final de la playlist**: cuando termina la última pista de YouTube Music, o cuando pides la siguiente estando en la última, el reproductor busca pistas relacionadas (la radio de YouTube Music) y sigue sonando, sin pausa entre una y otra. La tecla `A` lo activa y desactiva durante la reproducción. Las pistas que ya están en la playlist no entran de nuevo.
- **Guardar lo que escuché y vi en el historial de YouTube**: activada por defecto. Al escuchar una pista de YouTube Music o ver un vídeo de YouTube el tiempo suficiente (alrededor del 30% de la duración, entre 15 y 30 segundos), el reproductor lo marca en el historial de tu cuenta. Los vídeos del YouTube normal necesitan YouTube.js activado. Desactívala para reproducir sin registrar nada.

**Cuenta de YouTube**

- **Avisar de las notificaciones nuevas**: cada cuánto tiempo KeyTune consulta las notificaciones de tu cuenta de YouTube y dice las que llegaron: cada 5, 15 (el valor por defecto), 30 o 60 minutos, o **Nunca**. Requiere cuenta conectada y YouTube.js activado. Consulta [Notificaciones de YouTube](#notificaciones-de-youtube).
- **Usar la notificación de Windows con KeyTune en segundo plano**: activada por defecto. Con la ventana minimizada, en la bandeja o detrás de otra, el aviso de notificación nueva va al centro de notificaciones de Windows en lugar de decirlo KeyTune.

**Idioma y región**

- **Idioma del contenido**: el idioma que se pide a YouTube en las búsquedas y en los textos que devuelve (recuentos, fechas). El valor predeterminado es **El mismo de KeyTune**. Con **El mismo de KeyTune**, cambiar el **Idioma de la interfaz** ya cambia el idioma del contenido, incluso antes de que el reproductor se vuelva a abrir. Vale para las búsquedas y las listas de YouTube, incluidos los títulos que el canal tradujo; las búsquedas de YouTube Music usan solo la región. Una lista que ya está abierta se queda como llegó: ábrela de nuevo para verla en el idioma nuevo.
- **Región del contenido**: el país que se usa en las búsquedas de YouTube y de YouTube Music. Con **Automática**, YouTube decide según tu conexión.
- **Audio de los vídeos doblados**: algunos vídeos traen el audio original y doblajes. Aquí eliges qué suena: **La que YouTube entregue** (el valor predeterminado), **Original del video** o el doblaje en un idioma. Los vídeos sin la pista pedida suenan con normalidad. Una pista que no es la predeterminada pasa por yt-dlp y tarda unos segundos más en empezar.

### Radios y podcasts

- **País de las radios**: el país con el que se abre el inicio de la pestaña **Radios en línea** y que aparece como opción de búsqueda. Con **Automático (seguir el sistema)**, vale el país configurado en Windows. Un país que no está en la lista se puede definir en la propia pestaña, en el menú de acciones del país.
- **País de los podcasts**: **Usar el país de Radios en línea** aplica el mismo país a la búsqueda y a los podcasts populares. También puedes elegir otro.

### Recursos adicionales

Reúne las integraciones y las bibliotecas opcionales de YouTube y de AutoDJ. Antes de la primera descarga, KeyTune muestra un diálogo con todos los componentes que se instalarán.

**Componentes de YouTube**

- **Activar la integración con YouTube y YouTube Music**: descarga y mantiene el ejecutable `yt-dlp`, los paquetes de Python necesarios y, si no hay uno compatible, un Node.js portátil para el resolutor EJS. Sin esto, KeyTube no funciona. La primera vez la descarga puede tardar unos minutos y requiere internet. Al desactivarla, los archivos ya descargados se quedan donde están.
- **Actualizar los componentes automáticamente**: busca y aplica actualizaciones en el intervalo definido abajo. Solo está disponible con la integración activada.
- **Usar la versión nightly de yt-dlp (recomendado)**: descarga las builds nightly de `yt-dlp`. YouTube cambia sus mecanismos de extracción con frecuencia, y la nightly suele recibir las correcciones antes que el canal estable.
- **Usar YouTube.js (recomendado)**: mejora la resolución y la reproducción. Instala YouTube.js y usa el mismo Node.js 24 o superior preparado para `yt-dlp`, que sigue como alternativa. El paquete entra en la comprobación periódica de actualizaciones.
- **Intervalo de actualización (horas)**: cada cuánto intenta el reproductor actualizar las dependencias cuando se abre KeyTube (1 a 720 h). Solo está disponible con la actualización automática activada.

**AutoDJ**

- **Descargar recursos y activar AutoDJ**: descarga aparte `librosa`, NumPy, SciPy, Numba y PyAV, que no vienen en el instalador. Al desactivarlo, los archivos descargados se quedan donde están.

## Funciones de accesibilidad

KeyTune se pensó para lectores de pantalla y para usarse solo con el teclado:

- el foco evita saltos innecesarios al área nativa de vídeo;
- los estados y la navegación se anuncian cuando hay soporte de accesibilidad disponible;
- los campos, botones, listas y grupos tienen nombres y descripciones legibles por los lectores de pantalla.

Si usas un lector de pantalla, `T`, `V` y `S` (consulta [Atajos de reproducción](#atajos-de-reproduccion)) y la ayuda rápida `F1` te ayudan a orientarte sin depender de los anuncios automáticos. Esos anuncios, como el cambio de pista, el cambio de pestaña y el cambio de volumen, se pueden activar o desactivar en `Ctrl+,` > **Accesibilidad**.

Los favoritos y las valoraciones se dicen junto con el elemento, y los detalles, los comentarios y los permisos de los plugins aparecen en campos de lectura con etiqueta. El lector de pantalla también anuncia el nombre del grupo cuando el foco entra en él.

## Actualizaciones

Al iniciar, KeyTune puede comprobar las actualizaciones por sí solo. Para comprobarlas en cualquier momento, usa **Ayuda > Comprobar actualizaciones**.

Cuando hay una versión nueva, la aplicación muestra las notas de la release, el nombre del archivo y el tamaño de la descarga antes de pedir confirmación. Si aceptas, descarga el paquete, muestra el progreso y pide permiso para instalar cuando el archivo esté listo. Las notas llegan en el idioma de la interfaz.

En la versión portátil, el archivo descargado es `KeyTune-Portable.zip`. `KeyTuneUpdater.exe` sustituye los archivos de la carpeta después de que el reproductor se cierra y no usa el instalador. Si falla la sustitución de archivos, el actualizador intenta restaurar y volver a abrir la versión anterior. Consulta [Versión portátil](#version-portatil).

Para leer qué cambió en cada versión, incluidas las anteriores, usa **Ayuda > Historial de cambios**: elige una versión en el árbol, expándela con la flecha derecha y elige un tema. Tab o Intro lleva al texto a la derecha. El diálogo de actualización usa el mismo árbol.

### Recibir versiones de prueba (canal alfa)

KeyTune tiene dos canales de actualización. En **Estable**, el predeterminado, solo ofrece las versiones normales. En **Alfa (versiones de prueba)**, ofrece también las versiones de prueba, publicadas con cada cambio en el código, antes de convertirse en una versión estable. Traen las novedades primero, pero pueden tener errores.

1. Pulsa `Ctrl+,` y quédate en la pestaña **General**.
2. En el grupo **Actualizaciones**, elige **Alfa (versiones de prueba)** en **Canal de actualización**.
3. Activa **Guardar**. KeyTune avisa que las versiones de prueba pueden tener errores y pregunta si quieres cambiar. Responde **Sí**.

A partir de ahí, la comprobación de actualizaciones ofrece la versión más nueva entre la estable y la alfa. Una versión alfa tiene un número como `2.7.0-alpha.12`, y la ventana de la actualización avisa que es una versión de prueba. Si instalas una alfa descargada directamente de GitHub, KeyTune ya empieza en el canal alfa.

Para volver, elige **Estable**. KeyTune no instala una versión más antigua que la que tienes: te quedas con la alfa instalada hasta que salga una versión estable más nueva que ella, y desde ella recibes solo las estables.

## Solución de problemas

**Empieza por el diagnóstico.** **Ayuda > Diagnóstico > Ejecutar diagnóstico...** prueba lo que KeyTune necesita para reproducir: la biblioteca de MPV y sus dependencias en Windows, el inicio del reproductor, los dispositivos de audio, `yt-dlp`, Node.js, YouTube.js, FFmpeg, la cuenta de YouTube y, resolviendo un video público de verdad, si YouTube responde a YouTube.js y a `yt-dlp`. El informe se abre en un cuadro de lectura, con los problemas primero y, en cada uno, qué hacer. **Copiar informe** lleva el texto al portapapeles, para adjuntarlo a un informe de error. El diagnóstico solo lee y prueba; no instala ni cambia nada.

En **Ayuda > Diagnóstico > Configurar logs...**, ajusta el registro de logs a investigar problemas. **Registrar logs de diagnóstico** escribe un archivo de registro, en inglés, en la carpeta de datos, útil para adjuntar a un informe de errores. **Nivel de detalle** va de *Solo errores*, el más silencioso, a *Depuración*, que genera archivos grandes. **Abrir la carpeta de logs** te lleva hasta ellos.

Si el reproductor no consigue iniciarse al abrir KeyTune, el mismo diagnóstico se ejecuta solo, muestra el motivo y la aplicación se cierra a continuación.

**La aplicación no se abre bien.** Comprueba que la instalación terminó sin errores (reinstalar con el instalador más reciente resuelve la mayoría de los casos) y que el sistema tiene permiso para acceder a los archivos o carpetas que intentaste abrir.

**El reproductor no encuentra el runtime de MPV.** Comprueba que está en uno de estos lugares: una carpeta `mpv/` junto al ejecutable, `MPV_HOME`, `MPV_DLL_DIR`, la caché guardada de la ejecución anterior o una instalación compatible de Chocolatey.

**La asociación de archivos no funciona como esperabas.** Son dos pasos separados. Primero, KeyTune debe estar registrado como opción (durante la instalación, o después en **Configuración > Preferencias > General > Registrar como reproductor predeterminado**). Segundo, debe estar elegido como aplicación predeterminada para esos formatos en la configuración de aplicaciones predeterminadas de Windows. Registrar no basta para que KeyTune sea el predeterminado. El mismo registro incluye **Añadir a la lista de KeyTune** en el menú contextual. Si esa opción no aparece, registra de nuevo.

**KeyTube no carga o muestra errores de dependencias.** Abre `Ctrl+,` > **Recursos adicionales** y comprueba que **Activar la integración con YouTube y YouTube Music** está marcada. La descarga inicial puede tardar unos minutos y requiere internet. Si las dependencias ya están instaladas pero la búsqueda o la carga fallan, usa la versión nightly de `yt-dlp`, en las mismas preferencias: suele recibir correcciones antes que el canal estable.

**Una conversión falló.** Comprueba que el archivo se abre con normalidad en el reproductor y que la carpeta de destino admite escritura. El mensaje de FFmpeg se muestra y se anuncia; los archivos dañados o en formatos poco comunes pueden no convertirse.

**Una descarga o una transmisión en vivo no funciona.** Comprueba que los **Recursos adicionales** están activados y actualizados (`yt-dlp` cambia con frecuencia para seguir a YouTube). En una descarga, comprueba también que la carpeta existe y admite escritura. El error 429 indica un bloqueo temporal de YouTube por exceso de peticiones: espera unos minutos e inténtalo de nuevo.

**Una radio en línea no suena o la lista no se abre.** El directorio de Radio Browser y las propias emisoras a veces están fuera de servicio. Prueba otra radio de la lista, o vuelve a la lista y ábrela de nuevo.

**La cuenta de YouTube aparece desconectada, o el reproductor pide conectar de nuevo.** El navegador cambió las cookies que KeyTune había guardado; consulta [Por qué se cae la conexión](#por-que-se-cae-la-conexion-el-cambio-de-cookies). Exporta un `cookies.txt` nuevo desde una ventana privada, como en [Conectar con un cookies.txt](#conectar-con-un-cookies-txt-recomendado), y conecta de nuevo. Si la biblioteca aparece vacía o es de otra persona, la sesión tiene más de una cuenta de Google: conecta de nuevo y elige la cuenta correcta.

**Un vídeo de YouTube no se reproduce y KeyTune habla de restricción de edad.** YouTube solo libera esos vídeos para una cuenta con la edad confirmada. Conecta la cuenta en la pestaña KeyTube (`Ctrl+Shift+Y`), en **Cuenta y biblioteca** > **Conectar cuenta...**, con una cuenta que ya haya confirmado la edad en YouTube. Se reproducen con imagen de calidad media.

**Otros problemas.** Activa el registro de logs en **Ayuda > Diagnóstico > Configurar logs...**. Con **Registrar logs de diagnóstico** activado y el nivel en *Depuración*, el reproductor escribe información detallada en `keytune.log`, en la carpeta de datos. **Abrir la carpeta de logs** te lleva hasta el archivo. Si vas a informar del problema, adjunta el log a la issue.

## Plugins y marketplace

Abre **Plugins > Gestionar plugins...** para instalar un archivo `.ktplugin` o elegir **Abrir marketplace**. Selecciona un plugin, comprueba autor, versión, origen, permisos y aislamiento y confirma con **Instalar y activar**. El gestor también activa, desactiva y desinstala plugins.

Las acciones que añaden los plugins están en **Plugins > Acciones de plugins**. Los plugins también pueden ofrecer pestañas y pantallas. Instala solo código de autores en quienes confíes: ejecutarse en un proceso aparte no es un sandbox de seguridad. El sello de verificación indica una revisión de procedencia, no una garantía de seguridad.

La [guía de desarrollo y API 3.0](plugins.es.md) incluye el manifiesto, los permisos, los métodos, los eventos y la publicación. Acompaña al reproductor y se puede leer sin conexión; los enlaces externos requieren internet.

## Para desarrolladores

KeyTune es un proyecto de código abierto. El repositorio, las issues, los pull requests y las releases están en [github.com/ed-fe/KeyTune](https://github.com/ed-fe/KeyTune). El código fuente de este manual está en [docs/manual.es.md](https://github.com/ed-fe/KeyTune/blob/main/docs/manual.es.md).

Para ejecutar el proyecto desde el código, instala las dependencias con `uv sync` y abre el reproductor con `uv run keytune`. Las reglas de redacción del manual, el changelog y los commits están en `.github/instructions/writing.instructions.md`.
