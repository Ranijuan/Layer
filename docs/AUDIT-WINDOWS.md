# Auditoría de la máquina virtual Windows (`win10`)

**Fecha de auditoría:** 2026-12-22  
**VM inspeccionada:** `win10` (libvirt `qemu:///system`, IP `192.168.122.238`)  
**Host / Usuario:** `DESKTOP-UEJRNTT` / `Layer`  
**Sistema operativo:** Microsoft Windows 10 Home, versión `10.0.19045` (Compilación `19045.2965`, 64 bits)  
**Hardware virtual:** AMD Ryzen 5 7520U (4 núcleos / 4 procesadores lógicos), 7.93 GiB RAM, Adaptador de pantalla básico de Microsoft (`10.0.19041.3636`)

---

## 1. Versiones y binarios encontrados en la VM

| Ubicación | Versión / Origen | Tamaño | Fecha | SHA-256 |
| --- | --- | ---: | --- | --- |
| `Desktop\layer.exe` | Layer `0.4.0` (compilación local E5/E6) | 16.620.544 B | 2026-12-21 18:19:48 | `812CA50C0854B14F56BC945C190C2F2345C3E00EE9BD964B92F03EA981DEB170` |
| `Desktop\Layer-test\Layer-windows-x64\layer.exe` | Layer `0.4.0` (ZIP extraído de GitHub Release) | 8.692.224 B | 2026-12-21 19:28:10 | `7199342DF348B2547DC13E6A1FE3091CB1AAEBD85C3F5EBECED9575621FDA3E8` |

No existe árbol de código fuente Rust (`.rs` / `.git`) ni toolchain de compilación dentro de la VM. La VM se utilizó exclusivamente para ejecutar binarios compilados en Arch Linux (`x86_64-pc-windows-gnu` / GitHub Actions) y validar el paquete portable.

---

## 2. Herramientas, dependencias y DLLs

### Herramientas en `PATH` del sistema
- **Ausentes en `PATH`:** `rustc`, `cargo`, `git`, `py`, `mpv`, `ffmpeg`, `ffprobe`, `yt-dlp`, `deno`, `node`, `curl`, `spotdl`.
- `python` / `python3` apuntan únicamente al alias de Microsoft Store (`WindowsApps\python.exe`), no a un intérprete instalado.

### Herramientas portables incluidas en `Desktop\bin\` y `Desktop\Layer-test\Layer-windows-x64\bin\`

| Archivo | Versión | Tamaño | SHA-256 |
| --- | --- | ---: | --- |
| `mpv.exe` | `mpv v0.42.0-269-gafd386480` (`libplacebo v7.414.0`) | 123.271.680 B | `96339A3869BDBAEB4DDE87BD38BADA73DFDD7AC36A9B8B3139A27D947E5DC1F0` |
| `ffmpeg.exe` | `N-130505-g065ec55e1d-20261221` (gcc 16.2.0) | 173.309.440 B | `F999023120000978A0C51B39EF9A52B13E3B85D539010D7BD18B42DECECA4545` |
| `ffprobe.exe` | `N-130505-g065ec55e1d-20261221` (gcc 16.2.0) | 173.091.328 B | `27615941242415B56BB1F7503D2AA6F1B82AD0B4EFB42FC81BEE62EDBA7FF2ED` |
| `yt-dlp.exe` | `2026.12.12` | 23.676.803 B | `4ECF269CF8D492DF9A1E5C8B52658A2B531BB18CB7739045229707FA3D8C76B6` |
| `deno.exe` | `2.9.9` (`x86_64-pc-windows-msvc`, v8 `15.8.62.23`) | 101.419.296 B | `0C4AF03C7512CD49FB3133539A75D4DF13359EA4DC60FBF0029C8303EC061B88` |
| `vulkan-1.dll` | LunarG VulkanRT `1.4.370.0` (Apache 2.0 / MIT) | 1.657.784 B | `9498883131FF5CF0519700BDCDA52713C917B2355CC277AF8FADE5FD2FE45969` |
| `d3dcompiler_43.dll` | Direct3D Compiler | 4.481.992 B | — |

### Estado de DLLs en `C:\Windows\System32\`
- `vcruntime140.dll`: **Ausente** (`False`) -> mitigado mediante `.cargo/config.toml` (`+crt-static` para `x86_64-pc-windows-msvc` o compilación GNU).
- `vcruntime140_1.dll`: **Ausente** (`False`).
- `msvcp140.dll`: **Ausente** (`False`).
- `vulkan-1.dll`: **Ausente** (`False`) -> **crítico**: `mpv.exe` falla con `0xC0000135` (`STATUS_DLL_NOT_FOUND`) si no se incluye `vulkan-1.dll` en `bin/`.
- `d3d12.dll`, `d3d11.dll`, `opengl32.dll`: **Presentes** (`True`).

