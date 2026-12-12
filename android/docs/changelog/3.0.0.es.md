## [Sin publicar]

La primera versión de KeyTune para Android. Lleva al teléfono el reproductor de Windows, con la biblioteca, las playlists, las radios, los podcasts y KeyTube, y fue hecha para TalkBack: cada pantalla sigue el orden de Windows, y el foco no salta cuando una lista cambia.

Las funciones de YouTube dependen de cómo funciona YouTube por dentro. Cuando cambia, algo puede dejar de funcionar. Si pasa, abre el **Diagnóstico**, en **Preferencias > General > Acerca de**, y actualiza KeyTune cuando salga una versión nueva.

### Agregado

#### Plugins

- **Catálogo de plugins**: en **Preferencias > Plugins**, busca e instala desde el catálogo o importa un archivo `.ktplugin`. Abre la **Calculadora de tiempo de escucha** para introducir la duración y la velocidad. El ejemplo **Pista actual** muestra el título y el artista con tu permiso.

#### Biblioteca y playlists

- **Biblioteca**: elige una carpeta del teléfono y recorre sus carpetas y archivos, con búsqueda por nombre en toda la biblioteca y **Clasificar por** nombre, fecha, tipo o tamaño. Una carpeta se reproduce con o sin sus subcarpetas, y sus playlists M3U se abren, incluso con rutas de Windows.
- **Playlists**: crea, renombra, reordena y borra playlists, guardadas en M3U8 como en Windows. **Exportar en M3U8** guarda una o todas en una carpeta, con rutas relativas, así se abren en Windows copiadas junto con la música. Cada playlist vuelve a la pista y a la posición en que se detuvo, y **Empezar desde el principio** reproduce desde el primer elemento.
- **Playlists inteligentes y biblioteca inteligente**: las reglas de Windows (favoritas, valoración, carpeta, reproducidas o no hace N días, límite y orden), más **Favoritas**, **Mejor valoradas**, **Continuar escuchando**, **Historial de reproducción** y el **Resumen del año**.
- **Historial de reproducción**: el botón **Historial** de la barra superior, en cada pestaña, muestra lo que escuchaste y viste, de lo más reciente a lo más antiguo, como el historial de YouTube. Cada elemento aparece una vez, separado por día (**Hoy**, **Ayer**, el día de la semana y después la fecha), con su tipo: archivo local, vídeo de YouTube, YouTube Music, podcast, radio o enlace. Las radios también entran. **Todas las reproducciones** y **Más reproducidas** siguen en **Ver**.
- **Abrir con KeyTune**: el audio, el video, las playlists y los enlaces de YouTube abiertos o compartidos desde otra app se reproducen directamente.

#### Reproductor

- **Reproducción en segundo plano**: la música sigue con la pantalla apagada, con los controles en la notificación, en la pantalla de bloqueo, en los auriculares, en el reloj y en el coche.
- **Reproductor y Más opciones**: el reproductor se abre desde el minirreproductor y reúne velocidad, tono, los cuatro modos de repetición de Windows, aleatorio, reproducción automática, temporizador, marcadores, repetición A-B, capítulos y letras sincronizadas.
- **Ecualizador y efectos**: los presets y las 10 bandas de Windows, presets propios, un ecualizador para cada playlist, compresor, ReplayGain, normalizar volumen, saltar silencios y los efectos especiales (audio 8D, sala de conciertos y cine inmersivo).
- **Crossfade y AutoDJ**: el crossfade de Windows, de 0 a 12 segundos, con cada pista en un solo reproductor y la música de KeyTube descargada una sola vez (se guarda en el teléfono, hasta 128 MB), y el AutoDJ, que analiza la cola y hace la transición al ritmo con los perfiles **Suave**, **Fiesta** y **Electrónica**. **Reproducir con AutoDJ** abre una sesión a partir de una playlist.
- **Etiquetas y subtítulos**: edita el título, el artista, el álbum, el número y la portada de archivos MP3, FLAC, Ogg y M4A. Los subtítulos de los videos de la biblioteca se leen en voz alta.
- **Teclado físico**: las mismas teclas que en Windows, y `F1` muestra su lista.

- **Convertir medios**: convierte archivos locales en KeyTune, como en Windows. Cambia el formato de audio, extrae audio de un video, crea un video con portada o fondo negro, o cambia el contenedor de un video. El archivo original no se modifica.
- **Guardar una copia con los efectos actuales**: en **Más opciones**, debajo de **Tono** (o `Ctrl+Alt+S` en un teclado físico), guarda una copia del archivo que suena con el tono, la velocidad, el ecualizador y los demás efectos activados, en el mismo formato y la misma calidad, como en Windows. La barra **Tono** del diálogo empieza en el tono del reproductor y guarda la copia en otro tono sin tocarlo; también puedes desmarcar efectos y elegir la carpeta. El original nunca se modifica.
- **Crear y duplicar preajustes**: el nombre, la preamplificación y las bandas están en la misma pantalla. El preajuste solo se crea al elegir **Guardar preajuste**.
- **Búsqueda en la biblioteca**: encuentra archivos por nombre o carpeta, sin tener que acertar los acentos o el orden de las palabras. Filtra por favoritos, archivos con valoración o historial local.

