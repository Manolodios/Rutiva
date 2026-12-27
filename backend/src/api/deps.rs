//! Axum extractors for auth, roles, active license, demo read-only, and mobile context.

use std::net::SocketAddr;

use axum::{
    extract::{ConnectInfo, FromRequestParts, OriginalUri},
    http::{HeaderMap, Method, request::Parts},
};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::core::security::decode_token;
use crate::db::{DbParam, DbPool, DbRow};
use crate::db::init_db::DEMO_LICENSE_KEY;
use crate::error::AppError;
use crate::middleware::license::LicenseCompanyId;
use crate::models::{Company, Device, Role, SecurityEventType, User};
use crate::services::audit::{PendingSecurityEvent, persist_security_events_pool};
use crate::services::licensing;
use crate::services::token_revocation::is_token_revoked;

pub fn user_from_row(r: &DbRow) -> User {
    User {
        id: r.get_uuid("id"),
        company_id: r.get_uuid("company_id"),
        user_cedula: r.get_str("user_cedula"),
        pin_hash: r.get_str("pin_hash"),
        full_name: r.get_str("full_name"),
        role: Role::from_db(&r.get_str("role")),
        is_active: r.get_bool("is_active"),
        last_login_at: r.get_opt_datetime("last_login_at"),
        created_at: r.get_datetime("created_at"),
        updated_at: r.get_datetime("updated_at"),
    }
}

pub async fn get_user_by_id(db: &DbPool, user_id: Uuid) -> Result<Option<User>, sqlx::Error> {
    let row = db
        .fetch_optional(
            "SELECT id, company_id, user_cedula, pin_hash, full_name, role,
                    is_active, last_login_at, created_at, updated_at
             FROM users WHERE id = $1",
            &[DbParam::Uuid(user_id)],
        )
        .await?;
    Ok(row.as_ref().map(user_from_row))
}

pub fn client_ip_from_headers(headers: &HeaderMap, peer: Option<SocketAddr>) -> String {
    if let Some(forwarded) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok())
        && let Some(last) = forwarded
            .split(',')
            .map(str::trim)
            .rfind(|s| !s.is_empty())
    {
        return last.to_string();
    }
    peer.map(|addr| addr.ip().to_string())
        .unwrap_or_else(|| "desconocida".to_string())
}

pub fn client_ip_from_parts(parts: &Parts) -> String {
    let peer = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0);
    client_ip_from_headers(&parts.headers, peer)
}

pub struct ClientIp(pub String);

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(ClientIp(client_ip_from_parts(parts)))
    }
}

async fn is_blocked_demo_write(
    state: &AppState,
    method: &Method,
    path: &str,
    user: &User,
) -> Result<bool, sqlx::Error> {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return Ok(false);
    }
    if !(state.settings.demo_read_only || state.settings.is_production()) {
        return Ok(false);
    }
    let clean = path.trim_end_matches('/');
    if clean.ends_with("/auth/logout") || clean.ends_with("/api/v1/mobile/heartbeat") {
        return Ok(false);
    }
    let Some(company) = licensing::get_company_by_id(&state.db, user.company_id).await? else {
        return Ok(false);
    };
    Ok(company.license_key == DEMO_LICENSE_KEY)
}

pub struct AuthUser(pub User);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let token = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::unauthorized("Token de acceso requerido.", "UNAUTHORIZED"))?;

        let claims = decode_token(&state.settings, token, Some("access"))
            .map_err(|_| AppError::unauthorized("Token inválido o vencido.", "INVALID_TOKEN"))?;

        if is_token_revoked(&state.db, &state.cache, Some(&claims.jti)).await? {
            return Err(AppError::unauthorized("Sesión revocada.", "TOKEN_REVOKED"));
        }

        let user_id = Uuid::parse_str(&claims.sub)
            .map_err(|_| AppError::unauthorized("Token inválido.", "INVALID_TOKEN"))?;

        let user = get_user_by_id(&state.db, user_id).await?;
        let Some(user) = user.filter(|u| u.is_active) else {
            return Err(AppError::unauthorized(
                "Usuario inexistente o desactivado.",
                "USER_DISABLED",
            ));
        };

        let full_path = parts
            .extensions
            .get::<OriginalUri>()
            .map(|u| u.0.path())
            .unwrap_or_else(|| parts.uri.path());
        if is_blocked_demo_write(state, &parts.method, full_path, &user).await? {
            return Err(AppError::forbidden(
                "La demo pública es de solo lectura. Cree una empresa de prueba para modificar datos.",
                "DEMO_READ_ONLY",
            ));
        }

        Ok(AuthUser(user))
    }
}

/// Authenticated ADMIN user (license screen allowed even if expired).
pub struct AdminUser {
    pub user: User,
    pub company: Company,
}

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let AuthUser(user) = AuthUser::from_request_parts(parts, state).await?;
        if user.role != Role::Admin {
            return Err(AppError::forbidden(
                "Permiso insuficiente para esta operación.",
                "FORBIDDEN_ROLE",
            ));
        }
        let company = licensing::get_company_by_id(&state.db, user.company_id)
            .await?
            .ok_or_else(|| AppError::forbidden("Empresa no encontrada.", "COMPANY_NOT_FOUND"))?;
        Ok(Self { user, company })
    }
}

