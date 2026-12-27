# Layer Preload

Implementado en `src/bin/layer/preload.rs` e integrado con `mixer.rs` y `queue.rs`.

## Modos disponibles

El modo se puede alternar desde el panel de Cola (`Precarga: <modo>`):

- **Desactivado (`Off`):** No realiza precargas anticipadas.
- **Ligero (`Light`):** Resuelve anticipadamente la URL directa de audio (`yt-dlp -g`) y valida su marca temporal `expire=`.
- **Inteligente (`Smart`, predeterminado):** Resuelve la URL directa y descarga el audio en disco dentro de `cache_dir()/preload` (límite de 256 MiB, limpieza LRU que protege la pista en reproducción).
- **Completo (`Full`):** Igual que Inteligente con límite ampliado a 512 MiB para reutilización intensiva y repeticiones.

## Comportamiento adaptativo e integración con Instant Play

- **Prioridad a la reproducción actual:** La precarga en segundo plano solo se inicia cuando el reproductor está activo y la pista actual ya terminó de cargar (`!self.mixer.loading`).
- **Reproducción inmediata ágil:** En *Reproducir ahora* (`request_instant`), solo se espera a resolver la URL directa (`cache_audio = false`) para evitar retrasar la transición descargando el archivo completo antes de sonar.
- **Pistas locales y copias descargadas:** Si la siguiente pista es local o tiene copia local validada, no realiza descargas.
- **Aislamiento y cancelación:** Cada solicitud recibe un `req_id` incremental y una bandera `AtomicBool`. Al cambiar de canción o lanzar una nueva solicitud de *Reproducir ahora*, se cancelan los procesos `yt-dlp`/`curl` previos y se descartan resultados obsoletos.
- **Reproducir ahora:** si la canción ya está en caché, se usa inmediatamente. En caso contrario, espera a resolver la URL directa y comienza la reproducción sin aguardar a descargar el archivo completo; mientras tanto conserva la canción actual. La precarga completa sigue reservada para la siguiente canción de la cola.
- **Tolerancia a fallos:** Si la precarga falla o la URL expira, `start_current` conserva el flujo normal mediante `watch_url`.
