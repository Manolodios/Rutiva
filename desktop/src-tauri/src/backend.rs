//! Backend discovery, health-check probing, process spawning, and clean shutdown.

use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

pub const PORT: u16 = 8000;
pub const HOME_URL: &str = "http://127.0.0.1:8000/app/";

#[cfg(windows)]
const BACKEND_BIN_NAME: &str = "rutiva-backend.exe";
#[cfg(not(windows))]
const BACKEND_BIN_NAME: &str = "rutiva-backend";

pub struct BackendProcess {
    child: Mutex<Option<Child>>,
}

impl Default for BackendProcess {
    fn default() -> Self {
        Self::new()
    }
}

/// Returns the writable directory for local user data (SQLite DB and uploads).
///
/// - On Windows: `%LOCALAPPDATA%\Rutiva` (fallback: `%USERPROFILE%\AppData\Local\Rutiva`)
/// - On other platforms: `$XDG_DATA_HOME/Rutiva` or `$HOME/.local/share/Rutiva`
pub fn app_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(local) = env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            return PathBuf::from(local).join("Rutiva");
        }
        if let Some(profile) = env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            return PathBuf::from(profile)
                .join("AppData")
                .join("Local")
                .join("Rutiva");
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(xdg).join("Rutiva");
        }
        if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("Rutiva");
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Convert a filesystem path to a SQLx-compatible SQLite URL matching
/// `backend/src/db/mod.rs::sqlite_connect_options`.
pub fn sqlite_url_for_path(db_path: &Path) -> String {
    let normalized = db_path.to_string_lossy().replace('\\', "/");
    if normalized.starts_with('/') {
        format!("sqlite://{normalized}")
    } else {
        format!("sqlite:///{normalized}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RuntimePaths {
    work_dir: PathBuf,
    database_url: String,
    upload_dir: PathBuf,
    web_dir: PathBuf,
    landing_dir: PathBuf,
}

fn resolve_static_dir(project: &Path, binary: &Path, name: &str) -> PathBuf {
    let mut candidates = Vec::new();
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join(name));
        candidates.push(dir.join("resources").join(name));
    }
    if let Some(bin_dir) = binary.parent() {
        candidates.push(bin_dir.join(name));
    }
    candidates.push(project.join(name));

    candidates
        .into_iter()
        .find(|p| p.join("index.html").is_file())
        .unwrap_or_else(|| project.join(name))
}

fn resolve_runtime_paths(project: &Path, binary: &Path, fallback_data_dir: &Path) -> RuntimePaths {
    let is_repo_checkout = project.join("backend").join("Cargo.toml").is_file();
    let (work_dir, database_url, upload_dir) = if is_repo_checkout {
        (
            project.join("backend"),
            "sqlite://./rutascan_demo.db".to_string(),
            project.join("uploads"),
        )
    } else {
        let db_path = fallback_data_dir.join("rutascan_demo.db");
        (
            fallback_data_dir.to_path_buf(),
            sqlite_url_for_path(&db_path),
            fallback_data_dir.join("uploads"),
        )
    };

    RuntimePaths {
        work_dir,
        database_url,
        upload_dir,
        web_dir: resolve_static_dir(project, binary, "web"),
        landing_dir: resolve_static_dir(project, binary, "landing"),
    }
}

impl BackendProcess {
    pub fn new() -> Self {
        Self {
            child: Mutex::new(None),
        }
    }

    pub fn start(&self, project: &Path, binary: &Path) -> Result<(), String> {
        let bind = env::var("RUTASCAN_BIND")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "127.0.0.1".to_string());

