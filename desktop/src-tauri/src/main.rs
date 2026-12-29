//! Rutiva desktop application (Tauri v2 / Rust).
//!
//! Lightweight native desktop client that connects directly to the cloud Rutiva
//! server so office staff and Android drivers share the same live database,
//! licenses, and real-time fleet tracking — with no local backend binary.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod updater;

use std::env;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::webview::NewWindowResponse;
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;
use url::Url;

use crate::updater::{
    CURRENT_VERSION, SharedUpdater, UpdateInfo, UpdateProgress, download_and_install,
    fetch_latest_release,
};

const DEFAULT_SERVER_URL: &str = "https://rutascan.onrender.com";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(90);
const SLOW_HINT_AFTER: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum StartupState {
    Connecting { server_url: String, slow: bool },
    Failed { server_url: String, message: String },
    Ready,
}

struct SharedStartup(Mutex<StartupState>);
struct SharedServerUrl(Url);
struct ConnectingGuard(Arc<AtomicBool>);

/// Normalize a raw server URL (trim whitespace & trailing slashes) and parse it.
fn parse_server_url(raw: &str) -> Option<Url> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    match parsed.scheme() {
        "http" | "https" if parsed.host_str().is_some() => Some(parsed),
        _ => None,
    }
}

/// Resolve the Rutiva server URL from runtime `RUTIVA_SERVER_URL`, compile-time
/// `RUTIVA_SERVER_URL`, or the production default.
fn resolve_server_url() -> Url {
    if let Ok(runtime) = env::var("RUTIVA_SERVER_URL")
        && let Some(url) = parse_server_url(&runtime)
    {
        return url;
    }
    if let Some(compile_time) = option_env!("RUTIVA_SERVER_URL")
        && let Some(url) = parse_server_url(compile_time)
    {
        return url;
    }
    Url::parse(DEFAULT_SERVER_URL).expect("valid DEFAULT_SERVER_URL")
}

fn server_home_url(base: &Url) -> Url {
    let mut url = base.clone();
    url.set_path("/app/");
    url.set_query(None);
    url.set_fragment(None);
    url
}

fn server_health_url(base: &Url) -> Url {
    let mut url = base.clone();
    url.set_path("/health");
    url.set_query(None);
    url.set_fragment(None);
    url
}

#[tauri::command]
fn get_startup_state(state: State<'_, SharedStartup>) -> StartupState {
    state.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tauri::command]
fn retry_connect(
    app: tauri::AppHandle,
    server: State<'_, SharedServerUrl>,
    guard: State<'_, ConnectingGuard>,
) {
    spawn_connect_task(app, server.0.clone(), Arc::clone(&guard.0));
}

#[tauri::command]
fn get_desktop_version() -> String {
    CURRENT_VERSION.to_string()
}

#[tauri::command]
async fn check_for_update() -> Result<UpdateInfo, String> {
    fetch_latest_release().await
}

#[tauri::command]
fn get_update_status(state: State<'_, SharedUpdater>) -> UpdateProgress {
    state.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tauri::command]
async fn install_update(
    app: tauri::AppHandle,
    download_url: String,
    target_version: String,
) -> Result<(), String> {
    download_and_install(app, download_url, target_version).await
}

fn set_startup_state(handle: &tauri::AppHandle, next: StartupState) {
    if let Some(shared) = handle.try_state::<SharedStartup>() {
        let mut guard = shared.0.lock().unwrap_or_else(|e| e.into_inner());
        *guard = next.clone();
    }
    if let Some(win) = handle.get_webview_window("main")
        && let Ok(payload) = serde_json::to_string(&next)
    {
        let _ = win.eval(format!(
            "if (window.__rutivaApplyState) window.__rutivaApplyState({payload});"
        ));
    }
}

fn spawn_connect_task(handle: tauri::AppHandle, server_url: Url, connecting: Arc<AtomicBool>) {
    if connecting
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    tauri::async_runtime::spawn(async move {
        let display_url = server_url.as_str().trim_end_matches('/').to_string();
        let health_url = server_health_url(&server_url);
        let home_url = server_home_url(&server_url);

        set_startup_state(
            &handle,
            StartupState::Connecting {
                server_url: display_url.clone(),
                slow: false,
            },
        );

        let client = match reqwest::Client::builder()
            .user_agent(format!("Rutiva-Desktop/{CURRENT_VERSION}"))
            .timeout(Duration::from_secs(10))
            .build()
        {
            Ok(c) => c,
            Err(err) => {
                set_startup_state(
                    &handle,
                    StartupState::Failed {
                        server_url: display_url,
                        message: format!("No se pudo inicializar el cliente de red: {err}"),
                    },
                );
                connecting.store(false, Ordering::SeqCst);
                return;
            }
        };

        let started = Instant::now();
        let mut slow_notified = false;
        let mut last_error = String::new();

        while started.elapsed() < CONNECT_TIMEOUT {
            match client.get(health_url.clone()).send().await {
                Ok(resp) if resp.status().is_success() => {
                    set_startup_state(&handle, StartupState::Ready);
                    if let Some(win) = handle.get_webview_window("main") {
                        let _ = win.navigate(home_url);
                    }
                    connecting.store(false, Ordering::SeqCst);
                    return;
                }
                Ok(resp) => {
                    last_error = format!("El servidor respondió con estado HTTP {}.", resp.status().as_u16());
                }
                Err(err) => {
                    last_error = if err.is_timeout() {
                        "Tiempo de espera agotado al contactar el servidor.".to_string()
                    } else if err.is_connect() {
                        "No hay conexión con el servidor. Verifique su acceso a internet.".to_string()
                    } else {
                        format!("Error de conexión: {err}")
                    };
                }
            }

            if !slow_notified && started.elapsed() >= SLOW_HINT_AFTER {
                slow_notified = true;
                set_startup_state(
                    &handle,
                    StartupState::Connecting {
                        server_url: display_url.clone(),
                        slow: true,
                    },
                );
            }

            tokio::time::sleep(Duration::from_secs(2)).await;
        }

        let message = if last_error.is_empty() {
            "El servidor no respondió a tiempo. Verifique su conexión a internet e intente nuevamente."
                .to_string()
        } else {
            last_error
        };

        set_startup_state(
            &handle,
            StartupState::Failed {
                server_url: display_url,
                message,
            },
        );
        connecting.store(false, Ordering::SeqCst);
    });
}

