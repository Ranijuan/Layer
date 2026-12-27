//! Actualizador integrado para Windows y Linux usando GitHub Releases.
//! Verifica integridad SHA-256, origen confiable, rutas seguras y respeta gestores de paquetes.
use super::*;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

const REPO_API_LATEST: &str = "https://api.github.com/repos/Ranijuan/Layer/releases/latest";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageKind {
    Update,
    Full,
}

#[derive(Clone, Debug)]
pub struct ReleaseInfo {
    pub version: String,
    pub notes: String,
    pub asset_name: String,
    pub asset_url: String,
    pub expected_sha256: String,
    pub kind: PackageKind,
}

#[derive(Clone, Debug)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(ReleaseInfo),
    Downloading,
    ReadyToRestart(String),
    PackageManaged(String),
    Error(String),
}

enum WorkerMsg {
    Checked(Result<Option<ReleaseInfo>, String>),
    Staged(Result<StagedUpdate, String>),
}

#[derive(Clone, Debug)]
struct StagedUpdate {
    version: String,
    archive_path: PathBuf,
    kind: PackageKind,
}

pub struct Updater {
    pub open: bool,
    pub auto_check: bool,
    pub state: UpdateState,
    cancel: Option<Arc<AtomicBool>>,
    tx: mpsc::Sender<WorkerMsg>,
    rx: mpsc::Receiver<WorkerMsg>,
    staged: Option<StagedUpdate>,
}

impl Default for Updater {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            open: false,
            auto_check: false, // Inicialmente desactivada por requisito de seguridad.
            state: UpdateState::Idle,
            cancel: None,
            tx,
            rx,
            staged: None,
        }
    }
}

pub fn installed_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn stable_version(s: &str) -> Option<(u64, u64, u64)> {
    fn component(part: &str) -> Option<u64> {
        if !part.bytes().all(|b| b.is_ascii_digit()) || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        part.parse().ok()
    }
    let mut parts = s.strip_prefix('v').unwrap_or(s).split('.');
    let version = (component(parts.next()?)?, component(parts.next()?)?, component(parts.next()?)?);
    parts.next().is_none().then_some(version)
}

pub fn semver_gt(candidate: &str, current: &str) -> bool {
    stable_version(candidate)
        .zip(stable_version(current))
        .is_some_and(|(a, b)| a > b)
}

/// Protege frente a Zip-Slip y rutas absolutas o peligrosas.
pub fn is_safe_archive_entry(name: &str) -> bool {
    if name.is_empty() || name.contains('\0') || name.starts_with('/') || name.starts_with('\\') {
        return false;
    }
    let bytes = name.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        return false;
    }
    !name
        .split(['/', '\\'])
        .any(|seg| seg == ".." || seg.is_empty() && name.contains(".."))
}

pub fn is_trusted_download_url(url: &str) -> bool {
    url.starts_with("https://github.com/Ranijuan/Layer/")
        || url.starts_with("https://objects.githubusercontent.com/")
        || url.starts_with("https://release-assets.githubusercontent.com/")
}

pub fn is_package_managed(exe: &Path) -> bool {
    #[cfg(windows)]
    {
        let _ = exe;
        false
    }
    #[cfg(not(windows))]
    {
        let s = exe.to_string_lossy();
        if s.starts_with("/usr/") || s.starts_with("/opt/") || s.starts_with("/snap/") {
            return true;
        }
        std::process::Command::new("pacman")
            .arg("-Qo")
            .arg(exe)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|st| st.success())
    }
}

/// Implementación ligera de SHA-256 (FIPS 180-4) para verificar integridad sin dependencias externas.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, val) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(val);
        }
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    Ok(sha256_hex(&buf))
}

