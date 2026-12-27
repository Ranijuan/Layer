# Cierre de Layer 0.5.1

Actualizado: 2026-12-27

## Publicación

- Release: https://github.com/Ranijuan/Layer/releases/tag/v0.5.1
- Tag `v0.5.1` apunta a `6d4514c`.
- Linux y Windows publicaron el paquete completo, incremental y checksums. Workflows de release: Linux `52173089521`, Windows `52173089524`; ambos terminaron en verde.
- PR #4 actualizó el PKGBUILD a `0.5.1`, con SHA-256 del código fuente `5ccaebbad0e767f74b4bb06025373ff23a4826cf6fdc9daeb2af1869157db836`. `makepkg --printsrcinfo` pasó. PR integrado como `5898186`.
- CI del PR #4 pasó en Linux y Windows: `52174729356`, `52174734820`.

## Verificación Windows 10

- Se descargó el ZIP oficial 0.5.0 y su SHA-256 coincidió con el digest publicado. Layer 0.5.0 abrió.
- La interfaz detectó 0.5.1 y ofreció el paquete incremental. Se inició la descarga, pero QEMU fue terminado por el OOM killer del anfitrión antes de verificar el resultado. El registro del kernel muestra 6.1 GB RSS para QEMU y errores de escritura de zram.
- Tras bajar temporalmente la memoria de la VM a 4 GB, Windows volvió a arrancar. La interacción posterior fue inestable y no se confirmó la aplicación del update. La memoria persistente quedó restaurada a 8 GB; la VM quedó encendida sobre el disco diferencial de prueba.

## Límites

- No declarar validada la actualización completa 0.5.0 → 0.5.1 en Windows 10.
- Windows 11 y Windows físico no se probaron.
- CI Windows y empaquetado sí pasaron; no sustituyen la prueba manual completa.
- Se conservaron los archivos locales sin seguimiento y no se incluyeron copias `.bak`.