/// Authenticated ADMIN user with active license guard (402 if suspended/expired).
pub struct ActiveAdminUser {
    pub user: User,
    pub company: Company,
}

impl FromRequestParts<AppState> for ActiveAdminUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let AuthUser(user) = AuthUser::from_request_parts(parts, state).await?;
        let company = licensing::get_company_by_id(&state.db, user.company_id)
            .await?
            .ok_or_else(|| AppError::forbidden("Empresa no encontrada.", "COMPANY_NOT_FOUND"))?;
        licensing::assert_subscription_valid(&company, &state.settings.report_timezone)?;
        if user.role != Role::Admin {
            return Err(AppError::forbidden(
                "Permiso insuficiente para esta operación.",
                "FORBIDDEN_ROLE",
            ));
        }
        Ok(Self { user, company })
    }
}

/// Authenticated ADMIN or WAREHOUSE user with active license guard.
pub struct ActiveStaffUser {
    pub user: User,
    pub company: Company,
}

impl FromRequestParts<AppState> for ActiveStaffUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let AuthUser(user) = AuthUser::from_request_parts(parts, state).await?;
        let company = licensing::get_company_by_id(&state.db, user.company_id)
            .await?
            .ok_or_else(|| AppError::forbidden("Empresa no encontrada.", "COMPANY_NOT_FOUND"))?;
        licensing::assert_subscription_valid(&company, &state.settings.report_timezone)?;
        if !matches!(user.role, Role::Admin | Role::Warehouse) {
            return Err(AppError::forbidden(
                "Permiso insuficiente para esta operación.",
                "FORBIDDEN_ROLE",
            ));
        }
        Ok(Self { user, company })
    }
}

/// Authenticated DRIVER user with active license guard + driver rate limit.
pub struct ActiveDriverUser {
    pub user: User,
    pub company: Company,
}

impl FromRequestParts<AppState> for ActiveDriverUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let AuthUser(user) = AuthUser::from_request_parts(parts, state).await?;
        let company = licensing::get_company_by_id(&state.db, user.company_id)
            .await?
            .ok_or_else(|| AppError::forbidden("Empresa no encontrada.", "COMPANY_NOT_FOUND"))?;
        licensing::assert_subscription_valid(&company, &state.settings.report_timezone)?;

        let rl_key = format!("driver-api:user:{}", user.id);
        let rl = state.cache.rate_limit(&rl_key, 120, 300).await;
        if !rl.allowed {
            return Err(AppError::too_many_requests(
                "Demasiadas peticiones. Espere antes de reintentar.",
                "RATE_LIMIT",
                rl.retry_after,
            ));
        }
        state.cache.incr(&rl_key, 300).await;

        if user.role != Role::Driver {
            return Err(AppError::forbidden(
                "Permiso insuficiente para esta operación.",
                "FORBIDDEN_ROLE",
            ));
        }
        Ok(Self { user, company })
    }
}

/// Mobile request context validated after LicenseGuardMiddleware.
pub struct MobileContext {
    pub company: Company,
    pub user: User,
    pub device_uuid: String,
    pub device: Device,
}

impl FromRequestParts<AppState> for MobileContext {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let AuthUser(user) = AuthUser::from_request_parts(parts, state).await?;

        let lic_cid = parts
            .extensions
            .get::<LicenseCompanyId>()
            .map(|x| x.0)
            .ok_or_else(|| {
                AppError::unauthorized("Contexto de licencia ausente.", "MISSING_LICENSE_CONTEXT")
            })?;

        let company = licensing::get_company_by_id(&state.db, lic_cid)
            .await?
            .ok_or_else(|| AppError::payment_required("Licencia no válida.", "INVALID_LICENSE_KEY"))?;

        let device_uuid = parts
            .headers
            .get("X-Device-UUID")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .trim()
            .to_string();

        if user.company_id != company.id {
            let full_path = parts
                .extensions
                .get::<OriginalUri>()
                .map(|u| u.0.path())
                .unwrap_or_else(|| parts.uri.path());
            let _ = persist_security_events_pool(
                &state.db,
                company.id,
                &[PendingSecurityEvent {
                    event_type: SecurityEventType::CrossTenant,
                    user_id: Some(user.id),
                    device_uuid: if device_uuid.is_empty() {
                        None
                    } else {
                        Some(device_uuid.clone())
                    },
                    latitude: None,
                    longitude: None,
                    detail: Some(json!({
                        "user_company": user.company_id.to_string(),
                        "license_company": company.id.to_string(),
                        "path": full_path,
                    })),
                }],
            )
            .await;
            return Err(AppError::forbidden(
                "La licencia no corresponde al usuario autenticado.",
                "CROSS_TENANT",
            ));
        }

        let platform = parts
            .headers
            .get("X-Device-Platform")
            .and_then(|v| v.to_str().ok());
        let app_version = parts
            .headers
            .get("X-App-Version")
            .and_then(|v| v.to_str().ok());

        let device = licensing::register_device(
            &state.db,
            &state.settings,
            &company,
            &device_uuid,
            Some(user.id),
            platform,
            app_version,
            true,
        )
        .await?;

        Ok(Self {
            company,
            user,
            device_uuid,
            device,
        })
    }
}
