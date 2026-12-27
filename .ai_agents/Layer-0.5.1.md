# Cierre de Layer 0.5.1

Actualizado: 2026-12-27

## Publicación y GitHub

- Release: https://github.com/Ranijuan/Layer/releases/tag/v0.5.1
- Tag `v0.5.1` apunta a `6d4514c`.
- Main quedó en `72e5267` después de PR #4 (PKGBUILD), PR #5 (registro oculto) y PR #6 (estado final y `.SRCINFO`).
- Los workflows de release Linux/Windows y los CI de PR #4, #5 y #6 pasaron.
- Se publicaron paquetes completos e incrementales de Linux y Windows con checksums.

## Prueba completa en Windows 10

- El ZIP oficial 0.5.0 descargado coincidió con el SHA-256 publicado.
- Layer 0.5.0 abrió y detectó 0.5.1 como actualización incremental.
- La descarga se verificó; al elegir reiniciar y aplicar, Layer volvió a abrir en `v0.5.1`.
- `layer-log.txt` registró `Layer 0.5.1 iniciando`; PowerShell confirmó `layer` activo.
- Una ejecución anterior cayó porque el anfitrión agotó memoria y mató QEMU. Al reiniciar la VM aislada con 4 GB, la actualización completa pasó. La memoria configurada se restauró a 8 GB y la VM quedó encendida.

## Archivos y límites

- Informe detallado: `docs/RELEASE-0.5.1-STATUS.md`.
- `.SRCINFO` de `packaging/aur/` se generó desde el PKGBUILD y quedó en GitHub.
- AUR pausado por Juanes; Layer no está publicado allí.
- Windows 11 no se probó.
- Paquetes/capturas viejos y planes internos se movieron a `~/.config/_papelera/Layer-0.5.0-generados-20261227` sin borrarlos. Archivos locales de otros proyectos se conservaron fuera de GitHub.
