# Dependencias de Layer

## Dependencias Rust (`Cargo.toml`)

| Crate | Versión | Uso |
| --- | --- | --- |
| `eframe` | `0.29` | Ventana e interfaz gráfica `egui` (`wgpu` en Windows, `glow` en Linux) |
| `image` | `0.25` | Decodificación de carátulas (`jpeg`, `png`, sin `default-features`) |
| `serde_json` | `1` | Persistencia de cola, estado, IPC de `mpv`, GitHub API y manifiestos |
| `wgpu` | `22` *(solo Windows)* | Backend DirectX 12 / DirectX 11 para compatibilidad sin OpenGL |

Se eliminó `chrono` por no tener uso real en el código, reduciendo dependencias y advertencias de compilación.

## Herramientas externas en tiempo de ejecución

| Herramienta | Uso en Layer | Distribución portable Windows (`bin/`) |
| --- | --- | --- |
| `mpv` | Motor único de reproducción de audio e IPC | `mpv.exe` + DLLs acompañantes + `vulkan-1.dll` (LunarG `1.4.370.0`) |
| `ffmpeg` / `ffprobe` | Extracción de portadas, validación de descargas y decodificación de video | `ffmpeg.exe`, `ffprobe.exe` (BtbN Win64 GPL) |
| `yt-dlp` | Búsqueda, resolución de streams y descargas de YouTube | Distribución descomprimida `yt-dlp_win.zip` (`yt-dlp.exe` + `_internal/`) |
| `deno` | Runtime JavaScript requerido por `yt-dlp` (EJS) | `deno.exe` (`v2.9.9`, licencia MIT en `licenses/Deno-LICENSE.md`) |
| `curl` | Consultas HTTP a LRCLIB, Deezer, Spotify oEmbed y GitHub Releases | Integrado en Windows 10/11 (`curl.exe`) y estándar en Linux |
| `spotdl` *(opcional)* | Descarga directa de Spotify si el usuario lo tiene instalado | **No empaquetado**: si falta, Layer usa Spotify oEmbed + `yt-dlp` |
