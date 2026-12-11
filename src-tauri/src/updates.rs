//! Check for and install updates from GitHub Releases (`keeojxexod/samata`).
//!
//! Supports both Tauri `latest.json` manifests and standard GitHub Releases
//! assets (`*-setup.exe`, `*.exe`, `*.msi`) so releases work whether or not a
//! separate updater JSON manifest was uploaded.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const GITHUB_REPO: &str = "keeojxexod/samata";
pub const LATEST_JSON_URL: &str =
    "https://github.com/keeojxexod/samata/releases/latest/download/latest.json";
pub const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/keeojxexod/samata/releases/latest";
pub const RELEASES_PAGE_URL: &str =
    "https://github.com/keeojxexod/samata/releases/latest";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
    pub url: String,
    pub asset_name: String,
    pub size: Option<u64>,
    pub published_at: Option<String>,
    pub html_url: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub done: u64,
    pub total: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct TauriLatestJson {
    version: String,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    pub_date: Option<String>,
    #[serde(default)]
    platforms: HashMap<String, TauriPlatformEntry>,
}

#[derive(Debug, Deserialize)]
struct TauriPlatformEntry {
    url: String,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

pub fn parse_semver(raw: &str) -> Option<semver::Version> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if let Ok(v) = semver::Version::parse(trimmed) {
        return Some(v);
    }
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() == 2 {
        let padded = format!("{}.{}.0", parts[0], parts[1]);
        return semver::Version::parse(&padded).ok();
    }
    None
}

fn target_arch_tokens() -> &'static [&'static str] {
    #[cfg(target_arch = "aarch64")]
    {
        &["arm64", "aarch64"]
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        &["x64", "x86_64", "amd64"]
    }
}

fn platform_keys() -> &'static [&'static str] {
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        &["windows-aarch64", "windows-aarch64-nsis", "windows-aarch64-msi"]
    }
    #[cfg(all(target_os = "windows", not(target_arch = "aarch64")))]
    {
        &["windows-x86_64", "windows-x86_64-nsis", "windows-x86_64-msi"]
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        &["darwin-aarch64", "darwin-universal", "darwin-x86_64"]
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        &["darwin-x86_64", "darwin-universal"]
    }
    #[cfg(target_os = "linux")]
    {
        &["linux-x86_64", "linux-x86_64-appimage", "linux-x86_64-deb"]
    }
}

pub fn is_allowed_download_url(url: &str) -> bool {
    url.starts_with(&format!("https://github.com/{GITHUB_REPO}/"))
        || url.starts_with("https://objects.githubusercontent.com/")
        || url.starts_with("https://release-assets.githubusercontent.com/")
        || url.starts_with("https://github-releases.githubusercontent.com/")
}

fn pick_from_latest_json(json: &TauriLatestJson, current: &semver::Version) -> Option<UpdateInfo> {
    let remote_ver = parse_semver(&json.version)?;
    if remote_ver <= *current {
        return None;
    }
    for key in platform_keys() {
        if let Some(entry) = json.platforms.get(*key) {
            if !is_allowed_download_url(&entry.url) {
                continue;
            }
            let asset_name = entry
                .url
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("Samata-setup.exe")
                .to_string();
            return Some(UpdateInfo {
                version: remote_ver.to_string(),
                notes: json.notes.clone(),
                url: entry.url.clone(),
                asset_name,
                size: None,
                published_at: json.pub_date.clone(),
                html_url: RELEASES_PAGE_URL.to_string(),
                source: "manifest".to_string(),
            });
        }
    }
    None
}

fn is_installed_app() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join("uninstall.exe").exists()))
        .unwrap_or(false)
}