#### KeyTube

- **Abrir enlace multimedia**: abre enlaces directos, listas M3U y páginas compatibles en Android. yt-dlp también resuelve descargas compatibles de otros sitios y actúa como alternativa cuando falla la red o el formato de YouTube.
- **Búsqueda y reproducción**: busca en YouTube Music y en YouTube sin cuenta y reproduce en el reproductor de la app, incluidas las transmisiones en vivo. Un enlace pegado en la búsqueda se abre directamente, y `Ctrl+R` inicia la radio de una pista.
- **Cuenta de YouTube (opcional)**: con la cuenta aparecen las recomendaciones, tus playlists, los me gusta, el historial, las suscripciones, Ver más tarde y las notificaciones. Sin ella, la línea **Conectar cuenta de YouTube** ocupa el lugar de las carpetas de la cuenta, en las carpetas **YouTube** y **YouTube Music**. Puedes guardar varias cuentas y cambiar entre ellas.
- **Canales, comentarios y chat en vivo**: publicaciones, suscripción, comentarios con respuestas y el chat en vivo, que lee en voz alta los mensajes nuevos. Con la cuenta, puedes comentar, dar me gusta y escribir en el chat.
- **SponsorBlock, detalles y transcripción**: salta o solo avisa los fragmentos marcados por la comunidad. Cada video tiene detalles, transcripción y capítulos.
- **Descargas**: `Ctrl+Shift+B` (o **Descargar**, en las acciones de una pista) guarda el audio de KeyTube y episodios de podcast en Music/KeyTune. La descarga sigue con la app cerrada. En la Biblioteca, **Abrir descargas** muestra los archivos descargados por KeyTune sin elegir una carpeta.

#### Radios y podcasts

- **Radios**: las carpetas de Windows (favoritas, recientes, más escuchadas, países, géneros e idiomas), búsqueda, una dirección de stream pegada, radios agregadas a mano y el envío de una radio a Radio Browser.
- **Podcasts**: suscripciones, episodios nuevos, continuar escuchando y los más escuchados del país, con búsqueda en el directorio de Apple, una dirección de feed pegada y OPML para importar y exportar.

#### Accesibilidad

- **Avisos hablados**: lo que hace el reproductor se dice por TalkBack, y cada categoría se puede silenciar en **Preferencias > Accesibilidad**.
- **Sonidos de aviso**: los sonidos de Windows para el chat, las notificaciones, los me gusta, la cola, las descargas, el temporizador, más elementos cargándose, las preguntas de confirmación, una actualización nueva y la apertura de la app. Cada uno tiene su interruptor y se puede cambiar por un audio tuyo.
- **Locutor**: **Anunciar cada canción** dice el nombre de la pista al empezar, bajando la música mientras habla. La voz sale por donde sale la música (los auriculares Bluetooth, un altavoz), y con crossfade espera a que termine la transición.

#### Actualizaciones y ayuda

- **Opciones de descarga**: elige audio o video, formato o resolución y carpeta antes de añadir uno o varios elementos a la cola.
- **Nombres de los archivos descargados**: numera las pistas en el orden de la lista o personaliza el nombre del archivo con una vista previa en el diálogo de descarga.
- **Acciones del minirreproductor**: desde el título con TalkBack, reproduce, pausa, pasa a otra pista, vuelve a la anterior o cambia el favorito cuando esté disponible.
- **Pista de audio de un video local**: elige una pista compatible en **Más opciones** sin reiniciar el video.

- **Actualizaciones**: la app busca sola una versión nueva al abrirse, en el canal Estable o Alfa, descarga el APK de las releases de GitHub y comprueba su SHA-256 antes de instalarlo. La ventana de la versión nueva muestra cada dato en una línea, y el botón **Historial de cambios** abre las notas de Android de esa versión.
- **Textos para leer**: la descripción de un pódcast, de un episodio o de un video, la información de una pista y los demás textos de solo lectura se abren con un párrafo por línea, para que TalkBack lea uno a la vez. Un enlace del texto se abre en el navegador: toca dos veces su párrafo.
- **Manual, Historial de cambios, Diagnóstico y Créditos**: están en **Preferencias > General > Acerca de**, como en la Ayuda de Windows. El **Diagnóstico** comprueba internet, YouTube, las radios, los podcasts y las letras, y **Copiar informe** o **Compartir informe** lleva el resultado a quien te está ayudando.
- **Historial por temas**: tanto en las notas de la actualización como en el historial instalado, toca un tema para expandirlo o contraerlo. TalkBack anuncia su estado y lee cada elemento por separado.
