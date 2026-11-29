## [Sin publicar]

### Agregado

- **Podcasts**: `Ctrl+Shift+P` (o **Ver > Podcasts en una pestaña**) abre una pestaña para buscar podcasts y episodios en el directorio gratuito de Apple, o abrir un feed pegando su dirección. La lista sigue el modelo de las radios en línea. El inicio tiene tus suscripciones, sus episodios nuevos, lo que quedó a medias, los escuchados recientemente y los más populares de tu país. `Ctrl+D` te suscribe o cancela la suscripción, `Ctrl+C` copia la dirección, `F5` lee el feed de nuevo y `Ctrl+Shift+B` descarga los episodios seleccionados. El episodio vuelve donde se detuvo y aparece en **Continuar escuchando**. Las suscripciones se pueden importar y exportar en OPML.

- **Publicar una radio en el directorio**: en la pestaña **Radios en línea**, **Añadir radio al directorio...** (el botón junto a **Añadir radio manualmente...**, o el mismo elemento del menú **Acciones...**) registra la radio en Radio Browser. El registro es público y KeyTune no puede deshacerlo ni editarlo. Si la dirección ya existe, KeyTune dice el nombre de la radio que ya está ahí y no la envía. Si el directorio rechaza, la comprobación falla o la respuesta no llega después del envío, muestra lo que pasó y pregunta si quieres volver al formulario, con No marcado. Cuando la respuesta no llega, busca la radio antes de intentarlo de nuevo.

- **Presets de radio FM en el ecualizador**: **Radio FM** imita el sonido de una emisora FM, con el rango de frecuencias limitado y la música comprimida para que suene fuerte y constante. **Radio FM con cuerpo** es la versión más suave, con compresión ligera que conserva el ritmo y más cuerpo en los graves.

- **Compresor**: la pestaña del ecualizador tiene el nuevo **Compresor**, con **Ligero**, **Fuerte** y **Modo nocturno**. Vale para todas las pestañas, incluido el reproductor rápido, y funciona con el ecualizador desactivado. El modo nocturno sube las partes suaves sin dejar que las fuertes revienten.

- **Normalizar volumen**: en el grupo **Efectos** de la pestaña del ecualizador, hace que los medios grabados bajo y alto suenen con un volumen parecido. Vale para todas las pestañas, incluido el reproductor rápido, y funciona con el ecualizador desactivado. En radios y otros medios por internet, el sonido puede tardar hasta unos 2 segundos más en empezar.
- **Saltar silencios**: en el mismo grupo, hace que las pausas largas de pódcasts y audiolibros suenen a 4 veces la velocidad, sin cortar nada, así que la posición y el punto de reanudación siguen siendo correctos. Las radios en vivo y los videos suenan normal, y el silencio no se salta durante un crossfade o una mezcla del AutoDJ, ni al final de la pista que va a tener uno. Ninguna de las dos opciones tiene atajo de fábrica; puedes asignar uno en **Configuración > Personalizar teclado**.
- **ReplayGain**: en el grupo **Efectos** de la pestaña del ecualizador, **Usar ReplayGain** reproduce cada archivo con el ajuste de volumen guardado en sus etiquetas, **Por pista** o **Por álbum**. Solo cambia el volumen de la pista entera, sin tocar la dinámica. Con la normalización también activada, el archivo que tiene ReplayGain suena solo con él, y los demás siguen con la normalización, para que el volumen nunca se ajuste dos veces. Viene desactivado.
- **Repetición A-B**: `L` marca el inicio de un tramo, `L` otra vez marca el final y el tramo empieza a repetirse, y un `L` más la desactiva. `Shift+L` repite desde el marcador en que está el medio hasta el siguiente. Mientras el tramo se repite, la pista siguiente no empieza, ni el crossfade. Los elementos están en **Reproducción > Capítulos, marcadores y repetición A-B**.
- **Editor de etiquetas**: `Ctrl+I` (o **Archivo > Editar etiquetas...**, también en el menú contextual de las listas) cambia el título, el artista, el álbum, el número de pista y la portada de archivos MP3, FLAC, Ogg, Opus y M4A. Con el foco en una lista, edita la selección; en el reproductor, el medio actual. Con varios archivos, un campo vacío conserva el valor de cada uno, y **Numerar las pistas en el orden de la lista** numera la selección. Solo se guarda lo que cambió. El archivo que está sonando vuelve desde el mismo punto después de guardarse.

- **Sorpresas escondidas**: KeyTune tiene algunos secretos nuevos. ¡Buena búsqueda!

- **Ambientes en el ecualizador**: nuevos presets **Radio AM**, **Teléfono**, **Vinilo antiguo**, **Fiesta del vecino** y **Equipo de auto**.
- **Efecto especial**: la pestaña del ecualizador tiene **Audio 8D** y **Sala de concierto**, en el nuevo grupo **Efectos**, junto con el compresor.
- **Dial de presets**: `Ctrl+Alt+.` y `Ctrl+Alt+,` pasan al preset siguiente o anterior.

- **Retrospectiva del año**: **Biblioteca > Retrospectiva del año...** resume tu año de música a partir del historial: pistas y artistas más escuchados, tiempo de escucha, el mes y el día favoritos y la primera pista del año.

