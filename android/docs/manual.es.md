# Manual de KeyTune para Android

Para instalar la aplicación y empezar a escuchar, consulta el [README](../README.md).

## Biblioteca

### Elegir y ordenar una carpeta

Abre **Biblioteca** y elige una carpeta. Android solo te pide acceso a esa carpeta. Las carpetas aparecen antes que los archivos.

En **Acciones**, ajusta el orden de la lista. KeyTune guarda tus preferencias y las aplica también a los resultados de búsqueda.

- **Clasificar por** te permite elegir entre nombre, fecha de modificación, tipo o tamaño. Android no ofrece la fecha de creación de Windows.
- **Orden** alterna entre ascendente y descendente.

### Buscar en toda la biblioteca

Pulsa `Ctrl+G` o usa la búsqueda de la **Biblioteca**. Escribe partes del nombre del archivo o de la carpeta en cualquier orden y sin preocuparte por las tildes.

En **Acciones > Filtro de búsqueda**, elige si quieres ver solo tus pistas favoritas, los medios que has valorado o los del historial local. El filtro funciona aunque dejes la búsqueda en blanco.

### Reproducir o añadir una carpeta

Puedes reproducir la carpeta con o sin subcarpetas o añadir los medios a la cola. Para guardar las pistas, usa **Añadir a una playlist** o **Crear lista con esta carpeta**.

- Si hay subcarpetas y usas las acciones de la pantalla, KeyTune te pregunta si quieres incluirlas.
- Si usas las acciones de una carpeta de la lista, siempre se incluyen las subcarpetas.

Reproduce una playlist M3U de la carpeta o impórtala. Si contiene rutas de Windows, como `D:\Música\pista.mp3`, KeyTune busca los archivos en la carpeta que elegiste.

### Abrir archivos desde otra aplicación

Abre un audio, un vídeo o un archivo M3U en el gestor de archivos o en otra aplicación y elige KeyTune. De la playlist se reproducen los elementos de la biblioteca o de internet. Una lista HLS `.m3u8` se reproduce como una sola transmisión.

Si la cola está vacía, la reproducción empieza de inmediato. Si ya hay elementos, KeyTune te pregunta una sola vez. El foco se sitúa en **Reproducir ahora**, que sustituye la cola. También puedes elegir **Reproducir a continuación** o **Añadir a la cola**.

### Abrir un enlace

Elige **Abrir enlace multimedia** en el menú de la barra superior o comparte el enlace con KeyTune desde Android. Pega la dirección de un audio, un vídeo, una transmisión HLS, una lista M3U o una página compatible.

Cuando abres o compartes un enlace de YouTube, KeyTube reproduce el vídeo o abre la playlist o la lista del canal.

KeyTune usa yt-dlp para encontrar los medios de una página. En YouTube prueba primero el acceso directo. Si hay un problema de red o de formato, recurre a yt-dlp. Siguen vigentes las restricciones de acceso y de la cuenta.

## Playlists

### Abrir y reanudar una playlist

La pestaña **Playlists** reúne **Mis playlists**, **Listas inteligentes** y **Biblioteca inteligente**. Toca el nombre para abrir la lista.

Las primeras acciones son **Reproducir**, **Reproducir en orden aleatorio** y **Añadir a la cola**. Después vienen los comandos propios de la lista. Cuando está disponible, **Eliminar** aparece al final.

- En una playlist guardada, **Reproducir** reanuda la pista en el punto donde la dejaste. Si tocas esa misma pista, también se reanuda desde ese punto.
- **Empezar desde el principio**, justo después de **Reproducir**, vuelve a la primera pista. Si la lista llega al final, la próxima vez también se reproduce desde el principio.

### Organizar y exportar playlists

En la pestaña puedes crear, renombrar o eliminar playlists. Dentro de una lista, cambia el orden de las pistas o quita elementos. Si usas **Eliminar** al final de las acciones de la propia playlist, vuelves a la pestaña con el foco en la lista contigua.

KeyTune guarda las listas en M3U8, como en Windows.

- **Exportar en M3U8** guarda una lista en el dispositivo. Escribe el nombre en el selector de Android.
- **Exportar todas en M3U8**, en las acciones de la pestaña, guarda todas las listas en la carpeta que elijas. Si ya existe un archivo con el mismo nombre, KeyTune añade un número y conserva el archivo anterior.

Para abrir la playlist en Windows, copia también las canciones y mantén la misma estructura de carpetas. Las rutas son relativas a la carpeta de la playlist, como `../Rock/pista.mp3`.

### Crear una playlist inteligente

En **Listas inteligentes**, crea una lista y elige las reglas. KeyTune guarda las reglas y vuelve a generar la lista cada vez que la abres.

- Elige tus pistas favoritas, una valoración mínima o una carpeta. Puedes excluir los medios de internet.
- Incluye pistas que no has escuchado en los últimos días, que has reproducido un mínimo de veces o que nunca has escuchado. Puedes indicar el número de días.
- Define el orden y el límite de elementos.

Puedes editar, eliminar o reproducir la lista, también en orden aleatorio.

### Consultar el historial

Pulsa `Ctrl+Shift+H` o toca **Historial** en la barra superior de cualquier pestaña, entre **KeyTube** y **Preferencias**. También puedes ir a **Playlists > Biblioteca inteligente > Historial de reproducción**.

Un elemento entra en el historial a los 20 segundos o cuando se reproduce un cuarto de su duración, lo que ocurra primero. Para las radios son 20 segundos.

En **Recientes**, cada elemento aparece una vez. Si vuelves a escucharlo, pasa al principio. La fila indica el artista, la hora, el número de reproducciones si hay más de una y el tipo de medio (archivo local, YouTube, YouTube Music, pódcast, radio o enlace).

