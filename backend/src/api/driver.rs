//! Driver portal read-only endpoints (/api/v1/driver/*).

use axum::{
    Json, Router,
    extract::State,
    routing::get,
};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::AppState;
use crate::api::deps::ActiveDriverUser;
use crate::error::{AppError, PathParam, QueryParams};
use crate::services::driver_portal;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/today", get(today))
        .route("/history", get(history))
        .route("/routes/{route_id}", get(route_detail))
}

async fn today(
    State(state): State<AppState>,
    ActiveDriverUser { user, .. }: ActiveDriverUser,
) -> Result<Json<Value>, AppError> {
    let data = driver_portal::driver_today(
        &state.db,
        &state.settings,
        user.company_id,
        &user,
        &state.settings.report_timezone,
    )
    .await?;
    Ok(Json(data))
}

#[derive(Debug, Deserialize)]
struct HistoryQuery {
    days: Option<i64>,
}

async fn history(
    State(state): State<AppState>,
    ActiveDriverUser { user, .. }: ActiveDriverUser,
    QueryParams(q): QueryParams<HistoryQuery>,
) -> Result<Json<Value>, AppError> {
    let days = q.days.unwrap_or(14);
    if !(1..=60).contains(&days) {
        return Err(AppError::validation("days", "Debe estar entre 1 y 60"));
    }
    let data = driver_portal::driver_history(
        &state.db,
        &state.settings,
        user.company_id,
        user.id,
        &state.settings.report_timezone,
        days,
    )
    .await?;
    Ok(Json(data))
}

async fn route_detail(
    State(state): State<AppState>,
    ActiveDriverUser { user, .. }: ActiveDriverUser,
    PathParam(route_id): PathParam<Uuid>,
) -> Result<Json<Value>, AppError> {
    let Some(data) = driver_portal::driver_route_detail(
        &state.db,
        &state.settings,
        user.company_id,
        user.id,
        route_id,
    )
    .await?
    else {
        return Err(AppError::not_found("Ruta no encontrada.", "ROUTE_NOT_FOUND"));
    };
    Ok(Json(data))
}
