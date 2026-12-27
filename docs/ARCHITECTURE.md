# Arquitectura de Layer

Layer es un reproductor musical multiplataforma en Rust (`edition = 2021`) construido alrededor de un único motor `mpv` persistente y una interfaz inmediata en `eframe 0.29` / `egui`.

## Componentes principales

- **`src/lib.rs`**: Utilidades compartidas (`home`, `music_dir`, `conf_dir`, `cache_dir`), resolución portable de herramientas (`tool_path`, `tool_command`, `ensure_portable_bin_on_path`), descarga inteligente de YouTube (`yt_download_smart`) y respaldo de enlaces de Spotify mediante oEmbed cuando `spotdl` no está instalado.
- **`src/bin/layer.rs`**: Ciclo de vida principal, configuración del renderizador (`Glow` en Linux, `Wgpu` / DirectX en Windows), carga de estado, catálogo y coordinación de ventanas.
- **`src/bin/layer/engine.rs`**: Subproceso único `mpv` controlado por IPC (Unix domain socket en Linux, Named Pipe `\\.\pipe\layer-player-mpv` en Windows). Clasifica errores de proveedor (`Blocked` vs `Unavailable`) y envía `quit` + `kill()`/`wait()` al salir.
- **`src/bin/layer/queue.rs` y `src/bin/layer/mixer.rs`**: Cola unificada mixta (pistas locales y enlaces de YouTube) con identificadores estables por entrada (`ids: Vec<u64>`), mezcla reversible (`original`), prioridad FIFO (`enqueue(..., true)`) e inserción inmediata (`insert_now`).
- **`src/bin/layer/preload.rs`**: Precarga adaptativa en segundo plano y preparación prioritaria para reproducción inmediata (`Preloader`), con caché temporal en `cache_dir()/preload` separada de la biblioteca musical.
- **`src/bin/layer/updater.rs`**: Actualizador integrado contra GitHub Releases con verificación SHA-256 en Rust puro, protección Zip-Slip, soporte `Update` / `Full` y respeto a gestores de paquetes (`pacman` / rutas de sistema).
- **`src/bin/layer/aur.rs`, `home.rs`, `discovery.rs`, `queue_view.rs`, `stage.rs`**: Interfaz gráfica de biblioteca, búsqueda local/en línea, cola y reproducción.
- **`src/bin/layer/video.rs`, `video_controller.rs`, `lyrics.rs`, `lyrics_online.rs`, `artwork.rs`, `artists.rs`**: Reproducción de video, letras sincronizadas (LRCLIB), carátulas y normalización de artistas.