fn asset_priority(name: &str, prefer_portable: bool) -> Option<u8> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".sig") || lower.ends_with(".json") || lower.ends_with(".zip") {
        return None;
    }
    let arch_ok = target_arch_tokens().iter().any(|t| lower.contains(t));
    #[cfg(target_os = "windows")]
    {
        let is_setup = lower.ends_with("-setup.exe") || lower.contains("setup");
        if lower.ends_with(".exe") && !is_setup {
            return Some(match (prefer_portable, arch_ok) {
                (true, true) => 0,
                (true, false) => 1,
                (false, true) => 2,
                (false, false) => 3,
            });
        }
        if lower.ends_with("-setup.exe") || (lower.ends_with(".exe") && is_setup) {
            return Some(match (prefer_portable, arch_ok) {
                (false, true) => 0,
                (false, false) => 1,
                (true, true) => 2,
                (true, false) => 3,
            });
        }
        if lower.ends_with(".msi") {
            return Some(if arch_ok { 4 } else { 5 });
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let _ = prefer_portable;
        if lower.ends_with(".dmg") {
            return Some(if arch_ok { 0 } else { 2 });
        }
        None
    }
    #[cfg(target_os = "linux")]
    {
        let _ = prefer_portable;
        if lower.ends_with(".appimage") {
            return Some(if arch_ok { 0 } else { 2 });
        }
        if lower.ends_with(".deb") {
            return Some(if arch_ok { 1 } else { 3 });
        }
        None
    }
}

fn pick_from_github_release(
    rel: &GithubRelease,
    current: &semver::Version,
    prefer_portable: bool,
) -> Option<UpdateInfo> {
    if rel.draft || rel.prerelease {
        return None;
    }
    let remote_ver = parse_semver(&rel.tag_name)?;
    if remote_ver <= *current {
        return None;
    }
    let best = rel
        .assets
        .iter()
        .filter_map(|a| {
            if !is_allowed_download_url(&a.browser_download_url) {
                return None;
            }
            asset_priority(&a.name, prefer_portable).map(|prio| (prio, a))
        })
        .min_by_key(|(prio, _)| *prio)
        .map(|(_, a)| a)?;

    Some(UpdateInfo {
        version: remote_ver.to_string(),
        notes: rel.body.clone(),
        url: best.browser_download_url.clone(),
        asset_name: best.name.clone(),
        size: Some(best.size),
        published_at: rel.published_at.clone(),
        html_url: rel
            .html_url
            .clone()
            .unwrap_or_else(|| RELEASES_PAGE_URL.to_string()),
        source: "github".to_string(),
    })
}

fn http_client(current_version: &str, timeout: Duration) -> Result<reqwest::Client, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .timeout(timeout)
        .user_agent(format!("Samata/{current_version} ({GITHUB_REPO})"))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

pub async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let current = app.package_info().version.clone();
    let client = http_client(&current.to_string(), Duration::from_secs(15))?;

    if let Ok(resp) = client.get(LATEST_JSON_URL).send().await {
        if resp.status().is_success() {
            if let Ok(manifest) = resp.json::<TauriLatestJson>().await {
                if let Some(info) = pick_from_latest_json(&manifest, &current) {
                    return Ok(Some(info));
                }
                // latest.json exists and current >= manifest version.
                if parse_semver(&manifest.version).is_some_and(|v| v <= current) {
                    return Ok(None);
                }
            }
        }
    }

    let resp = client
        .get(GITHUB_LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Failed to check GitHub releases: {e}"))?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("GitHub releases returned HTTP {}", resp.status()));
    }
    let release = resp
        .json::<GithubRelease>()
        .await
        .map_err(|e| format!("Invalid GitHub release payload: {e}"))?;

    let prefer_portable = !is_installed_app();
    Ok(pick_from_github_release(&release, &current, prefer_portable))
}

fn safe_asset_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "Samata-setup.exe".to_string()
    } else {
        cleaned
    }
}

pub fn cached_installer_path(version: &str, asset_name: &str) -> PathBuf {
    let ver = safe_asset_filename(version);
    let file = safe_asset_filename(asset_name);
    std::env::temp_dir()
        .join("samata-updates")
        .join(ver)
        .join(file)
}

