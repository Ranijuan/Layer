# Layer

Layer reproduce música local y en línea. La interfaz usa Rust y egui. MPV reproduce el audio, LRCLIB aporta las letras y yt-dlp permite buscar música en YouTube y guardarla cuando lo solicitas.

## Novedades en 0.5.1

- **Reproducir ahora:** la canción actual sigue sonando mientras se prepara la elegida.
- **Precarga** de la siguiente canción en línea.
- **Actualizador integrado** valida versiones, plataforma, rutas y SHA-256; restaura respaldos si una actualización falla.
- **Guardar** rechaza MP3 vacíos o dañados y conserva el archivo anterior.
- Arreglos al cerrar MPV, al abrir Layer con otro MPV activo y en el orden de «A continuación».
- El guion de Windows admite rutas con tildes, apóstrofos y corchetes.

Lista completa en el [Changelog](CHANGELOG.md).

## Descargas e instalación

| Plataforma | Descarga | Notas |
| --- | --- | --- |
| **Arch Linux (x86_64)** | [`Layer-Linux-x86_64.tar.gz`](https://github.com/Ranijuan/Layer/releases/download/v0.5.1/Layer-Linux-x86_64.tar.gz) | Requiere `mpv`, `ffmpeg`, `yt-dlp` y `curl` |
| **Ubuntu 24.04 LTS (amd64)** | [Descargar RC3 .deb](https://github.com/Ranijuan/Layer/releases/download/colaborador-rc3-20261230/layer_0.5.1.rc3-1noble1_amd64.deb) | Experimental; CI y pruebas nativas en VM Ubuntu 24.04 |
| **Linux RC3 (x86_64)** | [Descargar tar.gz](https://github.com/Ranijuan/Layer/releases/download/colaborador-rc3-20261230/Layer-Linux-x86_64-RC3.tar.gz) | Linux x86_64, glibc ≥ 2.39; experimental |
| **Windows 10 / 11 (x64)** | [`Layer-Windows-x64.zip`](https://github.com/Ranijuan/Layer/releases/download/v0.5.1/Layer-Windows-x64.zip) | Portable, experimental |

### Linux RC3: compatibilidad general (tar.gz)

El paquete genérico contiene el mismo ejecutable x86_64 que el `.deb` RC3 de Ubuntu. Está orientado a distribuciones GNU/Linux de 64 bits que usan **glibc 2.39 o superior** (además de un entorno gráfico compatible y las herramientas del reproductor). Se verificó ese ejecutable en Arch Linux y Ubuntu 24.04; otras distribuciones, como Fedora, Debian y Linux Mint, son candidatas si cumplen los requisitos, pero todavía no se han validado en ellas.

Antes de descargar, comprueba la arquitectura y la versión de glibc:

```sh
uname -m
getconf GNU_LIBC_VERSION
```

La primera línea debe indicar `x86_64` y la segunda `glibc 2.39` o una versión posterior. No es un binario para ARM, 32 bits ni sistemas basados únicamente en musl (como Alpine). Si tu distribución tiene una glibc anterior, no la reemplaces manualmente: utiliza una distribución compatible o espera una compilación para tu sistema.

Instala `mpv`, `ffmpeg`, `yt-dlp`, `curl` y `xdg-utils` mediante el gestor de paquetes de tu distribución. Descarga [el tar.gz RC3](https://github.com/Ranijuan/Layer/releases/download/colaborador-rc3-20261230/Layer-Linux-x86_64-RC3.tar.gz) y su [SHA256SUMS](https://github.com/Ranijuan/Layer/releases/download/colaborador-rc3-20261230/SHA256SUMS). Desde la carpeta de descarga:

```sh
sha256sum --check --ignore-missing SHA256SUMS && tar -xzf Layer-Linux-x86_64-RC3.tar.gz
cd Layer-Linux-x86_64
./layer
```

En Ubuntu 24.04 usa preferentemente el `.deb`, que deja las dependencias a cargo de APT.

### Arch Linux: instalar como paquete (recomendado)

```sh
sudo pacman -S --needed base-devel git
git clone https://github.com/Ranijuan/Layer
cd Layer/packaging/aur
makepkg -si
```

Compila Layer e instala las dependencias. Para quitarlo: `sudo pacman -R layer`.

Layer todavía no está en AUR ni en los repositorios de Arch, así que `yay -S layer` y `pacman -S layer` no lo instalan.

### Arch Linux: binario 0.5.1

```sh
sudo pacman -S --needed mpv ffmpeg yt-dlp curl
tar -xzf Layer-Linux-x86_64.tar.gz
./Layer-Linux-x86_64/layer
```

### Arch Linux: portable antiguo sin dependencias

[`Layer-0.3.0-linux-x86_64.tar.xz`](https://github.com/Ranijuan/Layer/releases/download/v0.3.0/Layer-0.3.0-linux-x86_64.tar.xz) incluye todas las herramientas, pero no trae las novedades. Extrae la carpeta `Layer` y abre `Layer`.

<details>
<summary>Compilar desde código fuente en Arch Linux (<code>./install.sh</code>)</summary>

Necesitas Rust/Cargo, MPV, FFmpeg, yt-dlp y curl. Instálalos con el gestor de paquetes que prefieras; el instalador de Layer no ejecuta `sudo` ni modifica servicios del sistema.

Desde la carpeta del proyecto:

```sh
./install.sh
```

El instalador compila `layer` y lo instala como `~/.local/bin/layer`. También crea un lanzador en `~/.local/share/applications/layer.desktop` y respalda los archivos existentes antes de sustituirlos. Para usar otra ubicación absoluta, define `LAYER_INSTALL_PREFIX` antes de ejecutarlo.

La biblioteca predeterminada es `~/Music/Layer`; se puede seleccionar otra con `LAYER_MUSIC_DIR`. Actualmente se indexan archivos MP3 del directorio principal. Los videos descargados se guardan en `~/.cache/layer/videos`.

</details>

### Ubuntu 24.04 LTS (candidato RC3)

1. [**Descargar Layer para Ubuntu (.deb, 40 MB)**](https://github.com/Ranijuan/Layer/releases/download/colaborador-rc3-20261230/layer_0.5.1.rc3-1noble1_amd64.deb).
2. En Archivos, abre la carpeta donde lo descargaste y elige **Abrir en una terminal**. Pega esta única línea (verifica el archivo y APT resuelve las dependencias):

```sh
echo 'e81ae4f4db943a73b29480e7c694e7d486241101a741649678cd22f5dab66c34  layer_0.5.1.rc3-1noble1_amd64.deb' | sha256sum -c - && sudo apt install ./layer_0.5.1.rc3-1noble1_amd64.deb
```

3. Abre **Layer** desde el menú de aplicaciones. No necesitas Rust, Cargo ni instalar dependencias manualmente. APT puede pedir conexión y tu contraseña de administrador.

[Notas, código y hashes del prelanzamiento](https://github.com/Ranijuan/Layer/releases/tag/colaborador-rc3-20261230). Solo Ubuntu 24.04 LTS amd64. Para desinstalar: `sudo apt remove layer`. Para actualizar, instala un nuevo .deb verificado, nunca el tarball de Arch.

**Estado de pruebas (30 de diciembre de 2026):** RC3 se compiló en Ubuntu 24.04 y pasó las [pruebas automatizadas de CI](https://github.com/Ranijuan/Layer/actions/runs/52683776617). También se verificó el mismo `.deb` instalado en una máquina virtual Ubuntu 24.04 con GNOME Wayland, sin ejecutar Layer como administrador:

- Inicio desde el menú, reproducción local de tonos de prueba, pausa, reanudación y anterior/siguiente con un único proceso MPV.
- Salto de posición mediante IPC de MPV; el control visual de seek aún requiere validación específica.
- Reintento tras un error de red simulado (HTTP 429) con audio de prueba, sin perder la cola.
- Pantalla completa y retorno a la ventana a 1280 × 800, escala 100 %; cierre limpio y reapertura.
- Desinstalación y reinstalación por APT: ocho archivos del perfil sintético conservaron sus hashes.

Pendientes: probar el resolvedor en línea real, escala fraccional, audio físico y compatibilidad en equipos reales. El borrado de archivos de la biblioteca sigue deshabilitado mientras se valida la papelera. RC3 está disponible para pruebas, no es una versión estable.

El [RC2 anterior](https://github.com/Ranijuan/Layer/releases/tag/ubuntu-rc2-20261229) es el candidato anterior. Los prelanzamientos no sustituyen la versión estable.

### Windows 10 / 11 (Portable experimental)

El paquete publicado de 0.5.1 es anterior a RC3. La compilación más reciente de Windows está en laboratorio; todavía no hay una nueva descarga firmada ni validación nativa completa.

1. Ve a la [release v0.5.1](https://github.com/Ranijuan/Layer/releases/tag/v0.5.1) y descarga **`Layer-Windows-x64.zip`**.
2. Descomprime toda la carpeta.
3. Haz doble clic en **`layer.exe`**.

No necesitas instalar `mpv`, `ffmpeg` ni `yt-dlp` por separado: el paquete portable ya los incluye en `bin/` (`curl.exe` viene integrado en Windows 10/11).

La biblioteca predeterminada es `%USERPROFILE%\Music\Layer`; se puede cambiar definiendo `LAYER_MUSIC_DIR`.

Si algo falla, revisa `layer-log.txt` junto a `layer.exe`.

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

## Desarrollo

```sh
cargo test --offline
cargo build --release --bin layer
./scripts/test-layer-specialized.sh
```

Los módulos `home`, `navigation` y `stage` dibujan Inicio, navegación y reproducción. `discovery` muestra resultados y `online` gestiona búsquedas y metadatos. `engine` mantiene un proceso mpv y `mixer` controla la cola mixta. `queue_view` ofrece controles de cola y alineación. `playlist_import` carga listas y `imports` permite revisar las versiones antes de guardarlas. `offline_save` guarda los archivos elegidos.

El código de la interfaz y del reproductor está en `src/bin/layer.rs` y `src/bin/layer/`. El módulo `ui` contiene la interfaz; `artists` y `artist_views`, la agrupación y vistas de artistas; `artwork`, las imágenes; `library_views`, las filas y playlists; `downloads`, el buscador y las descargas; `lyrics`, las letras; `queue` y `playback`, la cola y el estado de MPV; `video`, `video_source` y `video_controller`, la visualización y el origen del video. `src/lib.rs` reúne funciones compartidas para biblioteca y descargas.

Las pruebas especializadas son locales por defecto. Para validar también los videos que ya estén en `~/.cache/layer/videos`, ejecuta `LAYER_TEST_CACHED_VIDEOS=1 ./scripts/test-layer-specialized.sh`.

## Precarga y actualizaciones

- **Precarga en línea:** Desde **Cola**, el botón **Precarga** permite alternar entre *Desactivado*, *Ligero*, *Inteligente* (predeterminado) y *Completo*. Prepara la siguiente canción en línea en segundo plano en una caché temporal independiente de tu biblioteca.
- **Actualizaciones integradas (experimental):** El botón de versión en la barra inferior abre **Actualizaciones de Layer**, que consulta GitHub Releases, exige y verifica sumas SHA-256, conserva tus datos y cola, y respeta instalaciones administradas por gestores de paquetes (`pacman` / rutas de sistema). La comprobación automática está desactivada por defecto.

## Documentación técnica

[Índice de documentación](docs/README.md) · [Hoja de ruta](docs/ROADMAP.md)

- [Auditoría VM Windows](docs/AUDIT-WINDOWS.md) · [Pruebas Windows E5/E6](docs/PRUEBAS-WINDOWS.md)
- [Arquitectura](docs/ARCHITECTURE.md) · [Dependencias](docs/DEPENDENCIES.md) · [Windows portable](docs/WINDOWS-PORTABLE.md)
- [Cola e Instant Play](docs/QUEUE.md) · [Precarga](docs/PRELOAD.md) · [Actualizador](docs/UPDATER.md)
- [Rendimiento](docs/PERFORMANCE.md) · [Informe de pruebas](docs/TEST-REPORT.md) · [Registro de desarrollo](docs/DEVELOPMENT-LOG.md) · [Changelog](CHANGELOG.md)

## Créditos

Layer es un proyecto de [Ranijuan](https://github.com/Ranijuan). Codex ayudó a implementar y probar el reproductor. Claude y Gemini aportaron ideas y revisaron el diseño de la interfaz, la cola mixta y la sincronización de las letras.

## Licencia

El código del proyecto usa la licencia [MIT](LICENSE). Las fuentes Inter incluidas tienen su propia licencia en `assets/fonts/LICENSE.txt`.
