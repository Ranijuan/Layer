# Layer Updater

Implementado en `src/bin/layer/updater.rs` utilizando GitHub Releases (`Ranijuan/Layer`) como fuente oficial.

## Funcionamiento

1. **Consulta discreta:** Comprueba `releases/latest` (ignorando borradores y pre-lanzamientos). La comprobación automática está desactivada por defecto (`auto_check = false`).
2. **Selección de paquete:** Lee `manifest.json` de la release para comprobar `min_compatible_version`:
   - Si la versión instalada es compatible, descarga el paquete incremental (`Layer-Windows-x64-Update.zip` o `Layer-Linux-x86_64-Update.tar.gz`).
   - En caso contrario, descarga el paquete completo (`Layer-Windows-x64.zip` o `Layer-Linux-x86_64.tar.gz`).
3. **Origen e integridad:**
   - Solo acepta URLs de `https://github.com/Ranijuan/Layer/`, `https://objects.githubusercontent.com/` y `https://release-assets.githubusercontent.com/`.
   - Exige un hash SHA-256 del paquete antes de descargarlo: `SHA256SUMS` en Windows o `SHA256SUMS-linux` en Linux. Si falta el archivo, la entrada o la descarga falla, rechaza la actualización.
   - Comprueba la integridad del archivo descargado frente a esa suma.
   - `is_safe_archive_entry` se usa en la ruta Linux para comprobar nombres de entradas del tar; la ruta Windows todavía no valida las entradas del ZIP antes de extraer.
4. **Aplicación actual (experimental):**
   - **Windows:** Genera un script auxiliar en `%TEMP%` que espera el cierre de `layer.exe`, respalda `layer.exe` a `layer.exe.bak`, aplica los archivos y relanza `layer.exe`.
   - **Linux:** Detecta instalaciones administradas por gestores de paquetes (`pacman -Qo` o `/usr/`, `/opt/`, `/snap/`) y bloquea la sobrescritura automática. En instalaciones portables de usuario, respalda el binario a `.bak` y realiza un reemplazo atómico (`fs::rename`).
   - La descarga no interrumpe la reproducción actual y el reinicio requiere pulsar el botón.

## Bloqueos antes de publicar el actualizador como seguro

- **Autenticidad:** `SHA256SUMS` proviene de la misma release que el paquete. No existe una firma verificada con una clave fijada en la aplicación; HTTPS y la URL restringida no constituyen por sí solos una verificación independiente del publicador.
- **Windows:** el script auxiliar usa `Expand-Archive` y copia archivos sin validar todas las rutas, tipos ni hashes de cada componente. Interpola rutas en cadenas de PowerShell y solo guarda `layer.exe.bak`; no hay restauración transaccional de `bin/`.
- **Linux:** comprobar los nombres con `tar -tf` no descarta enlaces simbólicos o duros que apunten fuera del destino. El paquete Full solo reemplaza el ejecutable, no sus dependencias. No hay reversión automática si el nuevo ejecutable no arranca.
- **Distribución:** el flujo Linux todavía está sin versionar en la copia local y no se ha ejecutado en GitHub Actions. El flujo Windows modificado también está sin publicar. No se han probado actualizaciones reales en la VM.
- **Interfaz:** todavía no muestra progreso de bytes descargados ni conserva la opción de comprobación automática entre sesiones.

Por estos bloqueos, no etiquetar una release que dependa del actualizador integrado como estable. La corrección de SHA-256 evita aceptar un paquete sin suma, pero no resuelve los demás puntos.
