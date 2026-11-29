## [Sin publicar]

### Agregado

- **Publicar una radio en el directorio**: en la pestaña **Radios en línea**, **Añadir radio al directorio...** (el botón junto a **Añadir radio manualmente...**, o el mismo elemento del menú **Acciones...**) registra la radio en Radio Browser. El registro es público y KeyTune no puede deshacerlo ni editarlo. Si la dirección ya existe, KeyTune dice el nombre de la radio que ya está ahí y no la envía. Si el directorio rechaza, la comprobación falla o la respuesta no llega después del envío, muestra lo que pasó y pregunta si quieres volver al formulario, con No marcado. Cuando la respuesta no llega, busca la radio antes de intentarlo de nuevo.

- **Presets de radio FM en el ecualizador**: **Radio FM** imita el sonido de una emisora FM, con el rango de frecuencias limitado y la música comprimida para que suene fuerte y constante. **Radio FM con cuerpo** es la versión más suave, con compresión ligera que conserva el ritmo y más cuerpo en los graves.

- **Compresor**: la pestaña del ecualizador tiene el nuevo **Compresor**, con **Ligero**, **Fuerte** y **Modo nocturno**. Vale para todas las pestañas, incluido el reproductor rápido, y funciona con el ecualizador desactivado. El modo nocturno sube las partes suaves sin dejar que las fuertes revienten.

- **Normalizar volumen**: en el grupo **Efectos** de la pestaña del ecualizador, hace que los medios grabados bajo y alto suenen con un volumen parecido. Vale para todas las pestañas, incluido el reproductor rápido, y funciona con el ecualizador desactivado. En radios y otros medios por internet, el sonido puede tardar hasta unos 2 segundos más en empezar.
- **Saltar silencios**: en el mismo grupo, hace que las pausas largas de pódcasts y audiolibros suenen a 4 veces la velocidad, sin cortar nada, así que la posición y el punto de reanudación siguen siendo correctos. Las radios en vivo y los videos suenan normal, y el silencio no se salta durante un crossfade o una mezcla del AutoDJ, ni al final de la pista que va a tener uno. Ninguna de las dos opciones tiene atajo de fábrica; puedes asignar uno en **Configuración > Personalizar teclado**.

- **Sorpresas escondidas**: KeyTune tiene algunos secretos nuevos. ¡Buena búsqueda!

- **Ambientes en el ecualizador**: nuevos presets **Radio AM**, **Teléfono**, **Vinilo antiguo**, **Fiesta del vecino** y **Equipo de auto**.
- **Efecto especial**: la pestaña del ecualizador tiene **Audio 8D** y **Sala de concierto**, en el nuevo grupo **Efectos**, junto con el compresor.
- **Dial de presets**: `Ctrl+Alt+.` y `Ctrl+Alt+,` pasan al preset siguiente o anterior.

- **Retrospectiva del año**: **Biblioteca > Retrospectiva del año...** resume tu año de música a partir del historial: pistas y artistas más escuchados, tiempo de escucha, el mes y el día favoritos y la primera pista del año.

- **Modo locutor**: en **Preferencias > Reproducción**, en el grupo **Locutor**, una voz anuncia cada canción sobre su comienzo, con la música bajando poco a poco. Puedes elegir el motor de voz, la voz, la velocidad y el volumen, y escuchar un ejemplo.
- **AutoDJ por playlist**: **Reproducción > AutoDJ de esta playlist...** (también en `Shift+F10` sobre la lista) activa o desactiva el AutoDJ solo en esa playlist y elige su perfil, la duración de la transición, los efectos de DJ y el crossfade. Lo que no cambies sigue las preferencias. Al cambiar de pestaña, el lector de pantalla dice el AutoDJ de la playlist que tiene configuración propia. La elección vuelve con el reproductor y va incluida al guardar la playlist.

- **Canal de actualización alfa**: en **Preferencias > General**, en el grupo **Actualizaciones**, **Canal de actualización** elige entre **Estable**, el predeterminado, y **Alfa (versiones de prueba)**. En alfa, KeyTune ofrece también las versiones de prueba, publicadas con cada cambio en el código, y siempre la más nueva entre la estable y la alfa. Pueden tener errores, y KeyTune lo avisa al cambiar de canal. En estable, nada cambia: las versiones de prueba nunca se ofrecen.

### Cambiado

- **Sonidos en las listas de radios**: la pestaña **Radios en línea** ahora reproduce los mismos sonidos de aviso que KeyTube al abrir una lista, al volver a la anterior y al cargar más elementos.
- **Idiomas de las radios en una sola lista**: en **Radios en línea > Idiomas**, cada idioma aparece una vez, con el nombre en el idioma de la interfaz, y abre todas sus radios en una sola lista. Antes, el mismo idioma aparecía en varios elementos, como "portuguese", "brazilian portuguese" y "português", repartidos en varias páginas. El cuadro de detalles de la radio también muestra el idioma con estos nombres.
- **Esc en las pestañas de radios y de KeyTube**: al abrir la pestaña de nuevo después de cerrarla con `Esc`, la lista vuelve en el mismo elemento y, si el foco estaba en ella, vuelve a la lista. Antes, la selección volvía al primer elemento y el foco caía en el campo de búsqueda.

### Corregido

- **Descripción del editor de ajustes del ecualizador**: al abrirse, el lector de pantalla ahora lee solo la introducción, sin las ayudas ni las etiquetas de las bandas.