pub async fn download_update(
    app: AppHandle,
    version: String,
    url: String,
    asset_name: String,
    expected_size: Option<u64>,
) -> Result<String, String> {
    if !is_allowed_download_url(&url) {
        return Err("Update URL is not from the allowed repository".to_string());
    }
    let dest = cached_installer_path(&version, &asset_name);
    if let Ok(meta) = fs::metadata(&dest) {
        let valid_cached = match expected_size {
            Some(sz) => meta.len() == sz && sz > 0,
            None => meta.len() > 1024 * 100,
        };
        if valid_cached {
            let _ = app.emit(
                "td-update-progress",
                UpdateProgress {
                    done: meta.len(),
                    total: Some(meta.len()),
                },
            );
            return Ok(dest.to_string_lossy().into_owned());
        }
    }

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot prepare update directory: {e}"))?;
    }

    let current = app.package_info().version.to_string();
    let client = http_client(&current, Duration::from_secs(300))?;
    let mut resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Update download failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Update download returned HTTP {}", resp.status()));
    }
    if !is_allowed_download_url(resp.url().as_str()) {
        return Err("Update redirect escaped allowed GitHub hosts".to_string());
    }

    let total = resp.content_length().or(expected_size);
    let part = dest.with_extension("part");
    let raw_file = File::create(&part)
        .map_err(|e| format!("Cannot create temporary installer: {e}"))?;
    let mut file = BufWriter::new(raw_file);

    let mut done: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let _ = app.emit("td-update-progress", UpdateProgress { done: 0, total });

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Download stream error: {e}"))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("Write error: {e}"))?;
        done += chunk.len() as u64;
        if last_emit.elapsed() >= Duration::from_millis(80) {
            last_emit = Instant::now();
            let _ = app.emit("td-update-progress", UpdateProgress { done, total });
        }
    }

    file.flush()
        .map_err(|e| format!("Flush error: {e}"))?;
    drop(file);

    fs::rename(&part, &dest)
        .map_err(|e| format!("Finalize installer error: {e}"))?;

    let _ = app.emit(
        "td-update-progress",
        UpdateProgress {
            done,
            total: total.or(Some(done)),
        },
    );
    Ok(dest.to_string_lossy().into_owned())
}

