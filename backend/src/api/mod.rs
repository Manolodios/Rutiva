pub mod admin;
pub mod auth;
pub mod deps;
pub mod driver;
pub mod mobile;
pub mod platform;
pub mod pod;
pub mod public;

use axum::Router;

use crate::AppState;

pub fn v1_router(max_upload_mb: usize) -> Router<AppState> {
    Router::new()
        .nest("/mobile", mobile::router(max_upload_mb))
        .nest("/driver", driver::router())
        .nest("/admin", admin::router())
        .nest("/platform", platform::router())
        .nest("/pod", pod::router())
        .nest("/public", public::router())
}
