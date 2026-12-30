# Contribuir a Layer

## Flujo compartido

- Windows y Linux comparten la base Rust de escritorio. Android se mantiene como proyecto separado hasta integrar su fuente de forma revisada y autorizada.
- `main` es la referencia pública; no hacer cambios directos ni forzar pushes.
- Coordinar el punto de partida de la tarea con la rama de integración vigente: [integration/colaborador-20261229](https://github.com/Ranijuan/Layer/tree/integration/colaborador-20261229). Contiene trabajo todavía no integrado en `main`.
- Cada desarrollador crea una rama por corrección o función (`fix/...`, `feature/...`, `docs/...`). Subir únicamente los cambios de la tarea y abrir un Pull Request hacia la base acordada. Revisar diferencias, colisiones y CI antes de integrar.
- Si ya tienes cambios locales, revísalos con `git status` y preserva el trabajo antes de cambiar de rama. No usar `reset --hard`, `clean` ni force-push para sincronizar.
- No subir claves de firma, tokens, datos personales, música, caches, artefactos de compilación ni material que no tengas derecho a compartir.
- Prioridad: corregir errores y comprobar regresiones antes de añadir funciones.

## Ejemplo para un clon nuevo

```sh
git clone https://github.com/Ranijuan/Layer.git
cd Layer
git switch -c fix/mi-tarea origin/integration/colaborador-20261229
# Editar y probar, luego revisar git diff y git status.
# Sustituye ruta/al/archivo por los archivos concretos de la tarea.
git add ruta/al/archivo
git commit -m "fix: describe la corrección"
git push -u origin fix/mi-tarea
```

Después de subir el commit revisado, abre un PR en [GitHub](https://github.com/Ranijuan/Layer/pulls). El ejemplo de push requiere haber creado el commit de tu tarea; no hace falta enviar ZIP por chat.

## Verificación local

```sh
cargo test --offline
cargo build --release --bin layer
./scripts/test-layer-specialized.sh
```

Los módulos `home`, `navigation` y `stage` dibujan Inicio, navegación y reproducción. `discovery` muestra resultados y `online` gestiona búsquedas y metadatos. `engine` mantiene un proceso mpv y `mixer` controla la cola mixta. `queue_view` ofrece controles de cola y alineación. `playlist_import` carga listas y `imports` permite revisar las versiones antes de guardarlas. `offline_save` guarda los archivos elegidos.

El código de la interfaz y del reproductor está en `src/bin/layer.rs` y `src/bin/layer/`. El módulo `ui` contiene la interfaz; `artists` y `artist_views`, la agrupación y vistas de artistas; `artwork`, las imágenes; `library_views`, las filas y playlists; `downloads`, el buscador y las descargas; `lyrics`, las letras; `queue` y `playback`, la cola y el estado de MPV; `video`, `video_source` y `video_controller`, la visualización y el origen del video. `src/lib.rs` reúne funciones compartidas para biblioteca y descargas.

Las pruebas especializadas son locales por defecto. Para validar también los videos que ya estén en `~/.cache/layer/videos`, ejecuta `LAYER_TEST_CACHED_VIDEOS=1 ./scripts/test-layer-specialized.sh`.

## Criterios de revisión

- Describir el problema, el cambio, las pruebas y lo que aún no se verificó.
- Separar resultados de CI, pruebas de laboratorio y equipos físicos.
- No publicar nuevas descargas ni actualizar la versión sin validación y autorización.
