//! Admin report export endpoints (/api/v1/admin/reports/*).

use axum::{
    Router,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use chrono::{Duration, NaiveDate};
use serde::Deserialize;
use uuid::Uuid;

use crate::AppState;
use crate::api::deps::ActiveStaffUser;
use crate::core::geo::local_today;
use crate::error::{AppError, QueryParams};
use crate::services::reports;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/deliveries.xlsx", get(deliveries_xlsx))
        .route("/deliveries.pdf", get(deliveries_pdf))
}

#[derive(Debug, Deserialize)]
struct ReportQuery {
    date_from: Option<NaiveDate>,
    date_to: Option<NaiveDate>,
    route_id: Option<Uuid>,
}

fn resolve_and_validate_range(
    q: &ReportQuery,
    tz_name: &str,
) -> Result<(NaiveDate, NaiveDate), AppError> {
    let today = local_today(tz_name);
    let date_from = q.date_from.unwrap_or_else(|| today - Duration::days(6));
    let date_to = q.date_to.unwrap_or(today);
    if date_to < date_from {
        return Err(AppError::unprocessable(
            "date_to debe ser >= date_from.",
            "INVALID_RANGE",
        ));
    }
    if (date_to - date_from).num_days() > 366 {
        return Err(AppError::unprocessable(
            "Rango máximo: 366 días.",
            "RANGE_TOO_WIDE",
        ));
    }
    Ok((date_from, date_to))
}

async fn deliveries_xlsx(
    State(state): State<AppState>,
    ActiveStaffUser { user, company }: ActiveStaffUser,
    QueryParams(q): QueryParams<ReportQuery>,
) -> Result<Response, AppError> {
    let tz = &state.settings.report_timezone;
    let (date_from, date_to) = resolve_and_validate_range(&q, tz)?;

    let rows = reports::fetch_delivery_rows(
        &state.db,
        &state.settings,
        user.company_id,
        date_from,
        date_to,
        q.route_id,
        tz,
    )
    .await?;
    let summary =
        reports::fetch_route_summary(&state.db, user.company_id, date_from, date_to).await?;
    let company_name = company.name.clone();
    let tz_owned = tz.clone();

    let content = tokio::task::spawn_blocking(move || {
        reports::build_deliveries_xlsx(&rows, &summary, &company_name, &tz_owned)
    })
    .await
    .map_err(|_| AppError::internal("Error generando Excel."))?
    .map_err(|e| AppError::internal(format!("Error generando Excel: {e}")))?;

    let filename = format!(
        "rutiva_entregas_{}_{}.xlsx",
        date_from.format("%Y-%m-%d"),
        date_to.format("%Y-%m-%d")
    );
    let mut resp = (StatusCode::OK, content).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
    );
    if let Ok(cd) = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\"")) {
        resp.headers_mut().insert(header::CONTENT_DISPOSITION, cd);
    }
    Ok(resp)
}

async fn deliveries_pdf(
    State(state): State<AppState>,
    ActiveStaffUser { user, company }: ActiveStaffUser,
    QueryParams(q): QueryParams<ReportQuery>,
) -> Result<Response, AppError> {
    let tz = &state.settings.report_timezone;
    let (date_from, date_to) = resolve_and_validate_range(&q, tz)?;

    let rows = reports::fetch_delivery_rows(
        &state.db,
        &state.settings,
        user.company_id,
        date_from,
        date_to,
        q.route_id,
        tz,
    )
    .await?;
    let summary =
        reports::fetch_route_summary(&state.db, user.company_id, date_from, date_to).await?;
    let company_name = company.name.clone();

    let content = tokio::task::spawn_blocking(move || {
        reports::build_deliveries_pdf(&rows, &summary, &company_name, date_from, date_to)
    })
    .await
    .map_err(|_| AppError::internal("Error generando PDF."))?;

    let filename = format!(
        "rutiva_entregas_{}_{}.pdf",
        date_from.format("%Y-%m-%d"),
        date_to.format("%Y-%m-%d")
    );
    let mut resp = (StatusCode::OK, content).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    if let Ok(cd) = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\"")) {
        resp.headers_mut().insert(header::CONTENT_DISPOSITION, cd);
    }
    Ok(resp)
}
