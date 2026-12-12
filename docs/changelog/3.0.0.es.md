## [Sin publicar]

### Agregado

#### Actualizaciones y ayuda

- **Preferencias más sencillas**: Radios y podcasts comparten categoría. Los podcasts pueden seguir el país de las radios o usar otro. En Windows, el perfil, las transiciones y los efectos de AutoDJ están en Reproducción, y los logs en Ayuda > Diagnóstico.

- **KeyTune para Android**: las versiones estables y las alfas que incluyen Android traen `KeyTune-Android.apk`, la app para teléfonos con Android 8 o más nuevo, con la biblioteca, las playlists, las radios, los podcasts, KeyTube y el ecualizador, pensada para TalkBack. Busca actualizaciones sola en el canal que elijas, estable o alfa, como en Windows. Si instalaste el APK de prueba de GitHub, desinstala KeyTune del teléfono una vez para pasar a la versión publicada; los ajustes y las listas de ese dispositivo se borran.
- **Canal de actualización alfa**: en **Preferencias > General**, en el grupo **Actualizaciones**, **Canal de actualización** elige entre **Estable**, el predeterminado, y **Alfa (versiones de prueba)**. En alfa, KeyTune ofrece también las versiones de prueba, publicadas cuando cambia la plataforma, y elige la versión estable o alfa más reciente que trae el archivo correcto. Pueden tener errores, y KeyTune lo avisa al cambiar de canal. En estable, nada cambia: las versiones de prueba nunca se ofrecen.
- **Historial por temas**: en la actualización y en **Ayuda > Historial de cambios**, abre un tema del árbol con la flecha derecha y lee su texto con Tab o Intro.

#### Descargas

- **Nombres de los archivos descargados**: numera las pistas en el orden de la lista o personaliza el nombre del archivo con una vista previa en el diálogo de descarga.

#### KeyTube

- **Conectar la cuenta con el navegador de KeyTune (Windows)**: el diálogo **Conectar a YouTube** tiene el nuevo modo **Iniciar sesión con el navegador de KeyTune**. KeyTune abre Chrome, Brave o Edge en un perfil aparte, en music.youtube.com; inicias sesión en la cuenta y cierras la ventana para terminar. Guarda solo las cookies de YouTube, borra el perfil y vuelve al frente. Funciona en Windows, donde la exportación directa de esos navegadores suele fallar, no necesita extensión y la conexión dura como un `cookies.txt` exportado de una ventana privada.

#### Radios y pódcasts

- **Podcasts**: `Ctrl+Shift+P` (o **Ver > Podcasts en una pestaña**) abre una pestaña para buscar podcasts y episodios en el directorio gratuito de Apple, o abrir un feed pegando su dirección. La lista sigue el modelo de las radios en línea. El inicio tiene tus suscripciones, sus episodios nuevos, lo que quedó a medias, los escuchados recientemente y los más populares de tu país. `Ctrl+D` te suscribe o cancela la suscripción, `Ctrl+C` copia la dirección, `F5` lee el feed de nuevo y `Ctrl+Shift+B` descarga los episodios seleccionados. El episodio vuelve donde se detuvo y aparece en **Continuar escuchando**. Las suscripciones se pueden importar y exportar en OPML.
- **Publicar una radio en el directorio**: en la pestaña **Radios en línea**, **Añadir radio al directorio...** (el botón junto a **Añadir radio manualmente...**, o el mismo elemento del menú **Acciones...**) registra la radio en Radio Browser. El registro es público y KeyTune no puede deshacerlo ni editarlo. Si la dirección ya existe, KeyTune dice el nombre de la radio que ya está ahí y no la envía. Si el directorio rechaza, la comprobación falla o la respuesta no llega después del envío, muestra lo que pasó y pregunta si quieres volver al formulario, con No marcado. Cuando la respuesta no llega, busca la radio antes de intentarlo de nuevo.

#### Reproducción y AutoDJ