fn select_asset(assets: &[Value], current_ver: &str, min_compat: Option<&str>) -> Option<(String, String, PackageKind)> {
    let (update_name, full_name) = if cfg!(windows) {
        ("Layer-Windows-x64-Update.zip", "Layer-Windows-x64.zip")
    } else {
        ("Layer-Linux-x86_64-Update.tar.gz", "Layer-Linux-x86_64.tar.gz")
    };
    let can_incremental = min_compat
        .and_then(stable_version)
        .zip(stable_version(current_ver))
        .is_some_and(|(min, current)| min <= current);
    if can_incremental {
        if let Some(a) = assets.iter().find(|a| a["name"].as_str() == Some(update_name)) {
            if let Some(url) = a["browser_download_url"].as_str() {
                if is_trusted_download_url(url) {
                    return Some((update_name.into(), url.into(), PackageKind::Update));
                }
            }
        }
    }
    let legacy = cfg!(windows).then_some("Layer-windows-x64.zip");
    for candidate in std::iter::once(full_name).chain(legacy) {
        if let Some(a) = assets.iter().find(|a| a["name"].as_str() == Some(candidate)) {
            if let Some(url) = a["browser_download_url"].as_str() {
                if is_trusted_download_url(url) {
                    return Some((candidate.into(), url.into(), PackageKind::Full));
                }
            }
        }
    }
    None
}

fn parse_sha256_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    let mut found = None;
    for line in sums_text.trim_start_matches('\u{feff}').lines().filter(|s| !s.trim().is_empty()) {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?;
        if name.strip_prefix('*').unwrap_or(name) != asset_name {
            continue;
        }
        if found.is_some() || parts.next().is_some() || hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        found = Some(hash.to_ascii_lowercase());
    }
    found
}

#[cfg(any(windows, test))]
fn windows_update_script(exe: &Path, archive: &Path, pid: u32) -> String {
    // Windows PowerShell 5.1 necesita el BOM para reconocer UTF-8.
    let literal = |path: &Path| path.to_string_lossy().replace('\'', "''");
    let exe = literal(exe);
    let archive = literal(archive);
    let bom = '\u{feff}';
    format!(
        r#"{bom}$ErrorActionPreference = 'Stop'
$exe = '{exe}'
$zip = '{archive}'
$old = Get-Process -Id {pid} -ErrorAction SilentlyContinue
if ($old -and !$old.WaitForExit(15000)) {{ throw 'Layer sigue abierto.' }}
$appDir = [IO.Path]::GetDirectoryName($exe)
$stage = [IO.Path]::Combine([IO.Path]::GetTempPath(), [guid]::NewGuid().ToString('N'))
Expand-Archive -LiteralPath $zip -DestinationPath $stage
$src = Get-ChildItem -LiteralPath $stage -Directory | Select-Object -First 1
$from = if ($src -and (Test-Path -LiteralPath (Join-Path $src.FullName 'layer.exe'))) {{ $src.FullName }} else {{ $stage }}
if (!(Test-Path -LiteralPath (Join-Path $from 'layer.exe') -PathType Leaf)) {{ throw 'Falta layer.exe.' }}
Copy-Item -LiteralPath $exe -Destination ($exe + '.bak') -Force
Get-ChildItem -LiteralPath $from -Force | ForEach-Object {{
    Copy-Item -LiteralPath $_.FullName -Destination $appDir -Recurse -Force
}}
# PowerShell 5.1 puede interpretar los corchetes de la ruta como comodines.
$start = [Diagnostics.ProcessStartInfo]::new($exe)
$start.WorkingDirectory = $appDir
$start.UseShellExecute = $false
$null = [Diagnostics.Process]::Start($start)
"#
    )
}

