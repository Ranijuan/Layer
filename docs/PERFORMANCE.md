# Rendimiento y métricas

Solo se registran mediciones obtenidas directamente en este equipo y en la VM de pruebas (`docs/PRUEBAS-WINDOWS.md`).

## Compilación y binario (Arch Linux `x86_64`)

| Métrica | Valor observado | Notas |
| --- | ---: | --- |
| Binario release (`target/release/layer`, sin strip) | `20 MiB` | Compilado con `cargo build --locked --release --bin layer` (rustc `1.100.1`) |
| Tiempo de compilación release | `28.51 s` | Incluye `eframe 0.29`, `image 0.25`, `serde_json 1` (sin `chrono`) |
| Suite de pruebas unitarias (`cargo test --offline`) | `~4.2 s` | 6 pruebas en `lib` + 72 pruebas en `bin layer` (8 ignoradas de red/lab) |
| Advertencias de compilación | `0` | Eliminada dependencia sin uso `chrono` y warnings en `preload.rs` |

## Referencias previas en Windows 10 VM (`docs/PRUEBAS-WINDOWS.md`)

| Métrica | Valor observado | Entorno |
| --- | ---: | --- |
| Tamaño del ZIP portable E5 (`Layer-Windows-x64-E5-prueba.zip`) | `263.323.895 B` (~251 MiB) | 176 entradas, CRC verificado |
| Memoria observada de `mpv.exe` | `59.008` – `70.732 KiB` | Windows 10 `19045.2965`, 4 núcleos, 7.93 GiB RAM |
| Arranque de `yt-dlp` autónomo vs extraído (`_internal`) | `12.77 s` vs `1.83`–`7.09 s` | Observaciones individuales en VM bajo carga |
| Carga de 1.000 muestras locales (W04/W05) | `0.44 s` en tercera pasada sin cambios | 4 trabajadores, con validación `ffprobe` |
| Reconocimiento de 1.000 MP3 existentes (Arch) | `0.033 s` | Excluye red y decodificación |

## Pendientes de medición

- RAM/CPU en reposo y durante reproducción en sesión gráfica activa de Hyprland/Wayland (la ejecución dentro de un shell headless sin `WAYLAND_DISPLAY`/`DISPLAY` termina al abrir ventana).
- Latencia de transición con y sin `Layer Preload` sobre red real en Windows 10 y Windows 11 limpio.
- Uso de GPU y sesiones prolongadas.