- **Repetición A-B**: `L` marca el inicio de un tramo, `L` otra vez marca el final y el tramo empieza a repetirse, y un `L` más la desactiva. `Shift+L` repite desde el marcador en que está el medio hasta el siguiente. Mientras el tramo se repite, la pista siguiente no empieza, ni el crossfade. Los elementos están en **Reproducción > Capítulos, marcadores y repetición A-B**.
- **Modo locutor**: en **Preferencias > Reproducción**, en el grupo **Locutor**, una voz anuncia cada canción sobre su comienzo, con la música bajando poco a poco. Con crossfade o AutoDJ, la voz espera a que termine la transición. Puedes elegir el motor de voz, la voz, la velocidad y el volumen, y escuchar un ejemplo.
- **AutoDJ por playlist**: **Reproducción > AutoDJ > AutoDJ de esta lista...** (también en `Shift+F10` sobre la lista) activa o desactiva el AutoDJ solo en esa playlist y elige su perfil, la duración de la transición, los efectos de DJ y el crossfade. Lo que no cambies sigue las preferencias. Al cambiar de pestaña, el lector de pantalla dice el AutoDJ de la playlist que tiene configuración propia. La elección vuelve con el reproductor y va incluida al guardar la playlist.
- **Capítulos**: `Re Pág` y `Av Pág` van al capítulo anterior y al siguiente en audiolibros M4B, pódcasts en MP3 y vídeos, también de YouTube, y `Ctrl+Alt+P` abre la lista de capítulos para ir directo a uno. Mientras el medio suena, KeyTune dice el nombre de cada capítulo que empieza; el aviso tiene su propia categoría en **Avisos que hablan**.
- **Marcadores**: `Ctrl+M` marca el punto actual de la pista, `Shift+Re Pág` y `Shift+Av Pág` se mueven entre los marcadores y `Ctrl+Alt+M` abre la lista, donde puedes ir, crear, renombrar y eliminar. Se guardan para cada archivo o enlace y sirven para el mismo vídeo de YouTube en cualquier enlace. Los elementos están en **Reproducción > Capítulos, marcadores y repetición A-B**.
- **Letra sincronizada**: cuando LRCLIB tiene la letra sincronizada, el panel de letras (`Ctrl+Alt+L`) sigue la canción. **Línea actual** muestra la parte que está sonando, el cursor del campo de la letra va a ella mientras el foco está fuera del campo, y **Leer en voz la línea actual** (`Alt+O`) hace que el lector de pantalla diga cada línea cuando empieza. Sin letra sincronizada, el panel muestra la letra simple, como antes.
- **Guardar copia con los efectos actuales**: `Ctrl+Alt+S` (o **Reproducción > Velocidad y tono > Guardar copia con los efectos actuales**) guarda una copia del archivo que suena con el tono, la velocidad, el ecualizador y los demás efectos activados. El diálogo **Guardar copia** tiene el campo **Tono en semitonos** (de -12 a +12, empezando en el tono del reproductor) para guardar en otro tono sin tocar el reproductor, una casilla marcada para cada otro efecto y la elección de la carpeta. La copia conserva el formato, la calidad, la portada y las etiquetas del original, y su nombre dice qué cambió, como `Canción (tono +2, 1,25x).mp3`. El original nunca se modifica. El diálogo se abre aunque no haya ningún efecto activado, para guardar solo con otro tono.

#### Ecualizador y efectos

