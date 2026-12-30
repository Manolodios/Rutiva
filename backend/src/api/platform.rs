//! Platform operator endpoints (/api/v1/platform/*) protected by X-Platform-Key.

use std::collections::HashMap;

use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{delete, get, patch, post},
};
use chrono::{DateTime, Duration, Months, Utc};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::AppState;
use crate::api::deps::{ClientIp, user_from_row};
use crate::core::config::APP_VERSION;
use crate::core::geo::{local_day_start_utc, local_today, parse_tz, utcnow};
use crate::core::security::{create_access_token, create_refresh_token, hash_pin_async};
use crate::db::{DbParam, init_db::generate_license_key};
use crate::error::{AppError, JsonBody, PathParam, QueryParams};
use crate::models::{Role, RouteStatus, ScanAction, SecurityEventType, SubscriptionStatus};
use crate::schemas::Message;
use crate::schemas::admin::{
    BulkRenewRequest, BulkRenewResult, CompanyCreateRequest, CompanyCreatedOut, CompanyDetailStats,
    CompanyLicenseUpdate, CompanyOut, CompanyProfileUpdate, DeviceOut, ImpersonateRequest,
    PinResetRequest, PlatformCompanyDetailOut, PlatformCompanyRank, PlatformDailyPoint,
    PlatformDeviceItem, PlatformOverviewOut, PlatformRouteItem, PlatformSecurityCount,
    PlatformSecurityEventItem, PlatformSystemInfo, PlatformTotals, PlatformTruckItem,
    PlatformUserItem, PurgeTokensOut, SecurityEventOut, UnlockRateLimitRequest, UserBrief,
    UserCreate, UserOut, UserUpdate,
};
use crate::schemas::auth::{CompanyPublic, TokenPair, UserPublic};
use crate::services::licensing;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/overview", get(get_overview))
        .route("/companies", post(create_company).get(list_companies))
        .route("/companies/bulk-renew", post(bulk_renew_companies))
        .route("/companies/{company_id}", patch(update_company))
        .route("/companies/{company_id}/detail", get(get_company_detail))
        .route("/companies/{company_id}/license", patch(update_license))
        .route(
            "/companies/{company_id}/rotate-license",
            post(rotate_license),
        )
        .route(
            "/companies/{company_id}/impersonate",
            post(impersonate_company),
        )
        .route("/companies/{company_id}/users", post(create_company_user))
        .route(
            "/companies/{company_id}/devices/{device_id}",
            delete(release_company_device),
        )
        .route(
            "/companies/{company_id}/devices/{device_id}/block",
            post(block_company_device),
        )
        .route(
            "/companies/{company_id}/devices/{device_id}/unblock",
            post(unblock_company_device),
        )
        .route("/users", get(list_global_users))
        .route("/users/{user_id}", patch(update_global_user))
        .route("/users/{user_id}/reset-pin", post(reset_global_user_pin))
        .route("/devices", get(list_global_devices))
        .route("/security-events", get(list_global_security_events))
        .route("/registrations", get(list_registrations))
        .route(
            "/registrations/{request_id}/approve",
            post(approve_registration),
        )
        .route(
            "/registrations/{request_id}/reject",
            post(reject_registration),
        )
        .route(
            "/maintenance/purge-revoked-tokens",
            post(purge_revoked_tokens),
        )
        .route("/maintenance/unlock-rate-limit", post(unlock_rate_limit))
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

async fn company_to_out(
    state: &AppState,
    c: &crate::models::Company,
) -> Result<CompanyOut, sqlx::Error> {
    let today = local_today(&state.settings.report_timezone);
    let seven_days_ago = utcnow() - Duration::days(7);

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
    let routes_count = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM routes WHERE company_id = $1",
            &[DbParam::Uuid(c.id)],
        )
        .await?
        .get_i64("cnt");
    let routes_today = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM routes WHERE company_id = $1 AND route_date = $2",
            &[DbParam::Uuid(c.id), DbParam::Date(today)],
        )
        .await?
        .get_i64("cnt");
    let scans_7d = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM delivery_logs
             WHERE company_id = $1 AND server_timestamp_utc >= $2",
            &[DbParam::Uuid(c.id), DbParam::DateTime(seven_days_ago)],
        )
        .await?
        .get_i64("cnt");
    let security_events_7d = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM security_events
             WHERE company_id = $1 AND created_at >= $2",
            &[DbParam::Uuid(c.id), DbParam::DateTime(seven_days_ago)],
        )
        .await?
        .get_i64("cnt");

    let last_scan = state
        .db
        .fetch_one(
            "SELECT MAX(server_timestamp_utc) AS ts FROM delivery_logs WHERE company_id = $1",
            &[DbParam::Uuid(c.id)],
        )
        .await?
        .get_opt_datetime("ts");
    let last_login = state
        .db
        .fetch_one(
            "SELECT MAX(last_login_at) AS ts FROM users WHERE company_id = $1",
            &[DbParam::Uuid(c.id)],
        )
        .await?
        .get_opt_datetime("ts");
    let last_activity_at = match (last_scan, last_login) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };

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
        routes_count,
        routes_today,
        scans_7d,
        security_events_7d,
        last_activity_at,
    })
}

// --------------------------------------------------------------- overview --