- **Modo locutor**: en **Preferencias > Reproducción**, en el grupo **Locutor**, una voz anuncia cada canción sobre su comienzo, con la música bajando poco a poco. Puedes elegir el motor de voz, la voz, la velocidad y el volumen, y escuchar un ejemplo.
- **AutoDJ por playlist**: **Reproducción > AutoDJ de esta playlist...** (también en `Shift+F10` sobre la lista) activa o desactiva el AutoDJ solo en esa playlist y elige su perfil, la duración de la transición, los efectos de DJ y el crossfade. Lo que no cambies sigue las preferencias. Al cambiar de pestaña, el lector de pantalla dice el AutoDJ de la playlist que tiene configuración propia. La elección vuelve con el reproductor y va incluida al guardar la playlist.

- **Canal de actualización alfa**: en **Preferencias > General**, en el grupo **Actualizaciones**, **Canal de actualización** elige entre **Estable**, el predeterminado, y **Alfa (versiones de prueba)**. En alfa, KeyTune ofrece también las versiones de prueba, publicadas con cada cambio en el código, y siempre la más nueva entre la estable y la alfa. Pueden tener errores, y KeyTune lo avisa al cambiar de canal. En estable, nada cambia: las versiones de prueba nunca se ofrecen.

- **Capítulos**: `Re Pág` y `Av Pág` van al capítulo anterior y al siguiente en audiolibros M4B, pódcasts en MP3 y vídeos, también de YouTube, y `Ctrl+Alt+P` abre la lista de capítulos para ir directo a uno. Mientras el medio suena, KeyTune dice el nombre de cada capítulo que empieza; el aviso tiene su propia categoría en **Avisos que hablan**.
- **Marcadores**: `Ctrl+M` marca el punto actual de la pista, `Shift+Re Pág` y `Shift+Av Pág` se mueven entre los marcadores y `Ctrl+Alt+M` abre la lista, donde puedes ir, crear, renombrar y eliminar. Se guardan para cada archivo o enlace y sirven para el mismo vídeo de YouTube en cualquier enlace. Los elementos están en **Reproducción > Capítulos, marcadores y repetición A-B**.
- **Letra sincronizada**: cuando LRCLIB tiene la letra sincronizada, el panel de letras (`Ctrl+Alt+L`) sigue la canción. **Línea actual** muestra la parte que está sonando, el cursor del campo de la letra va a ella mientras el foco está fuera del campo, y **Leer en voz la línea actual** (`Alt+O`) hace que el lector de pantalla diga cada línea cuando empieza. Sin letra sincronizada, el panel muestra la letra simple, como antes.
- **Atajos en más campos**: en la pestaña **Radios en línea**, **Buscar una radio o pegar una dirección** (`Alt+U`) y **Buscar en** (`Alt+E`); en **KeyTube**, **Buscar o pegar un enlace** (`Alt+U`), **Buscar en** (`Alt+E`) y **Tipo** (`Alt+T`); en el **Ecualizador**, **Preset** (`Alt+T`), **Descripción del preset** (`Alt+I`) y, en el editor de presets, **Preamplificación** (`Alt+P`); en **Preferencias > Accesibilidad**, **Escuchar el sonido** (`Alt+U`), **Elegir un archivo para el sonido...** (`Alt+R`) y **Volver al sonido original** (`Alt+L`). En KeyTube, el botón **Actualizar acceso...** pasó a `Alt+S`, para no repetir la letra del campo de búsqueda.

### Cambiado

- **Sonidos en las listas de radios**: la pestaña **Radios en línea** ahora reproduce los mismos sonidos de aviso que KeyTube al abrir una lista, al volver a la anterior y al cargar más elementos.
- **Idiomas de las radios en una sola lista**: en **Radios en línea > Idiomas**, cada idioma aparece una vez, con el nombre en el idioma de la interfaz, y abre todas sus radios en una sola lista. Antes, el mismo idioma aparecía en varios elementos, como "portuguese", "brazilian portuguese" y "português", repartidos en varias páginas. El cuadro de detalles de la radio también muestra el idioma con estos nombres.
- **Esc en las pestañas de radios y de KeyTube**: al abrir la pestaña de nuevo después de cerrarla con `Esc`, la lista vuelve en el mismo elemento y, si el foco estaba en ella, vuelve a la lista. Antes, la selección volvía al primer elemento y el foco caía en el campo de búsqueda.
- **Ver capítulos del medio actual**: ahora sirve para cualquier medio con capítulos, tiene el atajo `Ctrl+Alt+P` y abre la lista en una ventana, sin salir del reproductor. Antes, solo funcionaba con vídeos de YouTube y abría la pestaña de KeyTube.
- **Búsqueda de letras**: LRCLIB ahora se consulta por el artista, el título y la duración de la pista, y los adornos de los títulos de video, como *(Official Video)*, quedan fuera. Así se encuentra la versión correcta de la canción más a menudo.
- **Radios y KeyTube**: el cuadro **En**, junto al campo de búsqueda, ahora se llama **Buscar en**.

### Corregido

- **Descripción del editor de ajustes del ecualizador**: al abrirse, el lector de pantalla ahora lee solo la introducción, sin las ayudas ni las etiquetas de las bandas.
- **Letras sin internet**: el panel decía que la letra no existía cuando el problema era la falta de conexión. Ahora avisa que no pudo buscarla y lo intenta de nuevo cuando vuelves a abrir el panel.
- **Panel de letras**: `Esc` cierra el panel también con el foco en el botón **Copiar letra completa**, y no solo en el campo de la letra.
