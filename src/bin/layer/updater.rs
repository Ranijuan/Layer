//! Actualizador integrado para Windows y Linux usando GitHub Releases.
//! Verifica integridad SHA-256, origen confiable, rutas seguras y respeta gestores de paquetes.
use super::*;
use sha2::{Digest, Sha256};
use std::io::{BufReader, Read};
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
}

pub struct Updater {
    pub open: bool,
    pub auto_started: bool,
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
            auto_started: false,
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
    let version = (
        component(parts.next()?)?,
        component(parts.next()?)?,
        component(parts.next()?)?,
    );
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
    !name.split(['/', '\\']).any(|seg| seg == "..")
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

#[cfg(test)]
fn sha256_hex(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = BufReader::new(fs::File::open(path)?);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buf)?;
        if count == 0 {
            break;
        }
        hasher.update(&buf[..count]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn select_asset(
    assets: &[Value],
    current_ver: &str,
    min_compat: Option<&str>,
) -> Option<(String, String, PackageKind)> {
    let (update_name, full_name) = if cfg!(windows) {
        ("Layer-Windows-x64-Update.zip", "Layer-Windows-x64.zip")
    } else {
        (
            "Layer-Linux-x86_64-Update.tar.gz",
            "Layer-Linux-x86_64.tar.gz",
        )
    };
    let can_incremental = min_compat
        .and_then(stable_version)
        .zip(stable_version(current_ver))
        .is_some_and(|(min, current)| min <= current);
    if can_incremental {
        if let Some(a) = assets
            .iter()
            .find(|a| a["name"].as_str() == Some(update_name))
        {
            if let Some(url) = a["browser_download_url"].as_str() {
                if is_trusted_download_url(url) {
                    return Some((update_name.into(), url.into(), PackageKind::Update));
                }
            }
        }
    }
    let legacy = cfg!(windows).then_some("Layer-windows-x64.zip");
    for candidate in std::iter::once(full_name).chain(legacy) {
        if let Some(a) = assets
            .iter()
            .find(|a| a["name"].as_str() == Some(candidate))
        {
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
    for line in sums_text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|s| !s.trim().is_empty())
    {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?;
        if name.strip_prefix('*').unwrap_or(name) != asset_name {
            continue;
        }
        if found.is_some()
            || parts.next().is_some()
            || hash.len() != 64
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
$exe = [IO.Path]::GetFullPath($exe)
$appDir = [IO.Path]::GetDirectoryName($exe)
$appRoot = [IO.Path]::GetFullPath($appDir)
if (!$appRoot.EndsWith([IO.Path]::DirectorySeparatorChar.ToString())) {{ $appRoot += [IO.Path]::DirectorySeparatorChar }}
$stage = [IO.Path]::Combine([IO.Path]::GetTempPath(), [guid]::NewGuid().ToString('N'))
$backup = [IO.Path]::Combine([IO.Path]::GetTempPath(), [guid]::NewGuid().ToString('N'))
$changed = New-Object System.Collections.Generic.List[string]
$existing = New-Object System.Collections.Generic.HashSet[string]([StringComparer]::OrdinalIgnoreCase)
$log = Join-Path $appDir 'layer-log.txt'
try {{
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archiveFile = [IO.Compression.ZipFile]::OpenRead($zip)
    try {{
        foreach ($entry in $archiveFile.Entries) {{
            $name = $entry.FullName.Replace('\', '/')
            if ([IO.Path]::IsPathRooted($name) -or $name.Contains(':') -or
                @($name.TrimEnd('/').Split('/') | Where-Object {{ $_ -eq '..' -or $_ -eq '' }}).Count -gt 0) {{
                throw "Ruta insegura en el ZIP: $name"
            }}
        }}
    }} finally {{ $archiveFile.Dispose() }}
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $stage)
    $src = Get-ChildItem -LiteralPath $stage -Directory | Select-Object -First 1
    $from = if ($src -and (Test-Path -LiteralPath (Join-Path $src.FullName 'layer.exe'))) {{ $src.FullName }} else {{ $stage }}
    if (!(Test-Path -LiteralPath (Join-Path $from 'layer.exe') -PathType Leaf)) {{ throw 'Falta layer.exe.' }}
    $files = @(Get-ChildItem -LiteralPath $from -File -Recurse -Force)
    foreach ($file in $files) {{
        $relative = $file.FullName.Substring($from.Length).TrimStart('\', '/')
        $dest = [IO.Path]::GetFullPath((Join-Path $appDir $relative))
        if (![string]::Equals($dest, $exe, [StringComparison]::OrdinalIgnoreCase) -and
            !$dest.StartsWith($appRoot, [StringComparison]::OrdinalIgnoreCase)) {{
            throw "Destino inválido: $relative"
        }}
        if (Test-Path -LiteralPath $dest -PathType Leaf) {{ $null = $existing.Add($relative) }}
    }}
    New-Item -ItemType Directory -Path $backup | Out-Null
    foreach ($relative in $existing) {{
        $saved = Join-Path $backup $relative
        $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($saved))
        [IO.File]::Copy((Join-Path $appDir $relative), $saved, $true)
    }}
    foreach ($file in $files) {{
        $relative = $file.FullName.Substring($from.Length).TrimStart('\', '/')
        $dest = Join-Path $appDir $relative
        $changed.Add($relative)
        $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest))
        [IO.File]::Copy($file.FullName, $dest, $true)
    }}
    $start = [Diagnostics.ProcessStartInfo]::new($exe)
    $start.WorkingDirectory = $appDir
    $start.UseShellExecute = $false
    $newProcess = [Diagnostics.Process]::Start($start)
    if ($newProcess.WaitForExit(2000) -and $newProcess.ExitCode -ne 0) {{
        throw "Layer terminó durante el arranque con código $($newProcess.ExitCode)."
    }}
    try {{ [IO.File]::AppendAllText($log, [Environment]::NewLine + 'Actualización aplicada y Layer iniciado.', [Text.Encoding]::UTF8) }} catch {{ }}
}} catch {{
    $failure = $_.Exception.Message
    $rollbackErrors = New-Object System.Collections.Generic.List[string]
    foreach ($relative in $changed) {{
        try {{
            $dest = Join-Path $appDir $relative
            $saved = Join-Path $backup $relative
            if (Test-Path -LiteralPath $saved -PathType Leaf) {{
                $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest))
                [IO.File]::Copy($saved, $dest, $true)
            }} elseif (Test-Path -LiteralPath $dest -PathType Leaf) {{
                [IO.File]::Delete($dest)
            }}
        }} catch {{
            $rollbackErrors.Add("${{relative}}: $($_.Exception.Message)")
        }}
    }}
    if ($rollbackErrors.Count -gt 0) {{ $failure += ' | Restauración: ' + ($rollbackErrors -join '; ') }}
    try {{ [IO.File]::AppendAllText($log, [Environment]::NewLine + 'Actualización fallida: ' + $failure, [Text.Encoding]::UTF8) }} catch {{ }}
    if (Test-Path -LiteralPath $exe -PathType Leaf) {{
        try {{
            $start = [Diagnostics.ProcessStartInfo]::new($exe)
            $start.WorkingDirectory = $appDir
            $start.UseShellExecute = $false
            $oldProcess = [Diagnostics.Process]::Start($start)
            if ($oldProcess.WaitForExit(2000) -and $oldProcess.ExitCode -ne 0) {{
                throw "La versión anterior terminó durante el arranque con código $($oldProcess.ExitCode)."
            }}
            try {{ [IO.File]::AppendAllText($log, [Environment]::NewLine + 'Versión anterior reabierta.', [Text.Encoding]::UTF8) }} catch {{ }}
        }} catch {{
            try {{ [IO.File]::AppendAllText($log, [Environment]::NewLine + 'No se pudo reabrir Layer: ' + $_.Exception.Message, [Text.Encoding]::UTF8) }} catch {{ }}
        }}
    }}
}}
"#
    )
}

