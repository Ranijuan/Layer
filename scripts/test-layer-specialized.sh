#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."

# Las pruebas no necesitan conexión ni modifican la biblioteca musical.
cargo test --offline --bin layer
cargo test --offline --lib

if [[ ${LAYER_TEST_CACHED_VIDEOS:-0} == 1 ]]; then
    command -v ffprobe >/dev/null
    command -v ffmpeg >/dev/null
    shopt -s nullglob
    videos=("$HOME"/.cache/layer/videos/*.mp4)
    if (( ${#videos[@]} == 0 )); then
        printf '%s\n' 'No hay videos guardados para comprobar.'
    fi
    for video in "${videos[@]}"; do
        printf 'Comprobando %s\n' "$video"
        ffprobe -v error -select_streams v:0 -show_entries stream=codec_type -of csv=p=0 "$video" | grep -qx video
        ffmpeg -v error -i "$video" -frames:v 1 -f null -
    done
fi
printf '%s\n' 'Pruebas completadas.'
