# Manual de uso

## Escuchar y guardar música

1. Escribe en el buscador para filtrar tu biblioteca local. Pulsa **En línea** para enviar la búsqueda a YouTube. Si abres primero **En línea**, escribe el nombre y pulsa **Enter** o **Buscar**.
2. Al pulsar una pista en línea o local, Layer aplica **Reproducir ahora** (Instant Play): la inserta justo después de la canción actual sin perder el resto de tu cola. Mientras prepara la pista en línea, la canción actual sigue sonando. Usa **+** para añadir al final o el menú **⋯** para elegir **Reproducir a continuación**.
3. En **Guardar**, elige **Solo audio** para añadir un MP3 o **Audio + video** para guardar también el video del mismo enlace, hasta 1080p si está disponible. La calidad depende de la fuente. El botón **Mi música** cambia la búsqueda a la biblioteca local.
4. Pulsa la portada de la barra inferior para abrir **Reproductor**. En **Letra**, pulsa un verso sincronizado para saltar a ese momento. Si desplazas la letra manualmente, pulsa **Sincronizar** para volver a seguir la canción.

Layer recuerda hasta 12 búsquedas durante 10 minutos en memoria. Ordena los resultados por título, artista y versión. Si quieres un remix o instrumental, inclúyelo en la búsqueda. Si la página pública cambia, la búsqueda usa yt-dlp como respaldo.

El audio se solicita al empezar cada pista. Si falla el inicio rápido, Layer intenta una vez el método habitual para el mismo video y lo recuerda durante la sesión. Las descargas conservan la selección de calidad original.

## Cola y biblioteca

La barra inferior muestra **Cola** con la cantidad de canciones pendientes. Usa **⋯** en una canción local o en línea para ponerla a continuación o al final. Si pones varias a continuación, respetan el orden de selección. Desde **Cola** puedes moverlas, quitarlas y guardar las siguientes con un nombre. **Mis colas** recupera una selección sin cortar la canción actual.

En **Biblioteca**, **Reproducir** empieza por la primera pista de la vista. Activa **Aleatorio** y pulsa **Mezclar** para recorrer una permutación de las canciones sin repetir entradas. Si tienes un filtro, se aplica a la selección. Al cambiar de pista, mpv sustituye el audio en el mismo proceso. Las pistas en línea se omiten en modo sin conexión.

## Importar listas sin cuenta

Abre **Biblioteca → Importar lista**. Puedes buscar listas de YouTube por nombre, pegar un enlace público de YouTube, YouTube Music o Spotify, o escribir la ruta de un archivo de listas JSON de la exportación personal de Spotify. La revisión indica qué temas están disponibles. Spotify puede mostrar solo parte de una lista y YouTube se consulta hasta las primeras mil entradas. Las páginas públicas pueden cambiar.

Usa **Buscar** y **Elegir** para vincular cada canción sin fuente confirmada. **Guardar lista** conserva la selección y los temas pendientes en **Mis listas**. La importación guarda referencias, sin credenciales ni audio. Solo guarda material para el que tengas autorización.

## Letras en línea

Layer usa el título, los créditos y la duración de mpv para buscar la versión en LRCLIB. Si difiere la duración, puede mostrar texto sin tiempos. Cuando hay marcas disponibles, pulsa **Sincronizar con este video** o **Alinear verso** y selecciona la línea que escuchas. El ajuste se guarda por video. Los botones de medio segundo afinan el desfase. Pulsa el valor central para volver a cero. Un ajuste fijo puede requerir otra alineación si el video incluye cortes intermedios.

El modo offline de **Descargas** desactiva la búsqueda en línea. El audio se guarda en tu biblioteca y el video en `~/.cache/layer/videos`. Las pruebas de red están separadas de la suite local y requieren un perfil temporal.

## Uso y límites

- La biblioteca local funciona sin conexión; las búsquedas y descargas en línea necesitan internet.
- En canciones instrumentales o sin letra identificada, Layer puede consultar el enlace de YouTube guardado en el archivo y reutilizar el video descargado. Si el archivo no tiene ese enlace, no se inventa uno.
- Usa las descargas solo para contenido que tengas derecho a guardar y respeta las condiciones de la fuente.
- La versión principal está orientada a Arch Linux. Ubuntu 24.04 tiene un candidato experimental RC3; el paquete portable de Windows 10/11 sigue siendo experimental hasta completar sus pruebas reales.

## Precarga y actualizaciones

- **Precarga en línea:** Desde **Cola**, el botón **Precarga** permite alternar entre *Desactivado*, *Ligero*, *Inteligente* (predeterminado) y *Completo*. Prepara la siguiente canción en línea en segundo plano en una caché temporal independiente de tu biblioteca.
- **Actualizaciones integradas (experimental):** El botón de versión en la barra inferior abre **Actualizaciones de Layer**, que consulta GitHub Releases, exige y verifica sumas SHA-256, conserva tus datos y cola, y respeta instalaciones administradas por gestores de paquetes (`pacman` / rutas de sistema). La comprobación automática está desactivada por defecto.
