# Changelog

## [0.5.1] — 2026-12-27

### Corregido
- Guardar valida el MP3 generado y rechaza un archivo vacío o dañado sin reemplazar el anterior; las listas se escriben de forma atómica y conservan su contenido si falla el guardado.
- SHA-256 procesa los paquetes por bloques y rechaza sumas duplicadas o contradictorias.
- El actualizador ignora ZIP de Windows en Linux y no usa un paquete incremental si la versión mínima es inválida. Valida rutas y restaura respaldos cuando falla una copia.
- En Windows, Layer cierra mpv antes de actualizar y reinicia; el guion PowerShell usa BOM UTF-8 y admite tildes, apóstrofos y corchetes.
- El candado libre permite abrir Layer aunque haya un mpv independiente activo. «Reproducir ahora» conserva la prioridad FIFO de «A continuación».
- Los paquetes Windows fijan y verifican FFmpeg, mpv y sus herramientas; incluyen las licencias y referencias de origen.

## [0.5.0]

### Añadido
- **Layer Instant Play** mantiene el audio actual mientras prepara la pista elegida en línea y la inserta después de la canción actual.
- **Layer Preload (`src/bin/layer/preload.rs`):** Precarga adaptativa con modos Desactivado, Ligero, Inteligente (predeterminado) y Completo, caché temporal aislada (`cache_dir()/preload`), expiración de URLs y cancelación de solicitudes obsoletas.
- **Layer Updater** permite buscar actualizaciones en GitHub Releases. Verifica la suma SHA-256, admite paquetes completos e incrementales y respeta las instalaciones gestionadas por el sistema. La actualización completa y la recuperación en caso de fallo siguen pendientes de validación.
- Identificadores estables por entrada (`ids: Vec<u64>`) en la cola unificada (`queue.rs`).
- Botón `+` en resultados en línea (`discovery.rs`) para añadir al final de la cola y botón de modo de precarga en `queue_view.rs`.
- Respaldo automático mediante Spotify oEmbed + `yt-dlp` cuando `spotdl` no está instalado.
- `ensure_portable_bin_on_path()` para resolver `bin/` relativamente al ejecutable desde cualquier directorio de inicio.
- Flujo `.github/workflows/release-linux.yml` y generación de paquetes `Update`, `versions.json`, `licenses/`, `manifest.json` y `SHA256SUMS` en `.github/workflows/release-windows.yml`.
- Documentación técnica en `docs/` (`AUDIT-WINDOWS.md`, `ARCHITECTURE.md`, `DEPENDENCIES.md`, `WINDOWS-PORTABLE.md`, `UPDATER.md`, `PRELOAD.md`, `QUEUE.md`, `PERFORMANCE.md`, `TEST-REPORT.md`, `DEVELOPMENT-LOG.md`).

### Corregido
- Guardar comprueba con FFprobe el audio nuevo y el existente. Si el MP3 está vacío o dañado, muestra un error y conserva el archivo previo.
- El actualizador descarta el paquete incremental si la versión mínima es inválida. Rechaza sumas duplicadas o contradictorias y evita elegir el ZIP de Windows en Linux.
- Al actualizar, Layer guarda la sesión, cierra su mpv y libera el candado antes de reiniciar. El guion de PowerShell usa UTF-8 con BOM y admite rutas con tildes, apóstrofos y corchetes.
- Un canal de mpv ocupado ya no impide abrir Layer cuando el candado está libre. En Windows, el mpv lanzado por Layer queda ligado a la vida de la aplicación.
- «Reproducir ahora» conserva el orden de «A continuación», incluso con mezcla.
- Rutas de caché de videos y auditoría de letras que dependían de `CARGO_MANIFEST_DIR` en Linux; ahora usan `layer::cache_dir()`.
- Cierre ordenado de `mpv` enviando `quit` antes de terminar el proceso hijo.
- Sincronización de todos los cambios E5/E6 de Windows (manejo de `vulkan-1.dll`, `cplayer`, `deno`, descargas aisladas en `.layer-partial`, retención de texturas `wgpu`, marcas de portada `_audio_only_v2` y clasificación de bloqueos de YouTube).

### Eliminado
- Dependencia sin uso `chrono` en `Cargo.toml`.
