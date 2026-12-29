//! Rutiva desktop application (Tauri v2 / Rust).
//!
//! Opens the Rutiva web panel in a native desktop window, automatically starts
//! the Rust backend (`rutiva-backend`) if not already running, and stops it cleanly
//! when the application closes.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backend;
mod updater;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::webview::NewWindowResponse;
use tauri::{Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;
use url::Url;

use crate::backend::{
    BackendProcess, HOME_URL, PORT, find_backend_binary, find_project, health_check,
};
use crate::updater::{
    CURRENT_VERSION, SharedUpdater, UpdateInfo, UpdateProgress, download_and_install,
    fetch_latest_release,
};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum StartupState {
    Loading,
    Missing { searched: String },
    Failed { message: String },
    Ready,
}

struct SharedStartup(Mutex<StartupState>);
struct SharedBackend(Arc<BackendProcess>);

#[tauri::command]
fn get_startup_state(state: State<'_, SharedStartup>) -> StartupState {
    state.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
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
    backend: State<'_, SharedBackend>,
    download_url: String,
    target_version: String,
) -> Result<(), String> {
    let proc = Arc::clone(&backend.0);
    download_and_install(app, proc, download_url, target_version).await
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

/// Returns true for URLs that should load inside the Rutiva desktop webview.
fn is_internal_url(raw: &str) -> bool {
    if raw == "about:blank" || raw.starts_with("blob:") || raw.starts_with("data:") {
        return true;
    }
    let Ok(parsed) = Url::parse(raw) else {
        return false;
    };
    match parsed.scheme() {
        "tauri" => true,
        "http" => {
            let host = parsed.host_str().unwrap_or("");
            let port = parsed.port_or_known_default();
            (host == "127.0.0.1" && port == Some(PORT)) || host == "tauri.localhost"
        }
        "https" => {
            let host = parsed.host_str().unwrap_or("");
            if host == "tauri.localhost" {
                return true;
            }
            // Allow the SecurityView embedded OpenStreetMap iframe inside the dashboard
            host == "www.openstreetmap.org" && parsed.path().starts_with("/export/embed.html")
        }
        _ => false,
    }
}

fn main() {
    let process = Arc::new(BackendProcess::new());
    let process_on_exit = Arc::clone(&process);
    let process_for_state = Arc::clone(&process);

    let app = tauri::Builder::default()
        .manage(SharedStartup(Mutex::new(StartupState::Loading)))
        .manage(SharedBackend(process_for_state))
        .manage(SharedUpdater::default())
        .invoke_handler(tauri::generate_handler![
            get_startup_state,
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
                    if is_internal_url(s) {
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
                    if !is_internal_url(s) {
                        let _ = new_win_handle.opener().open_url(s, None::<&str>);
                        return NewWindowResponse::Deny;
                    }
                    NewWindowResponse::Allow
                })
                .build()?;

            let handle = app.handle().clone();
            let proc_clone = Arc::clone(&process);

            std::thread::spawn(move || {
                let project = find_project();
                let already_up = health_check();

                if !already_up {
                    match find_backend_binary(&project) {
                        Some(bin) => {
                            if let Err(err) = proc_clone.start(&project, &bin) {
                                eprintln!("Rutiva desktop: {err}");
                                set_startup_state(
                                    &handle,
                                    StartupState::Failed {
                                        message: format!(
                                            "No se pudo iniciar el servidor local: {err}"
                                        ),
                                    },
                                );
                                return;
                            }
                        }
                        None => {
                            set_startup_state(
                                &handle,
                                StartupState::Missing {
                                    searched: project.to_string_lossy().to_string(),
                                },
                            );
                            return;
                        }
                    }
                }

                // Poll /health for up to 75 seconds (750 x 100ms)
                let mut healthy = already_up;
                if !healthy {
                    for _ in 0..750 {
                        if health_check() {
                            healthy = true;
                            break;
                        }
                        if let Some(exit_code) = proc_clone.try_wait_exited() {
                            let detail = match exit_code {
                                Some(code) => format!(
                                    "El servidor local se detuvo inesperadamente (código {code}). \
                                     Verifique que el puerto {PORT} no esté ocupado."
                                ),
                                None => "El servidor local se detuvo inesperadamente.".to_string(),
                            };
                            set_startup_state(&handle, StartupState::Failed { message: detail });
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }

                if !healthy {
                    set_startup_state(
                        &handle,
                        StartupState::Failed {
                            message: format!(
                                "El servidor local no respondió en http://127.0.0.1:{PORT}/health \
                                 después de 75 segundos."
                            ),
                        },
                    );
                    return;
                }

                set_startup_state(&handle, StartupState::Ready);
                if let Some(win) = handle.get_webview_window("main")
                    && let Ok(url) = HOME_URL.parse()
                {
                    let _ = win.navigate(url);
                }
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Rutiva desktop app");

    app.run(move |_handle, event| {
        if let RunEvent::Exit = event {
            process_on_exit.shutdown();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::is_internal_url;

    #[test]
    fn internal_url_checks_exact_origin_and_embed_allowlist() {
        assert!(is_internal_url("http://127.0.0.1:8000/app/"));
        assert!(is_internal_url("http://127.0.0.1:8000/api/v1/pod/abc"));
        assert!(is_internal_url("tauri://localhost/index.html"));
        assert!(is_internal_url("http://tauri.localhost/index.html"));
        assert!(is_internal_url("https://tauri.localhost/index.html"));
        assert!(is_internal_url("blob:http://127.0.0.1:8000/1234"));
        assert!(is_internal_url("data:image/png;base64,AAAA"));
        assert!(is_internal_url("about:blank"));
        assert!(is_internal_url(
            "https://www.openstreetmap.org/export/embed.html?bbox=-67,10,-66,11"
        ));

        // Must reject port-prefix spoofing and external sites
        assert!(!is_internal_url("http://127.0.0.1:80001/evil"));
        assert!(!is_internal_url("http://127.0.0.1:8000.evil.com/"));
        assert!(!is_internal_url("https://127.0.0.1:8000/app/"));
        assert!(!is_internal_url(
            "https://www.openstreetmap.org/?mlat=10&mlon=-66"
        ));
        assert!(!is_internal_url("https://example.com"));
    }
}
