# Changelog

## [Unreleased] — rama `integration/v0.5`

### Añadido
- **Layer Instant Play:** Reproducir ahora en resultados en línea y locales inserta la pista inmediatamente después de la actual (`insert_now`) sin destruir el orden aleatorio ni las prioridades pendientes, manteniendo el audio actual mientras se prepara la pista en línea.
- **Layer Preload (`src/bin/layer/preload.rs`):** Precarga adaptativa con modos Desactivado, Ligero, Inteligente (predeterminado) y Completo, caché temporal aislada (`cache_dir()/preload`), expiración de URLs y cancelación de solicitudes obsoletas.
- **Layer Updater (`src/bin/layer/updater.rs`):** Actualizador integrado contra GitHub Releases con verificación SHA-256, protección Zip-Slip, soporte `Update`/`Full`, respaldo `.bak` y protección para instalaciones gestionadas por paquetes (`pacman` / rutas de sistema).
- Identificadores estables por entrada (`ids: Vec<u64>`) en la cola unificada (`queue.rs`).
- Botón `+` en resultados en línea (`discovery.rs`) para añadir al final de la cola y botón de modo de precarga en `queue_view.rs`.
- Respaldo automático mediante Spotify oEmbed + `yt-dlp` cuando `spotdl` no está instalado.
- `ensure_portable_bin_on_path()` para resolver `bin/` relativamente al ejecutable desde cualquier directorio de inicio.
- Flujo `.github/workflows/release-linux.yml` y generación de paquetes `Update`, `versions.json`, `licenses/`, `manifest.json` y `SHA256SUMS` en `.github/workflows/release-windows.yml`.
- Documentación técnica en `docs/` (`AUDIT-WINDOWS.md`, `ARCHITECTURE.md`, `DEPENDENCIES.md`, `WINDOWS-PORTABLE.md`, `UPDATER.md`, `PRELOAD.md`, `QUEUE.md`, `PERFORMANCE.md`, `TEST-REPORT.md`, `DEVELOPMENT-LOG.md`).

### Corregido
- Rutas de caché de videos y auditoría de letras que dependían de `CARGO_MANIFEST_DIR` en Linux; ahora usan `layer::cache_dir()`.
- Cierre ordenado de `mpv` enviando `quit` antes de terminar el proceso hijo.
- Sincronización de todos los cambios E5/E6 de Windows (manejo de `vulkan-1.dll`, `cplayer`, `deno`, descargas aisladas en `.layer-partial`, retención de texturas `wgpu`, marcas de portada `_audio_only_v2` y clasificación de bloqueos de YouTube).

### Eliminado
- Dependencia sin uso `chrono` en `Cargo.toml`.
