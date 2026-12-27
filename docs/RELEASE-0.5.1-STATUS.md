# Layer 0.5.1 — resultado de publicación y pruebas

Actualizado: 2026-12-27

## Publicación

- Release: https://github.com/Ranijuan/Layer/releases/tag/v0.5.1
- Tag `v0.5.1` apunta a `6d4514c`.
- Se publicaron paquetes Linux y Windows, completos e incrementales, con sus checksums.
- Workflows de release: Linux `52173089521` y Windows `52173089524`; ambos terminaron en verde.
- PKGBUILD actualizado a `0.5.1` en main mediante PR #4 (`5898186`).
- Registro oculto del proyecto integrado en `.ai_agents/Layer-0.5.1.md` mediante PR #5 (`865b7db`).

## Pruebas

| Prueba | Resultado |
| --- | --- |
| `cargo test --locked --lib --bin layer` local | 7 pruebas de biblioteca y 84 del binario aprobadas; 8 ignoradas; 0 fallidas. |
| `cargo fmt --all --check` y `git diff --check` | Aprobados. |
| `cargo clippy --locked --all-targets` y build release local | Código 0; Clippy dejó avisos de estilo. |
| CI Linux/Windows en PR #4 | Aprobado en runs `52174729356` y `52174734820`. |
| CI Linux/Windows en PR #5 | Aprobado en runs `52185783986` y `52185789882`. |
| Empaquetado de release Linux/Windows | Aprobado en los workflows indicados arriba. |

## Actualización manual de Windows 10

1. Se descargó el ZIP oficial 0.5.0 y el SHA-256 coincidió con el digest publicado: `5ae792628b59372c1893dfe04eda73fe882b6d6558e174d0a5e3b910f7fd6363`.
2. Layer 0.5.0 abrió y detectó la 0.5.1 como paquete incremental.
3. La descarga terminó y la interfaz indicó que la actualización estaba verificada y lista.
4. Se pulsó **Reiniciar y aplicar actualización**. Layer volvió a abrir mostrando `v0.5.1`.
5. `layer-log.txt` añadió `Layer 0.5.1 iniciando`; PowerShell confirmó el proceso `layer` activo.

La primera prueba se interrumpió porque el anfitrión mató QEMU por falta de memoria. Se reinició la VM aislada con 4 GB y la actualización completa pasó. Windows 11 no se probó. La VM de prueba quedó encendida; su memoria configurada se devolverá a 8 GB antes de cerrar esta tarea.

## Archivos locales conservados

Se revisaron los archivos sin seguimiento. Solo los documentos finales y metadatos de empaquetado de Layer se proponen para GitHub. Se conservaron fuera del repo planes internos, capturas y datos de prueba, scripts de otros proyectos, paquetes 0.5.0 y archivos personales. Los artefactos viejos de compilación se trasladaron a la papelera del usuario, sin borrarlos.

## AUR

La publicación en el AUR queda pausada por decisión de Juanes. El PKGBUILD está actualizado en GitHub; el paquete `layer` todavía no está publicado en el AUR.