Navega por los encabezados de TalkBack para cambiar de día. Tras **Hoy** y **Ayer** aparecen los días de la semana hasta hace una semana y después las fechas. Toca un elemento para escuchar a partir de él.

- En **Ver**, elige **Todas las reproducciones** para ver cada vez que se reprodujo un elemento, también por día, o **Más reproducidas** para comparar cuántas veces se reprodujo cada uno.
- **Quitar del historial** elimina todas las reproducciones del elemento. En **Todas las reproducciones**, **Quitar la entrada** elimina solo esa reproducción.
- Las acciones de la pantalla incluyen **Resumen del año** y **Borrar el historial**.

## Reproductor

### Controlar la reproducción

Toca el minirreproductor o la notificación. El título reúne los datos del medio actual. En las acciones del título, TalkBack te permite reproducir, pausar, cambiar de pista, retroceder, avanzar y crear un marcador.

Usa la barra de posición o los botones de pista anterior, reproducción y pausa y pista siguiente. Desde esta pantalla también puedes acceder a los atajos de YouTube, a la cola y a **Más opciones**.

El servicio multimedia de Media3 sigue reproduciendo el contenido fuera de la aplicación y con la pantalla apagada. Controla la reproducción desde la notificación, la pantalla de bloqueo, los auriculares, el reloj o el coche.

### Elegir una acción

En la cola, las playlists, la biblioteca, KeyTube y los episodios, abre las acciones del elemento para reproducirlo ahora o a continuación, añadirlo a la cola o a una playlist y consultar su información.

En **Más opciones**, cada fila muestra el valor actual debajo del nombre. El tiempo restante del temporizador se actualiza cada minuto.

- **Reproducción** reúne la velocidad, el tono, la copia con efectos, la repetición, el orden aleatorio, la reproducción automática, el salto de silencios, el temporizador, el ecualizador y AutoDJ.
- **Contenido actual** reúne los marcadores, la repetición A-B, los capítulos disponibles, las playlists, **Favorito**, **Valoración** y la información. Las demás acciones dependen del medio.

La velocidad va de 0,25x a 3x en pasos de 0,25. El tono va de −12 a +12 semitonos y puedes volver al original.

### Compartir una dirección

Usa `Ctrl+Shift+C` o **Copiar enlace**. El atajo confirma “Enlace del elemento actual copiado.” Para enviar la dirección a otra aplicación, usa **Compartir** y elige el destino en la ventana de Android.

El enlace es la dirección del episodio, de la transmisión de radio o del vídeo (`music.youtube.com/watch?v=`, como en las playlists M3U). En las radios, usa **Copiar la dirección del stream**. Los archivos locales no tienen enlace.

### Repetir una pista o parar al final

Pulsa `R` en el reproductor o abre **Más opciones**. Los modos siguen el orden de Windows.

- **Repetición desactivada**
- **Repetir la pista actual**
- **Repetir playlist**
- **Reproducir solo esta pista** detiene la reproducción al final y anuncia “Pista finalizada.”

Si desactivas **Reproducción automática** en **Más opciones** o en **Preferencias > Reproducción**, el elemento que elijas se reproduce hasta el final y se detiene, salvo que estés repitiendo la pista actual.

Cada playlist guardada conserva los ajustes de repetición y orden aleatorio que elijas mientras se reproduce. Durante una sesión de AutoDJ no hay repetición. El modo que elijas se aplica al terminar la sesión.

En **Preferencias > Reproducción > Listas nuevas**, configura **Orden aleatorio en listas nuevas** y **Repetición en listas nuevas**. Ambas opciones vienen desactivadas. Las carpetas, los álbumes, las búsquedas, los pódcasts, las listas de KeyTube y los archivos que abras usan estos ajustes sin heredar los de la lista anterior.

### Marcar y repetir un tramo

Pulsa `Ctrl+M` o usa **Más opciones > Contenido actual** para crear un marcador en el punto actual. Puedes ir al anterior o al siguiente, renombrar marcadores y eliminarlos.

Para repetir un tramo, marca el inicio y el final en **Repetición A-B** o elige **Repetir el tramo entre los marcadores**.

### Programar una pausa

Pulsa `Ctrl+Shift+D` o abre **Más opciones > Temporizador**. Elige 5, 10, 15, 30, 45, 60, 90 o 120 minutos, escribe un valor de 1 a 720 minutos o elige el final de la pista actual.

KeyTune te avisa cuando faltan 5 minutos y cuando queda 1. Al terminar, pone la reproducción en pausa para que puedas reanudarla desde el mismo punto.

### Seguir la letra

Pulsa `Ctrl+Alt+L` o elige **Más opciones > Letra de la canción**. KeyTune busca primero en LRCLIB, con preferencia por la letra sincronizada, y después en YouTube Music. La letra cambia con la pista. Se excluyen las radios y las transmisiones en vivo.

- En la letra sincronizada, la línea actual aparece marcada. Toca una línea para ir a ese punto.
- Activa **Leer en voz la línea actual** para que TalkBack lea cada línea cuando empiece. La lectura requiere que la pantalla de la letra esté abierta y KeyTune en primer plano. Si bloqueas la pantalla o cambias de pantalla, la lectura se detiene.
- En las acciones, usa **Copiar letra completa** o **Buscar la letra de nuevo**.

### Mostrar el vídeo y elegir el audio

Pulsa `Ctrl+Alt+V` o activa **Preferencias > Reproducción > Mostrar el vídeo** para ver la imagen de los vídeos de la biblioteca y de KeyTube. La opción viene desactivada.

En un vídeo local con varias pistas, elige **Más opciones > Pista de audio** para cambiar de pista sin reiniciar el vídeo.

## Descargas

### Elegir el formato y el destino

Pulsa `Ctrl+Shift+B` o usa **Descargar** en las acciones del elemento o en **Más opciones**. Para una lista, elige **Descargar todo**.