async fn get_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
) -> Result<Json<PlatformOverviewOut>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;

    let tz_name = &state.settings.report_timezone;
    let tz = parse_tz(tz_name);
    let now = utcnow();
    let today = local_today(tz_name);
    let day_start = local_day_start_utc(Some(today), tz_name);
    let seven_days_ago = now - Duration::days(7);
    let thirty_days_ago = now - Duration::days(30);
    let fourteen_days_start = local_day_start_utc(Some(today - Duration::days(13)), tz_name);
    let device_threshold = now - Duration::days(state.settings.device_ttl_days);

    let companies_rows = state
        .db
        .fetch_all(
            "SELECT id, name, tax_id, license_key, subscription_status, expiration_date,
                    max_trucks, is_active, created_at, updated_at
             FROM companies
             ORDER BY created_at DESC",
            &[],
        )
        .await?;

    let companies: Vec<crate::models::Company> = companies_rows
        .iter()
        .map(licensing::company_from_row)
        .collect();
    let max_trucks_capacity: i64 = companies.iter().map(|c| c.max_trucks as i64).sum();

    let users_total = state
        .db
        .fetch_one("SELECT COUNT(*) AS cnt FROM users", &[])
        .await?
        .get_i64("cnt");
    let active_users = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM users WHERE is_active = $1",
            &[DbParam::Bool(true)],
        )
        .await?
        .get_i64("cnt");
    let trucks_total = state
        .db
        .fetch_one("SELECT COUNT(*) AS cnt FROM trucks", &[])
        .await?
        .get_i64("cnt");
    let active_trucks = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM trucks WHERE is_active = $1",
            &[DbParam::Bool(true)],
        )
        .await?
        .get_i64("cnt");
    let products_total = state
        .db
        .fetch_one("SELECT COUNT(*) AS cnt FROM products", &[])
        .await?
        .get_i64("cnt");
    let routes_total = state
        .db
        .fetch_one("SELECT COUNT(*) AS cnt FROM routes", &[])
        .await?
        .get_i64("cnt");
    let routes_today = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM routes WHERE route_date = $1",
            &[DbParam::Date(today)],
        )
        .await?
        .get_i64("cnt");
    let routes_in_progress = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM routes WHERE status = $1",
            &[DbParam::Text(RouteStatus::InProgress.as_str().to_string())],
        )
        .await?
        .get_i64("cnt");

    let scans_total = state
        .db
        .fetch_one("SELECT COUNT(*) AS cnt FROM delivery_logs", &[])
        .await?
        .get_i64("cnt");
    let scans_today = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM delivery_logs WHERE server_timestamp_utc >= $1",
            &[DbParam::DateTime(day_start)],
        )
        .await?
        .get_i64("cnt");
    let scans_7d_rows = state
        .db
        .fetch_all(
            "SELECT action, COUNT(*) AS cnt FROM delivery_logs
             WHERE server_timestamp_utc >= $1
             GROUP BY action",
            &[DbParam::DateTime(seven_days_ago)],
        )
        .await?;
    let mut scans_7d = 0i64;
    let mut deliveries_7d = 0i64;
    let mut rejections_7d = 0i64;
    for r in scans_7d_rows {
        let cnt = r.get_i64("cnt");
        scans_7d += cnt;
        match ScanAction::from_db(&r.get_str("action")) {
            ScanAction::Deliver => deliveries_7d += cnt,
            ScanAction::Reject => rejections_7d += cnt,
            ScanAction::Load => {}
        }
    }

    let security_events_7d = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM security_events WHERE created_at >= $1",
            &[DbParam::DateTime(seven_days_ago)],
        )
        .await?
        .get_i64("cnt");

    let devices_total = state
        .db
        .fetch_one("SELECT COUNT(*) AS cnt FROM devices", &[])
        .await?
        .get_i64("cnt");
    let devices_active = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM devices
             WHERE is_active = $1 AND last_seen_at >= $2",
            &[DbParam::Bool(true), DbParam::DateTime(device_threshold)],
        )
        .await?
        .get_i64("cnt");
    let devices_blocked = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM devices WHERE is_active = $1",
            &[DbParam::Bool(false)],
        )
        .await?
        .get_i64("cnt");

    let pod_row = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt, COALESCE(SUM(size_bytes), 0) AS total_bytes FROM pod_files",
            &[],
        )
        .await?;
    let pod_files_count = pod_row.get_i64("cnt");
    let pod_storage_bytes = pod_row.get_i64("total_bytes");

    let sync_batches_7d = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM sync_batches WHERE created_at >= $1",
            &[DbParam::DateTime(seven_days_ago)],
        )
        .await?
        .get_i64("cnt");

    // 14-day daily activity series (bucketed in report_timezone for Postgres & SQLite parity).
    let mut daily_map: HashMap<String, (i64, i64, i64, i64)> = HashMap::new();
    let mut ordered_days = Vec::with_capacity(14);
    for offset in (0..14).rev() {
        let d = (today - Duration::days(offset))
            .format("%Y-%m-%d")
            .to_string();
        daily_map.insert(d.clone(), (0, 0, 0, 0));
        ordered_days.push(d);
    }

    let log_rows = state
        .db
        .fetch_all(
            "SELECT action, server_timestamp_utc FROM delivery_logs
             WHERE server_timestamp_utc >= $1",
            &[DbParam::DateTime(fourteen_days_start)],
        )
        .await?;
    for r in log_rows {
        let ts = r.get_datetime("server_timestamp_utc");
        let day_key = ts.with_timezone(&tz).format("%Y-%m-%d").to_string();
        if let Some(entry) = daily_map.get_mut(&day_key) {
            match ScanAction::from_db(&r.get_str("action")) {
                ScanAction::Deliver => entry.0 += 1,
                ScanAction::Reject => entry.1 += 1,
                ScanAction::Load => entry.2 += 1,
            }
        }
    }

    let sec_rows = state
        .db
        .fetch_all(
            "SELECT created_at FROM security_events WHERE created_at >= $1",
            &[DbParam::DateTime(fourteen_days_start)],
        )
        .await?;
    for r in sec_rows {
        let ts = r.get_datetime("created_at");
        let day_key = ts.with_timezone(&tz).format("%Y-%m-%d").to_string();
        if let Some(entry) = daily_map.get_mut(&day_key) {
            entry.3 += 1;
        }
    }

    let daily_activity: Vec<PlatformDailyPoint> = ordered_days
        .into_iter()
        .map(|date| {
            let (deliveries, rejections, loads, security_events) =
                daily_map.get(&date).copied().unwrap_or((0, 0, 0, 0));
            PlatformDailyPoint {
                date,
                deliveries,
                rejections,
                loads,
                security_events,
            }
        })
        .collect();

    // Security breakdown (last 30 days)
    let breakdown_rows = state
        .db
        .fetch_all(
            "SELECT event_type, COUNT(*) AS cnt FROM security_events
             WHERE created_at >= $1
             GROUP BY event_type
             ORDER BY cnt DESC",
            &[DbParam::DateTime(thirty_days_ago)],
        )
        .await?;
    let security_breakdown: Vec<PlatformSecurityCount> = breakdown_rows
        .into_iter()
        .map(|r| PlatformSecurityCount {
            event_type: SecurityEventType::from_db(&r.get_str("event_type")),
            count: r.get_i64("cnt"),
        })
        .collect();

    // Top companies ranking
    let mut top_companies: Vec<PlatformCompanyRank> = Vec::with_capacity(companies.len());
    for c in &companies {
        let out = company_to_out(&state, c).await?;
        top_companies.push(PlatformCompanyRank {
            id: out.id,
            name: out.name,
            tax_id: out.tax_id,
            trucks_count: out.trucks_count,
            max_trucks: out.max_trucks,
            active_devices: out.active_devices,
            routes_today: out.routes_today,
            scans_7d: out.scans_7d,
            security_events_7d: out.security_events_7d,
            last_activity_at: out.last_activity_at,
        });
    }
    top_companies.sort_by(|a, b| {
        b.scans_7d
            .cmp(&a.scans_7d)
            .then_with(|| b.routes_today.cmp(&a.routes_today))
            .then_with(|| b.trucks_count.cmp(&a.trucks_count))
    });
    top_companies.truncate(8);

    let revoked_tokens_count = state
        .db
        .fetch_one("SELECT COUNT(*) AS cnt FROM revoked_tokens", &[])
        .await?
        .get_i64("cnt");
    let db_ok = state.db.ping().await;
    let cache_backend = state.cache.backend().await.to_string();

    Ok(Json(PlatformOverviewOut {
        totals: PlatformTotals {
            companies: companies.len() as i64,
            users: users_total,
            active_users,
            trucks: trucks_total,
            active_trucks,
            max_trucks_capacity,
            products: products_total,
            routes_total,
            routes_today,
            routes_in_progress,
            scans_total,
            scans_today,
            scans_7d,
            deliveries_7d,
            rejections_7d,
            security_events_7d,
            devices_total,
            devices_active,
            devices_blocked,
            pod_files_count,
            pod_storage_bytes,
            sync_batches_7d,
        },
        daily_activity,
        top_companies,
        security_breakdown,
        system: PlatformSystemInfo {
            version: APP_VERSION.to_string(),
            environment: state.settings.environment.clone(),
            database_engine: if state.db.is_postgres() {
                "postgresql".to_string()
            } else {
                "sqlite".to_string()
            },
            database_ok: db_ok,
            cache_backend,
            report_timezone: state.settings.report_timezone.clone(),
            device_ttl_days: state.settings.device_ttl_days,
            max_upload_mb: state.settings.max_upload_mb,
            seed_demo_data: state.settings.seed_demo_data,
            demo_read_only: state.settings.demo_read_only,
            revoked_tokens_count,
            server_time_utc: now,
        },
    }))
}