impl Updater {
    pub fn check_now(&mut self) {
        if let Ok(exe) = std::env::current_exe() {
            if is_package_managed(&exe) {
                self.state = UpdateState::PackageManaged(
                    "Layer está administrado por el gestor de paquetes del sistema. Actualízalo con pacman o tu gestor.".into(),
                );
                return;
            }
        }
        self.state = UpdateState::Checking;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = fetch_latest_release();
            let _ = tx.send(WorkerMsg::Checked(res));
        });
    }

    pub fn download(&mut self, info: ReleaseInfo) {
        if !is_trusted_download_url(&info.asset_url) {
            self.state = UpdateState::Error("Origen de descarga no confiable.".into());
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        self.state = UpdateState::Downloading;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = download_and_verify(&info, &cancel);
            let _ = tx.send(WorkerMsg::Staged(res));
        });
    }

    pub fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::Checked(Ok(Some(info))) => self.state = UpdateState::Available(info),
                WorkerMsg::Checked(Ok(None)) => self.state = UpdateState::UpToDate,
                WorkerMsg::Checked(Err(e)) => self.state = UpdateState::Error(e),
                WorkerMsg::Staged(Ok(staged)) => {
                    let ver = staged.version.clone();
                    self.staged = Some(staged);
                    self.state = UpdateState::ReadyToRestart(ver);
                }
                WorkerMsg::Staged(Err(e)) => self.state = UpdateState::Error(e),
            }
        }
    }

    fn prepare_restart(&mut self) -> Result<Command, String> {
        let Some(staged) = self.staged.take() else {
            return Err("No hay actualización preparada.".into());
        };
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        if is_package_managed(&exe) {
            return Err("Instalación administrada por el gestor de paquetes.".into());
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let script = std::env::temp_dir().join(format!("layer-update-{}.ps1", std::process::id()));
            let ps = windows_update_script(&exe, &staged.archive_path, std::process::id());
            fs::write(&script, ps).map_err(|e| e.to_string())?;
            let _ = staged.kind;
            let mut command = Command::new("powershell.exe");
            command
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(&script);
            Ok(command)
        }
        #[cfg(not(windows))]
        {
            let app_dir = exe.parent().ok_or("Directorio inválido")?;
            let stage_dir = std::env::temp_dir().join(format!("layer-stage-{}", std::process::id()));
            let _ = fs::remove_dir_all(&stage_dir);
            fs::create_dir_all(&stage_dir).map_err(|e| e.to_string())?;
            let list_out = std::process::Command::new("tar")
                .arg("-tf")
                .arg(&staged.archive_path)
                .output()
                .map_err(|e| e.to_string())?;
            if !list_out.status.success() {
                return Err("Archivo de actualización corrupto.".into());
            }
            for line in String::from_utf8_lossy(&list_out.stdout).lines() {
                if !is_safe_archive_entry(line) {
                    return Err(format!("Ruta insegura en el paquete: {line}"));
                }
            }
            let extract = std::process::Command::new("tar")
                .arg("-xzf")
                .arg(&staged.archive_path)
                .arg("-C")
                .arg(&stage_dir)
                .status()
                .map_err(|e| e.to_string())?;
            if !extract.success() {
                return Err("No se pudo extraer la actualización.".into());
            }
            let candidate = [
                stage_dir.join("layer"),
                stage_dir.join("Layer"),
                stage_dir.join("Layer-Linux-x86_64/layer"),
            ]
            .into_iter()
            .find(|p| p.is_file())
            .ok_or("El paquete no contiene el ejecutable layer.")?;
            let backup = exe.with_extension("bak");
            let _ = fs::copy(&exe, &backup);
            let tmp_bin = app_dir.join(format!(".layer.new.{}", std::process::id()));
            fs::copy(&candidate, &tmp_bin).map_err(|e| e.to_string())?;
            fs::rename(&tmp_bin, &exe).map_err(|e| e.to_string())?;
            let _ = staged.kind;
            Ok(Command::new(exe))
        }
    }
}

