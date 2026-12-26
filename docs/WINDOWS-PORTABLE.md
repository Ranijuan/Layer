# Layer Portable para Windows

El paquete `Layer-Windows-x64.zip` está diseñado para ejecutarse sin instalar Rust, Python, Git, mpv, FFmpeg ni yt-dlp, y sin permisos de administrador.

## Estructura del paquete

```text
Layer-Windows-x64/
├── layer.exe
├── bin/
│   ├── mpv.exe
│   ├── ffmpeg.exe
│   ├── ffprobe.exe
│   ├── yt-dlp.exe
│   ├── _internal/
│   ├── deno.exe
│   ├── vulkan-1.dll
│   └── DLLs acompañantes de mpv
├── licenses/
│   ├── FONT-LICENSE.txt
│   ├── Deno-LICENSE.md
│   └── VulkanRT-License.txt
├── versions.json
├── LEEME.txt
└── README.md
```

## Resolución de rutas y portabilidad

- Al iniciar `main()`, `layer::ensure_portable_bin_on_path()` antepone `<exe_dir>/bin` a `PATH`, permitiendo que `layer.exe`, `mpv.exe` y `yt-dlp.exe` encuentren `deno.exe`, `ffmpeg.exe` y `vulkan-1.dll` independientemente del directorio de trabajo inicial.
- Las rutas de usuario (`%LOCALAPPDATA%\Layer`, `%LOCALAPPDATA%\Layer\cache`, `%USERPROFILE%\Music\Layer`) se mantienen separadas del directorio de la aplicación para permitir actualizaciones seguras sin pérdida de datos.
- Enlace estático de CRT (`+crt-static` en `.cargo/config.toml` para MSVC) para evitar dependencias externas de `VCRUNTIME140.dll`.
