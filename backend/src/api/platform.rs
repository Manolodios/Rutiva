//! Platform operator endpoints (/api/v1/platform/*) protected by X-Platform-Key.

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{patch, post},
};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::AppState;
use crate::api::deps::ClientIp;
use crate::core::geo::utcnow;
use crate::core::security::hash_pin_async;
use crate::db::{DbParam, init_db::generate_license_key};
use crate::error::{AppError, JsonBody, PathParam};
use crate::models::{Role, SubscriptionStatus};
use crate::schemas::admin::{
    CompanyCreateRequest, CompanyCreatedOut, CompanyLicenseUpdate, CompanyOut,
};
use crate::services::licensing;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/companies", post(create_company).get(list_companies))
        .route("/companies/{company_id}/license", patch(update_license))
}

async fn require_platform_key(
    state: &AppState,
    headers: &HeaderMap,
    ip: &str,
) -> Result<(), AppError> {
    let window = state.settings.platform_key_lockout_minutes * 60;
    let limit = state
        .cache
        .check_rate_limit(
            "platform-key",
            ip,
            state.settings.platform_key_max_attempts,
            window,
        )
        .await;
    if !limit.allowed {
        return Err(AppError::too_many_requests(
            "Demasiados intentos desde esta conexión. Espere antes de reintentar.",
            "RATE_LIMIT",
            limit.retry_after,
        ));
    }

    let provided = headers
        .get("X-Platform-Key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let expected = state.settings.platform_api_key.as_str();

    let matches = !provided.is_empty()
        && provided.len() == expected.len()
        && bool::from(provided.as_bytes().ct_eq(expected.as_bytes()));

    if !matches {
        state
            .cache
            .register_failed_attempt("platform-key", ip, window as u64)
            .await;
        return Err(AppError::forbidden(
            "Clave de plataforma inválida.",
            "INVALID_PLATFORM_KEY",
        ));
    }

    state.cache.reset_rate_limit("platform-key", ip).await;
    Ok(())
}

async fn unique_license_key(state: &AppState) -> Result<String, AppError> {
    for _ in 0..20 {
        let key = generate_license_key();
        let existing = state
            .db
            .fetch_optional(
                "SELECT id FROM companies WHERE license_key = $1",
                &[DbParam::Text(key.clone())],
            )
            .await?;
        if existing.is_none() {
            return Ok(key);
        }
    }
    Err(AppError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "No se pudo generar licencia.",
        "LICENSE_GEN_FAILED",
    ))
}

async fn create_company(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    JsonBody(payload): JsonBody<CompanyCreateRequest>,
) -> Result<(StatusCode, Json<CompanyCreatedOut>), AppError> {
    require_platform_key(&state, &headers, &ip).await?;
    payload.validate()?;

    let tax_id = payload.tax_id.trim().to_string();
    let admin_cedula = payload.admin_cedula.trim().to_string();

    if state
        .db
        .fetch_optional(
            "SELECT id FROM companies WHERE tax_id = $1",
            &[DbParam::Text(tax_id.clone())],
        )
        .await?
        .is_some()
    {
        return Err(AppError::conflict(
            "Ya existe una empresa con ese RIF.",
            "TAX_ID_EXISTS",
        ));
    }

    if state
        .db
        .fetch_optional(
            "SELECT id FROM users WHERE user_cedula = $1",
            &[DbParam::Text(admin_cedula.clone())],
        )
        .await?
        .is_some()
    {
        return Err(AppError::conflict(
            "La cédula del admin ya está registrada.",
            "CEDULA_EXISTS",
        ));
    }

    let license_key = unique_license_key(&state).await?;
    let company_id = Uuid::new_v4();
    let admin_user_id = Uuid::new_v4();
    let now = utcnow();
    let name = payload.name.trim().to_string();
    let pin_hash = hash_pin_async(payload.admin_pin.clone())
        .await
        .map_err(|_| AppError::internal("No se pudo encriptar el PIN."))?;

    let mut tx = state.db.begin().await?;
    tx.execute(
        "INSERT INTO companies (
            id, name, tax_id, license_key, subscription_status, expiration_date,
            max_trucks, is_active, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        &[
            DbParam::Uuid(company_id),
            DbParam::Text(name.clone()),
            DbParam::Text(tax_id),
            DbParam::Text(license_key.clone()),
            DbParam::Text(SubscriptionStatus::Active.as_str().to_string()),
            DbParam::Date(payload.expiration_date),
            DbParam::I32(payload.max_trucks),
            DbParam::Bool(true),
            DbParam::DateTime(now),
            DbParam::DateTime(now),
        ],
    )
    .await?;

    tx.execute(
        "INSERT INTO users (
            id, company_id, user_cedula, pin_hash, full_name, role,
            is_active, last_login_at, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        &[
            DbParam::Uuid(admin_user_id),
            DbParam::Uuid(company_id),
            DbParam::Text(admin_cedula),
            DbParam::Text(pin_hash),
            DbParam::Text(payload.admin_full_name.trim().to_string()),
            DbParam::Text(Role::Admin.as_str().to_string()),
            DbParam::Bool(true),
            DbParam::OptDateTime(None),
            DbParam::DateTime(now),
            DbParam::DateTime(now),
        ],
    )
    .await?;
    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(CompanyCreatedOut {
            company_id,
            name,
            license_key,
            expiration_date: payload.expiration_date,
            max_trucks: payload.max_trucks,
            admin_user_id,
        }),
    ))
}