impl Player {
    pub(super) fn updater_window(&mut self, ctx: &egui::Context) {
        if !self.updater.open {
            return;
        }
        let mut open = self.updater.open;
        egui::Window::new("Actualizaciones de Layer")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.)
            .show(ctx, |ui| {
                ui.label(format!("Versión instalada: v{}", installed_version()));
                ui.checkbox(
                    &mut self.updater.auto_check,
                    "Comprobar actualizaciones automáticamente (solo aviso)",
                );
                ui.separator();
                match self.updater.state.clone() {
                    UpdateState::Idle | UpdateState::UpToDate => {
                        if matches!(self.updater.state, UpdateState::UpToDate) {
                            ui.label("Layer ya está en la última versión estable.");
                        }
                        if ui.button("Buscar actualizaciones").clicked() {
                            self.updater.check_now();
                        }
                    }
                    UpdateState::Checking => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Consultando GitHub Releases…");
                        });
                    }
                    UpdateState::Available(info) => {
                        let kind = match info.kind {
                            PackageKind::Update => "Paquete incremental (Update)",
                            PackageKind::Full => "Paquete completo (Full)",
                        };
                        ui.label(format!("Nueva versión disponible: v{} · {kind}", info.version));
                        if !info.notes.is_empty() {
                            egui::ScrollArea::vertical().max_height(140.).show(ui, |ui| {
                                ui.label(&info.notes);
                            });
                        }
                        if ui.button("Descargar en segundo plano").clicked() {
                            self.updater.download(info);
                        }
                    }
                    UpdateState::Downloading => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Descargando y verificando integridad SHA-256…");
                        });
                    }
                    UpdateState::ReadyToRestart(ver) => {
                        ui.label(format!(
                            "Actualización v{ver} verificada y lista. Tus datos y cola se conservarán."
                        ));
                        if ui.button("Reiniciar y aplicar actualización").clicked() {
                            match self.updater.prepare_restart() {
                                Ok(command) => {
                                    self.restart = Some(command);
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                                Err(err) => self.updater.state = UpdateState::Error(err),
                            }
                        }
                    }
                    UpdateState::PackageManaged(msg) | UpdateState::Error(msg) => {
                        ui.label(msg);
                        if ui.button("Reintentar").clicked() {
                            self.updater.check_now();
                        }
                    }
                }
            });
        self.updater.open = open;
    }
}

fn fetch_latest_release() -> Result<Option<ReleaseInfo>, String> {
    let out = layer::output_with_timeout(
        layer::tool_command("curl").args([
            "-fsSL",
            "--max-time",
            "10",
            "-H",
            "User-Agent: Layer-Updater",
            REPO_API_LATEST,
        ]),
        std::time::Duration::from_secs(12),
    )
    .map_err(|e| format!("Error de red: {e}"))?;
    if !out.status.success() {
        return Err("No se pudo consultar GitHub Releases.".into());
    }
    let json: Value =
        serde_json::from_slice(&out.stdout).map_err(|_| "Respuesta inválida de GitHub.".to_string())?;
    if json["prerelease"].as_bool().unwrap_or(false) || json["draft"].as_bool().unwrap_or(false) {
        return Ok(None);
    }
    let tag = json["tag_name"].as_str().unwrap_or("");
    let version = tag.trim_start_matches('v').to_string();
    if !semver_gt(&version, installed_version()) {
        return Ok(None);
    }
    let assets = json["assets"].as_array().ok_or("Sin archivos en la release.")?;
    let mut min_compat: Option<String> = None;
    let sums_name = if cfg!(windows) { "SHA256SUMS" } else { "SHA256SUMS-linux" };
    let sums_url = assets
        .iter()
        .find(|a| a["name"].as_str() == Some(sums_name))
        .and_then(|a| a["browser_download_url"].as_str())
        .filter(|u| is_trusted_download_url(u))
        .ok_or("La release no incluye sumas SHA-256 para esta plataforma.")?;
    let s_out = layer::output_with_timeout(
        layer::tool_command("curl").args(["-fsSL", "--max-time", "8", sums_url]),
        std::time::Duration::from_secs(10),
    )
    .map_err(|e| format!("No se pudieron descargar las sumas SHA-256: {e}"))?;
    if !s_out.status.success() {
        return Err("No se pudieron descargar las sumas SHA-256.".into());
    }
    let sums_text = String::from_utf8(s_out.stdout)
        .map_err(|_| "Las sumas SHA-256 no son texto válido.".to_string())?;
    if let Some(manifest_url) = assets
        .iter()
        .find(|a| a["name"].as_str() == Some("manifest.json"))
        .and_then(|a| a["browser_download_url"].as_str())
        .filter(|u| is_trusted_download_url(u))
    {
        if let Ok(m_out) = layer::output_with_timeout(
            layer::tool_command("curl").args(["-fsSL", "--max-time", "8", manifest_url]),
            std::time::Duration::from_secs(10),
        ) {
            if let Ok(m) = serde_json::from_slice::<Value>(&m_out.stdout) {
                min_compat = m["min_compatible_version"].as_str().map(String::from);
            }
        }
    }
    let (asset_name, asset_url, kind) =
        select_asset(assets, installed_version(), min_compat.as_deref())
            .ok_or("No hay paquete compatible para esta plataforma.")?;
    let expected_sha256 = parse_sha256_for_asset(&sums_text, &asset_name)
        .ok_or("El paquete no tiene una suma SHA-256 válida en la release.")?;
    let notes = json["body"].as_str().unwrap_or("").trim().to_string();
    Ok(Some(ReleaseInfo {
        version,
        notes,
        asset_name,
        asset_url,
        expected_sha256,
        kind,
    }))
}