- Para el audio, elige el original, M4A (AAC), MP3 de 128 a 320 kbps o FLAC. Si hay conversión, la frecuencia de muestreo puede ser la original, 44.100 o 48.000 Hz. Los episodios de pódcast solo ofrecen audio.
- Para los vídeos de KeyTube, elige la mejor calidad disponible o una resolución de 144p a 2160p. KeyTune te avisa si usa otra resolución.
- Otros sitios admitidos ofrecen las mismas opciones de audio, vídeo y carpeta cuando hay transmisiones directas compatibles. Las listas HLS y DASH no se pueden guardar como archivos multimedia.

El audio se guarda en `Music/KeyTune` y el vídeo en `Download/KeyTune`. En Android 8 y 9, el destino predeterminado es la carpeta de la aplicación. Elegir otra carpeta en el selector de Android no cambia la carpeta de la biblioteca.

### Dar nombre a los archivos

**Descargar todo** crea una subcarpeta con el nombre de la lista. Si descargas la playlist entera, la opción **Numerar según el orden de la lista** viene marcada y añade la posición original al nombre del archivo.

En **Personalizar el nombre del archivo**, usa **Insertar campo** o escribe una plantilla como `{número} - {título}`. Comprueba la vista previa antes de descargar. El formato final determina la extensión.

### Descargar las que fallaron

Cuando una descarga falla, KeyTune guarda el elemento y el motivo, aunque cierres la aplicación. Para volver a intentarlo:

1. Abre la lista, el álbum o el pódcast y elige **Acciones > Descargar las que fallaron**. El número entre paréntesis indica cuántas son. Para ver las de todas las listas, usa **Biblioteca > Abrir descargas > Acciones**.
2. Desmarca lo que no quieras descargar ahora.
3. Elige **Descargar marcadas**.

Cada elemento va a la misma carpeta, con el mismo número y las mismas opciones de antes. Lo que se descarga sale de la lista, y la opción desaparece cuando no queda ningún fallo. Si un vídeo ya no está disponible en YouTube, deja solo ese marcado y usa **Quitar de la lista**.

### Consultar el progreso o cancelar la descarga

**Descargar todo** abre la pantalla **Progreso de las descargas**, con una línea por canción: en la cola, la etapa y el porcentaje, "Descarga terminada" o "Descarga no terminada" con el motivo. Toca una canción de la cola para cancelarla, o una que falló para volver a descargarla. Si cierras la pantalla, vuelve a ella desde la notificación de la descarga.

Durante la descarga, KeyTune dice cada etapa: la preparación, el 25, 50 y 75 % y la extracción o conversión del audio. En **Descargar todo**, también dice qué elemento es, como "Descargando 3 de 20", y su nombre. En una descarga corta pueden omitirse algunos porcentajes.

Para consultarla en cualquier momento, toca la barra de descarga encima del reproductor: TalkBack lee la etapa y el porcentaje. Si prefieres oír solo el resultado, desactiva **Etapas y porcentaje de la descarga** en **Preferencias > Accesibilidad > Avisos hablados**.

Vuelve a la acción del elemento en la cola para consultar el progreso o cancelar la descarga. Si permites las notificaciones, también verás el progreso y el botón para cancelar en la notificación. La descarga funciona incluso sin ese permiso y continúa con la aplicación cerrada.

**Biblioteca > Abrir descargas** muestra los archivos descargados aunque no hayas elegido una carpeta para la biblioteca. En **Acciones > Opciones de descarga**, ajusta los valores predeterminados y elige si quieres abrir el cuadro de diálogo para cada pista. Las descargas por lotes siempre piden confirmación.

## Editar etiquetas

Pulsa `Ctrl+I` o elige **Editar etiquetas** en las acciones de la pista de la biblioteca o en **Más opciones** del reproductor. Para varias pistas, usa **Editar etiquetas de esta carpeta** o **Editar etiquetas de la playlist**.

1. En **Aplicar a**, elige una pista o todas.
2. Abre el campo de título, artista, álbum o número de pista (por ejemplo, `3` o `3/12`) en la propia lista.
3. Para la portada, conserva la imagen, quítala o elige un archivo JPEG o PNG de hasta 10 MB.

En archivos MP3, FLAC, Ogg (.ogg u .oga), M4A, M4B y MP4, los campos con valores distintos aparecen vacíos. Deja el campo en blanco para conservar cada valor o usa la opción de borrar el campo para quitarlo. **Numerar las pistas en el orden de la lista** sigue el orden de la selección.

Si la carpeta es de solo lectura, vuelve a elegirla una vez para permitir la escritura. KeyTune edita y comprueba una copia en la aplicación antes de sobrescribir el original. Si falla la escritura, intenta restaurar el original. La pista que sonaba vuelve al mismo punto.

## Convertir medios locales

Pulsa `Ctrl+Shift+K` en la fila que tiene el foco o en el medio actual. También puedes usar **Convertir multimedia** en las acciones de un elemento local o en **Más opciones**. Para convertir una carpeta de la biblioteca sin las subcarpetas, elige **Acciones > Convertir archivos de esta carpeta**.

- **Audio a otro formato de audio** y **Vídeo a audio** ofrecen MP3, M4A (AAC), OGG (Vorbis), Opus, FLAC y WAV.
- Para los formatos con pérdida, elige 128, 192, 256 o 320 kbps. La frecuencia de muestreo puede ser la original, 44.100 o 48.000 Hz. Opus siempre usa 48.000 Hz.
- **Audio a vídeo** crea archivos MP4, MKV o WebM en 480p, 720p o 1080p con la portada del audio o, si no la hay, un fondo negro.
- **Vídeo a otro formato de vídeo** ofrece MP4, MKV, WebM, AVI y MOV. Las pistas compatibles se copian sin volver a codificarlas. Solo MKV conserva los subtítulos.