// -------------------------------------------------------------- companies --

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

async fn update_company(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    PathParam(company_id): PathParam<Uuid>,
    JsonBody(payload): JsonBody<CompanyProfileUpdate>,
) -> Result<Json<CompanyOut>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;
    payload.validate()?;

    let mut company = licensing::get_company_by_id(&state.db, company_id)
        .await?
        .ok_or_else(|| AppError::not_found("Empresa no encontrada.", "COMPANY_NOT_FOUND"))?;

    if let Some(name) = payload.name {
        company.name = name.trim().to_string();
    }
    if let Some(tax_id) = payload.tax_id {
        let trimmed = tax_id.trim().to_string();
        if trimmed != company.tax_id {
            let exists = state
                .db
                .fetch_optional(
                    "SELECT id FROM companies WHERE tax_id = $1 AND id <> $2",
                    &[DbParam::Text(trimmed.clone()), DbParam::Uuid(company.id)],
                )
                .await?
                .is_some();
            if exists {
                return Err(AppError::conflict(
                    "Ya existe otra empresa con ese RIF.",
                    "TAX_ID_EXISTS",
                ));
            }
            company.tax_id = trimmed;
        }
    }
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
             SET name = $1, tax_id = $2, subscription_status = $3, expiration_date = $4,
                 max_trucks = $5, is_active = $6, updated_at = $7
             WHERE id = $8",
            &[
                DbParam::Text(company.name.clone()),
                DbParam::Text(company.tax_id.clone()),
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

async fn rotate_license(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    PathParam(company_id): PathParam<Uuid>,
) -> Result<Json<CompanyOut>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;

    let mut company = licensing::get_company_by_id(&state.db, company_id)
        .await?
        .ok_or_else(|| AppError::not_found("Empresa no encontrada.", "COMPANY_NOT_FOUND"))?;

    let new_key = unique_license_key(&state).await?;
    let now = utcnow();
    state
        .db
        .execute(
            "UPDATE companies SET license_key = $1, updated_at = $2 WHERE id = $3",
            &[
                DbParam::Text(new_key.clone()),
                DbParam::DateTime(now),
                DbParam::Uuid(company.id),
            ],
        )
        .await?;
    company.license_key = new_key;

    Ok(Json(company_to_out(&state, &company).await?))
}

async fn bulk_renew_companies(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    JsonBody(payload): JsonBody<BulkRenewRequest>,
) -> Result<Json<BulkRenewResult>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;
    payload.validate()?;

    let today = local_today(&state.settings.report_timezone);
    let now = utcnow();
    let mut updated_companies = Vec::new();

    for company_id in &payload.company_ids {
        let Some(mut company) = licensing::get_company_by_id(&state.db, *company_id).await? else {
            continue;
        };
        let base_date = company.expiration_date.max(today);
        let next_exp = base_date
            .checked_add_months(Months::new(payload.months as u32))
            .unwrap_or_else(|| base_date + Duration::days(30 * payload.months as i64));

        company.expiration_date = next_exp;
        state
            .db
            .execute(
                "UPDATE companies SET expiration_date = $1, updated_at = $2 WHERE id = $3",
                &[
                    DbParam::Date(next_exp),
                    DbParam::DateTime(now),
                    DbParam::Uuid(company.id),
                ],
            )
            .await?;
        updated_companies.push(company_to_out(&state, &company).await?);
    }

    Ok(Json(BulkRenewResult {
        updated: updated_companies.len(),
        companies: updated_companies,
    }))
}

