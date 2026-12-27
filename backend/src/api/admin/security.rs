//! Admin security events audit trail (/api/v1/admin/security-events).

use axum::{
    Json, Router,
    extract::State,
    routing::get,
};
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Deserializer};

use crate::AppState;
use crate::api::deps::ActiveStaffUser;
use crate::db::DbParam;
use crate::error::{AppError, QueryParams};
use crate::models::{Role, SecurityEventType};
use crate::schemas::admin::{SecurityEventOut, UserBrief};

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(list_security_events))
}

fn deserialize_opt_utc_datetime<'de, D>(deserializer: D) -> Result<Option<DateTime<Utc>>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<String>::deserialize(deserializer)?;
    let Some(raw) = opt.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if let Ok(dt) = DateTime::parse_from_rfc3339(&raw) {
        return Ok(Some(dt.with_timezone(&Utc)));
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(&raw, fmt) {
            return Ok(Some(naive.and_utc()));
        }
    }
    if let Ok(date) = NaiveDate::parse_from_str(&raw, "%Y-%m-%d")
        && let Some(naive) = date.and_hms_opt(0, 0, 0)
    {
        return Ok(Some(naive.and_utc()));
    }
    Err(serde::de::Error::custom(format!(
        "Invalid ISO-8601 datetime: {raw}"
    )))
}

#[derive(Debug, Deserialize)]
struct SecurityQuery {
    event_type: Option<SecurityEventType>,
    #[serde(default, deserialize_with = "deserialize_opt_utc_datetime")]
    date_from: Option<DateTime<Utc>>,
    limit: Option<i64>,
    offset: Option<i64>,
}

async fn list_security_events(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    QueryParams(q): QueryParams<SecurityQuery>,
) -> Result<Json<Vec<SecurityEventOut>>, AppError> {
    let limit = q.limit.unwrap_or(100);
    let offset = q.offset.unwrap_or(0);
    if !(1..=500).contains(&limit) {
        return Err(AppError::validation("limit", "Debe estar entre 1 y 500"));
    }
    if offset < 0 {
        return Err(AppError::validation("offset", "Debe ser >= 0"));
    }

    let mut sql = String::from(
        "SELECT se.id, se.event_type, se.created_at, se.device_uuid,
                se.latitude, se.longitude, se.detail,
                u.id AS uid, u.user_cedula, u.full_name, u.role
         FROM security_events se
         LEFT JOIN users u ON u.id = se.user_id
         WHERE se.company_id = $1",
    );
    let mut params = vec![DbParam::Uuid(user.company_id)];

    if let Some(et) = q.event_type {
        let idx = params.len() + 1;
        sql.push_str(&format!(" AND se.event_type = ${idx}"));
        params.push(DbParam::Text(et.as_str().to_string()));
    }
    if let Some(from) = q.date_from {
        let idx = params.len() + 1;
        sql.push_str(&format!(" AND se.created_at >= ${idx}"));
        params.push(DbParam::DateTime(from));
    }

    let lim_idx = params.len() + 1;
    let off_idx = params.len() + 2;
    sql.push_str(&format!(
        " ORDER BY se.created_at DESC, se.id DESC LIMIT ${lim_idx} OFFSET ${off_idx}"
    ));
    params.push(DbParam::I64(limit));
    params.push(DbParam::I64(offset));

    let rows = state.db.fetch_all(&sql, &params).await?;
    let out = rows
        .into_iter()
        .map(|r| {
            let user = r.get_opt_uuid("uid").map(|uid| UserBrief {
                id: uid,
                user_cedula: r.get_str("user_cedula"),
                full_name: r.get_str("full_name"),
                role: Role::from_db(&r.get_str("role")),
            });
            SecurityEventOut {
                id: r.get_uuid("id"),
                event_type: SecurityEventType::from_db(&r.get_str("event_type")),
                created_at: r.get_datetime("created_at"),
                device_uuid: r.get_opt_str("device_uuid"),
                latitude: r.get_opt_f64("latitude"),
                longitude: r.get_opt_f64("longitude"),
                detail: r.get_json("detail"),
                user,
            }
        })
        .collect();
    Ok(Json(out))
}