Elige **Misma carpeta que el archivo original** u **Otra carpeta**. Si Android te lo pide, concede acceso a la carpeta en el selector. La conversión conserva el original y no sobrescribe archivos existentes.

Vuelve a la pantalla de conversión para consultar cuántos archivos se han convertido, cuáles han fallado o para usar **Cancelar**.

## Guardar una copia con efectos

Pulsa `Ctrl+Alt+S` o elige **Más opciones > Reproducción > Guardar una copia con los efectos actuales**, justo debajo de **Tono**. El comando usa el archivo local que se está reproduciendo. Si el medio es de internet, descarga primero el archivo.

1. En **Guardar copia**, ajusta **Tono** entre −12 y +12 semitonos. La barra empieza en el tono del reproductor y el centro corresponde al original. Cambiar el tono de la copia no altera la reproducción.
2. Desmarca los efectos que quieras excluir. Cada efecto activo aparece marcado con su valor, como una velocidad de 1,25x o el ecualizador Rock.
3. Revisa **Elegir carpeta de salida**. El destino es la carpeta del original si permite la escritura o la última que elegiste. Toca el botón para elegir otra en el selector del sistema.
4. Toca **Guardar**.

La copia puede incluir la velocidad, el ecualizador, el efecto especial, la normalización, el compresor y ReplayGain. Incluso sin efectos activos, puedes cambiar solo el tono. Se excluyen el crossfade, AutoDJ, el salto de silencios y el volumen.

KeyTune conserva el original e intenta mantener el formato, la calidad, la portada y las etiquetas. El nombre y el título indican los cambios, como en `Canción (tono +2, 1,25x).mp3`.

Consulta el progreso en la fila de **Más opciones**. Tócala o vuelve a pulsar `Ctrl+Alt+S` para ver la opción de cancelar.

## Ecualizador y efectos

### Crear o cambiar un preset

Pulsa `Ctrl+Shift+E` o elige **Ecualizador** en la barra superior, antes de **KeyTube** y **Preferencias**. El botón está disponible en todas las pestañas, incluso dentro de las carpetas. Si hay una pantalla anterior, el lado izquierdo de la barra se reserva para **Atrás**.

Junto a **Preset activo**, abre **Acciones**.

- Para un preset propio, elige **Nuevo…**, **Editar…**, **Duplicar…** o **Eliminar**.
- Para un preset incluido en la aplicación, elige **Nuevo…** o **Guardar copia…**. El original se mantiene intacto.

El editor reúne el nombre, la preamplificación y las 10 bandas de Windows. Cada gesto ajusta medio decibelio. Solo **Guardar preajuste** crea el preset. **Cancelar** y **Atrás** descartan los cambios.

### Usar un preset en una playlist

Elige **Ecualizador de esta playlist** o abre el ecualizador mientras se reproduce la playlist. Activa **Usar un ecualizador solo para esta playlist**.

Si abres el ecualizador desde la playlist, el título incluye el nombre de la lista. Si la lista usa el ecualizador general, solo aparece el interruptor con el preset general o la indicación de que está desactivado. Activa el interruptor para ver el control de encendido, el preset, las bandas y los efectos.

El ajuste se aplica mientras se reproduce un elemento de la lista. Se guarda en el dispositivo, fuera del archivo M3U8. Desactiva el interruptor para volver al ecualizador general.

### Ajustar el sonido

Las curvas y los filtros son los mismos que en Windows, incluidos los de radio FM y AM, teléfono, vinilo, fiesta del vecino y equipo de auto. El preset de 8 bits no está disponible.

En **Efectos**, elige los ajustes de audio.

- **Compresor** puede quedar desactivado o usar compresión ligera, fuerte o nocturna.
- **ReplayGain** usa las etiquetas por pista o por álbum. **Normalizar volumen** no aplica un segundo ajuste si ReplayGain ya ajusta la pista.
- **Saltar silencio** acorta las pausas.
- **Efecto especial** ofrece **Audio 8D**, **Sala de concierto** y **Cine inmersivo**.

En Android 9 o posterior, el procesador de dinámica del sistema reproduce la curva en 30 bandas, con un compresor y un limitador al final. En versiones anteriores se usa el ecualizador del dispositivo, por lo general con cinco bandas, sin compresor ni ReplayGain.

Los efectos especiales, la normalización y los presets que mezclan los canales en mono o añaden eco (radio AM, teléfono y fiesta del vecino) funcionan en la propia aplicación en todas las versiones. La salida sigue siendo estéreo.

## Transiciones y AutoDJ

### Ajustar el avance y el crossfade

Abre **Preferencias > Reproducción > Avance y transición entre pistas**.

- **Paso de búsqueda** va de 1 a 120 segundos. El valor predeterminado es 5.
- **Crossfade** superpone las pistas hasta 12 segundos. El valor predeterminado es 0, desactivado.
- **Aplicar el crossfade al cambiar de pista manualmente** viene desactivado.

Con la curva de Windows, la pista que entra apenas se oye en el primer tercio. A mitad de la transición, ambas rondan los −9 dB. En el último tercio, la pista que sale ya no se oye.

No hay crossfade en las radios, en las transmisiones en vivo, al repetir una pista o un tramo A-B ni cuando el temporizador está programado para el final de la pista.

Cada pista usa un solo reproductor de principio a fin. Para evitar descargar dos veces la misma canción de KeyTube, KeyTune guarda hasta 128 MB en el dispositivo. Android puede borrar esta caché.

Al pausar o detener la reproducción, el volumen baja en 180 ms. Durante el crossfade, el volumen de ambas pistas baja a la vez. La pausa suspende la transición. Al reanudar, ambas pistas continúan desde el mismo punto sin que el volumen suba de forma gradual.