- **Presets de radio FM en el ecualizador**: **Radio FM** imita el sonido de una emisora FM, con el rango de frecuencias limitado y la música comprimida para que suene fuerte y constante. **Radio FM con cuerpo** es la versión más suave, con compresión ligera que conserva el ritmo y más cuerpo en los graves.
- **Compresor**: la pestaña del ecualizador tiene el nuevo **Compresor**, con **Ligero**, **Fuerte** y **Modo nocturno**. Vale para todas las pestañas, incluido el reproductor rápido, y funciona con el ecualizador desactivado. El modo nocturno sube las partes suaves sin dejar que las fuertes revienten.
- **Normalizar volumen**: en el grupo **Efectos** de la pestaña del ecualizador, hace que los medios grabados bajo y alto suenen con un volumen parecido. Vale para todas las pestañas, incluido el reproductor rápido, y funciona con el ecualizador desactivado. En radios y otros medios por internet, el sonido puede tardar hasta unos 2 segundos más en empezar.
- **Saltar silencios**: en el mismo grupo, hace que las pausas largas de pódcasts y audiolibros suenen a 4 veces la velocidad, sin cortar nada, así que la posición y el punto de reanudación siguen siendo correctos. Las radios en vivo y los videos suenan normal, y el silencio no se salta durante un crossfade o una mezcla del AutoDJ, ni al final de la pista que va a tener uno. Ninguna de las dos opciones tiene atajo de fábrica; puedes asignar uno en **Configuración > Personalizar teclado**.
- **ReplayGain**: en el grupo **Efectos** de la pestaña del ecualizador, **Usar ReplayGain** reproduce cada archivo con el ajuste de volumen guardado en sus etiquetas, **Por pista** o **Por álbum**. Solo cambia el volumen de la pista entera, sin tocar la dinámica. Con la normalización también activada, el archivo que tiene ReplayGain suena solo con él, y los demás siguen con la normalización, para que el volumen nunca se ajuste dos veces. Viene desactivado.
- **Ambientes en el ecualizador**: nuevos presets **Radio AM**, **Teléfono**, **Vinilo antiguo**, **Fiesta del vecino** y **Equipo de auto**.
- **Efecto especial**: la pestaña del ecualizador tiene **Audio 8D** y **Sala de concierto**, en el nuevo grupo **Efectos**, junto con el compresor.
- **Dial de presets**: `Ctrl+Alt+.` y `Ctrl+Alt+,` pasan al preset siguiente o anterior.

#### Biblioteca

- **Editor de etiquetas**: `Ctrl+I` (o **Archivo > Editar etiquetas...**, también en el menú contextual de las listas) cambia el título, el artista, el álbum, el número de pista y la portada de archivos MP3, FLAC, Ogg, Opus y M4A. Con el foco en una lista, edita la selección; en el reproductor, el medio actual. Con varios archivos, un campo vacío conserva el valor de cada uno, y **Numerar las pistas en el orden de la lista** numera la selección. Solo se guarda lo que cambió. El archivo que está sonando vuelve desde el mismo punto después de guardarse.
- **Editar etiquetas (Windows y Android)**: en **Aplicar a**, elige todas las pistas o solo una. Marca **Borrar** para quitar un campo; déjalo vacío para conservarlo. En Android, expande el campo para editarlo en la lista.
- **Retrospectiva del año**: **Biblioteca > Retrospectiva del año...** resume tu año de música a partir del historial: pistas y artistas más escuchados, tiempo de escucha, el mes y el día favoritos y la primera pista del año.

#### Accesibilidad y atajos

- **Subtítulos hablados**: con una película o un vídeo local, KeyTune dice cada línea de los subtítulos cuando aparece. Entran el archivo con el mismo nombre del vídeo (también `nombre.pt-BR.srt`), un archivo elegido en **Reproducción > Audio y subtítulos > Cargar archivo de subtítulos...** (SRT, ASS, SSA o VTT) y el subtítulo incrustado, como el de un MKV. **Reproducción > Audio y subtítulos > Elegir subtítulo...** cambia la pista, incluida **Ninguna**. `Ctrl+Alt+G` activa y desactiva la lectura. Un subtítulo de imagen, como PGS o VobSub, avisa que no tiene texto. En **Preferencias > Reproducción**, **Leer subtítulos** y **Una línea nueva interrumpe la anterior** guardan el valor predeterminado. Con los anuncios de accesibilidad desactivados, los subtítulos también se callan. YouTube, la radio y el reproductor rápido quedan fuera.
- **Atajos en más campos**: en la pestaña **Radios en línea**, **Buscar una radio o pegar una dirección** (`Alt+U`) y **Buscar en** (`Alt+E`); en **KeyTube**, **Buscar o pegar un enlace** (`Alt+U`), **Buscar en** (`Alt+E`) y **Tipo** (`Alt+T`); en el **Ecualizador**, **Preset** (`Alt+T`), **Descripción del preset** (`Alt+I`) y, en el editor de presets, **Preamplificación** (`Alt+P`); en **Preferencias > Accesibilidad**, **Escuchar el sonido** (`Alt+U`), **Elegir un archivo para el sonido...** (`Alt+R`) y **Volver al sonido original** (`Alt+L`). En KeyTube, el botón **Actualizar acceso...** pasó a `Alt+S`, para no repetir la letra del campo de búsqueda.

