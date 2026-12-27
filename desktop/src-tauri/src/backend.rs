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

        let backend_dir = project.join("backend");
        let work_dir = if backend_dir.is_dir() {
            backend_dir
        } else {
            project.to_path_buf()
        };

        let redis_url = env::var("REDIS_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "disabled".to_string());

        let mut cmd = Command::new(binary);
        cmd.current_dir(&work_dir)
            .env("DATABASE_URL", "sqlite://./rutascan_demo.db")
            .env("REDIS_URL", redis_url)
            .env("SEED_DEMO_DATA", "true")
            .env("DEMO_AUTO_REFRESH", "true")
            .env("WEB_DIR", project.join("web"))
            .env("LANDING_DIR", project.join("landing"))
            .env("UPLOAD_DIR", project.join("uploads"))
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

/// Locate the Rutiva project root folder.
///
/// Search order:
///   1. `RUTASCAN_PROJECT` environment variable
///   2. `%LOCALAPPDATA%/RutaScan/project.txt` (written by `tools/instalar_escritorio.ps1`)
///   3. Ancestor directories of the running executable (up to 6 levels)
///   4. Current working directory and its ancestors
pub fn find_project() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(p) = env::var("RUTASCAN_PROJECT") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed));
        }
    }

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
    candidates.push(project.join(BACKEND_BIN_NAME));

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
    let req = format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nConnection: close\r\n\r\n");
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
}
