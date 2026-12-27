# Cola unificada e Instant Play

La cola mixta (local y en línea) reside en `src/bin/layer/queue.rs` y su transporte en `src/bin/layer/mixer.rs`.

## Identificadores estables por entrada

- Cada elemento de `Queue` tiene un identificador único `u64` en `ids: Vec<u64>` paralelo a `tracks: Vec<Item>`.
- Esto permite distinguir canciones repetidas cuando el usuario selecciona una ocurrencia concreta o alterna el modo aleatorio (`original: Option<Vec<(u64, Item)>>`).
- `remove_at`, `swap_at` y `set_tracks` mantienen `tracks` e `ids` sincronizados.

## Acciones de reproducción

| Acción | Comportamiento |
| --- | --- |
| **Reproducir ahora** (`play_now` / botón de reproducción en `discovery.rs`) | Usa `insert_now` para insertar la pista en `next_index()` sin borrar `original` ni reiniciar `priority`. Si es en línea y no está en caché mientras suena otra pista, la prepara en `Preloader` manteniendo el audio actual y muestra `Preparando…`. |
| **Reproducir siguiente** (`enqueue(item, true)` / menú `⋯`) | Inserta en `next_index() + priority` respetando orden FIFO entre varias pistas priorizadas. |
| **Añadir a la cola** (`enqueue(item, false)` / botón `+`) | Añade al final de la cola sin alterar la reproducción actual. |

## Casos especiales cubiertos

- Si una solicitud *Reproducir ahora* falla al prepararse, la reproducción actual continúa y la cola no se modifica.
- Si el usuario pulsa varias veces *Reproducir ahora*, `Preloader` incrementa `generation` y descarta los resultados obsoletos de solicitudes previas.
- Si el reproductor está pausado, detenido, en modo sin conexión o la pista ya está en caché / copia local, la transición se realiza de inmediato.
