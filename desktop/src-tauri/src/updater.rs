//! In-app GitHub Releases updater for Rutiva Desktop.
//!
//! Checks `https://api.github.com/repos/Manolodios/Rutiva/releases/latest`,
//! downloads `Rutiva-Setup.exe` with real-time progress, shuts down the local
//! `rutiva-backend.exe` sidecar cleanly, and runs the NSIS installer in passive
//! mode (`/P`) so Rutiva updates in-place and relaunches automatically without
//! losing user data in `%LOCALAPPDATA%\Rutiva`.

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::Manager;
use url::Url;

use crate::backend::BackendProcess;

const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/Manolodios/Rutiva/releases/latest";
const WINDOWS_INSTALLER_NAME: &str = "Rutiva-Setup.exe";
const MIN_INSTALLER_BYTES: u64 = 1_000_000;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_name: String,
    pub release_notes: String,
    pub download_url: Option<String>,
    pub release_url: String,
    pub asset_size: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum UpdateProgress {
    Idle,
    Downloading {
        downloaded: u64,
        total: Option<u64>,
        percent: u8,
    },
    Installing,
    Failed {
        message: String,
    },
}

pub struct SharedUpdater(pub Mutex<UpdateProgress>);

impl Default for SharedUpdater {
    fn default() -> Self {
        Self(Mutex::new(UpdateProgress::Idle))
    }
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

/// Parse a semver string like `"v1.2.3"` or `"1.2.3-beta.1"` into `(major, minor, patch)`.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Returns true when `latest` is strictly newer than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Only allow downloading installers from official GitHub Release hosts for this repo.
pub fn is_trusted_download_url(raw: &str) -> bool {
    let Ok(parsed) = Url::parse(raw) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    let host = parsed.host_str().unwrap_or("");
    if host == "github.com" {
        return parsed
            .path()
            .starts_with("/Manolodios/Rutiva/releases/download/");
    }
    host == "objects.githubusercontent.com" || host == "release-assets.githubusercontent.com"
}

fn push_progress(handle: &tauri::AppHandle, progress: UpdateProgress) {
    if let Some(shared) = handle.try_state::<SharedUpdater>() {
        let mut guard = shared.0.lock().unwrap_or_else(|e| e.into_inner());
        *guard = progress.clone();
    }
    if let Some(win) = handle.get_webview_window("main")
        && let Ok(payload) = serde_json::to_string(&progress)
    {
        let _ = win.eval(format!(
            "if (window.__rutivaUpdateProgress) window.__rutivaUpdateProgress({payload});"
        ));
    }
}

fn build_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!("Rutiva-Desktop/{CURRENT_VERSION}"))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| format!("No se pudo inicializar el cliente HTTP: {e}"))
}

pub async fn fetch_latest_release() -> Result<UpdateInfo, String> {
    let client = build_client(12)?;
    let resp = client
        .get(GITHUB_LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("No se pudo consultar actualizaciones: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "GitHub respondió con estado HTTP {} al consultar versiones.",
            resp.status().as_u16()
        ));
    }

    let release: GithubRelease = resp
        .json()
        .await
        .map_err(|e| format!("Respuesta inválida de GitHub Releases: {e}"))?;

    let latest_clean = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();

    let asset = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(WINDOWS_INSTALLER_NAME))
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe"))
        });

    let update_available = is_newer_version(CURRENT_VERSION, &latest_clean) && asset.is_some();

    Ok(UpdateInfo {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: latest_clean.clone(),
        update_available,
        release_name: release
            .name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("Rutiva v{latest_clean}")),
        release_notes: release.body.unwrap_or_default(),
        download_url: asset.map(|a| a.browser_download_url.clone()),
        release_url: release.html_url,
        asset_size: asset.map(|a| a.size),
    })
}

