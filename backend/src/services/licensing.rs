//! Server-side license control & device slot enforcement.

use chrono::Duration;
use serde_json::json;
use uuid::Uuid;

use crate::core::config::Settings;
use crate::core::geo::{local_today, utcnow};
use crate::db::{DbParam, DbPool, DbRow};
use crate::error::AppError;
use crate::models::{Company, Device, SecurityEventType, SubscriptionStatus};
use crate::schemas::auth::LicenseStatusOut;

pub const LICENSE_WARN_DAYS: i64 = 7;
pub const DEVICE_TOUCH_THROTTLE_SECONDS: i64 = 60;

pub fn company_from_row(r: &DbRow) -> Company {
    Company {
        id: r.get_uuid("id"),
        name: r.get_str("name"),
        tax_id: r.get_str("tax_id"),
        license_key: r.get_str("license_key"),
        subscription_status: SubscriptionStatus::from_db(&r.get_str("subscription_status")),
        expiration_date: r.get_date("expiration_date"),
        max_trucks: r.get_i32("max_trucks"),
        is_active: r.get_bool("is_active"),
        created_at: r.get_datetime("created_at"),
        updated_at: r.get_datetime("updated_at"),
    }
}

pub fn device_from_row(r: &DbRow) -> Device {
    Device {
        id: r.get_uuid("id"),
        company_id: r.get_uuid("company_id"),
        device_uuid: r.get_str("device_uuid"),
        user_id: r.get_opt_uuid("user_id"),
        platform: r.get_opt_str("platform"),
        app_version: r.get_opt_str("app_version"),
        first_seen_at: r.get_opt_datetime("first_seen_at"),
        last_seen_at: r.get_opt_datetime("last_seen_at"),
        is_active: r.get_bool("is_active"),
        created_at: r.get_datetime("created_at"),
        updated_at: r.get_datetime("updated_at"),
    }
}

pub async fn get_company_by_id(
    db: &DbPool,
    company_id: Uuid,
) -> Result<Option<Company>, sqlx::Error> {
    let row = db
        .fetch_optional(
            "SELECT id, name, tax_id, license_key, subscription_status, expiration_date,
                    max_trucks, is_active, created_at, updated_at
             FROM companies WHERE id = $1",
            &[DbParam::Uuid(company_id)],
        )
        .await?;
    Ok(row.as_ref().map(company_from_row))
}

pub async fn get_company_by_license(
    db: &DbPool,
    license_key: &str,
) -> Result<Option<Company>, sqlx::Error> {
    let trimmed = license_key.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let row = db
        .fetch_optional(
            "SELECT id, name, tax_id, license_key, subscription_status, expiration_date,
                    max_trucks, is_active, created_at, updated_at
             FROM companies WHERE license_key = $1",
            &[DbParam::Text(trimmed.to_string())],
        )
        .await?;
    Ok(row.as_ref().map(company_from_row))
}

pub fn assert_subscription_valid(company: &Company, tz_name: &str) -> Result<(), AppError> {
    if !company.is_active {
        return Err(AppError::payment_required(
            "Cuenta desactivada por el proveedor.",
            "SUBSCRIPTION_INACTIVE",
        ));
    }
    if company.subscription_status != SubscriptionStatus::Active {
        return Err(AppError::payment_required(
            "Suscripción suspendida. Contacte a su proveedor.",
            "SUBSCRIPTION_SUSPENDED",
        ));
    }
    if company.expiration_date < local_today(tz_name) {
        return Err(AppError::payment_required(
            "Licencia vencida. Renueve para continuar operando.",
            "SUBSCRIPTION_EXPIRED",
        )
        .with_extra(
            "expiration_date",
            json!(company.expiration_date.format("%Y-%m-%d").to_string()),
        ));
    }
    Ok(())
}

pub fn days_until_expiration(company: &Company, tz_name: &str) -> i64 {
    (company.expiration_date - local_today(tz_name)).num_days()
}

pub async fn count_active_devices(
    db: &DbPool,
    settings: &Settings,
    company_id: Uuid,
) -> Result<i64, sqlx::Error> {
    let threshold = utcnow() - Duration::days(settings.device_ttl_days);
    let row = db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM devices
             WHERE company_id = $1 AND is_active = $2 AND last_seen_at >= $3",
            &[
                DbParam::Uuid(company_id),
                DbParam::Bool(true),
                DbParam::DateTime(threshold),
            ],
        )
        .await?;
    Ok(row.get_i64("cnt"))
}

