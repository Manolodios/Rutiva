//! Rutiva Rust backend library: AppState, router factory, CORS, static mounts, health.

pub mod api;
pub mod core;
pub mod db;
pub mod error;
pub mod middleware;
pub mod models;
pub mod schemas;
pub mod services;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderName, HeaderValue, Method, header},
    middleware as axum_mw,
    response::Redirect,
    routing::get,
};
use serde_json::{Value, json};
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::services::ServeDir;

use crate::core::cache::Cache;
use crate::core::config::{APP_VERSION, Settings};
use crate::core::geo::seconds_until_next_midnight;
use crate::db::DbPool;
use crate::db::init_db::{init_db, refresh_demo_dates};
use crate::middleware::license::license_guard_middleware;
use crate::middleware::security_headers::security_headers_middleware;

#[derive(Clone)]
pub struct AppState {
    pub settings: Arc<Settings>,
    pub db: DbPool,
    pub cache: Cache,
}

pub fn resolve_project_root() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if cwd.join("web").join("index.html").is_file()
        || cwd.join("landing").join("index.html").is_file()
    {
        return cwd;
    }
    if let Some(parent) = cwd.parent()
        && (parent.join("web").join("index.html").is_file()
            || parent.join("landing").join("index.html").is_file())
    {
        return parent.to_path_buf();
    }
    cwd
}

pub fn build_cors_layer(settings: &Settings) -> Option<CorsLayer> {
    let mut origins = settings.cors_origin_list();
    if settings.is_production() && origins.len() == 1 && origins[0] == "*" {
        origins.clear();
    }
    if origins.is_empty() {
        return None;
    }

    let allow_origin = if origins.len() == 1 && origins[0] == "*" {
        AllowOrigin::mirror_request()
    } else {
        let parsed: Vec<HeaderValue> = origins
            .iter()
            .filter_map(|o| HeaderValue::from_str(o).ok())
            .collect();
        AllowOrigin::list(parsed)
    };

    Some(
        CorsLayer::new()
            .allow_origin(allow_origin)
            .allow_credentials(true)
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
                Method::OPTIONS,
            ])
            .allow_headers([
                header::AUTHORIZATION,
                header::CONTENT_TYPE,
                HeaderName::from_static("x-platform-key"),
                HeaderName::from_static("x-license-key"),
                HeaderName::from_static("x-device-uuid"),
                HeaderName::from_static("x-device-platform"),
                HeaderName::from_static("x-app-version"),
            ])
            .expose_headers([header::CONTENT_DISPOSITION]),
    )
}

async fn health(State(state): State<AppState>) -> Json<Value> {
    let db_ok = state.db.ping().await;
    let cache_backend = state.cache.backend().await;
    Json(json!({
        "status": if db_ok { "ok" } else { "degraded" },
        "version": APP_VERSION,
        "database": if db_ok { "up" } else { "down" },
        "cache_backend": cache_backend,
        "environment": state.settings.environment,
    }))
}

pub fn create_app(state: AppState) -> Router {
    let project_root = resolve_project_root();

    let upload_dir = PathBuf::from(&state.settings.upload_dir);
    let _ = std::fs::create_dir_all(&upload_dir);

    let web_path = if !state.settings.web_dir.trim().is_empty() {
        PathBuf::from(&state.settings.web_dir)
    } else {
        project_root.join("web")
    };

    let landing_path = if !state.settings.landing_dir.trim().is_empty() {
        PathBuf::from(&state.settings.landing_dir)
    } else {
        project_root.join("landing")
    };

    let api_prefix = state.settings.api_v1_prefix.clone();

    let mut router = Router::new()
        .route("/health", get(health))
        .nest("/auth", api::auth::router())
        .nest(&api_prefix, api::v1_router(state.settings.max_upload_mb))
        .nest_service("/uploads", ServeDir::new(&upload_dir));

    if web_path.join("index.html").is_file() {
        router = router
            .route("/app", get(|| async { Redirect::temporary("/app/") }))
            .nest_service("/app/", ServeDir::new(&web_path).append_index_html_on_directories(true));
    } else {
        router = router
            .route("/app", get(|| async { Redirect::temporary("/health") }))
            .route("/app/", get(|| async { Redirect::temporary("/health") }));
    }

    if Path::new(&landing_path).join("index.html").is_file() {
        router = router.fallback_service(
            ServeDir::new(&landing_path).append_index_html_on_directories(true),
        );
    } else {
        router = router.route("/", get(|| async { Redirect::temporary("/app/") }));
    }

    // Middleware execution order: last .layer() added runs FIRST on incoming requests.
    // 1. security_headers_middleware (outermost)
    // 2. CORS (if enabled)
    // 3. license_guard_middleware (guards /api/v1/mobile/*)
    let mut app = router
        .layer(axum_mw::from_fn_with_state(
            state.clone(),
            license_guard_middleware,
        ));

    if let Some(cors) = build_cors_layer(&state.settings) {
        app = app.layer(cors);
    }

    app.layer(axum_mw::from_fn_with_state(
        state.clone(),
        security_headers_middleware,
    ))
    .with_state(state)
}

/// Initialize DB resiliently: if DB is temporarily unreachable at startup (e.g. Supabase
/// pooler circuit breaker), keep API alive in degraded mode rather than crash-looping.
pub async fn initialize_database_resilient(db: &DbPool, settings: &Settings) {
    match init_db(
        db,
        &settings.report_timezone,
        settings.seed_demo_data,
        settings.demo_auto_refresh,
    )
    .await
    {
        Ok(()) => {}
        Err(err) => {
            tracing::warn!(
                "Base de datos no disponible o error en inicialización al arrancar ({err}); \
                 la API sigue en modo degradado y se recuperará cuando la base vuelva."
            );
        }
    }
}

/// Spawns the daily midnight demo refresh background task.
pub fn spawn_demo_refresh_task(
    db: DbPool,
    tz_name: String,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            let secs = seconds_until_next_midnight(&tz_name, None);
            tokio::time::sleep(Duration::from_secs_f64(secs)).await;
            match refresh_demo_dates(&db, &tz_name, None).await {
                Ok(moved) if moved > 0 => {
                    tracing::info!("Demo refrescada automáticamente: {moved} día(s).");
                }
                Ok(_) => {}
                Err(err) => {
                    tracing::error!("No se pudo refrescar la demo automáticamente: {err}");
                    tokio::time::sleep(Duration::from_secs(3600)).await;
                }
            }
        }
    })
}