async fn company_to_out(
    state: &AppState,
    c: &crate::models::Company,
) -> Result<CompanyOut, sqlx::Error> {
    let users_count = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM users WHERE company_id = $1",
            &[DbParam::Uuid(c.id)],
        )
        .await?
        .get_i64("cnt");
    let trucks_count = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM trucks WHERE company_id = $1",
            &[DbParam::Uuid(c.id)],
        )
        .await?
        .get_i64("cnt");
    let active_devices = licensing::count_active_devices(&state.db, &state.settings, c.id).await?;

    Ok(CompanyOut {
        id: c.id,
        name: c.name.clone(),
        tax_id: c.tax_id.clone(),
        license_key: c.license_key.clone(),
        subscription_status: c.subscription_status,
        expiration_date: c.expiration_date,
        max_trucks: c.max_trucks,
        is_active: c.is_active,
        created_at: c.created_at,
        active_devices,
        users_count,
        trucks_count,
    })
}

async fn list_companies(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
) -> Result<Json<Vec<CompanyOut>>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;
    let rows = state
        .db
        .fetch_all(
            "SELECT id, name, tax_id, license_key, subscription_status, expiration_date,
                    max_trucks, is_active, created_at, updated_at
             FROM companies
             ORDER BY created_at DESC",
            &[],
        )
        .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let c = licensing::company_from_row(r);
        out.push(company_to_out(&state, &c).await?);
    }
    Ok(Json(out))
}

async fn update_license(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    PathParam(company_id): PathParam<Uuid>,
    JsonBody(payload): JsonBody<CompanyLicenseUpdate>,
) -> Result<Json<CompanyOut>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;
    payload.validate()?;

    let mut company = licensing::get_company_by_id(&state.db, company_id)
        .await?
        .ok_or_else(|| AppError::not_found("Empresa no encontrada.", "COMPANY_NOT_FOUND"))?;

    if let Some(st) = payload.subscription_status {
        company.subscription_status = st;
    }
    if let Some(exp) = payload.expiration_date {
        company.expiration_date = exp;
    }
    if let Some(mt) = payload.max_trucks {
        company.max_trucks = mt;
    }
    if let Some(active) = payload.is_active {
        company.is_active = active;
    }

    let now = utcnow();
    state
        .db
        .execute(
            "UPDATE companies
             SET subscription_status = $1, expiration_date = $2, max_trucks = $3,
                 is_active = $4, updated_at = $5
             WHERE id = $6",
            &[
                DbParam::Text(company.subscription_status.as_str().to_string()),
                DbParam::Date(company.expiration_date),
                DbParam::I32(company.max_trucks),
                DbParam::Bool(company.is_active),
                DbParam::DateTime(now),
                DbParam::Uuid(company.id),
            ],
        )
        .await?;

    Ok(Json(company_to_out(&state, &company).await?))
}