/// Returns true for URLs that should load inside the Rutiva desktop webview.
fn is_internal_url(raw: &str, server_url: &Url) -> bool {
    if raw == "about:blank" || raw.starts_with("blob:") || raw.starts_with("data:") {
        return true;
    }
    let Ok(parsed) = Url::parse(raw) else {
        return false;
    };
    match parsed.scheme() {
        "tauri" => true,
        "http" | "https" => {
            let host = parsed.host_str().unwrap_or("");
            if host == "tauri.localhost" {
                return true;
            }
            if parsed.scheme() == server_url.scheme()
                && parsed.host_str() == server_url.host_str()
                && parsed.port_or_known_default() == server_url.port_or_known_default()
            {
                return true;
            }
            // Allow the SecurityView embedded OpenStreetMap iframe inside the dashboard
            parsed.scheme() == "https"
                && host == "www.openstreetmap.org"
                && parsed.path().starts_with("/export/embed.html")
        }
        _ => false,
    }
}

fn main() {
    let server_url = resolve_server_url();
    let display_url = server_url.as_str().trim_end_matches('/').to_string();
    let connecting = Arc::new(AtomicBool::new(false));

    let nav_server = server_url.clone();
    let new_win_server = server_url.clone();
    let startup_server = server_url.clone();
    let startup_connecting = Arc::clone(&connecting);

    tauri::Builder::default()
        .manage(SharedStartup(Mutex::new(StartupState::Connecting {
            server_url: display_url,
            slow: false,
        })))
        .manage(SharedServerUrl(server_url))
        .manage(ConnectingGuard(connecting))
        .manage(SharedUpdater::default())
        .invoke_handler(tauri::generate_handler![
            get_startup_state,
            retry_connect,
            get_desktop_version,
            check_for_update,
            get_update_status,
            install_update,
        ])
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
        }))
        .setup(move |app| {
            let nav_handle = app.handle().clone();
            let new_win_handle = app.handle().clone();
            let _win = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Rutiva")
                .inner_size(1440.0, 900.0)
                .min_inner_size(1024.0, 700.0)
                .resizable(true)
                .on_navigation(move |url| {
                    let s = url.as_str();
                    if is_internal_url(s, &nav_server) {
                        return true;
                    }
                    let _ = nav_handle.opener().open_url(s, None::<&str>);
                    false
                })
                .on_new_window(move |url, _features| {
                    let s = url.as_str();
                    if s.starts_with("blob:") || s.starts_with("data:") {
                        return NewWindowResponse::Allow;
                    }
                    if !is_internal_url(s, &new_win_server) {
                        let _ = new_win_handle.opener().open_url(s, None::<&str>);
                        return NewWindowResponse::Deny;
                    }
                    NewWindowResponse::Allow
                })
                .build()?;

            spawn_connect_task(app.handle().clone(), startup_server, startup_connecting);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Rutiva desktop app");
}

#[cfg(test)]
mod tests {
    use super::{is_internal_url, parse_server_url, server_health_url, server_home_url};
    use url::Url;

    #[test]
    fn server_url_normalization_and_paths() {
        let base = parse_server_url("  https://rutascan.onrender.com/  ").unwrap();
        assert_eq!(server_home_url(&base).as_str(), "https://rutascan.onrender.com/app/");
        assert_eq!(server_health_url(&base).as_str(), "https://rutascan.onrender.com/health");
        assert!(parse_server_url("ftp://rutascan.onrender.com").is_none());
        assert!(parse_server_url("   ").is_none());
    }

    #[test]
    fn internal_url_checks_exact_origin_and_embed_allowlist() {
        let server = Url::parse("https://rutascan.onrender.com").unwrap();

        assert!(is_internal_url("https://rutascan.onrender.com/app/", &server));
        assert!(is_internal_url("https://rutascan.onrender.com/api/v1/pod/abc", &server));
        assert!(is_internal_url("tauri://localhost/index.html", &server));
        assert!(is_internal_url("http://tauri.localhost/index.html", &server));
        assert!(is_internal_url("https://tauri.localhost/index.html", &server));
        assert!(is_internal_url("blob:https://rutascan.onrender.com/1234", &server));
        assert!(is_internal_url("data:image/png;base64,AAAA", &server));
        assert!(is_internal_url("about:blank", &server));
        assert!(is_internal_url(
            "https://www.openstreetmap.org/export/embed.html?bbox=-67,10,-66,11",
            &server
        ));

        // Must reject scheme downgrade, host spoofing, and external sites
        assert!(!is_internal_url("http://rutascan.onrender.com/app/", &server));
        assert!(!is_internal_url("https://rutascan.onrender.com.evil.com/", &server));
        assert!(!is_internal_url("https://rutascan.onrender.com:8443/app/", &server));
        assert!(!is_internal_url("http://127.0.0.1:8000/app/", &server));
        assert!(!is_internal_url(
            "https://www.openstreetmap.org/?mlat=10&mlon=-66",
            &server
        ));
        assert!(!is_internal_url("https://example.com", &server));
    }
}