async fn get_company_detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    PathParam(company_id): PathParam<Uuid>,
) -> Result<Json<PlatformCompanyDetailOut>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;

    let company = licensing::get_company_by_id(&state.db, company_id)
        .await?
        .ok_or_else(|| AppError::not_found("Empresa no encontrada.", "COMPANY_NOT_FOUND"))?;
    let company_out = company_to_out(&state, &company).await?;

    let today = local_today(&state.settings.report_timezone);
    let now = utcnow();
    let seven_days_ago = now - Duration::days(7);
    let thirty_days_ago = now - Duration::days(30);

    let products_count = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM products WHERE company_id = $1",
            &[DbParam::Uuid(company_id)],
        )
        .await?
        .get_i64("cnt");
    let routes_in_progress = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM routes WHERE company_id = $1 AND status = $2",
            &[
                DbParam::Uuid(company_id),
                DbParam::Text(RouteStatus::InProgress.as_str().to_string()),
            ],
        )
        .await?
        .get_i64("cnt");
    let scans_total = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM delivery_logs WHERE company_id = $1",
            &[DbParam::Uuid(company_id)],
        )
        .await?
        .get_i64("cnt");
    let scan_7d_rows = state
        .db
        .fetch_all(
            "SELECT action, COUNT(*) AS cnt FROM delivery_logs
             WHERE company_id = $1 AND server_timestamp_utc >= $2
             GROUP BY action",
            &[DbParam::Uuid(company_id), DbParam::DateTime(seven_days_ago)],
        )
        .await?;
    let mut deliveries_7d = 0i64;
    let mut rejections_7d = 0i64;
    for r in scan_7d_rows {
        match ScanAction::from_db(&r.get_str("action")) {
            ScanAction::Deliver => deliveries_7d += r.get_i64("cnt"),
            ScanAction::Reject => rejections_7d += r.get_i64("cnt"),
            ScanAction::Load => {}
        }
    }
    let security_events_30d = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM security_events
             WHERE company_id = $1 AND created_at >= $2",
            &[
                DbParam::Uuid(company_id),
                DbParam::DateTime(thirty_days_ago),
            ],
        )
        .await?
        .get_i64("cnt");
    let pod_row = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt, COALESCE(SUM(size_bytes), 0) AS total_bytes
             FROM pod_files WHERE company_id = $1",
            &[DbParam::Uuid(company_id)],
        )
        .await?;

    let user_rows = state
        .db
        .fetch_all(
            "SELECT id, user_cedula, full_name, role, is_active, last_login_at, created_at
             FROM users
             WHERE company_id = $1
             ORDER BY role ASC, created_at ASC",
            &[DbParam::Uuid(company_id)],
        )
        .await?;
    let users: Vec<UserOut> = user_rows
        .into_iter()
        .map(|r| UserOut {
            id: r.get_uuid("id"),
            user_cedula: r.get_str("user_cedula"),
            full_name: r.get_str("full_name"),
            role: Role::from_db(&r.get_str("role")),
            is_active: r.get_bool("is_active"),
            last_login_at: r.get_opt_datetime("last_login_at"),
            created_at: r.get_datetime("created_at"),
        })
        .collect();

    let truck_rows = state
        .db
        .fetch_all(
            "SELECT t.id, t.license_plate, t.model, t.is_active, u.full_name AS driver_name
             FROM trucks t
             LEFT JOIN users u ON u.id = t.assigned_driver_id
             WHERE t.company_id = $1
             ORDER BY t.license_plate ASC",
            &[DbParam::Uuid(company_id)],
        )
        .await?;
    let trucks: Vec<PlatformTruckItem> = truck_rows
        .into_iter()
        .map(|r| PlatformTruckItem {
            id: r.get_uuid("id"),
            license_plate: r.get_str("license_plate"),
            model: r.get_opt_str("model"),
            is_active: r.get_bool("is_active"),
            assigned_driver_name: r.get_opt_str("driver_name"),
        })
        .collect();

    let device_rows = state
        .db
        .fetch_all(
            "SELECT d.id, d.device_uuid, d.platform, d.app_version, d.is_active,
                    d.first_seen_at, d.last_seen_at,
                    u.id AS uid, u.user_cedula, u.full_name, u.role
             FROM devices d
             LEFT JOIN users u ON u.id = d.user_id
             WHERE d.company_id = $1
             ORDER BY d.last_seen_at DESC",
            &[DbParam::Uuid(company_id)],
        )
        .await?;
    let devices: Vec<DeviceOut> = device_rows
        .into_iter()
        .map(|r| {
            let user = r.get_opt_uuid("uid").map(|uid| UserBrief {
                id: uid,
                user_cedula: r.get_str("user_cedula"),
                full_name: r.get_str("full_name"),
                role: Role::from_db(&r.get_str("role")),
            });
            DeviceOut {
                id: r.get_uuid("id"),
                device_uuid: r.get_str("device_uuid"),
                platform: r.get_opt_str("platform"),
                app_version: r.get_opt_str("app_version"),
                is_active: r.get_bool("is_active"),
                first_seen_at: r.get_opt_datetime("first_seen_at"),
                last_seen_at: r.get_opt_datetime("last_seen_at"),
                user,
            }
        })
        .collect();

    let route_rows = state
        .db
        .fetch_all(
            "SELECT r.id, r.route_date, r.status, t.license_plate AS truck_plate,
                    u.full_name AS driver_name,
                    COALESCE((SELECT SUM(rd.assigned_quantity) FROM route_details rd WHERE rd.route_id = r.id), 0) AS assigned_units,
                    COALESCE((SELECT SUM(rd.delivered_quantity) FROM route_details rd WHERE rd.route_id = r.id), 0) AS delivered_units
             FROM routes r
             LEFT JOIN trucks t ON t.id = r.truck_id
             LEFT JOIN users u ON u.id = t.assigned_driver_id
             WHERE r.company_id = $1
             ORDER BY r.route_date DESC, r.created_at DESC
             LIMIT 10",
            &[DbParam::Uuid(company_id)],
        )
        .await?;
    let recent_routes: Vec<PlatformRouteItem> = route_rows
        .into_iter()
        .map(|r| PlatformRouteItem {
            id: r.get_uuid("id"),
            route_date: r.get_date("route_date"),
            status: RouteStatus::from_db(&r.get_str("status")),
            truck_plate: r.get_opt_str("truck_plate"),
            driver_name: r.get_opt_str("driver_name"),
            assigned_units: r.get_i64("assigned_units"),
            delivered_units: r.get_i64("delivered_units"),
        })
        .collect();

    let sec_rows = state
        .db
        .fetch_all(
            "SELECT se.id, se.event_type, se.created_at, se.device_uuid,
                    se.latitude, se.longitude, se.detail,
                    u.id AS uid, u.user_cedula, u.full_name, u.role
             FROM security_events se
             LEFT JOIN users u ON u.id = se.user_id
             WHERE se.company_id = $1
             ORDER BY se.created_at DESC, se.id DESC
             LIMIT 15",
            &[DbParam::Uuid(company_id)],
        )
        .await?;
    let recent_security_events: Vec<SecurityEventOut> = sec_rows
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

    let routes_today = state
        .db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM routes WHERE company_id = $1 AND route_date = $2",
            &[DbParam::Uuid(company_id), DbParam::Date(today)],
        )
        .await?
        .get_i64("cnt");

    Ok(Json(PlatformCompanyDetailOut {
        stats: CompanyDetailStats {
            products_count,
            routes_total: company_out.routes_count,
            routes_today,
            routes_in_progress,
            scans_total,
            scans_7d: company_out.scans_7d,
            deliveries_7d,
            rejections_7d,
            security_events_30d,
            pod_files_count: pod_row.get_i64("cnt"),
            pod_storage_bytes: pod_row.get_i64("total_bytes"),
        },
        company: company_out,
        users,
        trucks,
        devices,
        recent_routes,
        recent_security_events,
    }))
}