pub fn install_downloaded_update(app: &AppHandle, path: &str) -> Result<(), String> {
    let installer = Path::new(path);
    if !installer.exists() {
        return Err("Downloaded installer file was not found".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe_dir = current_exe
            .parent()
            .ok_or_else(|| "Cannot resolve application directory".to_string())?;
        let installed = exe_dir.join("uninstall.exe").exists();
        let pid = std::process::id().to_string();

        let update_dir = std::env::temp_dir().join("samata-updates");
        fs::create_dir_all(&update_dir)
            .map_err(|e| format!("Cannot prepare update directory: {e}"))?;
        let script_path = update_dir.join("apply-update.ps1");
        let log_path = update_dir.join("update.log");

        // Handle three Windows update modes reliably:
        // 1) Standalone portable .exe -> wait for PID exit and atomically swap current_exe.
        // 2) MSI installer -> run msiexec /i /passive /norestart.
        // 3) NSIS *-setup.exe -> run /S /UPDATE (plus /D=<exeDir> unquoted via cmd when portable).
        let script = r#"
$ErrorActionPreference = 'Stop'
$log = $env:SAMATA_UPD_LOG
function Write-Log([string]$msg) {
    try { Add-Content -Path $log -Value ("[{0}] {1}" -f (Get-Date -Format "s"), $msg) -Encoding UTF8 } catch {}
}
try {
    $pidVal = [int]$env:SAMATA_UPD_PID
    $inst = $env:SAMATA_UPD_FILE
    $exe = $env:SAMATA_UPD_EXE
    $exeDir = $env:SAMATA_UPD_DIR
    $installed = $env:SAMATA_UPD_INSTALLED -eq '1'
    Write-Log "Starting update: pid=$pidVal inst=$inst exe=$exe installed=$installed"

    $p = Get-Process -Id $pidVal -ErrorAction SilentlyContinue
    if ($p) {
        $null = $p.WaitForExit(20000)
    }
    Start-Sleep -Milliseconds 350

    $lower = $inst.ToLowerInvariant()
    if ($lower.EndsWith('.msi')) {
        Write-Log "Running MSI installer"
        Start-Process -FilePath 'msiexec.exe' -ArgumentList @('/i', $inst, '/passive', '/norestart') -Wait
    } elseif ($lower.EndsWith('.exe') -and -not $lower.EndsWith('-setup.exe')) {
        Write-Log "Applying portable exe replacement"
        $backup = "$exe.old"
        for ($i = 0; $i -lt 30; $i++) {
            try {
                if (Test-Path -LiteralPath $backup) {
                    Remove-Item -LiteralPath $backup -Force -ErrorAction SilentlyContinue
                }
                if (Test-Path -LiteralPath $exe) {
                    Move-Item -LiteralPath $exe -Destination $backup -Force
                }
                Copy-Item -LiteralPath $inst -Destination $exe -Force
                Remove-Item -LiteralPath $backup -Force -ErrorAction SilentlyContinue
                Write-Log "Portable exe replaced successfully"
                break
            } catch {
                Write-Log "Retry $i replacing exe: $($_.Exception.Message)"
                if (-not (Test-Path -LiteralPath $exe) -and (Test-Path -LiteralPath $backup)) {
                    try { Move-Item -LiteralPath $backup -Destination $exe -Force } catch {}
                }
                Start-Sleep -Milliseconds 250
            }
        }
    } else {
        if ($installed) {
            Write-Log "Running NSIS installer in installed directory"
            Start-Process -FilePath $inst -ArgumentList @('/S', '/UPDATE') -Wait
        } else {
            Write-Log "Running NSIS installer targeting portable dir: $exeDir"
            $cmdLine = "`"$inst`" /S /UPDATE /D=$exeDir"
            Start-Process -FilePath 'cmd.exe' -ArgumentList @('/c', $cmdLine) -WindowStyle Hidden -Wait
        }
    }

    if (Test-Path -LiteralPath $exe) {
        Write-Log "Relaunching $exe"
        Start-Process -FilePath $exe
    } else {
        Write-Log "Target exe not found after update: $exe"
    }
} catch {
    Write-Log "Update failed: $($_.Exception.Message)"
}
"#;
        fs::write(&script_path, script)
            .map_err(|e| format!("Failed to write update helper script: {e}"))?;

        Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&script_path)
            .env("SAMATA_UPD_PID", &pid)
            .env("SAMATA_UPD_FILE", installer)
            .env("SAMATA_UPD_EXE", &current_exe)
            .env("SAMATA_UPD_DIR", exe_dir)
            .env("SAMATA_UPD_INSTALLED", if installed { "1" } else { "0" })
            .env("SAMATA_UPD_LOG", &log_path)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to start installer: {e}"))?;

        crate::tray::allow_exit();
        app.exit(0);
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(appimage_path) = std::env::var_os("APPIMAGE") {
            use std::os::unix::fs::PermissionsExt;
            let target = std::path::PathBuf::from(appimage_path);
            let mut perms = std::fs::metadata(installer)
                .map_err(|e| format!("Failed to read downloaded AppImage metadata: {e}"))?
                .permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(installer, perms)
                .map_err(|e| format!("Failed to mark downloaded AppImage executable: {e}"))?;

            let tmp_target = target.with_extension("AppImage.new");
            std::fs::copy(installer, &tmp_target)
                .map_err(|e| format!("Failed to copy new AppImage: {e}"))?;
            let mut tmp_perms = std::fs::metadata(&tmp_target)
                .map_err(|e| format!("Failed to read new AppImage metadata: {e}"))?
                .permissions();
            tmp_perms.set_mode(0o755);
            let _ = std::fs::set_permissions(&tmp_target, tmp_perms);
            std::fs::rename(&tmp_target, &target)
                .map_err(|e| format!("Failed to replace current AppImage: {e}"))?;

            std::process::Command::new(&target)
                .spawn()
                .map_err(|e| format!("Failed to relaunch AppImage: {e}"))?;

            crate::tray::allow_exit();
            app.exit(0);
            return Ok(());
        }

        let _ = installer;
        std::process::Command::new("xdg-open")
            .arg("https://github.com/keeojxexod/samata/releases")
            .spawn()
            .map_err(|e| format!("Failed to open releases page: {e}"))?;
        Ok(())
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (app, installer);
        Err("Automatic installer launch is currently supported on Windows and Linux AppImage".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions_with_or_without_prefix() {
        assert_eq!(parse_semver("v3.1.0"), Some(semver::Version::new(3, 1, 0)));
        assert_eq!(parse_semver("3.0.1"), Some(semver::Version::new(3, 0, 1)));
        assert_eq!(parse_semver("V3.2"), Some(semver::Version::new(3, 2, 0)));
        assert!(parse_semver("v3.1.0").unwrap() > parse_semver("3.0.0").unwrap());
    }

    #[test]
    fn picks_update_from_latest_json() {
        let json: TauriLatestJson = serde_json::from_str(
            r#"{
                "version": "3.2.0",
                "notes": "Bug fixes",
                "platforms": {
                    "windows-x86_64": {
                        "url": "https://github.com/keeojxexod/samata/releases/download/v3.2.0/Samata_3.2.0_x64-setup.exe"
                    }
                }
            }"#,
        )
        .unwrap();
        let current = semver::Version::new(3, 0, 0);
        let picked = pick_from_latest_json(&json, &current).unwrap();
        assert_eq!(picked.version, "3.2.0");
        assert_eq!(picked.asset_name, "Samata_3.2.0_x64-setup.exe");
        assert_eq!(picked.source, "manifest");
    }

    #[test]
    fn picks_windows_setup_exe_from_github_release() {
        let rel: GithubRelease = serde_json::from_str(
            r#"{
                "tag_name": "v3.1.0",
                "body": "Faster launch",
                "html_url": "https://github.com/keeojxexod/samata/releases/tag/v3.1.0",
                "draft": false,
                "prerelease": false,
                "assets": [
                    {
                        "name": "Samata_3.1.0_x64_en-US.msi",
                        "browser_download_url": "https://github.com/keeojxexod/samata/releases/download/v3.1.0/Samata_3.1.0_x64_en-US.msi",
                        "size": 12000000
                    },
                    {
                        "name": "Samata_3.1.0_x64-setup.exe",
                        "browser_download_url": "https://github.com/keeojxexod/samata/releases/download/v3.1.0/Samata_3.1.0_x64-setup.exe",
                        "size": 11000000
                    },
                    {
                        "name": "Samata_3.1.0_x64-setup.exe.sig",
                        "browser_download_url": "https://github.com/keeojxexod/samata/releases/download/v3.1.0/Samata_3.1.0_x64-setup.exe.sig",
                        "size": 512
                    }
                ]
            }"#,
        )
        .unwrap();
        let current = semver::Version::new(3, 0, 0);
        let picked = pick_from_github_release(&rel, &current, false).unwrap();
        assert_eq!(picked.version, "3.1.0");
        assert_eq!(picked.asset_name, "Samata_3.1.0_x64-setup.exe");
        assert_eq!(picked.size, Some(11000000));
        assert_eq!(picked.source, "github");
    }

    #[test]
    fn picks_portable_exe_when_not_installed_via_nsis() {
        let rel: GithubRelease = serde_json::from_str(
            r#"{
                "tag_name": "v3.1.0",
                "assets": [
                    {
                        "name": "Samata_3.1.0_x64-setup.exe",
                        "browser_download_url": "https://github.com/keeojxexod/samata/releases/download/v3.1.0/Samata_3.1.0_x64-setup.exe",
                        "size": 4500000
                    },
                    {
                        "name": "samata-x64.exe",
                        "browser_download_url": "https://github.com/keeojxexod/samata/releases/download/v3.1.0/samata-x64.exe",
                        "size": 11500000
                    }
                ]
            }"#,
        )
        .unwrap();
        let current = semver::Version::new(3, 0, 0);
        let portable = pick_from_github_release(&rel, &current, true).unwrap();
        assert_eq!(portable.asset_name, "samata-x64.exe");
        let installed = pick_from_github_release(&rel, &current, false).unwrap();
        assert_eq!(installed.asset_name, "Samata_3.1.0_x64-setup.exe");
    }

    #[test]
    fn ignores_same_or_older_version() {
        let rel: GithubRelease = serde_json::from_str(
            r#"{
                "tag_name": "v3.0.0",
                "assets": [{
                    "name": "Samata_3.0.0_x64-setup.exe",
                    "browser_download_url": "https://github.com/keeojxexod/samata/releases/download/v3.0.0/Samata_3.0.0_x64-setup.exe",
                    "size": 100
                }]
            }"#,
        )
        .unwrap();
        assert!(pick_from_github_release(&rel, &semver::Version::new(3, 0, 0), true).is_none());
    }

    #[test]
    fn validates_download_hosts() {
        assert!(is_allowed_download_url(
            "https://github.com/keeojxexod/samata/releases/download/v3.1.0/Samata.exe"
        ));
        assert!(is_allowed_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/123"
        ));
        assert!(!is_allowed_download_url(
            "https://github.com/kusule1351-hue/thought-desk/releases/download/v1.0/old.exe"
        ));
        assert!(!is_allowed_download_url("http://evil.example.com/Samata.exe"));
    }

    #[test]
    fn builds_http_client() {
        let client = http_client("3.0.0", Duration::from_secs(5));
        assert!(client.is_ok(), "http_client failed: {:?}", client.err());
    }
}