impl Updater {
    pub fn check_now(&mut self) {
        if let Ok(exe) = std::env::current_exe() {
            if is_package_managed(&exe) {
                self.state = UpdateState::PackageManaged(
                    "Layer está administrado por el gestor de paquetes del sistema. Instala la nueva versión con el mismo método que usaste para instalar Layer.".into(),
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
            let script =
                std::env::temp_dir().join(format!("layer-update-{}.ps1", std::process::id()));
            let ps = windows_update_script(&exe, &staged.archive_path, std::process::id());
            fs::write(&script, ps).map_err(|e| e.to_string())?;
            let mut command = Command::new("powershell.exe");
            command
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(&script);
            Ok(command)
        }
        #[cfg(not(windows))]
        {
            let app_dir = exe.parent().ok_or("Directorio inválido")?;
            let stage_dir =
                std::env::temp_dir().join(format!("layer-stage-{}", std::process::id()));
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
                // Desactivada por defecto. Solo consulta y avisa; nunca descarga sola.
                if ui
                    .checkbox(
                        &mut self.aur.auto_update,
                        "Comprobar actualizaciones al abrir Layer (solo aviso)",
                    )
                    .changed()
                {
                    self.aur.save();
                }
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
                #[cfg(target_os = "linux")]
                {
                    ui.separator();
                    ui.label("Cerrar la ventana deja Layer en segundo plano.");
                    if ui.button("Salir de Layer    Ctrl+Q").clicked() {
                        self.quit_requested = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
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
    let json: Value = serde_json::from_slice(&out.stdout)
        .map_err(|_| "Respuesta inválida de GitHub.".to_string())?;
    if json["prerelease"].as_bool().unwrap_or(false) || json["draft"].as_bool().unwrap_or(false) {
        return Ok(None);
    }
    let tag = json["tag_name"].as_str().unwrap_or("");
    let version = tag.trim_start_matches('v').to_string();
    if !semver_gt(&version, installed_version()) {
        return Ok(None);
    }
    let assets = json["assets"]
        .as_array()
        .ok_or("Sin archivos en la release.")?;
    let mut min_compat: Option<String> = None;
    let sums_name = if cfg!(windows) {
        "SHA256SUMS"
    } else {
        "SHA256SUMS-linux"
    };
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
        assert!(script.contains("[IO.Compression.ZipFile]::ExtractToDirectory($zip, $stage)"));
        assert!(script.contains("[IO.Compression.ZipFile]::OpenRead($zip)"));
        assert!(script.contains("Ruta insegura en el ZIP"));
        assert!(script.contains("$changed.Add($relative)"));
        assert!(script.contains("Actualización fallida:"));
        assert!(script.contains("[IO.File]::Copy($saved, $dest, $true)"));
        assert!(script.contains("$rollbackErrors.Add"));
        assert!(script.contains("No se pudo reabrir Layer:"));
        assert!(script.contains("[IO.File]::Delete($dest)"));
        assert!(script.contains("[Diagnostics.ProcessStartInfo]::new($exe)"));
        assert!(script.contains("$start.WorkingDirectory = $appDir"));
        assert!(script.contains("$start.UseShellExecute = $false"));
        assert!(script.contains("[Diagnostics.Process]::Start($start)"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_update_script_success_and_rollback_are_observable() {
        use std::process::Command;

        fn ps_literal(path: &Path) -> String {
            path.to_string_lossy().replace('\'', "''")
        }

        fn run_powershell(script: &Path) {
            let source = fs::read_to_string(script).expect("leer guion PowerShell de prueba");
            let source = source.trim_start_matches('\u{feff}');
            let output = Command::new("powershell.exe")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command"])
                .arg(source)
                .output()
                .expect("iniciar Windows PowerShell 5.1");
            assert!(
                output.status.success(),
                "PowerShell falló ({}):\nstdout:\n{}\nstderr:\n{}",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }

        let unique = format!(
            "layer-updater-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let root = std::env::temp_dir().join(format!("Música de O'Brien [{unique}]"));
        fs::create_dir_all(&root).unwrap();
        let system =
            PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot")).join("System32");
        let mut old_process = Command::new("cmd.exe")
            .args(["/C", "exit", "0"])
            .spawn()
            .unwrap();
        let old_pid = old_process.id();
        old_process.wait().unwrap();

        for (case, old_name, new_name, should_succeed) in [
            ("success", "whoami.exe", "hostname.exe", true),
            ("rollback", "whoami.exe", "invalid.exe", false),
        ] {
            let app = root.join(case).join("Layer [prueba]");
            let package = root.join(case).join("paquete O'Brien");
            fs::create_dir_all(&app).unwrap();
            fs::create_dir_all(&package).unwrap();
            let exe = app.join("layer.exe");
            let marker = app.join("datos.txt");
            fs::copy(system.join(old_name), &exe).unwrap();
            fs::write(&marker, b"anterior").unwrap();

            let packaged_exe = package.join("layer.exe");
            if new_name == "invalid.exe" {
                fs::write(&packaged_exe, b"esto no es un ejecutable PE").unwrap();
            } else {
                fs::copy(system.join(new_name), &packaged_exe).unwrap();
            }
            fs::write(package.join("datos.txt"), b"nuevo").unwrap();
            let archive = root.join(case).join("Actualización [1].zip");
            let make_archive = root.join(case).join("crear-zip.ps1");
            let package_literal = ps_literal(&package);
            let archive_literal = ps_literal(&archive);
            fs::write(
                &make_archive,
                format!(
                    "\u{feff}Add-Type -AssemblyName System.IO.Compression.FileSystem\n[IO.Compression.ZipFile]::CreateFromDirectory('{package_literal}', '{archive_literal}')\n"
                ),
            )
            .unwrap();
            run_powershell(&make_archive);

            let update = windows_update_script(&exe, &archive, old_pid);
            let update_script = root.join(case).join("actualizar.ps1");
            fs::write(&update_script, update.as_bytes()).unwrap();
            run_powershell(&update_script);

            let log = fs::read_to_string(app.join("layer-log.txt")).unwrap();
            if should_succeed {
                assert_eq!(fs::read(&marker).unwrap(), b"nuevo", "{log}");
                assert_eq!(
                    sha256_file(&exe).unwrap(),
                    sha256_file(&system.join("hostname.exe")).unwrap(),
                    "{log}"
                );
                assert!(
                    log.contains("Actualización aplicada y Layer iniciado."),
                    "{log}"
                );
            } else {
                assert_eq!(
                    sha256_file(&exe).unwrap(),
                    sha256_file(&system.join("whoami.exe")).unwrap()
                );
                assert_eq!(fs::read(&marker).unwrap(), b"anterior");
                assert!(log.contains("Actualización fallida:"), "{log}");
                assert!(log.contains("Versión anterior reabierta."), "{log}");
            }
        }

        fs::remove_dir_all(root).unwrap();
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
    fn sha256_file_streams_data_larger_than_one_buffer() {
        let path = std::env::temp_dir().join(format!(
            "layer-sha256-{}-{}.bin",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let data = vec![0x5a; 2 * 64 * 1024 + 37];
        fs::write(&path, &data).unwrap();
        assert_eq!(sha256_file(&path).unwrap(), sha256_hex(&data));
        fs::remove_file(path).unwrap();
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
        assert!(!is_trusted_download_url(
            "https://evil.example.com/Layer.zip"
        ));
        assert!(!is_trusted_download_url(
            "http://github.com/Ranijuan/Layer/x.zip"
        ));
    }

    #[test]
    fn missing_or_malformed_checksum_is_not_accepted() {
        let name = "Layer-Windows-x64.zip";
        assert_eq!(parse_sha256_for_asset("", name), None);
        assert_eq!(
            parse_sha256_for_asset("abcd  Layer-Windows-x64.zip", name),
            None
        );
        assert_eq!(
            parse_sha256_for_asset(&format!("{}  other.zip", "a".repeat(64)), name),
            None
        );
        assert_eq!(
            parse_sha256_for_asset(&format!("{}  {name}", "a".repeat(64)), name),
            Some("a".repeat(64))
        );
    }

    #[test]
    fn conflicting_or_duplicate_checksums_are_rejected() {
        let name = "Layer-Windows-x64.zip";
        let first = format!("{}  {name}", "a".repeat(64));
        for second in ["b".repeat(64), "A".repeat(64), "bad".into()] {
            let sums = format!("{first}\r\n{second} *{name}\r\n");
            assert_eq!(parse_sha256_for_asset(&sums, name), None);
        }
        assert_eq!(
            parse_sha256_for_asset(&format!("{first} extra"), name),
            None
        );
    }

    #[test]
    fn windows_checksums_match_each_zip_with_crlf_and_binary_marker() {
        let full = "Layer-Windows-x64.zip";
        let update = "Layer-Windows-x64-Update.zip";
        let sums = format!(
            "{}  {full}\r\n{} *{update}\r\n",
            "A".repeat(64),
            "B".repeat(64)
        );
        assert_eq!(parse_sha256_for_asset(&sums, full), Some("a".repeat(64)));
        assert_eq!(parse_sha256_for_asset(&sums, update), Some("b".repeat(64)));
        let invalid = format!("{}  {full}", "g".repeat(64));
        assert_eq!(parse_sha256_for_asset(&invalid, full), None);
    }

    fn release_assets() -> [Value; 2] {
        let names = if cfg!(windows) {
            ["Layer-Windows-x64.zip", "Layer-Windows-x64-Update.zip"]
        } else {
            [
                "Layer-Linux-x86_64.tar.gz",
                "Layer-Linux-x86_64-Update.tar.gz",
            ]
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
        for min in [
            "invalid",
            "",
            "0.5",
            "0.5.0-rc1",
            "vv0.4.0",
            "0.04.0",
            "0.+4.0",
        ] {
            assert_selected(&assets, Some(min), &assets[0], PackageKind::Full);
            assert!(select_asset(&assets[1..], "0.5.0", Some(min)).is_none());
        }
    }
}
