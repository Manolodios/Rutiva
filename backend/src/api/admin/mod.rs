pub mod dashboard;
pub mod license;
pub mod products;
pub mod reports;
pub mod routes;
pub mod security;
pub mod trucks;
pub mod users;

use axum::Router;

use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .nest("/dashboard", dashboard::router())
        .nest("/trucks", trucks::router())
        .nest("/users", users::router())
        .nest("/products", products::router())
        .nest("/routes", routes::router())
        .nest("/license", license::router())
        .nest("/reports", reports::router())
        .nest("/security-events", security::router())
}
