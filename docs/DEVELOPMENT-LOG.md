# Registro de desarrollo (`integration/v0.5`)

## 2026-12-22

- **M0 / M1 (Auditoría VM Windows):**
  - Se inspeccionó la VM `win10` (`192.168.122.238`, `DESKTOP-UEJRNTT`) vía `virsh send-key`, capturas y servidor HTTP local temporal.
  - Se confirmó que no había árbol fuente `.rs` en la VM; solo binarios compilados (`Desktop\layer.exe` de E5/E6 y `Desktop\Layer-test\Layer-windows-x64\layer.exe` de v0.4.0) y datos de prueba en `Layer-E5` / `Layer-E6`.
  - Documentado en `docs/AUDIT-WINDOWS.md`.
- **M2 (Respaldo y sincronización):**
  - Se guardó respaldo de los cambios locales previos en `/home/ranijuan/proyectos/respaldos/layer-pre-integration-20261222.patch`.
  - Se creó la rama `integration/v0.5` y se confirmó el commit `b559c7a` con los 15 archivos modificados de E5/E6 y `docs/AUDIT-WINDOWS.md` / `docs/PRUEBAS-WINDOWS.md`.
- **M3 (Estabilización de arquitectura):**
  - Commit `d12c277`: eliminada dependencia sin uso `chrono`, reemplazadas rutas dependientes de `CARGO_MANIFEST_DIR` en `video_controller.rs` y `layer.rs` por `layer::cache_dir()`, y envío de `quit` a `mpv` antes de cerrar.
- **M4 (Portabilidad Windows):**
  - Commit `dd2a292`: añadida `ensure_portable_bin_on_path()` en `src/lib.rs` (invocada en `main()`), respaldo `open.spotify.com/oembed` + `yt_download_smart` cuando `spotdl` no está presente, estructura `licenses/`, `versions.json` y `LEEME.txt` en `release-windows.yml`.
- **M5 / M6 (Instant Play y Preload):**
  - Commit `4a26922`: identificadores estables `ids: Vec<u64>` e `insert_now` en `queue.rs`, nuevo módulo `src/bin/layer/preload.rs` (modos `Off`/`Light`/`Smart`/`Full`, caché temporal en `cache_dir()/preload`, validación de `expire=`, cancelación por generación y `AtomicBool`), integración en `mixer.rs`, `online.rs`, `discovery.rs` (botón `+` y reproducción inmediata) y selector de modo en `queue_view.rs`.
- **M7 (Layer Updater):**
  - Commit `66668ad`: nuevo módulo `src/bin/layer/updater.rs` con SHA-256 en Rust puro, comparación semver sin pre-lanzamientos, protección Zip-Slip, validación de dominios oficiales de GitHub, detección de `pacman` / rutas de sistema en Linux, y UI discreta en `aur.rs`.
- **M10 / M11 / M12 (Pruebas, endurecimiento, CI/CD y documentación):**
  - Commit `201c63b`: licencia MIT añadida y `Cargo.lock` actualizado.
  - `src/bin/layer/preload.rs`: `request_instant` pasa `cache_audio = false` para evitar bloquear hasta 45 s antes de iniciar reproducción inmediata.
  - `src/bin/layer/updater.rs`: `expected_sha256` obligatorio (fail-closed), soporte `SHA256SUMS-linux` y prueba `missing_or_malformed_checksum_is_not_accepted`. Bloqueos pendientes de firma independiente, validación ZIP/symlink y reversión transaccional documentados en `docs/UPDATER.md`.
  - `./scripts/test-layer-specialized.sh`: 6 + 72 pruebas aprobadas, 0 fallidas, 0 advertencias.
  - Workflows actualizados: `.github/workflows/release-windows.yml` (paquetes `Full`, `Update`, `manifest.json`, `SHA256SUMS`) y nuevo `.github/workflows/release-linux.yml`.