---

## 3. Configuración, backend gráfico y comunicación con `mpv`

- **Backend gráfico:** `eframe 0.29` con `wgpu 22` (DirectX 12 / DirectX 11 en Windows mediante `features = ["wgpu"]` en `Cargo.toml`).
- **Rutas de datos en Windows:**
  - Configuración y estado: `%LOCALAPPDATA%\Layer\` (`aur-preferencias.json`, `layer-biblioteca.json`, `layer-cola-actual.json`, `layer-estado.json`, `playlists\`).
  - Caché: `%LOCALAPPDATA%\Layer\cache\` (`covers\`, `videos\`, `artistas.json`).
  - Biblioteca por defecto: `%USERPROFILE%\Music\Layer` (sobreescribible con `LAYER_MUSIC_DIR`).
  - Log: `layer-log.txt` junto al ejecutable.
- **Comunicación IPC con `mpv`:**
  - En Windows utiliza Named Pipe `\\.\pipe\layer-player-mpv` (y `\\.\pipe\layer-test-<pid>` en tests).
  - Se inicia `mpv.exe` con `--player-operation-mode=cplayer --vo=null --force-window=no --no-config --no-terminal --no-video --idle=yes --no-audio-display` y `CREATE_NO_WINDOW` (`0x0800_0000`).
  - `yt-dlp.exe` recibe `--encoding utf-8` en Windows para preservar tildes y caracteres Unicode/CJK.

---

## 4. Problemas resueltos en la fase E5/E6 y diferencias respecto a `origin/main` (`84e1450`)

1. **`vulkan-1.dll` ausente (`W01`):** `mpv.exe` fallaba en Windows limpio; resuelto empaquetando `vulkan-1.dll` de LunarG en `bin/` con su licencia y verificación SHA-256.
2. **Proceso `mpv` abierto tras fin de audio (`W02`):** resuelto con `--player-operation-mode=cplayer --vo=null --force-window=no`.
3. **Demoras y HTTP 403 en `yt-dlp` (`W03`):** resuelto empaquetando `deno.exe` (2.9.9) y usando la distribución descomprimida `yt-dlp_win.zip` (`_internal/`) en lugar del ejecutable autoextraíble único.
4. **Descargas parciales y falsos 100 % (`W04`, `W05`):** resuelto aislando descargas en `.layer-partial` y validando códec/duración con `ffprobe`.
5. **Bloqueo/verificación de YouTube (`W07`):** `engine.rs` ahora clasifica errores de bloqueo (`Blocked`) vs pista no disponible (`Unavailable`) sin saltar toda la cola.
6. **Crash de textura `wgpu` (`W08`):** `aur.rs` retiene `frame_covers` hasta el siguiente cuadro para evitar destruir texturas `egui_texid_Managed` antes de `Queue::submit`.
7. **Falsos negativos de portadas (`W09`):** `thumb_none_path` migrado a `_audio_only_v2` para no cachear fallos de `ffmpeg` como ausencia de carátula.
8. **Dependencia de rutas del host de compilación en tests (`W10`):** `queue.rs` usa `current_exe()` en lugar de `CARGO_MANIFEST_DIR`.

### Diferencias entre VM Windows, Linux local y GitHub (`84e1450`)
- **GitHub (`origin/main` @ `84e1450`):** No contiene aún los 15 archivos modificados localmente (E5/E6: `engine.rs`, `mixer.rs`, `queue.rs`, `queue_view.rs`, `catalog.rs`, `aur.rs`, `artwork.rs`, `downloads.rs`, `home.rs`, `discovery.rs`, `online.rs`, `mixed_tests.rs`, `layer.rs`, `lib.rs`, `.github/workflows/release-windows.yml`).
- **VM Windows:** Contiene artefactos de prueba en `C:\Users\Layer\Layer-E5`, `C:\Users\Layer\Layer-E6` y `Desktop\Layer-test`. En `Desktop\Layer-test\Layer-windows-x64\LEEME-WINDOWS.txt` aún figuraba el nombre antiguo `ALARMA-TETO` / `TETO_MUSIC_DIR` (corregido en `087f2aa` y en `Desktop\LEEME-WINDOWS.txt`).
- **Errores o pendientes detectados:**
  - Falta un `versions.json` y carpeta `licenses/` estructurada en el paquete portable de Windows.
  - En `LocalAppData\Layer\cache\videos\` quedó un archivo temporal huérfano `original-f542babf1febc67e.1716.1797895884.saving.mp4` (110,8 MB).
  - No existe aún: **Layer Instant Play** integrado con precarga, **Layer Preload**, ni **Layer Updater**.
  - En `Cargo.toml` hay un warning de dependencia sin uso (`chrono = "0.4"`).