### Mezclar canciones al ritmo de la música

En **Preferencias > AutoDJ**, activa **Usar AutoDJ** para ver el perfil, la duración y los efectos de DJ. Elige **Suave**, **Fiesta** o **Electrónica**, una transición de 8, 16 o 32 pulsos y, si quieres, un efecto breve al principio.

AutoDJ analiza los pulsos, las frases musicales, la tonalidad, la energía y el volumen de las pistas de la cola. Elige entre las seis pistas siguientes e inicia la nueva al comienzo de una frase. Sincroniza el compás y el tempo con los de la pista anterior. Cada perfil tiene su propia curva de transición.

- En modo aleatorio, AutoDJ solo hace la transición y mantiene el orden.
- El análisis se queda en el dispositivo. Para las canciones de internet, incluidas las de KeyTube, Android debe considerar que la conexión no tiene límite de datos.
- En Android, AutoDJ no detecta voces.

En **AutoDJ de esta playlist**, ajusta estas opciones y el crossfade para una lista. La línea `#KEYTUNE-AUTODJ` del archivo M3U8 guarda los ajustes, como en Windows.

### Preparar una sesión

Elige **Reproducir con AutoDJ** en una playlist. La lista queda intacta y AutoDJ añade a la cola la pista que elige a continuación.

En **Más opciones > Sesión AutoDJ**, consulta el progreso del análisis, las pistas preparadas y la próxima transición. La pantalla muestra los pulsos, los tempos y los ajustes de volumen. El aviso “Voces protegidas.” depende de datos de voz que el análisis de Android no genera.

Usa **Cambiar la siguiente** o **Recalcular la secuencia** para cambiar la selección. También puedes pausar o reanudar la preparación y elegir **Finalizar la sesión**.

## KeyTube

### Buscar o pegar un enlace

Pulsa `Ctrl+Shift+Y` o toca **KeyTube** en la barra superior. Puedes buscar y reproducir contenido público sin cuenta.

1. Escribe en **Buscar o pegar un enlace**.
2. En **Dónde buscar**, elige **YouTube Music** o **YouTube**.
3. Elige el **Tipo** de resultado.
4. Toca **Buscar**.

En YouTube Music, busca canciones, vídeos, álbumes, artistas o playlists. En YouTube, busca vídeos, canales y playlists o usa **En vivo** para ver solo transmisiones en vivo. Aparecen identificadas en la búsqueda y se reproducen por HLS.

Un enlace abre directamente el vídeo, el canal, el mix o la playlist. Si la dirección incluye un vídeo y una playlist, la playlist tiene prioridad.

Los álbumes y las playlists se abren en listas propias. Puedes reproducirlos en orden o en modo aleatorio, añadirlos a la cola o guardarlos en una playlist de KeyTune. Las listas M3U usan `music.youtube.com/watch?v=`, como en Windows, y funcionan en ambos sistemas.

El reproductor mantiene la cola, los marcadores, la reanudación, el temporizador y el ecualizador. Para iniciar una radio, pulsa `Ctrl+R` o elige **Más opciones > Iniciar radio de esta pista**.

### Explorar la pantalla de inicio

Si no has iniciado sesión, **Conectar cuenta de YouTube** ocupa el lugar de las carpetas personales en los grupos **YouTube** y **YouTube Music**. Cuando vuelves tras iniciar sesión, las carpetas aparecen en ese lugar.

- **YouTube** reúne **Recomendados de YouTube**, **Ver más tarde**, **Videos que te gustan de YouTube** e **Historial de YouTube**.
- En el mismo grupo están **Videos de las suscripciones**, **Canales suscritos**, **Shorts** y **Notificaciones**.
- **YouTube Music** incluye **Para ti en YouTube Music**, con recomendaciones por sección. Al iniciar sesión aparecen **Tus playlists y mixes**, **Me gusta** e **Historial de YouTube Music**.
- En **Tendencias**, consulta la lista mundial o elige un país por continente. Para explorar por estilo, abre **Estados de ánimo y géneros**.

Usa **Atrás** para subir un nivel y devolver el foco a la carpeta de origen. Las carpetas **Notificaciones** y **Publicaciones** también tienen la opción **Carpeta superior** y sonidos de entrada y salida.

### Conectar una cuenta

1. Toca **Conectar cuenta** a la derecha de la barra superior.
2. Inicia sesión en la página de Google dentro de la aplicación.
3. Si la pantalla no se cierra al llegar a una página de YouTube, toca **Terminar el inicio de sesión**. KeyTune guarda la sesión o te avisa si aún está incompleta.

El botón de la cuenta pasa a mostrar el nombre. En el menú, usa **Añadir otra cuenta**, **Cambiar de cuenta** o **Desconectar cuenta**. Al desconectar la cuenta activa, se elimina esa cuenta y se conservan las demás. Al quitar la última, KeyTune borra la sesión y la clave.

La contraseña se queda en la página de Google. KeyTune guarda las cookies de sesión fuera de la copia de seguridad, cifradas con una clave de Android Keystore, y borra los datos del navegador interno.

KeyTune solicita el audio primero sin cuenta. Si YouTube te pide que confirmes que no eres un robot, KeyTune puede volver a intentarlo con la sesión. Solo la envía al dominio `youtube.com`.

Si la sesión caduca, el contenido público sigue disponible. Usa **Iniciar sesión de nuevo** en la lista que falló o en el menú de la cuenta.

### Marcar vídeos con Me gusta y guardarlos

Debajo de los controles del reproductor están **Me gusta** (con cuenta), **Comentarios**, **Descripción** y **Compartir**. Puedes leer la descripción sin interrumpir la música ni el vídeo.

Con la cuenta conectada, abre **Más opciones** para valorar o guardar el contenido.