async fn impersonate_company(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    PathParam(company_id): PathParam<Uuid>,
    body: Bytes,
) -> Result<Json<TokenPair>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;

    let company = licensing::get_company_by_id(&state.db, company_id)
        .await?
        .ok_or_else(|| AppError::not_found("Empresa no encontrada.", "COMPANY_NOT_FOUND"))?;

    let req: ImpersonateRequest = if body.is_empty() {
        ImpersonateRequest::default()
    } else {
        serde_json::from_slice(&body).map_err(|e| AppError::validation("body", &e.to_string()))?
    };

    let user_row = if let Some(uid) = req.user_id {
        state
            .db
            .fetch_optional(
                "SELECT id, company_id, user_cedula, pin_hash, full_name, role,
                        is_active, last_login_at, created_at, updated_at
                 FROM users
                 WHERE id = $1 AND company_id = $2 AND is_active = $3",
                &[
                    DbParam::Uuid(uid),
                    DbParam::Uuid(company_id),
                    DbParam::Bool(true),
                ],
            )
            .await?
    } else {
        state
            .db
            .fetch_optional(
                "SELECT id, company_id, user_cedula, pin_hash, full_name, role,
                        is_active, last_login_at, created_at, updated_at
                 FROM users
                 WHERE company_id = $1 AND role = 'ADMIN' AND is_active = $2
                 ORDER BY created_at ASC
                 LIMIT 1",
                &[DbParam::Uuid(company_id), DbParam::Bool(true)],
            )
            .await?
    };

    let user = user_row.as_ref().map(user_from_row).ok_or_else(|| {
        AppError::not_found(
            "No hay un usuario administrador activo en esta empresa.",
            "NO_ACTIVE_ADMIN",
        )
    })?;

    let access_token = create_access_token(
        &state.settings,
        user.id,
        user.company_id,
        user.role.as_str(),
    )
    .map_err(|_| AppError::internal("No se pudo emitir token de soporte."))?;
    let refresh_token = create_refresh_token(
        &state.settings,
        user.id,
        user.company_id,
        user.role.as_str(),
    )
    .map_err(|_| AppError::internal("No se pudo emitir refresh token."))?;

    let license_out = licensing::license_snapshot(&state.db, &state.settings, &company).await?;

    Ok(Json(TokenPair {
        access_token,
        refresh_token,
        token_type: "bearer".to_string(),
        expires_in: state.settings.access_token_minutes * 60,
        user: UserPublic {
            id: user.id,
            user_cedula: user.user_cedula,
            full_name: user.full_name,
            role: user.role,
            is_active: user.is_active,
        },
        company: Some(CompanyPublic {
            id: company.id,
            name: company.name,
            tax_id: company.tax_id,
            license_key: company.license_key,
        }),
        license: Some(license_out),
        grace_token: None,
        grace_expires_at: None,
    }))
}

// ------------------------------------------------------------------ users --

async fn create_company_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    PathParam(company_id): PathParam<Uuid>,
    JsonBody(payload): JsonBody<UserCreate>,
) -> Result<(StatusCode, Json<UserOut>), AppError> {
    require_platform_key(&state, &headers, &ip).await?;
    payload.validate()?;

    if licensing::get_company_by_id(&state.db, company_id)
        .await?
        .is_none()
    {
        return Err(AppError::not_found(
            "Empresa no encontrada.",
            "COMPANY_NOT_FOUND",
        ));
    }

    let cedula = payload.user_cedula.trim().to_string();
    let full_name = payload.full_name.trim().to_string();
    if state
        .db
        .fetch_optional(
            "SELECT id FROM users WHERE user_cedula = $1",
            &[DbParam::Text(cedula.clone())],
        )
        .await?
        .is_some()
    {
        return Err(AppError::conflict(
            "Ya existe un usuario con esa cédula.",
            "CEDULA_EXISTS",
        ));
    }

    let pin_hash = hash_pin_async(payload.pin.clone())
        .await
        .map_err(|_| AppError::internal("No se pudo encriptar el PIN."))?;
    let id = Uuid::new_v4();
    let now = utcnow();

    state
        .db
        .execute(
            "INSERT INTO users (
                id, company_id, user_cedula, pin_hash, full_name, role,
                is_active, last_login_at, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            &[
                DbParam::Uuid(id),
                DbParam::Uuid(company_id),
                DbParam::Text(cedula.clone()),
                DbParam::Text(pin_hash),
                DbParam::Text(full_name.clone()),
                DbParam::Text(payload.role.as_str().to_string()),
                DbParam::Bool(true),
                DbParam::OptDateTime(None),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(UserOut {
            id,
            user_cedula: cedula,
            full_name,
            role: payload.role,
            is_active: true,
            last_login_at: None,
            created_at: now,
        }),
    ))
}

#[derive(Debug, Deserialize)]
struct GlobalUsersQuery {
    company_id: Option<Uuid>,
    role: Option<Role>,
    search: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

async fn list_global_users(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    QueryParams(q): QueryParams<GlobalUsersQuery>,
) -> Result<Json<Vec<PlatformUserItem>>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;

    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    let offset = q.offset.unwrap_or(0).max(0);

    let mut sql = String::from(
        "SELECT u.id, u.company_id, c.name AS company_name, u.user_cedula, u.full_name,
                u.role, u.is_active, u.last_login_at, u.created_at
         FROM users u
         INNER JOIN companies c ON c.id = u.company_id
         WHERE 1 = 1",
    );
    let mut params: Vec<DbParam> = Vec::new();

    if let Some(cid) = q.company_id {
        let idx = params.len() + 1;
        sql.push_str(&format!(" AND u.company_id = ${idx}"));
        params.push(DbParam::Uuid(cid));
    }
    if let Some(role) = q.role {
        let idx = params.len() + 1;
        sql.push_str(&format!(" AND u.role = ${idx}"));
        params.push(DbParam::Text(role.as_str().to_string()));
    }
    if let Some(search) = q
        .search
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
    {
        let pattern = format!("%{search}%");
        let i1 = params.len() + 1;
        let i2 = params.len() + 2;
        let i3 = params.len() + 3;
        sql.push_str(&format!(
            " AND (LOWER(u.full_name) LIKE ${i1} OR LOWER(u.user_cedula) LIKE ${i2} OR LOWER(c.name) LIKE ${i3})"
        ));
        params.push(DbParam::Text(pattern.clone()));
        params.push(DbParam::Text(pattern.clone()));
        params.push(DbParam::Text(pattern));
    }

    let lim_idx = params.len() + 1;
    let off_idx = params.len() + 2;
    sql.push_str(&format!(
        " ORDER BY u.created_at DESC LIMIT ${lim_idx} OFFSET ${off_idx}"
    ));
    params.push(DbParam::I64(limit));
    params.push(DbParam::I64(offset));

    let rows = state.db.fetch_all(&sql, &params).await?;
    let out = rows
        .into_iter()
        .map(|r| PlatformUserItem {
            id: r.get_uuid("id"),
            company_id: r.get_uuid("company_id"),
            company_name: r.get_str("company_name"),
            user_cedula: r.get_str("user_cedula"),
            full_name: r.get_str("full_name"),
            role: Role::from_db(&r.get_str("role")),
            is_active: r.get_bool("is_active"),
            last_login_at: r.get_opt_datetime("last_login_at"),
            created_at: r.get_datetime("created_at"),
        })
        .collect();