#### Otras novedades

- **Sorpresas escondidas**: KeyTune tiene algunos secretos nuevos. ¡Buena búsqueda!

### Cambiado

#### Radios y KeyTube

- **Sonidos en las listas de radios**: la pestaña **Radios en línea** ahora reproduce los mismos sonidos de aviso que KeyTube al abrir una lista, al volver a la anterior y al cargar más elementos.
- **Idiomas de las radios en una sola lista**: en **Radios en línea > Idiomas**, cada idioma aparece una vez, con el nombre en el idioma de la interfaz, y abre todas sus radios en una sola lista. Antes, el mismo idioma aparecía en varios elementos, como "portuguese", "brazilian portuguese" y "português", repartidos en varias páginas. El cuadro de detalles de la radio también muestra el idioma con estos nombres.
- **Esc en las pestañas de radios y de KeyTube**: al abrir la pestaña de nuevo después de cerrarla con `Esc`, la lista vuelve en el mismo elemento y, si el foco estaba en ella, vuelve a la lista. Antes, la selección volvía al primer elemento y el foco caía en el campo de búsqueda.
- **Radios y KeyTube**: el cuadro **En**, junto al campo de búsqueda, ahora se llama **Buscar en**.
- **Carpeta YouTube sin cuenta**: en KeyTube, sin una cuenta conectada, la carpeta **YouTube** solo muestra **Conectar cuenta de YouTube...**, que abre la conexión. Al conectar la cuenta, sus carpetas ocupan el lugar de esa línea. En la carpeta **YouTube Music**, sin la cuenta, la misma línea ocupa el lugar de Tus playlists y mixes, Me gusta e Historial, como en Android. Antes, esas carpetas aparecían y cada una pedía la cuenta al abrirla.

#### Capítulos y letras

- **Ver capítulos del medio actual**: ahora sirve para cualquier medio con capítulos, tiene el atajo `Ctrl+Alt+P` y abre la lista en una ventana, sin salir del reproductor. Antes, solo funcionaba con vídeos de YouTube y abría la pestaña de KeyTube.
- **Búsqueda de letras**: LRCLIB ahora se consulta por el artista, el título y la duración de la pista, y los adornos de los títulos de video, como *(Official Video)*, quedan fuera. Así se encuentra la versión correcta de la canción más a menudo.

#### Biblioteca

- **Historial de reproducción como el de YouTube**: `Ctrl+Shift+H` se abre en la nueva vista **Recientes**, con una línea por elemento y el más reciente arriba. Volver a escucharlo lo sube en vez de repetir la línea. Sustituye a **Agrupado por medio**. La columna **Cuándo** dice "hoy", "ayer" o el día de la semana hasta una semana atrás, y la columna **Tipo**, en lugar de **Origen**, dice si es archivo local, vídeo de YouTube, YouTube Music, podcast, radio o enlace. Antes, todo vídeo de YouTube aparecía como YouTube Music y los podcasts como medio remoto.
- **Teclas y foco en el historial**: **Añadir a la cola** pasó a `Alt+A` y **Quitar** a `Alt+Q`, porque dos letras se repetían. Cambiar la vista en el campo **Ver** ya no lleva el foco a la lista, así que puedes recorrer las vistas con las flechas.

### Corregido

#### KeyTube

