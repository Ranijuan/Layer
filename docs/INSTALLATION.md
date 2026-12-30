# Instalación y descargas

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