    Ok(Json(out))
}

async fn update_global_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    PathParam(user_id): PathParam<Uuid>,
    JsonBody(payload): JsonBody<UserUpdate>,
) -> Result<Json<UserOut>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;
    payload.validate()?;

    let row = state
        .db
        .fetch_optional(
            "SELECT id, company_id, user_cedula, pin_hash, full_name, role,
                    is_active, last_login_at, created_at, updated_at
             FROM users WHERE id = $1",
            &[DbParam::Uuid(user_id)],
        )
        .await?
        .ok_or_else(|| AppError::not_found("Usuario no encontrado.", "USER_NOT_FOUND"))?;
    let mut user = user_from_row(&row);

    if let Some(full_name) = payload.full_name {
        user.full_name = full_name.trim().to_string();
    }
    if let Some(role) = payload.role {
        user.role = role;
    }
    if let Some(active) = payload.is_active {
        user.is_active = active;
    }

    let now = utcnow();
    state
        .db
        .execute(
            "UPDATE users SET full_name = $1, role = $2, is_active = $3, updated_at = $4
             WHERE id = $5",
            &[
                DbParam::Text(user.full_name.clone()),
                DbParam::Text(user.role.as_str().to_string()),
                DbParam::Bool(user.is_active),
                DbParam::DateTime(now),
                DbParam::Uuid(user.id),
            ],
        )
        .await?;

    Ok(Json(UserOut {
        id: user.id,
        user_cedula: user.user_cedula,
        full_name: user.full_name,
        role: user.role,
        is_active: user.is_active,
        last_login_at: user.last_login_at,
        created_at: user.created_at,
    }))
}

async fn reset_global_user_pin(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    PathParam(user_id): PathParam<Uuid>,
    JsonBody(payload): JsonBody<PinResetRequest>,
) -> Result<Json<Message>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;
    payload.validate()?;

    let row = state
        .db
        .fetch_optional(
            "SELECT user_cedula FROM users WHERE id = $1",
            &[DbParam::Uuid(user_id)],
        )
        .await?
        .ok_or_else(|| AppError::not_found("Usuario no encontrado.", "USER_NOT_FOUND"))?;
    let cedula = row.get_str("user_cedula");

    let pin_hash = hash_pin_async(payload.pin.clone())
        .await
        .map_err(|_| AppError::internal("No se pudo encriptar el PIN."))?;
    state
        .db
        .execute(
            "UPDATE users SET pin_hash = $1, updated_at = $2 WHERE id = $3",
            &[
                DbParam::Text(pin_hash),
                DbParam::DateTime(utcnow()),
                DbParam::Uuid(user_id),
            ],
        )
        .await?;

    // Clear any PIN lockout on this cédula so the user can sign in immediately.
    state.cache.reset_rate_limit("pin-login", &cedula).await;

    Ok(Json(Message::ok("PIN actualizado y desbloqueado.")))
}

// ---------------------------------------------------------------- devices --

#[derive(Debug, Deserialize)]
struct GlobalDevicesQuery {
    company_id: Option<Uuid>,
    status: Option<String>,
    search: Option<String>,
}

async fn list_global_devices(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    QueryParams(q): QueryParams<GlobalDevicesQuery>,
) -> Result<Json<Vec<PlatformDeviceItem>>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;

    let threshold = utcnow() - Duration::days(state.settings.device_ttl_days);

    let mut sql = String::from(
        "SELECT d.id, d.company_id, c.name AS company_name, d.device_uuid,
                d.platform, d.app_version, d.is_active, d.first_seen_at, d.last_seen_at,
                u.id AS uid, u.user_cedula, u.full_name, u.role
         FROM devices d
         INNER JOIN companies c ON c.id = d.company_id
         LEFT JOIN users u ON u.id = d.user_id
         WHERE 1 = 1",
    );
    let mut params: Vec<DbParam> = Vec::new();

    if let Some(cid) = q.company_id {
        let idx = params.len() + 1;
        sql.push_str(&format!(" AND d.company_id = ${idx}"));
        params.push(DbParam::Uuid(cid));
    }
    match q.status.as_deref() {
        Some("active") => {
            let i1 = params.len() + 1;
            let i2 = params.len() + 2;
            sql.push_str(&format!(
                " AND d.is_active = ${i1} AND d.last_seen_at >= ${i2}"
            ));
            params.push(DbParam::Bool(true));
            params.push(DbParam::DateTime(threshold));
        }
        Some("blocked") => {
            let i1 = params.len() + 1;
            sql.push_str(&format!(" AND d.is_active = ${i1}"));
            params.push(DbParam::Bool(false));
        }
        _ => {}
    }
    if let Some(search) = q
        .search
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
    {
        let pattern = format!("%{search}%");
        let i1 = params.len() + 1;
        let i2 = params.len() + 2;
        let i3 = params.len() + 3;
        sql.push_str(&format!(
            " AND (LOWER(d.device_uuid) LIKE ${i1} OR LOWER(c.name) LIKE ${i2} OR LOWER(COALESCE(u.full_name, '')) LIKE ${i3})"
        ));
        params.push(DbParam::Text(pattern.clone()));
        params.push(DbParam::Text(pattern.clone()));
        params.push(DbParam::Text(pattern));
    }

    sql.push_str(" ORDER BY d.last_seen_at DESC LIMIT 300");

    let rows = state.db.fetch_all(&sql, &params).await?;
    let out = rows
        .into_iter()
        .map(|r| {
            let last_seen_at: Option<DateTime<Utc>> = r.get_opt_datetime("last_seen_at");
            let is_active = r.get_bool("is_active");
            let is_within_ttl = is_active && last_seen_at.is_some_and(|ts| ts >= threshold);
            let user = r.get_opt_uuid("uid").map(|uid| UserBrief {
                id: uid,
                user_cedula: r.get_str("user_cedula"),
                full_name: r.get_str("full_name"),
                role: Role::from_db(&r.get_str("role")),
            });
            PlatformDeviceItem {
                id: r.get_uuid("id"),
                company_id: r.get_uuid("company_id"),
                company_name: r.get_str("company_name"),
                device_uuid: r.get_str("device_uuid"),
                platform: r.get_opt_str("platform"),
                app_version: r.get_opt_str("app_version"),
                is_active,
                is_within_ttl,
                first_seen_at: r.get_opt_datetime("first_seen_at"),
                last_seen_at,
                user,
            }
        })
        .collect();

    Ok(Json(out))
}