#[allow(clippy::too_many_arguments)]
pub async fn register_device(
    db: &DbPool,
    settings: &Settings,
    company: &Company,
    device_uuid_raw: &str,
    user_id: Option<Uuid>,
    platform: Option<&str>,
    app_version: Option<&str>,
    throttle: bool,
) -> Result<Device, AppError> {
    let device_uuid: String = device_uuid_raw.trim().chars().take(64).collect();
    if device_uuid.is_empty() {
        return Err(AppError::bad_request(
            "X-Device-UUID header is required.",
            "MISSING_DEVICE_UUID",
        ));
    }

    let now = utcnow();
    let existing = db
        .fetch_optional(
            "SELECT id, company_id, device_uuid, user_id, platform, app_version,
                    first_seen_at, last_seen_at, is_active, created_at, updated_at
             FROM devices WHERE company_id = $1 AND device_uuid = $2",
            &[
                DbParam::Uuid(company.id),
                DbParam::Text(device_uuid.clone()),
            ],
        )
        .await?
        .as_ref()
        .map(device_from_row);

    if let Some(mut dev) = existing {
        if !dev.is_active {
            return Err(AppError::forbidden(
                "Este dispositivo fue bloqueado. Contacte al administrador.",
                "DEVICE_BLOCKED",
            ));
        }

        let mut changed = false;
        let should_touch = !throttle
            || dev.last_seen_at.is_none()
            || (now - dev.last_seen_at.unwrap()).num_seconds() >= DEVICE_TOUCH_THROTTLE_SECONDS;
        if should_touch {
            dev.last_seen_at = Some(now);
            changed = true;
        }
        if let Some(uid) = user_id
            && dev.user_id != Some(uid)
        {
            dev.user_id = Some(uid);
            changed = true;
        }
        if let Some(p) = platform.filter(|s| !s.is_empty())
            && dev.platform.as_deref() != Some(p)
        {
            dev.platform = Some(p.chars().take(32).collect());
            changed = true;
        }
        if let Some(v) = app_version.filter(|s| !s.is_empty())
            && dev.app_version.as_deref() != Some(v)
        {
            dev.app_version = Some(v.chars().take(32).collect());
            changed = true;
        }

        if changed {
            dev.updated_at = now;
            db.execute(
                "UPDATE devices
                 SET user_id = $1, platform = $2, app_version = $3, last_seen_at = $4, updated_at = $5
                 WHERE id = $6",
                &[
                    DbParam::OptUuid(dev.user_id),
                    DbParam::OptText(dev.platform.clone()),
                    DbParam::OptText(dev.app_version.clone()),
                    DbParam::OptDateTime(dev.last_seen_at),
                    DbParam::DateTime(now),
                    DbParam::Uuid(dev.id),
                ],
            )
            .await?;
        }
        return Ok(dev);
    }

    // New device: enforce max_trucks cap
    let active_count = count_active_devices(db, settings, company.id).await?;
    if active_count >= company.max_trucks as i64 {
        // Re-check whether a concurrent request just registered this exact device.
        if let Some(dev) = db
            .fetch_optional(
                "SELECT id, company_id, device_uuid, user_id, platform, app_version,
                        first_seen_at, last_seen_at, is_active, created_at, updated_at
                 FROM devices WHERE company_id = $1 AND device_uuid = $2",
                &[
                    DbParam::Uuid(company.id),
                    DbParam::Text(device_uuid.clone()),
                ],
            )
            .await?
            .as_ref()
            .map(device_from_row)
        {
            if !dev.is_active {
                return Err(AppError::forbidden(
                    "Este dispositivo fue bloqueado. Contacte al administrador.",
                    "DEVICE_BLOCKED",
                ));
            }
            return Ok(dev);
        }

        let _ = db
            .execute(
                "INSERT INTO security_events (
                    id, company_id, event_type, user_id, device_uuid,
                    latitude, longitude, detail, created_at, updated_at
                ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                &[
                    DbParam::Uuid(Uuid::new_v4()),
                    DbParam::Uuid(company.id),
                    DbParam::Text(SecurityEventType::DeviceLimit.as_str().to_string()),
                    DbParam::OptUuid(user_id),
                    DbParam::OptText(Some(device_uuid.clone())),
                    DbParam::OptF64(None),
                    DbParam::OptF64(None),
                    DbParam::Json(Some(json!({
                        "license_key": company.license_key,
                        "max_trucks": company.max_trucks,
                    }))),
                    DbParam::DateTime(now),
                    DbParam::DateTime(now),
                ],
            )
            .await;

        return Err(AppError::forbidden(
            format!(
                "Límite de dispositivos alcanzado ({}). Libere un dispositivo desde el panel o amplíe su plan.",
                company.max_trucks
            ),
            "DEVICE_LIMIT_REACHED",
        )
        .with_extra("max_trucks", json!(company.max_trucks)));
    }

    let id = Uuid::new_v4();
    let plat = platform
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(32).collect::<String>());
    let ver = app_version
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(32).collect::<String>());

    let insert_res = db
        .execute(
            "INSERT INTO devices (
                id, company_id, device_uuid, user_id, platform, app_version,
                first_seen_at, last_seen_at, is_active, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            &[
                DbParam::Uuid(id),
                DbParam::Uuid(company.id),
                DbParam::Text(device_uuid.clone()),
                DbParam::OptUuid(user_id),
                DbParam::OptText(plat.clone()),
                DbParam::OptText(ver.clone()),
                DbParam::OptDateTime(Some(now)),
                DbParam::OptDateTime(Some(now)),
                DbParam::Bool(true),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await;

    if let Err(err) = insert_res {
        if crate::db::is_unique_violation(&err)
            && let Some(dev) = db
                .fetch_optional(
                    "SELECT id, company_id, device_uuid, user_id, platform, app_version,
                            first_seen_at, last_seen_at, is_active, created_at, updated_at
                     FROM devices WHERE company_id = $1 AND device_uuid = $2",
                    &[
                        DbParam::Uuid(company.id),
                        DbParam::Text(device_uuid.clone()),
                    ],
                )
                .await?
                .as_ref()
                .map(device_from_row)
        {
            if !dev.is_active {
                return Err(AppError::forbidden(
                    "Este dispositivo fue bloqueado. Contacte al administrador.",
                    "DEVICE_BLOCKED",
                ));
            }
            return Ok(dev);
        }
        return Err(AppError::from(err));
    }

    Ok(Device {
        id,
        company_id: company.id,
        device_uuid,
        user_id,
        platform: plat,
        app_version: ver,
        first_seen_at: Some(now),
        last_seen_at: Some(now),
        is_active: true,
        created_at: now,
        updated_at: now,
    })
}

pub async fn release_device(
    db: &DbPool,
    company_id: Uuid,
    device_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let affected = db
        .execute(
            "DELETE FROM devices WHERE id = $1 AND company_id = $2",
            &[DbParam::Uuid(device_id), DbParam::Uuid(company_id)],
        )
        .await?;
    Ok(affected > 0)
}

pub async fn block_device(
    db: &DbPool,
    company_id: Uuid,
    device_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let affected = db
        .execute(
            "UPDATE devices SET is_active = $1, user_id = $2, updated_at = $3
             WHERE id = $4 AND company_id = $5",
            &[
                DbParam::Bool(false),
                DbParam::OptUuid(None),
                DbParam::DateTime(utcnow()),
                DbParam::Uuid(device_id),
                DbParam::Uuid(company_id),
            ],
        )
        .await?;
    Ok(affected > 0)
}

pub async fn unblock_device(
    db: &DbPool,
    company_id: Uuid,
    device_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let affected = db
        .execute(
            "UPDATE devices SET is_active = $1, updated_at = $2
             WHERE id = $3 AND company_id = $4",
            &[
                DbParam::Bool(true),
                DbParam::DateTime(utcnow()),
                DbParam::Uuid(device_id),
                DbParam::Uuid(company_id),
            ],
        )
        .await?;
    Ok(affected > 0)
}

pub async fn license_snapshot(
    db: &DbPool,
    settings: &Settings,
    company: &Company,
) -> Result<LicenseStatusOut, sqlx::Error> {
    let days_left = days_until_expiration(company, &settings.report_timezone);
    let active_devices = count_active_devices(db, settings, company.id).await?;
    Ok(LicenseStatusOut {
        license_key: company.license_key.clone(),
        company_name: company.name.clone(),
        subscription_status: company.subscription_status,
        expiration_date: company.expiration_date.format("%Y-%m-%d").to_string(),
        days_remaining: days_left,
        expiring_soon: (0..=LICENSE_WARN_DAYS).contains(&days_left),
        expired: days_left < 0,
        max_trucks: company.max_trucks,
        active_devices,
        device_ttl_days: settings.device_ttl_days,
    })
}