fn download_and_verify(info: &ReleaseInfo, cancel: &AtomicBool) -> Result<StagedUpdate, String> {
    if cancel.load(Ordering::Acquire) {
        return Err("Descarga cancelada.".into());
    }
    let dir = layer::cache_dir().join("updates");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(&info.asset_name);
    let part = dir.join(format!("{}.part", info.asset_name));
    let out = layer::output_with_timeout(
        layer::tool_command("curl")
            .args(["-fsSL", "--max-time", "120", "-o"])
            .arg(&part)
            .arg(&info.asset_url),
        std::time::Duration::from_secs(125),
    )
    .map_err(|e| format!("Error descargando: {e}"))?;
    if !out.status.success() {
        let _ = fs::remove_file(&part);
        return Err("La descarga de la actualización falló.".into());
    }
    let actual = sha256_file(&part).map_err(|e| e.to_string())?;
    if actual != info.expected_sha256 {
        let _ = fs::remove_file(&part);
        return Err("Error de integridad SHA-256 en el paquete descargado.".into());
    }
    fs::rename(&part, &dest).map_err(|e| e.to_string())?;
    Ok(StagedUpdate {
        version: info.version.clone(),
        archive_path: dest,
        kind: info.kind.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powershell_preserves_unicode_apostrophes_and_brackets() {
        let exe = Path::new(r"C:\Música de O'Brien [prueba]\layer.exe");
        let zip = Path::new(r"C:\O'Brien\Actualización [1].zip");
        let script = windows_update_script(exe, zip, 42);
        assert!(script.as_bytes().starts_with(&[0xef, 0xbb, 0xbf]));
        assert!(script.contains(r"$exe = 'C:\Música de O''Brien [prueba]\layer.exe'"));
        assert!(script.contains(r"$zip = 'C:\O''Brien\Actualización [1].zip'"));
        assert!(script.contains("Expand-Archive -LiteralPath $zip"));
        assert!(script.contains("Copy-Item -LiteralPath $exe"));
        assert!(script.contains("[Diagnostics.ProcessStartInfo]::new($exe)"));
        assert!(script.contains("$start.WorkingDirectory = $appDir"));
        assert!(script.contains("$start.UseShellExecute = $false"));
        assert!(script.contains("[Diagnostics.Process]::Start($start)"));
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn semver_comparison_rejects_prereleases() {
        assert!(semver_gt("0.5.0", "0.4.0"));
        assert!(semver_gt("v1.0.0", "0.9.9"));
        assert!(!semver_gt("0.4.0", "0.4.0"));
        assert!(!semver_gt("0.5.0-rc1", "0.4.0"));
    }

    #[test]
    fn archive_entry_blocks_zip_slip() {
        assert!(is_safe_archive_entry("Layer-Windows-x64/layer.exe"));
        assert!(!is_safe_archive_entry("../evil.exe"));
        assert!(!is_safe_archive_entry("/etc/passwd"));
        assert!(!is_safe_archive_entry("C:\\Windows\\system32\\cmd.exe"));
        assert!(!is_safe_archive_entry("a/../../b"));
    }

    #[test]
    fn trusted_urls_only_allow_official_github() {
        assert!(is_trusted_download_url(
            "https://github.com/Ranijuan/Layer/releases/download/v0.5.0/Layer-Windows-x64.zip"
        ));
        assert!(!is_trusted_download_url("https://evil.example.com/Layer.zip"));
        assert!(!is_trusted_download_url("http://github.com/Ranijuan/Layer/x.zip"));
    }

    #[test]
    fn missing_or_malformed_checksum_is_not_accepted() {
        let name = "Layer-Windows-x64.zip";
        assert_eq!(parse_sha256_for_asset("", name), None);
        assert_eq!(parse_sha256_for_asset("abcd  Layer-Windows-x64.zip", name), None);
        assert_eq!(parse_sha256_for_asset(&format!("{}  other.zip", "a".repeat(64)), name), None);
        assert_eq!(parse_sha256_for_asset(&format!("{}  {name}", "a".repeat(64)), name), Some("a".repeat(64)));
    }

    #[test]
    fn conflicting_or_duplicate_checksums_are_rejected() {
        let name = "Layer-Windows-x64.zip";
        let first = format!("{}  {name}", "a".repeat(64));
        for second in ["b".repeat(64), "A".repeat(64), "bad".into()] {
            let sums = format!("{first}\r\n{second} *{name}\r\n");
            assert_eq!(parse_sha256_for_asset(&sums, name), None);
        }
        assert_eq!(parse_sha256_for_asset(&format!("{first} extra"), name), None);
    }

    #[test]
    fn windows_checksums_match_each_zip_with_crlf_and_binary_marker() {
        let full = "Layer-Windows-x64.zip";
        let update = "Layer-Windows-x64-Update.zip";
        let sums = format!("{}  {full}\r\n{} *{update}\r\n", "A".repeat(64), "B".repeat(64));
        assert_eq!(parse_sha256_for_asset(&sums, full), Some("a".repeat(64)));
        assert_eq!(parse_sha256_for_asset(&sums, update), Some("b".repeat(64)));
        let invalid = format!("{}  {full}", "g".repeat(64));
        assert_eq!(parse_sha256_for_asset(&invalid, full), None);
    }

    fn release_assets() -> [Value; 2] {
        let names = if cfg!(windows) {
            ["Layer-Windows-x64.zip", "Layer-Windows-x64-Update.zip"]
        } else {
            ["Layer-Linux-x86_64.tar.gz", "Layer-Linux-x86_64-Update.tar.gz"]
        };
        names.map(|name| {
            serde_json::json!({
                "name": name,
                "browser_download_url": format!("https://github.com/Ranijuan/Layer/releases/download/v0.5.1/{name}")
            })
        })
    }

    fn assert_selected(assets: &[Value], min: Option<&str>, expected: &Value, kind: PackageKind) {
        let (name, url, actual) = select_asset(assets, "0.5.0", min).unwrap();
        assert_eq!(actual, kind);
        assert_eq!(expected["name"], name);
        assert_eq!(expected["browser_download_url"], url);
    }

    #[test]
    fn legacy_windows_zip_is_only_for_windows() {
        let name = "Layer-windows-x64.zip";
        let assets = [serde_json::json!({
            "name": name,
            "browser_download_url": format!("https://github.com/Ranijuan/Layer/releases/download/v0.5.1/{name}")
        })];
        if cfg!(windows) {
            assert_selected(&assets, None, &assets[0], PackageKind::Full);
        } else {
            assert!(select_asset(&assets, "0.5.0", None).is_none());
        }
    }

    #[test]
    fn incremental_requires_a_compatible_minimum_version() {
        let assets = release_assets();
        for min in [Some("0.4.0"), Some("0.5.0")] {
            assert_selected(&assets, min, &assets[1], PackageKind::Update);
        }
        for min in [None, Some("0.5.1")] {
            assert_selected(&assets, min, &assets[0], PackageKind::Full);
            assert!(select_asset(&assets[1..], "0.5.0", min).is_none());
        }
    }

    #[test]
    fn missing_or_untrusted_incremental_falls_back_to_trusted_full_package() {
        let mut assets = release_assets();
        let min = Some("0.4.0");
        assert_selected(&assets[..1], min, &assets[0], PackageKind::Full);
        assets[1]["browser_download_url"] = "https://example.com/update.zip".into();
        assert_selected(&assets, min, &assets[0], PackageKind::Full);
        assert!(select_asset(&assets[1..], "0.5.0", min).is_none());
    }

    #[test]
    fn invalid_minimum_version_requires_full_package() {
        let assets = release_assets();
        for min in ["invalid", "", "0.5", "0.5.0-rc1", "vv0.4.0", "0.04.0", "0.+4.0"] {
            assert_selected(&assets, Some(min), &assets[0], PackageKind::Full);
            assert!(select_asset(&assets[1..], "0.5.0", Some(min)).is_none());
        }
    }
}