async fn release_company_device(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    PathParam((company_id, device_id)): PathParam<(Uuid, Uuid)>,
) -> Result<Json<Message>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;
    if !licensing::release_device(&state.db, company_id, device_id).await? {
        return Err(AppError::not_found(
            "Dispositivo no encontrado.",
            "DEVICE_NOT_FOUND",
        ));
    }
    Ok(Json(Message::ok("Ranura de dispositivo liberada.")))
}

async fn block_company_device(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    PathParam((company_id, device_id)): PathParam<(Uuid, Uuid)>,
) -> Result<Json<Message>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;
    if !licensing::block_device(&state.db, company_id, device_id).await? {
        return Err(AppError::not_found(
            "Dispositivo no encontrado.",
            "DEVICE_NOT_FOUND",
        ));
    }
    Ok(Json(Message::ok("Dispositivo bloqueado permanentemente.")))
}

async fn unblock_company_device(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    PathParam((company_id, device_id)): PathParam<(Uuid, Uuid)>,
) -> Result<Json<Message>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;
    if !licensing::unblock_device(&state.db, company_id, device_id).await? {
        return Err(AppError::not_found(
            "Dispositivo no encontrado.",
            "DEVICE_NOT_FOUND",
        ));
    }
    Ok(Json(Message::ok("Dispositivo desbloqueado.")))
}

// -------------------------------------------------------- security events --

#[derive(Debug, Deserialize)]
struct GlobalSecurityQuery {
    company_id: Option<Uuid>,
    event_type: Option<SecurityEventType>,
    limit: Option<i64>,
    offset: Option<i64>,
}

async fn list_global_security_events(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    QueryParams(q): QueryParams<GlobalSecurityQuery>,
) -> Result<Json<Vec<PlatformSecurityEventItem>>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;

    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let offset = q.offset.unwrap_or(0).max(0);

    let mut sql = String::from(
        "SELECT se.id, se.company_id, c.name AS company_name, se.event_type, se.created_at,
                se.device_uuid, se.latitude, se.longitude, se.detail,
                u.id AS uid, u.user_cedula, u.full_name, u.role
         FROM security_events se
         INNER JOIN companies c ON c.id = se.company_id
         LEFT JOIN users u ON u.id = se.user_id
         WHERE 1 = 1",
    );
    let mut params: Vec<DbParam> = Vec::new();

    if let Some(cid) = q.company_id {
        let idx = params.len() + 1;
        sql.push_str(&format!(" AND se.company_id = ${idx}"));
        params.push(DbParam::Uuid(cid));
    }
    if let Some(et) = q.event_type {
        let idx = params.len() + 1;
        sql.push_str(&format!(" AND se.event_type = ${idx}"));
        params.push(DbParam::Text(et.as_str().to_string()));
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
            PlatformSecurityEventItem {
                id: r.get_uuid("id"),
                company_id: r.get_uuid("company_id"),
                company_name: r.get_str("company_name"),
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

// ------------------------------------------------------------ maintenance --

async fn purge_revoked_tokens(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
) -> Result<Json<PurgeTokensOut>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;
    let now = utcnow();
    let purged = state
        .db
        .execute(
            "DELETE FROM revoked_tokens WHERE expires_at < $1",
            &[DbParam::DateTime(now)],
        )
        .await?;
    let remaining = state
        .db
        .fetch_one("SELECT COUNT(*) AS cnt FROM revoked_tokens", &[])
        .await?
        .get_i64("cnt");
    Ok(Json(PurgeTokensOut { purged, remaining }))
}

async fn unlock_rate_limit(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    JsonBody(payload): JsonBody<UnlockRateLimitRequest>,
) -> Result<Json<Message>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;
    payload.validate()?;
    let key = payload.key.trim();
    state.cache.reset_rate_limit(&payload.scope, key).await;
    Ok(Json(Message::ok(format!(
        "Bloqueo eliminado para {key} ({}).",
        payload.scope
    ))))
}

