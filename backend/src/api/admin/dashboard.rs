//! Admin dashboard endpoints (/api/v1/admin/dashboard/*).

use axum::{
    Json, Router,
    extract::State,
    routing::get,
};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::Value;

use crate::AppState;
use crate::api::deps::ActiveStaffUser;
use crate::error::{AppError, QueryParams};
use crate::services::dashboard;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/summary", get(summary))
        .route("/live-map", get(live_map))
        .route("/activity", get(activity))
}

#[derive(Debug, Deserialize)]
struct DayQuery {
    day: Option<NaiveDate>,
}

async fn summary(
    State(state): State<AppState>,
    ActiveStaffUser { company, .. }: ActiveStaffUser,
    QueryParams(q): QueryParams<DayQuery>,
) -> Result<Json<Value>, AppError> {
    let data = dashboard::dashboard_summary(
        &state.db,
        &company,
        &state.settings.report_timezone,
        q.day,
    )
    .await?;
    Ok(Json(data))
}

async fn live_map(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    QueryParams(q): QueryParams<DayQuery>,
) -> Result<Json<Value>, AppError> {
    let data = dashboard::live_map(
        &state.db,
        user.company_id,
        &state.settings.report_timezone,
        q.day,
    )
    .await?;
    Ok(Json(data))
}

#[derive(Debug, Deserialize)]
struct ActivityQuery {
    limit: Option<i64>,
}

async fn activity(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    QueryParams(q): QueryParams<ActivityQuery>,
) -> Result<Json<Vec<Value>>, AppError> {
    let limit = q.limit.unwrap_or(25);
    if !(1..=200).contains(&limit) {
        return Err(AppError::validation("limit", "Debe estar entre 1 y 200"));
    }
    let data = dashboard::recent_activity(&state.db, user.company_id, limit).await?;
    Ok(Json(data))
}