- `Ctrl+L` equivale a **Me gusta en YouTube Music**. `Ctrl+Shift+L` indica que no te gusta y pasa a la pista siguiente. Consulta también **Otras valoraciones en YouTube Music**.
- `Ctrl+Shift+A` abre **Añadir a una lista de YouTube Music**. En tu playlist, usa **Quitar de la lista de YouTube Music**.
- En las acciones del vídeo, elige **Guardar en Ver más tarde**. En la lista, usa **Quitar de Ver más tarde**.

Si no has iniciado sesión, los atajos de valoración explican por qué la acción no está disponible.

### Consultar detalles y capítulos

En las acciones de un vídeo o en **Más opciones** del reproductor, elige qué quieres consultar.

- **Ver detalles** muestra el canal, los suscriptores, la duración, las visualizaciones, los Me gusta, la fecha y la descripción. Usa **Ir al canal** para abrirlo.
- **Ver transcripción** muestra el momento de cada intervención.
- **Ver capítulos** permite reproducir el vídeo a partir de un capítulo.

### Explorar canales y publicaciones

Antes de los vídeos, el canal ofrece **Buscar en este canal…**, **Suscripción y notificaciones del canal…**, **Acerca del canal** y **Publicaciones**. Con la cuenta conectada, puedes suscribirte al canal, cancelar la suscripción o elegir los avisos de la campana.

Toca la publicación para abrir los comentarios. En las acciones, usa **Leer la publicación entera** o **Reproducir el video de la publicación**.

### Leer comentarios y participar en el chat

Pulsa `Ctrl+Shift+M` o elige **Comentarios** en las acciones del vídeo o en **Más opciones**. Abre las respuestas y elige si quieres ver primero los comentarios principales o los más recientes.

Con la cuenta conectada, elige **Escribir un comentario…**. También puedes responder, indicar que te gusta un comentario y editar o borrar tus propios comentarios.

Durante una transmisión, **Ver el chat en vivo** te permite seguir la conversación. Puedes detener la lectura de los mensajes nuevos. Si has iniciado sesión, aparece **Enviar un mensaje…** o el motivo por el que no puedes escribir.

### Recibir notificaciones

En **Preferencias > KeyTube > Avisar de las notificaciones nuevas**, elige si quieres recibir avisos cada 5, 15, 30 o 60 minutos o nunca. Con el reproductor abierto, recibes un aviso hablado y una notificación de Android que abre la lista.

En **Notificaciones**, los elementos sin leer aparecen identificados. Toca un elemento para reproducir el vídeo o usa **Marcar como leída** y **Ocultar esta notificación**.

### Ajustar el contenido de KeyTube

Abre **Preferencias > KeyTube**.

- En el reproductor, `A` activa o desactiva **Reproducir canciones relacionadas al final de la lista**. La radio de YouTube Music de la última pista se añade a la cola.
- En **Idioma y región**, define **Idioma del contenido** y **Región del contenido** para las búsquedas, las tendencias y las recomendaciones.
- En **Audio de los vídeos doblados**, usa la pista que envíe YouTube, la original o la de un idioma concreto.
- Para registrar las reproducciones en tu cuenta, activa **Guardar lo que escucho y veo en el historial de YouTube**.

### Saltar o marcar fragmentos con SponsorBlock

En **Preferencias > KeyTube > SponsorBlock**, usa **Saltar fragmentos marcados por la comunidad de SponsorBlock** para saltar o solo anunciar patrocinios, autopromociones, peticiones de interacción, cortinillas y otras categorías.

Pulsa `Ctrl+J` para saltar un fragmento y `Ctrl+Shift+J` para deshacer el salto. Activa **Ayudar a SponsorBlock: enviar fragmentos nuevos y votar** para marcar, enviar y valorar fragmentos. Consulta los demás atajos con `F1`.

## Radios y pódcasts

### Encontrar una emisora

Pulsa `Ctrl+Shift+N` o abre **Radios**. Explora tus emisoras favoritas, las recientes, las más escuchadas del país y del mundo, los géneros y los idiomas. En **Países**, cada país tiene las emisoras más escuchadas, los estados y la lista en orden alfabético.

Elige **Dónde buscar** o pega la dirección de la transmisión en la búsqueda. También puedes añadir una emisora a mano o enviarla al directorio Radio Browser.

Si la emisora indica qué canción suena, la notificación muestra ambas. El aviso de cambio de pista anuncia la emisora y la canción. Si el locutor está activado, se encarga del anuncio. Pulsa `S` para oír “Sonando en la radio” y el nombre de la canción.

Si se corta una emisora o una transmisión en vivo de YouTube, oyes “Se perdió la conexión con la transmisión en vivo. Reconectando.” KeyTune vuelve a intentarlo a los 2, 5 y 10 segundos antes de informar del error.

### Encontrar un pódcast

Pulsa `Ctrl+Shift+P` o abre **Podcasts**. Busca por pódcast o episodio, pega la dirección de un feed o importa suscripciones en OPML. También puedes exportarlas en ese formato.

La pantalla de inicio reúne tus suscripciones, los episodios nuevos, los que dejaste a medias, los que escuchaste hace poco y los más escuchados del país. En **Países**, consulta los más escuchados de cada país de la lista de Windows.

### Elegir el país

En **Preferencias > Radios y podcasts**, ajusta los dos catálogos.

- **País de las radios** usa al principio el país del dispositivo. También puedes cambiarlo desde las acciones de un país en **Países**, en la sección de radios.
- **País de los podcasts** se aplica a la búsqueda y a los más escuchados. La opción predeterminada **Usar el país de Radios en línea** usa el país de las radios.

## Complementos

Abre **Preferencias > Complementos**. En **Catálogo de plugins**, usa **Buscar en el catálogo** para buscar por nombre, autor o palabra clave. Deja la búsqueda en blanco para ver todos los plugins disponibles para Android.