// ---------------------------------------------------------- registrations --

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistrationRequestOut {
    pub id: Uuid,
    pub company_name: String,
    pub tax_id: String,
    pub contact_name: String,
    pub contact_email: String,
    pub contact_phone: String,
    pub admin_cedula: String,
    pub max_trucks: i32,
    pub plan_type: String,
    pub payment_method: Option<String>,
    pub payment_reference: Option<String>,
    pub payment_amount_usd: f64,
    pub notes: Option<String>,
    pub accepted_terms_at: DateTime<Utc>,
    pub accepted_ip: Option<String>,
    pub status: String,
    pub review_notes: Option<String>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub created_company_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
struct RegistrationListQuery {
    status: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ApproveRegistrationPayload {
    /// License duration in days (default: 30, range 1..=3650).
    days: Option<i64>,
    /// Override truck limit if needed (default: requested max_trucks).
    max_trucks: Option<i32>,
    review_notes: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RejectRegistrationPayload {
    review_notes: Option<String>,
}

fn registration_from_row(r: &crate::db::DbRow) -> RegistrationRequestOut {
    RegistrationRequestOut {
        id: r.get_uuid("id"),
        company_name: r.get_str("company_name"),
        tax_id: r.get_str("tax_id"),
        contact_name: r.get_str("contact_name"),
        contact_email: r.get_str("contact_email"),
        contact_phone: r.get_str("contact_phone"),
        admin_cedula: r.get_str("admin_cedula"),
        max_trucks: r.get_i32("max_trucks"),
        plan_type: r.get_str("plan_type"),
        payment_method: r.get_opt_str("payment_method"),
        payment_reference: r.get_opt_str("payment_reference"),
        payment_amount_usd: r.get_f64("payment_amount_usd"),
        notes: r.get_opt_str("notes"),
        accepted_terms_at: r.get_datetime("accepted_terms_at"),
        accepted_ip: r.get_opt_str("accepted_ip"),
        status: r.get_str("status"),
        review_notes: r.get_opt_str("review_notes"),
        reviewed_at: r.get_opt_datetime("reviewed_at"),
        created_company_id: r.get_opt_uuid("created_company_id"),
        created_at: r.get_datetime("created_at"),
    }
}

async fn list_registrations(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    QueryParams(q): QueryParams<RegistrationListQuery>,
) -> Result<Json<Vec<RegistrationRequestOut>>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;

    let rows = if let Some(ref st) = q.status {
        let normalized = st.trim().to_uppercase();
        if !normalized.is_empty() && normalized != "ALL" {
            state
                .db
                .fetch_all(
                    "SELECT id, company_name, tax_id, contact_name, contact_email, contact_phone,
                            admin_cedula, max_trucks, plan_type, payment_method, payment_reference,
                            payment_amount_usd, notes, accepted_terms_at, accepted_ip, status,
                            review_notes, reviewed_at, created_company_id, created_at
                     FROM registration_requests
                     WHERE status = $1
                     ORDER BY created_at DESC",
                    &[DbParam::Text(normalized)],
                )
                .await?
        } else {
            state
                .db
                .fetch_all(
                    "SELECT id, company_name, tax_id, contact_name, contact_email, contact_phone,
                            admin_cedula, max_trucks, plan_type, payment_method, payment_reference,
                            payment_amount_usd, notes, accepted_terms_at, accepted_ip, status,
                            review_notes, reviewed_at, created_company_id, created_at
                     FROM registration_requests
                     ORDER BY CASE WHEN status = 'PENDING' THEN 0 ELSE 1 END, created_at DESC",
                    &[],
                )
                .await?
        }
    } else {
        state
            .db
            .fetch_all(
                "SELECT id, company_name, tax_id, contact_name, contact_email, contact_phone,
                        admin_cedula, max_trucks, plan_type, payment_method, payment_reference,
                        payment_amount_usd, notes, accepted_terms_at, accepted_ip, status,
                        review_notes, reviewed_at, created_company_id, created_at
                 FROM registration_requests
                 ORDER BY CASE WHEN status = 'PENDING' THEN 0 ELSE 1 END, created_at DESC",
                &[],
            )
            .await?
    };

    Ok(Json(rows.iter().map(registration_from_row).collect()))
}

async fn approve_registration(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    PathParam(request_id): PathParam<Uuid>,
    body: Bytes,
) -> Result<(StatusCode, Json<CompanyCreatedOut>), AppError> {
    require_platform_key(&state, &headers, &ip).await?;

    let payload: ApproveRegistrationPayload = if body.is_empty() {
        ApproveRegistrationPayload::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|_| AppError::bad_request("Cuerpo JSON inválido.", "INVALID_JSON"))?
    };

    let days = payload.days.unwrap_or(30);
    if !(1..=3650).contains(&days) {
        return Err(AppError::validation(
            "days",
            "Los días de vigencia deben estar entre 1 y 3650",
        ));
    }

    let row = state
        .db
        .fetch_optional(
            "SELECT id, company_name, tax_id, contact_name, admin_cedula, admin_pin_hash,
                    max_trucks, status
             FROM registration_requests
             WHERE id = $1",
            &[DbParam::Uuid(request_id)],
        )
        .await?
        .ok_or_else(|| {
            AppError::not_found("Solicitud de registro no encontrada.", "REQUEST_NOT_FOUND")
        })?;

    let status = row.get_str("status");
    if status != "PENDING" {
        return Err(AppError::conflict(
            "Esta solicitud ya fue procesada.",
            "REQUEST_ALREADY_PROCESSED",
        ));
    }

    let company_name = row.get_str("company_name");
    let tax_id = row.get_str("tax_id");
    let contact_name = row.get_str("contact_name");
    let admin_cedula = row.get_str("admin_cedula");
    let admin_pin_hash = row.get_str("admin_pin_hash");
    let max_trucks = payload.max_trucks.unwrap_or_else(|| row.get_i32("max_trucks"));

    if !(1..=10_000).contains(&max_trucks) {
        return Err(AppError::validation(
            "max_trucks",
            "La cantidad de camiones debe estar entre 1 y 10000",
        ));
    }

    // Re-check uniqueness right before creating company + admin.
    if state
        .db
        .fetch_optional(
            "SELECT id FROM companies WHERE LOWER(tax_id) = LOWER($1)",
            &[DbParam::Text(tax_id.clone())],
        )
        .await?
        .is_some()
    {
        return Err(AppError::conflict(
            "Ya existe una empresa registrada con ese RIF.",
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
            "La cédula del administrador ya está registrada.",
            "CEDULA_EXISTS",
        ));
    }

    let license_key = unique_license_key(&state).await?;
    let company_id = Uuid::new_v4();
    let admin_user_id = Uuid::new_v4();
    let now = utcnow();
    let today = local_today(&state.settings.report_timezone);
    let expiration_date = today + Duration::days(days);
    let review_notes = payload
        .review_notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let mut tx = state.db.begin().await?;
    tx.execute(
        "INSERT INTO companies (
            id, name, tax_id, license_key, subscription_status, expiration_date,
            max_trucks, is_active, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        &[
            DbParam::Uuid(company_id),
            DbParam::Text(company_name.clone()),
            DbParam::Text(tax_id),
            DbParam::Text(license_key.clone()),
            DbParam::Text(SubscriptionStatus::Active.as_str().to_string()),
            DbParam::Date(expiration_date),
            DbParam::I32(max_trucks),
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
            DbParam::Text(admin_pin_hash),
            DbParam::Text(contact_name),
            DbParam::Text(Role::Admin.as_str().to_string()),
            DbParam::Bool(true),
            DbParam::OptDateTime(None),
            DbParam::DateTime(now),
            DbParam::DateTime(now),
        ],
    )
    .await?;

    tx.execute(
        "UPDATE registration_requests
         SET status = 'APPROVED',
             review_notes = $1,
             reviewed_at = $2,
             created_company_id = $3,
             updated_at = $4
         WHERE id = $5",
        &[
            DbParam::OptText(review_notes),
            DbParam::DateTime(now),
            DbParam::Uuid(company_id),
            DbParam::DateTime(now),
            DbParam::Uuid(request_id),
        ],
    )
    .await?;
    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(CompanyCreatedOut {
            company_id,
            name: company_name,
            license_key,
            expiration_date,
            max_trucks,
            admin_user_id,
        }),
    ))
}

async fn reject_registration(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    PathParam(request_id): PathParam<Uuid>,
    body: Bytes,
) -> Result<Json<Message>, AppError> {
    require_platform_key(&state, &headers, &ip).await?;

    let payload: RejectRegistrationPayload = if body.is_empty() {
        RejectRegistrationPayload::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|_| AppError::bad_request("Cuerpo JSON inválido.", "INVALID_JSON"))?
    };

    let row = state
        .db
        .fetch_optional(
            "SELECT status FROM registration_requests WHERE id = $1",
            &[DbParam::Uuid(request_id)],
        )
        .await?
        .ok_or_else(|| {
            AppError::not_found("Solicitud de registro no encontrada.", "REQUEST_NOT_FOUND")
        })?;

    if row.get_str("status") != "PENDING" {
        return Err(AppError::conflict(
            "Esta solicitud ya fue procesada.",
            "REQUEST_ALREADY_PROCESSED",
        ));
    }

    let now = utcnow();
    let review_notes = payload
        .review_notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    state
        .db
        .execute(
            "UPDATE registration_requests
             SET status = 'REJECTED',
                 review_notes = $1,
                 reviewed_at = $2,
                 updated_at = $3
             WHERE id = $4",
            &[
                DbParam::OptText(review_notes),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
                DbParam::Uuid(request_id),
            ],
        )
        .await?;

    Ok(Json(Message::ok("Solicitud rechazada.")))
}