- **Búsqueda al cerrar KeyTube**: cerrar la pestaña borra la búsqueda, lo que abriste desde ella y el texto del campo. Al abrirla de nuevo, esa búsqueda no vuelve. Las otras listas siguen donde estaban.
- **Tiempo al pulsar T**: en algunas pistas de YouTube el tiempo hablado se quedaba en 0:00 con la música ya en marcha. Cuando la posición del archivo no se mueve, T usa el reloj de la reproducción.
- **Avanzar una pista**: el final atrasado de la pista que acabas de dejar ya no avanza la lista otra vez.
- **Apertura de las pistas de YouTube Music**: YouTube.js había dejado de abrir las pistas, porque YouTube empezó a pedir una prueba de que no eres un robot y a cortar el archivo, y cada pista esperaba de 8 a 9 segundos a yt-dlp. Ahora pide el audio de la misma forma que yt-dlp y la pista se abre en menos de 1 segundo. yt-dlp entra cuando YouTube.js no puede: videos con restricción de edad, transmisiones programadas, o cuando YouTube bloquea YouTube.js o deja de responder. Tras 3 fallos seguidos, KeyTune usa solo yt-dlp durante 5 minutos, en vez de esperar a que YouTube.js falle en cada pista. La búsqueda anticipada de la siguiente pista tampoco compite ya por el procesador con la pista que pediste.
- **Transmisiones en directo de YouTube**: un directo ahora empieza en cerca de 1 segundo, también al reconectar tras un corte. Antes tardaba unos 8 segundos, porque siempre pasaba por yt-dlp. Cuando yt-dlp todavía tiene que entrar, también abre el directo después de que KeyTune cambió de perfil porque YouTube rechazó uno; antes, en ese caso, fallaba diciendo que yt-dlp no devolvió un stream compatible.
- **yt-dlp que tarda en responder**: con KeyTune en inglés o español, cuando yt-dlp tardaba demasiado en abrir una pista de YouTube, no lo volvía a intentar y la pista fallaba. Ahora lo intenta una vez más en cualquier idioma, como ya hacía en portugués.
- **Saltar una pista de YouTube Music con crossfade**: con el crossfade en el cambio manual activado, saltar a una pista aún no cargada podía dejar a KeyTune varios segundos sin cambiar el título ni anunciar nada, y había que pulsar `Inicio` y `Espacio` para destrabarlo. Ahora la pista entra directo cuando todavía hay que cargarla; mientras un crossfade espera, `Espacio` o `Inicio` devuelven la selección a la pista que sigue sonando.

#### Reproducción y AutoDJ

- **Tiempo al cambiar de medio**: al abrir otro enlace u otra pista, la barra de tiempo y la `T` seguían con la posición y la duración del medio anterior hasta que empezaba el nuevo. Mientras el nuevo carga, la barra dice **Tiempo: cargando el medio.** y la `T` avisa que todavía está cargando.
- **Pista que falla al reproducirse**: con el crossfade activado, una pista que fallaba al entrar detenía la playlist en vez de saltar a la siguiente. Ahora, al avanzar por la playlist, sola o con **Siguiente** y **Anterior**, una pista que no llega a sonar, o que suena menos de 5 segundos y se detiene, se salta en el mismo sentido, hasta 5 seguidas. Esto vale también para la pista que entra con el crossfade, antes o durante la transición, y para un stream que se abre y se traba esperando la red. Una pista que ya sonaba desde hace más tiempo y se cae no se salta: KeyTune avisa del error.
- **Anterior en modo aleatorio**: **Anterior** saltaba a un punto cualquiera del orden en vez de volver a la pista que escuchaste antes. Ahora vuelve por las pistas escuchadas y, en la primera, se queda ahí; con **Repetir playlist**, sigue a la última pista del orden aleatorio.

#### Accesibilidad

- **Descripción del editor de ajustes del ecualizador**: al abrirse, el lector de pantalla ahora lee solo la introducción, sin las ayudas ni las etiquetas de las bandas.

#### Letras

- **Letras sin internet**: el panel decía que la letra no existía cuando el problema era la falta de conexión. Ahora avisa que no pudo buscarla y lo intenta de nuevo cuando vuelves a abrir el panel.
- **Panel de letras**: `Esc` cierra el panel también con el foco en el botón **Copiar letra completa**, y no solo en el campo de la letra.
