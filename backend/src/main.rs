//! Rutiva backend binary entrypoint (Axum + SQLx + Tokio).
//!
//! Optional CLI flags:
//!   --init-db-only   Create tables (+ seed/refresh demo) and exit.
//!   --refresh-demo   Move demo tenant dates to today and exit.

use std::net::SocketAddr;
use std::sync::Arc;

use tracing_subscriber::{EnvFilter, fmt};

use rutiva_backend::core::cache::Cache;
use rutiva_backend::core::config::{APP_VERSION, Settings};
use rutiva_backend::db::DbPool;
use rutiva_backend::db::init_db::{init_db, refresh_demo_dates};
use rutiva_backend::{AppState, create_app, initialize_database_resilient, spawn_demo_refresh_task};

#[tokio::main]
async fn main() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    fmt().with_env_filter(filter).init();

    let settings = match Settings::from_env() {
        Ok(s) => Arc::new(s),
        Err(err) => {
            tracing::error!("{err}");
            std::process::exit(1);
        }
    };

    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.iter().any(|a| a == "--init-db-only") {
        let db = DbPool::connect(&settings.database_url)
            .await
            .expect("Failed to connect to database for --init-db-only");
        init_db(
            &db,
            &settings.report_timezone,
            settings.seed_demo_data,
            settings.demo_auto_refresh,
        )
        .await
        .expect("Failed to initialize database");
        tracing::info!("Database initialized successfully.");
        return;
    }

    if args.iter().any(|a| a == "--refresh-demo") {
        let db = DbPool::connect(&settings.database_url)
            .await
            .expect("Failed to connect to database for --refresh-demo");
        let moved = refresh_demo_dates(&db, &settings.report_timezone, None)
            .await
            .expect("Failed to refresh demo dates");
        tracing::info!("Demo refresh complete ({moved} days moved).");
        return;
    }

    let cache = Cache::new_memory();
    cache.connect(&settings.redis_url).await;
    if settings.is_production() && cache.backend().await == "memory" {
        tracing::warn!(
            "CACHE: Redis NO disponible en producción — rate-limit de login y revocación \
             de tokens usan memoria volátil (se pierden al reiniciar). Configura REDIS_URL."
        );
    }

    let db = match DbPool::connect(&settings.database_url).await {
        Ok(pool) => {
            initialize_database_resilient(&pool, &settings).await;
            pool
        }
        Err(err) => {
            tracing::warn!(
                "Base de datos no disponible al arrancar ({err}); la API levanta en modo degradado."
            );
            DbPool::connect_lazy(&settings.database_url).unwrap_or_else(|e| {
                tracing::error!("DATABASE_URL inválida: {e}");
                std::process::exit(1);
            })
        }
    };

    let _demo_task = if settings.demo_auto_refresh {
        tracing::info!(
            "Demo: refresco automático diario activo ({}).",
            settings.report_timezone
        );
        Some(spawn_demo_refresh_task(
            db.clone(),
            settings.report_timezone.clone(),
        ))
    } else {
        None
    };

    let addr_str = format!("{}:{}", settings.host, settings.port);
    let addr: SocketAddr = addr_str.parse().unwrap_or_else(|e| {
        tracing::error!("Dirección inválida {addr_str}: {e}");
        std::process::exit(1);
    });

    let state = AppState {
        settings,
        db,
        cache,
    };

    let app = create_app(state);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|e| {
            tracing::error!("No se pudo abrir el puerto {addr}: {e}");
            std::process::exit(1);
        });

    tracing::info!("Rutiva API v{APP_VERSION} escuchando en http://{addr}");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .expect("HTTP server exited unexpectedly");
}