        let redis_url = env::var("REDIS_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "disabled".to_string());

        let data_dir = app_data_dir();
        let paths = resolve_runtime_paths(project, binary, &data_dir);

        if !paths.work_dir.is_dir() {
            fs::create_dir_all(&paths.work_dir).map_err(|e| {
                format!(
                    "No se pudo crear la carpeta de datos {}: {e}",
                    paths.work_dir.display()
                )
            })?;
        }
        if !paths.upload_dir.is_dir() {
            fs::create_dir_all(&paths.upload_dir).map_err(|e| {
                format!(
                    "No se pudo crear la carpeta de uploads {}: {e}",
                    paths.upload_dir.display()
                )
            })?;
        }

        let mut cmd = Command::new(binary);
        cmd.current_dir(&paths.work_dir)
            .env("DATABASE_URL", &paths.database_url)
            .env("REDIS_URL", redis_url)
            .env("SEED_DEMO_DATA", "true")
            .env("DEMO_AUTO_REFRESH", "true")
            .env("WEB_DIR", &paths.web_dir)
            .env("LANDING_DIR", &paths.landing_dir)
            .env("UPLOAD_DIR", &paths.upload_dir)
            .env("HOST", bind)
            .env("PORT", PORT.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let child = cmd
            .spawn()
            .map_err(|e| format!("No se pudo arrancar {}: {e}", binary.display()))?;

        let mut guard = self.child.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(child);
        Ok(())
    }

    pub fn try_wait_exited(&self) -> Option<Option<i32>> {
        let mut guard = self.child.lock().unwrap_or_else(|e| e.into_inner());
        let child = guard.as_mut()?;
        match child.try_wait() {
            Ok(Some(status)) => {
                let code = status.code();
                *guard = None;
                Some(code)
            }
            Ok(None) => None,
            Err(_) => None,
        }
    }

    pub fn shutdown(&self) {
        let mut guard = self.child.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut child) = guard.take() {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x08000000;
                let pid = child.id().to_string();
                let _ = Command::new("taskkill")
                    .args(["/pid", &pid, "/t", "/f"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for BackendProcess {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn is_bundled_app_dir(dir: &Path) -> bool {
    dir.join(BACKEND_BIN_NAME).is_file()
        && (dir.join("web").join("index.html").is_file()
            || dir.join("landing").join("index.html").is_file())
}

/// Locate the Rutiva application directory (installed bundle dir or repo root).
///
/// Search order:
///   1. `RUTASCAN_PROJECT` environment variable
///   2. Directory containing the running executable when bundled with
///      `rutiva-backend(.exe)` and `web/` or `landing/`
///   3. `%LOCALAPPDATA%/RutaScan/project.txt` (written by `tools/instalar_escritorio.ps1`)
///   4. Ancestor directories of the running executable (up to 7 levels)
///   5. Current working directory and its ancestors
pub fn find_project() -> PathBuf {
    if let Ok(p) = env::var("RUTASCAN_PROJECT") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }

    if let Ok(exe) = env::current_exe()
        && let Some(exe_dir) = exe.parent()
        && is_bundled_app_dir(exe_dir)
    {
        return exe_dir.to_path_buf();
    }

    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(base) = env::var_os("LOCALAPPDATA").or_else(|| env::var_os("HOME")) {
        let cfg = PathBuf::from(base).join("RutaScan").join("project.txt");
        if let Ok(saved) = fs::read_to_string(&cfg) {
            let trimmed = saved.trim_start_matches('\u{feff}').trim();
            if !trimmed.is_empty() {
                candidates.push(PathBuf::from(trimmed));
            }
        }
    }

    if let Ok(exe) = env::current_exe() {
        let mut dir = exe.parent().map(Path::to_path_buf);
        for _ in 0..7 {
            if let Some(d) = dir {
                candidates.push(d.clone());
                dir = d.parent().map(Path::to_path_buf);
            } else {
                break;
            }
        }
    }

    if let Ok(cwd) = env::current_dir() {
        let mut dir = Some(cwd);
        for _ in 0..4 {
            if let Some(d) = dir {
                candidates.push(d.clone());
                dir = d.parent().map(Path::to_path_buf);
            } else {
                break;
            }
        }
    }

    for c in &candidates {
        if c.join("backend").join("Cargo.toml").is_file()
            || c.join("web").join("index.html").is_file()
        {
            return c.clone();
        }
    }

    candidates
        .into_iter()
        .next()
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

/// Locate the compiled `rutiva-backend` executable.
pub fn find_backend_binary(project: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(custom) = env::var("RUTIVA_BACKEND_BIN") {
        let t = custom.trim();
        if !t.is_empty() {
            candidates.push(PathBuf::from(t));
        }
    }

    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join(BACKEND_BIN_NAME));
    }

    candidates.push(project.join(BACKEND_BIN_NAME));
    candidates.push(
        project
            .join("backend")
            .join("target")
            .join("release")
            .join(BACKEND_BIN_NAME),
    );
    candidates.push(
        project
            .join("backend")
            .join("target")
            .join("debug")
            .join(BACKEND_BIN_NAME),
    );

    candidates.into_iter().find(|p| p.is_file())
}

/// Perform a lightweight HTTP GET `/health` check against `127.0.0.1:8000`.
pub fn health_check() -> bool {
    let addr: SocketAddr = ([127, 0, 0, 1], PORT).into();
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
    let req =
        format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nConnection: close\r\n\r\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut buf = [0u8; 256];
    let Ok(n) = stream.read(&mut buf) else {
        return false;
    };
    let head = String::from_utf8_lossy(&buf[..n]);
    head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_project_discovers_repo_root() {
        let root = find_project();
        assert!(!root.as_os_str().is_empty());
    }

    #[test]
    fn find_backend_binary_respects_custom_path() {
        let tmp = std::env::temp_dir().join("rutiva_test_fake_bin");
        let _ = fs::write(&tmp, b"fake");
        // SAFETY: isolated unit test setting custom binary path
        unsafe { env::set_var("RUTIVA_BACKEND_BIN", &tmp) };
        let found = find_backend_binary(Path::new("."));
        unsafe { env::remove_var("RUTIVA_BACKEND_BIN") };
        let _ = fs::remove_file(&tmp);
        assert_eq!(found.as_deref(), Some(tmp.as_path()));
    }

    #[test]
    fn sqlite_url_handles_windows_and_unix_paths() {
        assert_eq!(
            sqlite_url_for_path(Path::new("/home/user/.local/share/Rutiva/rutascan_demo.db")),
            "sqlite:///home/user/.local/share/Rutiva/rutascan_demo.db"
        );
        assert_eq!(
            sqlite_url_for_path(Path::new(
                r"C:\Users\Juan\AppData\Local\Rutiva\rutascan_demo.db"
            )),
            "sqlite:///C:/Users/Juan/AppData/Local/Rutiva/rutascan_demo.db"
        );
    }

    #[test]
    fn resolve_runtime_paths_uses_data_dir_when_installed() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("rutiva_installed_test_{unique}"));
        let install_dir = base.join("Program Files").join("Rutiva");
        let data_dir = base.join("LocalAppData").join("Rutiva");
        fs::create_dir_all(install_dir.join("web")).unwrap();
        fs::create_dir_all(install_dir.join("landing")).unwrap();
        fs::write(install_dir.join("web").join("index.html"), b"<html></html>").unwrap();
        fs::write(
            install_dir.join("landing").join("index.html"),
            b"<html></html>",
        )
        .unwrap();
        let bin = install_dir.join(BACKEND_BIN_NAME);
        fs::write(&bin, b"bin").unwrap();

        assert!(is_bundled_app_dir(&install_dir));

        let paths = resolve_runtime_paths(&install_dir, &bin, &data_dir);
        assert_eq!(paths.work_dir, data_dir);
        assert_eq!(paths.upload_dir, data_dir.join("uploads"));
        assert_eq!(
            paths.database_url,
            sqlite_url_for_path(&data_dir.join("rutascan_demo.db"))
        );
        assert_eq!(paths.web_dir, install_dir.join("web"));
        assert_eq!(paths.landing_dir, install_dir.join("landing"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn resolve_runtime_paths_keeps_repo_layout_in_checkout() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let repo = std::env::temp_dir().join(format!("rutiva_repo_test_{unique}"));
        let data_dir = std::env::temp_dir().join(format!("rutiva_repo_data_{unique}"));
        fs::create_dir_all(repo.join("backend")).unwrap();
        fs::create_dir_all(repo.join("web")).unwrap();
        fs::create_dir_all(repo.join("landing")).unwrap();
        fs::write(repo.join("backend").join("Cargo.toml"), b"[package]\n").unwrap();
        fs::write(repo.join("web").join("index.html"), b"<html></html>").unwrap();
        fs::write(repo.join("landing").join("index.html"), b"<html></html>").unwrap();
        let bin = repo
            .join("backend")
            .join("target")
            .join("release")
            .join(BACKEND_BIN_NAME);

        let paths = resolve_runtime_paths(&repo, &bin, &data_dir);
        assert_eq!(paths.work_dir, repo.join("backend"));
        assert_eq!(paths.database_url, "sqlite://./rutascan_demo.db");
        assert_eq!(paths.upload_dir, repo.join("uploads"));
        assert_eq!(paths.web_dir, repo.join("web"));
        assert_eq!(paths.landing_dir, repo.join("landing"));

        let _ = fs::remove_dir_all(&repo);
        let _ = fs::remove_dir_all(&data_dir);
    }
}
