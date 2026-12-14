# Layer

Reproductor de música local para Linux, hecho con Rust y egui. Utiliza MPV para reproducir, LRCLIB para consultar letras y yt-dlp para las descargas solicitadas desde la interfaz.

## Instalación en Arch Linux

Necesitas Rust/Cargo, MPV, FFmpeg, yt-dlp y curl. Instálalos con el gestor de paquetes que prefieras; el instalador de Layer no ejecuta `sudo` ni modifica servicios del sistema.

Desde la carpeta del proyecto:

```sh
./install.sh
```

El instalador compila `teto-player` y lo instala como `~/.local/bin/layer`. También crea un lanzador en `~/.local/share/applications/layer.desktop` y respalda los archivos existentes antes de sustituirlos. Para usar otra ubicación absoluta, define `LAYER_INSTALL_PREFIX` antes de ejecutarlo.

La biblioteca predeterminada es `~/Music/ALARMA-TETO`; se puede seleccionar otra con `TETO_MUSIC_DIR`. Actualmente se indexan archivos MP3 del directorio principal. Los videos descargados se guardan en `cacheteto/videos` dentro de la carpeta del proyecto: conserva esa carpeta de código después de compilar.

## Uso y límites

- La biblioteca local funciona sin conexión; las búsquedas y descargas en línea necesitan internet.
- En canciones instrumentales o sin letra identificada, Layer puede consultar el enlace de YouTube guardado en el archivo y reutilizar el video descargado. Si el archivo no tiene ese enlace, no se inventa uno.
- Usa las descargas solo para contenido que tengas derecho a guardar y respeta las condiciones de la fuente.
- Esta versión está orientada a Linux. Windows todavía no está soportado ni probado.

## Desarrollo

```sh
cargo test --offline
cargo build --release --bin teto-player
./scripts/test-layer-specialized.sh
```

El código de la interfaz y del reproductor está en `src/bin/teto-player.rs` y `src/bin/teto_player/`. El módulo `aur` contiene la interfaz; `artists` y `artist_views`, la agrupación y vistas de artistas; `artwork`, las imágenes; `library_views`, las filas y playlists; `downloads`, el buscador y las descargas; `lyrics`, las letras; `queue` y `playback`, la cola y el estado de MPV; `video`, `video_source` y `video_controller`, la visualización y el origen del video. `src/lib.rs` reúne funciones compartidas para biblioteca y descargas.

Las pruebas especializadas son locales por defecto. Para validar también los videos que ya estén en `cacheteto/videos`, ejecuta `LAYER_TEST_CACHED_VIDEOS=1 ./scripts/test-layer-specialized.sh`.

El código del proyecto no declara una licencia por ahora. Consulta al autor antes de reutilizarlo o redistribuirlo. Las fuentes Inter incluidas tienen su propia licencia en `assets/fonts/LICENSE.txt`.