1. Elige **Descargar plugin** en el catálogo o **Instalar archivo .ktplugin** para usar un archivo del dispositivo.
2. Revisa los datos y los permisos que solicita antes de elegir **Instalar plugin**.
3. En **Plugins instalados**, elige el plugin y usa **Abrir plugin**.

La instalación no ejecuta el plugin ni le concede permisos. Si necesita consultar la pista actual, KeyTune te pide autorización al abrirlo.

## Accesibilidad

### Navegar por las listas

Si hay un campo de búsqueda, aparece primero. Después vienen el título de la lista, que TalkBack reconoce como encabezado, y el botón de la pantalla. Si solo hay un comando, el botón lleva su nombre. Si hay varios, **Acciones** abre el menú.

Las carpetas y los resultados se abren en la misma lista. El gesto de retroceso vuelve a la lista anterior.

En la biblioteca, en las playlists normales e inteligentes y en la cola, la fila indica qué se está reproduciendo y las marcas del medio, por ejemplo, “Reproduciendo. Favorito, 5 estrellas. MP3”. La indicación cambia sin mover el foco.

### Buscar un elemento en la lista actual

En las listas sin campo de búsqueda, pulsa `Ctrl+F` o elige **Buscar…** en las acciones, antes de **Eliminar**. Esto se aplica a las playlists, la cola, los episodios, las listas de KeyTube, las playlists inteligentes y las carpetas de la biblioteca.

A partir del elemento actual, el foco pasa al primer nombre o detalle que contiene el texto. La búsqueda ignora las mayúsculas y las tildes. Si buscas “rock” y no hay resultados, por ejemplo, oyes “Ningún elemento coincide con «rock».”

Pulsa `F3` o usa **Buscar el siguiente** para continuar. `Shift+F3` vuelve al anterior. Al llegar al final, la búsqueda vuelve al principio.

### Leer textos y abrir enlaces

Las descripciones de pódcasts, episodios y vídeos, la información de la pista, **Acerca del canal** y otros textos se abren con un párrafo por línea. TalkBack lee un párrafo cada vez.

Los enlaces aparecen subrayados y figuran en la lista de enlaces de TalkBack. Toca dos veces el párrafo para abrir el enlace en el navegador. Si hay varios, elige cuál abrir.

### Elegir los avisos hablados

Abre **Preferencias > Accesibilidad > Avisos hablados**. Con la opción **Activar anuncios de accesibilidad** activada, elige las categorías que quieres oír.

- Reproducción, cambio de pista, velocidad, modos y progreso.
- Confirmaciones, errores y capítulos.
- Chat, notificaciones, etapas y fin de las descargas, y temporizador.

### Cambiar los sonidos de aviso

En **Preferencias > Accesibilidad > Sonidos de aviso**, ajusta el volumen y elige qué sonidos de Windows quieres usar.

- Apertura de KeyTune, preguntas de confirmación y actualizaciones disponibles.
- Mensajes y fin del chat, notificaciones, Me gusta, éxitos y fallos.
- Navegación por carpetas, carga de más elementos, cola, fragmentos omitidos, descargas y temporizador.

En las acciones de un sonido, usa **Elegir un archivo para el sonido…** para seleccionar un audio de hasta 5 segundos y 5 MB. Para deshacer el cambio, elige **Volver al sonido original**.

### Escuchar al locutor

En **Preferencias > Accesibilidad > Locutor**, activa **Modo locutor: anunciar cada canción sobre el comienzo**. Elige la voz, la velocidad y el volumen.

El locutor anuncia el nombre de la pista al principio, como en “Estás escuchando… en KeyTune FM”. El volumen de la música baja mientras habla. La voz se oye por los mismos auriculares Bluetooth o el mismo altavoz que la música. Con el crossfade, el locutor espera a que termine la transición.

### Escuchar los subtítulos de un vídeo

Pulsa `Ctrl+Alt+G` o usa **Preferencias > Reproducción > Leer subtítulos**. La lectura viene activada. En los vídeos de la biblioteca, KeyTune lee cada subtítulo en voz alta cuando aparece.

Usa subtítulos integrados o coloca un archivo `.srt`, `.vtt`, `.ass` o `.ssa` en la misma carpeta y con el mismo nombre que el vídeo, como `película.mkv` y `película.srt`.

## Teclado físico

Pulsa `F1` o abre **Preferencias > Teclado físico** para consultar la lista de atajos. Las teclas sin modificadores, salvo `F1` y `F3`, se usan en el reproductor.

| Atajo | Acción |
| --- | --- |
| `Flechas izquierda y derecha` | Retroceder y avanzar sin anuncios |
| `Flechas arriba y abajo` | Cambiar el volumen sin anuncios |
| `T` | Oír el tiempo |
| `V` | Oír el volumen |
| `S` | Oír el estado |
| `Ctrl+Re Pág` / `Ctrl+Av Pág` | Pista anterior o siguiente |
| `Re Pág` / `Av Pág` | Capítulo anterior o siguiente |
| `Ctrl+Alt+P` | Mostrar la lista de capítulos |
| `Ctrl+M` / `Ctrl+Alt+M` | Crear un marcador o ver la lista de marcadores |
| `Shift+Re Pág` / `Shift+Av Pág` | Marcador anterior o siguiente |
| `L` / `Shift+L` | Marcar el tramo A-B o repetir entre marcadores |
| `Ctrl+Shift+D` | Abrir el temporizador |
| `Ctrl+G` | Buscar en la biblioteca |
| `Ctrl+Shift+H` | Abrir el historial |
| `Ctrl+L` / `Ctrl+Shift+L` | Indicar que te gusta o no te gusta en YouTube |
| `Ctrl+Shift+A` | Añadir a una playlist de YouTube Music |
| `Ctrl+Shift+M` | Abrir los comentarios |
| `Ctrl+Alt+L` | Mostrar u ocultar la letra |
| `Ctrl+I` | Editar las etiquetas del archivo de la biblioteca |
| `Ctrl+Shift+C` | Copiar el enlace del medio actual |
| `Ctrl+Alt+.` / `Ctrl+Alt+,` | Preset siguiente o anterior, con anuncio del nombre y la posición |
| `Ctrl+Alt+V` | Mostrar u ocultar el vídeo |
| `Ctrl+Alt+S` | Guardar una copia con efectos |

