## [Sin publicar]

Esta versión arregla las descargas de KeyTube, sobre todo con la cuenta de YouTube conectada, y muestra qué ocurre con cada canción mientras se descarga.

### Añadido

- **Progreso de las descargas**: **Descargar todo** abre una pantalla con una línea por canción: en la cola, la etapa y el porcentaje, terminada o no terminada, con el motivo. Si cierras la pantalla durante la descarga, vuelve a ella desde la notificación.
- **Barra de la descarga actual**: está encima del minirreproductor y, al tocarla, TalkBack lee el nombre, la etapa y el porcentaje.
- **Etapas habladas**: KeyTune dice la preparación, el porcentaje y la conversión. Para oír solo el resultado, desactiva **Etapas y porcentaje de la descarga** en **Preferencias > Accesibilidad > Avisos hablados**.
- **Descargar las que fallaron**: en **Acciones**, vuelve a intentar solo las descargas con error, en la misma carpeta y con las mismas opciones. La opción desaparece cuando no queda ninguna, y **Quitar de la lista** descarta las que YouTube no permite.

### Corregido

- **Descargas de KeyTube que fallaban**: cuando YouTube pedía confirmar que no eres un robot, la descarga podía terminar en un error de conexión incluso con la cuenta conectada. Ahora KeyTune usa la cuenta en esos casos, también para reproducir.
- **Audio en calidad original**: en algunos móviles, Android rechazaba los archivos WebM y la canción no se guardaba. Ahora se guarda en Opus, sin recodificar.
