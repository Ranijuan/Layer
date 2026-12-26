# Informe de pruebas

**Fecha:** 2026-12-22  
**Rama:** `integration/v0.5`

## 1. Pruebas automatizadas ejecutadas en Arch Linux

Comando ejecutado: `./scripts/test-layer-specialized.sh` (`cargo test --offline --bin layer` y `cargo test --offline --lib`)

- **`src/lib.rs`:** `6` aprobadas, `0` fallidas (incluye `portable_path_handles_spaces_and_unicode`).
- **`src/bin/layer.rs`:** `72` aprobadas, `0` fallidas, `8` ignoradas (pruebas de red/laboratorio aislado).
- **Nuevas pruebas verificadas:**
  - `queue::tests::insert_now_preserves_queue_and_shuffle_order`
  - `preload::tests::extract_expire_parses_youtube_timestamp`
  - `preload::tests::cache_eviction_respects_limit_and_protects_playing`
  - `preload::tests::stale_generation_never_triggers_instant_ready`
  - `updater::tests::sha256_matches_nist_vectors`
  - `updater::tests::semver_comparison_rejects_prereleases`
  - `updater::tests::archive_entry_blocks_zip_slip`
  - `updater::tests::trusted_urls_only_allow_official_github`
  - `updater::tests::missing_or_malformed_checksum_is_not_accepted`
- **Compilación release:** `cargo build --locked --release --bin layer` finalizado con código `0` y sin advertencias (`28.51 s`, `20 MiB`).

## 2. Auditoría real en VM Windows 10

Ejecutada sobre la VM `win10` (`DESKTOP-UEJRNTT`, Windows 10 Home `10.0.19045`, 4 núcleos, 7.93 GiB RAM) mediante puente HTTP local (`192.168.122.1:18888`) y `virsh`.

- Se verificó la ausencia global de `rustc`, `cargo`, `git`, `mpv`, `ffmpeg`, `ffprobe`, `yt-dlp`, `deno`, `node`, `curl`, `spotdl`, `vcruntime140.dll`, `vcruntime140_1.dll`, `msvcp140.dll` y `vulkan-1.dll`.
- Se verificaron versiones y SHA-256 de los binarios en `Desktop\bin\` y `Desktop\Layer-test\Layer-windows-x64\bin\`.
- Detalle completo en [`docs/AUDIT-WINDOWS.md`](AUDIT-WINDOWS.md) y evidencias previas E5/E6 en [`docs/PRUEBAS-WINDOWS.md`](PRUEBAS-WINDOWS.md).

## 3. Pruebas pendientes (no declaradas como aprobadas)

- Compilar y probar el nuevo ZIP generado por GitHub Actions (`integration/v0.5`) en una segunda VM Windows 10 limpia y en Windows 11.
- Pruebas gráficas interactivas de extremo a extremo de `Layer Instant Play`, `Layer Preload` y `Layer Updater` con red real en Hyprland/Wayland y Windows.
- Pruebas de corte de red / falta de espacio en disco / actualización real descargada desde GitHub Releases.
- Resolver los bloqueos de seguridad y recuperación del actualizador detallados en [`docs/UPDATER.md`](UPDATER.md) antes de publicar una versión estable.