### Oír el estado

`S` anuncia, en el mismo orden que en Windows, el nombre y el estado de la reproducción, la canción de la radio, el tiempo o “Transmisión en vivo.”, la posición en la cola, la repetición A-B y el volumen.

Después vienen los ajustes que difieren de los predeterminados (velocidad, tono, orden aleatorio y repetición, incluido **Reproducir solo esta pista**) y el temporizador.

## Preferencias

Pulsa `Ctrl+,` o elige **Preferencias** en la barra superior. Además de **General**, **Reproducción** y **Biblioteca**, hay pantallas para **Accesibilidad**, **KeyTube**, **Radios y podcasts**, **Complementos**, **AutoDJ**, **Ecualizador** y **Teclado físico**. El ecualizador es el mismo que el de la barra superior.

### Elegir la pantalla de inicio y el idioma

En **General > Abrir al iniciar**, elige **Biblioteca** (predeterminada), **Playlists**, **Radios**, **Podcasts**, **Complementos**, **KeyTube** o **Última pestaña usada**. La elección se aplica al iniciar la aplicación. Si la pantalla se vuelve a crear, la pestaña no cambia.

KeyTune está disponible en portugués, el idioma original, inglés y español. En Android 13 o posterior, **General > Idioma de la aplicación** abre la pantalla del sistema para cambiar solo el idioma de KeyTune.

### Restaurar la cola

La opción **General > Restaurar la sesión al iniciar** viene activada. Al volver a abrir la aplicación, la última cola se restaura en pausa en la misma pista y posición. Se omiten los archivos que ya no están.

El aviso de confirmación “Sesión restaurada” indica la pista y el punto de la pausa.

### Reanudar medios de larga duración

Con la opción **Biblioteca > Reanudar donde lo dejaste** activada, ajusta la duración mínima (5 minutos de forma predeterminada) y el margen al principio y al final (30 segundos de forma predeterminada). Usa **Eliminar las posiciones de reanudación** para borrar los puntos guardados.

La misma pantalla reúne el historial y los marcadores. **Reproducciones guardadas en el historial** solo aparece si el historial está activado.

## Actualizaciones y ayuda

### Buscar e instalar una actualización

KeyTune busca una versión nueva dos segundos después de abrirse y solo te avisa si encuentra una. Para comprobarlo en cualquier momento, abre **Preferencias > General > Actualizaciones > Comprobar actualizaciones**.

En **Canal de actualización**, elige **Estable** o **Alfa (versiones de prueba)** y confirma el cambio. Si no eliges un canal, las versiones alfa siguen el canal alfa y las demás, el estable.

1. Comprueba la versión nueva y la instalada, el archivo, el tamaño y, si lo hay, el aviso de versión alfa. Cada dato ocupa una línea.
2. Abre **Historial de cambios** para leer las notas de esa versión.
3. Elige **Descargar e instalar**.

KeyTune descarga `KeyTune-Android.apk` de la publicación en GitHub, comprueba el SHA-256 con el archivo `.sha256` que acompaña al APK y abre el instalador de Android.

### Consultar el manual y los cambios

En **Preferencias > General > Acerca de**, consulta la versión y las secciones **Manual**, **Historial de cambios**, **Diagnóstico** y **Créditos**.

El manual sigue el idioma de la aplicación. Si usas la aplicación en español, el manual se abre en inglés mientras no haya traducción. TalkBack reconoce cada título como encabezado.

El historial muestra las versiones de Android, con las notas de la próxima versión en primer lugar. Elige una versión. Con TalkBack, toca dos veces un tema para expandirlo o contraerlo y lee cada elemento por separado.

### Preparar un informe

**Diagnóstico** comprueba la aplicación y el canal, el dispositivo, la conexión a internet, las radios, los pódcasts y las letras, con un resultado por línea. También prueba el audio de un vídeo público de YouTube sin cuenta, tanto por el acceso rápido como a través de NewPipe.

En las acciones de la pantalla, **Copiar informe** y **Compartir informe** incluyen los resultados y las últimas 200 líneas del registro de la aplicación, sin datos de cuenta, cookies ni tokens.

## Qué funciones faltan en Android

- El editor de etiquetas no admite Opus porque la biblioteca de edición no reconoce el formato.
- No hay icono en la bandeja del sistema, atajos globales, reproductor rápido ni salida de monitorización por auriculares durante las transmisiones. Para controlar la reproducción, usa la notificación, la pantalla de bloqueo o los botones de los auriculares.
- Los atajos del teclado físico son fijos. `Alt+Flecha izquierda` y `Alt+Flecha derecha` permiten navegar entre los elementos de TalkBack. Para cambiar de pista, usa `Ctrl+Re Pág` y `Ctrl+Av Pág`.
- En YouTube, la preferencia de audio doblado se aplica a todos los vídeos. Solo puedes cambiar la pista de audio de un vídeo concreto si es un archivo local.
- Al volver a abrir la aplicación, se restaura la cola sin la sesión de AutoDJ.
- TalkBack se encarga de los avisos de navegación. Siguen disponibles los sonidos al abrir una carpeta y al volver a la anterior. No hay sonidos específicos para cambiar de pestaña ni para cerrar la aplicación.