pub async fn download_and_install(
    handle: tauri::AppHandle,
    process: Arc<BackendProcess>,
    download_url: String,
    target_version: String,
) -> Result<(), String> {
    if !is_trusted_download_url(&download_url) {
        return Err("La URL de descarga no pertenece a un release oficial de Rutiva.".to_string());
    }

    push_progress(
        &handle,
        UpdateProgress::Downloading {
            downloaded: 0,
            total: None,
            percent: 0,
        },
    );

    let client = build_client(300)?;
    let mut resp = client
        .get(&download_url)
        .send()
        .await
        .map_err(|e| format!("Error al descargar la actualización: {e}"))?;

    if !resp.status().is_success() {
        let msg = format!(
            "No se pudo descargar el instalador (HTTP {}).",
            resp.status().as_u16()
        );
        push_progress(
            &handle,
            UpdateProgress::Failed {
                message: msg.clone(),
            },
        );
        return Err(msg);
    }

    let total = resp.content_length();
    let safe_ver: String = target_version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
        .collect();
    let file_name = if safe_ver.is_empty() {
        "Rutiva-Update.exe".to_string()
    } else {
        format!("Rutiva-Update-{safe_ver}.exe")
    };
    let dest_path: PathBuf = std::env::temp_dir().join(file_name);

    let mut file = File::create(&dest_path)
        .map_err(|e| format!("No se pudo crear el archivo temporal de actualización: {e}"))?;

    let mut downloaded: u64 = 0;
    let mut header_buf = [0u8; 2];
    let mut header_filled: usize = 0;
    let mut last_percent: u8 = 0;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Error leyendo la descarga: {e}"))?
    {
        if header_filled < 2 {
            let need = 2 - header_filled;
            let take = need.min(chunk.len());
            header_buf[header_filled..header_filled + take].copy_from_slice(&chunk[..take]);
            header_filled += take;
        }
        file.write_all(&chunk)
            .map_err(|e| format!("Error escribiendo el instalador en disco: {e}"))?;
        downloaded += chunk.len() as u64;

        let percent = match total {
            Some(t) if t > 0 => ((downloaded.saturating_mul(100)) / t).min(100) as u8,
            _ => 0,
        };
        if percent != last_percent || downloaded == total.unwrap_or(0) {
            last_percent = percent;
            push_progress(
                &handle,
                UpdateProgress::Downloading {
                    downloaded,
                    total,
                    percent,
                },
            );
        }
    }

    file.flush()
        .map_err(|e| format!("No se pudo finalizar el archivo descargado: {e}"))?;
    drop(file);

    if downloaded < MIN_INSTALLER_BYTES || header_buf != *b"MZ" {
        let _ = std::fs::remove_file(&dest_path);
        let msg = "El archivo descargado está incompleto o no es un instalador válido.".to_string();
        push_progress(
            &handle,
            UpdateProgress::Failed {
                message: msg.clone(),
            },
        );
        return Err(msg);
    }

    push_progress(&handle, UpdateProgress::Installing);

    #[cfg(windows)]
    {
        launch_windows_in_place_update(&dest_path, &process)?;
        handle.exit(0);
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = (&dest_path, &process);
        Err(
            "La actualización automática en sitio solo está disponible en Windows. Descargue la nueva versión desde GitHub Releases."
                .to_string(),
        )
    }
}

#[cfg(windows)]
fn escape_ps_single_quoted(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('\'', "''")
}

#[cfg(windows)]
fn launch_windows_in_place_update(
    installer_path: &std::path::Path,
    process: &BackendProcess,
) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x08000000;

    // Stop the local backend sidecar cleanly before NSIS overwrites the installed files.
    // All user data lives in %LOCALAPPDATA%\Rutiva and is never removed by an update.
    process.shutdown();

    let current_exe = std::env::current_exe().ok();
    let installer_ps = escape_ps_single_quoted(installer_path);
    let relaunch_cmd = current_exe
        .as_deref()
        .map(|exe| {
            let exe_ps = escape_ps_single_quoted(exe);
            format!("if (Test-Path '{exe_ps}') {{ Start-Process -FilePath '{exe_ps}' }}")
        })
        .unwrap_or_default();

    // Wait briefly for Rutiva.exe to exit, run NSIS in passive mode (/P) for an automatic
    // in-place upgrade without wizard clicks, clean up the temp file, and relaunch Rutiva.
    let script = format!(
        "Start-Sleep -Milliseconds 900; \
         $p = Start-Process -FilePath '{installer_ps}' -ArgumentList '/P' -Verb RunAs -PassThru -Wait; \
         Remove-Item -Path '{installer_ps}' -Force -ErrorAction SilentlyContinue; \
         if ($p -and $p.ExitCode -eq 0) {{ {relaunch_cmd} }}"
    );

    Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo iniciar el asistente de actualización: {e}"))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parsing_and_comparison() {
        assert_eq!(parse_semver("1.0.2"), Some((1, 0, 2)));
        assert_eq!(parse_semver("v1.1.0"), Some((1, 1, 0)));
        assert_eq!(parse_semver("V2.3.4-rc.1"), Some((2, 3, 4)));
        assert_eq!(parse_semver("invalid"), None);

        assert!(is_newer_version("1.0.2", "1.1.0"));
        assert!(is_newer_version("1.1.0", "1.1.1"));
        assert!(is_newer_version("1.1.0", "2.0.0"));
        assert!(!is_newer_version("1.1.0", "1.1.0"));
        assert!(!is_newer_version("1.2.0", "1.1.9"));
    }

    #[test]
    fn download_url_allowlist_blocks_untrusted_hosts() {
        assert!(is_trusted_download_url(
            "https://github.com/Manolodios/Rutiva/releases/download/v1.2.0/Rutiva-Setup.exe"
        ));
        assert!(is_trusted_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset-123/Rutiva-Setup.exe"
        ));
        assert!(!is_trusted_download_url(
            "http://github.com/Manolodios/Rutiva/releases/download/v1.2.0/Rutiva-Setup.exe"
        ));
        assert!(!is_trusted_download_url(
            "https://github.com/other/repo/releases/download/v1.2.0/Rutiva-Setup.exe"
        ));
        assert!(!is_trusted_download_url(
            "https://evil.example.com/Rutiva-Setup.exe"
        ));
    }
}
