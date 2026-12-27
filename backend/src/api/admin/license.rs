//! Admin license & device management (/api/v1/admin/license/*).
//! Note: intentionally does NOT require active subscription so expired tenants can inspect status.

use axum::{
    Json, Router,
    extract::State,
    routing::{delete, get, post},
};
use uuid::Uuid;

use crate::AppState;
use crate::api::deps::AdminUser;
use crate::db::{DbParam, DbPool};
use crate::error::{AppError, PathParam};
use crate::models::Role;
use crate::schemas::Message;
use crate::schemas::admin::{DeviceOut, LicenseOut, UserBrief};
use crate::services::licensing;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(get_license))
        .route("/devices", get(list_devices))
        .route("/devices/{device_id}", delete(release_device))
        .route("/devices/{device_id}/block", post(block_device))
}

async fn fetch_devices(db: &DbPool, company_id: Uuid) -> Result<Vec<DeviceOut>, sqlx::Error> {
    let rows = db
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

    Ok(rows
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
        .collect())
}

async fn get_license(
    State(state): State<AppState>,
    AdminUser { company, .. }: AdminUser,
) -> Result<Json<LicenseOut>, AppError> {
    let snap = licensing::license_snapshot(&state.db, &state.settings, &company).await?;
    let devices = fetch_devices(&state.db, company.id).await?;
    Ok(Json(LicenseOut {
        license_key: snap.license_key,
        company_name: snap.company_name,
        tax_id: company.tax_id,
        subscription_status: snap.subscription_status,
        expiration_date: snap.expiration_date,
        days_remaining: snap.days_remaining,
        expiring_soon: snap.expiring_soon,
        expired: snap.expired,
        max_trucks: snap.max_trucks,
        active_devices: snap.active_devices,
        device_ttl_days: snap.device_ttl_days,
        devices,
    }))
}

async fn list_devices(
    State(state): State<AppState>,
    AdminUser { user, .. }: AdminUser,
) -> Result<Json<Vec<DeviceOut>>, AppError> {
    let devices = fetch_devices(&state.db, user.company_id).await?;
    Ok(Json(devices))
}

async fn release_device(
    State(state): State<AppState>,
    AdminUser { user, .. }: AdminUser,
    PathParam(device_id): PathParam<Uuid>,
) -> Result<Json<Message>, AppError> {
    if !licensing::release_device(&state.db, user.company_id, device_id).await? {
        return Err(AppError::not_found(
            "Dispositivo no encontrado.",
            "DEVICE_NOT_FOUND",
        ));
    }
    Ok(Json(Message::ok("Ranura de dispositivo liberada.")))
}

async fn block_device(
    State(state): State<AppState>,
    AdminUser { user, .. }: AdminUser,
    PathParam(device_id): PathParam<Uuid>,
) -> Result<Json<Message>, AppError> {
    if !licensing::block_device(&state.db, user.company_id, device_id).await? {
        return Err(AppError::not_found(
            "Dispositivo no encontrado.",
            "DEVICE_NOT_FOUND",
        ));
    }
    Ok(Json(Message::ok("Dispositivo bloqueado permanentemente.")))
}
