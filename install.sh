#!/usr/bin/env bash
set -euo pipefail

# Instala Layer para el usuario actual; no modifica pacman, MPV ni servicios.
cd -- "$(dirname -- "${BASH_SOURCE[0]}")"
prefix=${LAYER_INSTALL_PREFIX:-"$HOME/.local"}
case "$prefix" in
    /*) ;;
    *) printf '%s\n' 'LAYER_INSTALL_PREFIX debe ser una ruta absoluta.' >&2; exit 1 ;;
esac
case "$prefix" in
    *'"'*|*'%'*|*'\'*|*$'\n'*) printf '%s\n' 'La ruta de instalación contiene caracteres no admitidos.' >&2; exit 1 ;;
esac

missing=0
for tool in cargo mpv ffmpeg ffprobe yt-dlp curl; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        printf 'Falta: %s\n' "$tool" >&2
        missing=1
    fi
done
if (( missing )); then
    printf '%s\n' 'Instala las herramientas faltantes y vuelve a ejecutar el instalador.' >&2
    exit 1
fi

if [[ ${LAYER_CARGO_OFFLINE:-0} == 1 ]]; then
    cargo build --release --offline --bin teto-player
else
    cargo build --release --locked --bin teto-player
fi

mkdir -p -- "$prefix/bin" "$prefix/share/applications"
binary="$prefix/bin/layer"
desktop="$prefix/share/applications/layer.desktop"
stamp=$(date +%Y%m%d-%H%M%S)
for file in "$binary" "$desktop"; do
    if [[ -e $file ]]; then
        backup="$file.$stamp.bak"
        if [[ -e $backup ]]; then
            printf 'Ya existe el respaldo %s; vuelve a intentarlo.\n' "$backup" >&2
            exit 1
        fi
        cp -p -- "$file" "$backup"
        printf 'Respaldo: %s\n' "$backup"
    fi
done

temp_binary="$prefix/bin/.layer-$$.tmp"
temp_desktop="$prefix/share/applications/.layer-$$.tmp"
install -m 755 target/release/teto-player "$temp_binary"
printf '%s\n' '[Desktop Entry]' 'Type=Application' 'Name=Layer' \
    'GenericName=Reproductor de música' 'Comment=Reproductor de música local' \
    "Exec=\"$binary\"" 'Icon=multimedia-audio-player' 'Terminal=false' \
    'Categories=AudioVideo;Audio;Player;' 'StartupWMClass=layer' > "$temp_desktop"
mv -- "$temp_binary" "$binary"
mv -- "$temp_desktop" "$desktop"
printf 'Layer instalado: %s\n' "$binary"
