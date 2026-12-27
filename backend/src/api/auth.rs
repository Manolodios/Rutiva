use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, header},
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::api::deps::{AuthUser, ClientIp, get_user_by_id, user_from_row};
use crate::core::geo::utcnow;
use crate::core::security::{
    create_access_token, create_grace_token, create_refresh_token, decode_token, hash_pin_async,
    token_expiry, verify_pin_async,
};
use crate::db::DbParam;
use crate::error::{AppError, JsonBody};
use crate::models::{Company, Role, SecurityEventType, User};
use crate::schemas::Message;
use crate::schemas::auth::{
    ChangePinRequest, CompanyPublic, HeartbeatResponse, LicenseStatusOut, LoginRequest,
    LogoutRequest, RefreshRequest, TokenPair, UserPublic,
};
use crate::services::audit::{PendingSecurityEvent, persist_security_events_pool};
use crate::services::licensing;
use crate::services::token_revocation::{is_token_revoked, revoke_token};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", post(login))
        .route("/refresh", post(refresh))
        .route("/logout", post(logout))
        .route("/me", get(me))
        .route("/change-pin", post(change_pin))
        .route("/heartbeat", get(heartbeat))
}

fn user_public(u: &User) -> UserPublic {
    UserPublic {
        id: u.id,
        user_cedula: u.user_cedula.clone(),
        full_name: u.full_name.clone(),
        role: u.role,
        is_active: u.is_active,
    }
}

fn company_public(c: &Company) -> CompanyPublic {
    CompanyPublic {
        id: c.id,
        name: c.name.clone(),
        tax_id: c.tax_id.clone(),
        license_key: c.license_key.clone(),
    }
}

fn grace_for(
    state: &AppState,
    user: &User,
    company: Option<&Company>,
) -> Result<Option<(String, DateTime<Utc>)>, AppError> {
    let Some(company) = company else {
        return Ok(None);
    };
    if user.role == Role::Admin {
        return Ok(None);
    }
    let pair = create_grace_token(
        &state.settings,
        company.id,
        &company.license_key,
        &company.name,
        company.max_trucks,
    )
    .map_err(|_| AppError::internal("No se pudo emitir grace token."))?;
    Ok(Some(pair))
}

fn build_token_pair(
    state: &AppState,
    user: &User,
    company: Option<&Company>,
    license_out: Option<LicenseStatusOut>,
    grace: Option<(String, DateTime<Utc>)>,
) -> Result<TokenPair, AppError> {
    let access = create_access_token(
        &state.settings,
        user.id,
        user.company_id,
        user.role.as_str(),
    )
    .map_err(|_| AppError::internal("Error creando access token."))?;
    let refresh = create_refresh_token(
        &state.settings,
        user.id,
        user.company_id,
        user.role.as_str(),
    )
    .map_err(|_| AppError::internal("Error creando refresh token."))?;

    Ok(TokenPair {
        access_token: access,
        refresh_token: refresh,
        token_type: "bearer".to_string(),
        expires_in: state.settings.access_token_minutes * 60,
        user: user_public(user),
        company: company.map(company_public),
        license: license_out,
        grace_token: grace.as_ref().map(|(t, _)| t.clone()),
        grace_expires_at: grace.as_ref().map(|(_, exp)| *exp),
    })
}

async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientIp(ip): ClientIp,
    JsonBody(payload): JsonBody<LoginRequest>,
) -> Result<Json<TokenPair>, AppError> {
    payload.validate()?;

    let license_key = headers
        .get("X-License-Key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim()
        .to_string();

    let mut company: Option<Company> = None;
    if !license_key.is_empty() {
        let found = licensing::get_company_by_license(&state.db, &license_key).await?;
        let Some(c) = found else {
            return Err(AppError::payment_required(
                "Licencia no válida o no registrada.",
                "INVALID_LICENSE_KEY",
            ));
        };
        licensing::assert_subscription_valid(&c, &state.settings.report_timezone)?;
        company = Some(c);
    }

    let cedula = payload.cedula.trim().to_string();
    let user = state
        .db
        .fetch_optional(
            "SELECT id, company_id, user_cedula, pin_hash, full_name, role,
                    is_active, last_login_at, created_at, updated_at
             FROM users WHERE user_cedula = $1",
            &[DbParam::Text(cedula.clone())],
        )
        .await?
        .as_ref()
        .map(user_from_row);

    let window = state.settings.pin_lockout_minutes * 60;

    let ip_limit = state
        .cache
        .check_rate_limit("login-ip", &ip, state.settings.login_ip_max_attempts, window)
        .await;
    if !ip_limit.allowed {
        return Err(AppError::too_many_requests(
            "Demasiados intentos desde esta conexión. Espere antes de reintentar.",
            "IP_LOCKOUT",
            ip_limit.retry_after,
        ));
    }

    let limit = state
        .cache
        .check_rate_limit("pin-login", &cedula, state.settings.pin_max_attempts, window)
        .await;
    if !limit.allowed {
        if let Some(u) = &user {
            let _ = persist_security_events_pool(
                &state.db,
                u.company_id,
                &[PendingSecurityEvent {
                    event_type: SecurityEventType::PinLockout,
                    user_id: Some(u.id),
                    device_uuid: None,
                    latitude: None,
                    longitude: None,
                    detail: Some(json!({
                        "cedula": cedula,
                        "retry_after_seconds": limit.retry_after,
                    })),
                }],
            )
            .await;
        }
        return Err(AppError::too_many_requests(
            "Demasiados intentos fallidos. Espere antes de reintentar.",
            "PIN_LOCKOUT",
            limit.retry_after,
        ));
    }

    let valid_user = match user {
        Some(u)
            if u.is_active
                && verify_pin_async(payload.pin.clone(), u.pin_hash.clone()).await =>
        {
            u
        }
        _ => {
            state
                .cache
                .register_failed_attempt("pin-login", &cedula, window as u64)
                .await;
            state
                .cache
                .register_failed_attempt("login-ip", &ip, window as u64)
                .await;
            return Err(AppError::unauthorized(
                "Cédula o PIN incorrectos.",
                "INVALID_CREDENTIALS",
            ));
        }
    };

    if let Some(c) = &company
        && valid_user.company_id != c.id
    {
        let _ = persist_security_events_pool(
            &state.db,
            c.id,
            &[PendingSecurityEvent {
                event_type: SecurityEventType::CrossTenant,
                user_id: Some(valid_user.id),
                device_uuid: payload.device_uuid.clone(),
                latitude: None,
                longitude: None,
                detail: Some(json!({
                    "license_key": c.license_key,
                    "cedula": cedula,
                })),
            }],
        )
        .await;
        return Err(AppError::forbidden(
            "La licencia no corresponde a este usuario.",
            "CROSS_TENANT",
        ));
    }

    state.cache.reset_rate_limit("pin-login", &cedula).await;
    let now = utcnow();
    state
        .db
        .execute(
            "UPDATE users SET last_login_at = $1, updated_at = $2 WHERE id = $3",
            &[
                DbParam::DateTime(now),
                DbParam::DateTime(now),
                DbParam::Uuid(valid_user.id),
            ],
        )
        .await?;

    let target_company = match company {
        Some(c) => Some(c),
        None => licensing::get_company_by_id(&state.db, valid_user.company_id).await?,
    };

    if let (Some(duid), Some(tc)) = (
        payload.device_uuid.as_deref().filter(|s| !s.is_empty()),
        target_company.as_ref(),
    ) && valid_user.role != Role::Admin
    {
        licensing::register_device(
            &state.db,
            &state.settings,
            tc,
            duid,
            Some(valid_user.id),
            payload.platform.as_deref(),
            payload.app_version.as_deref(),
            false,
        )
        .await?;
    }

    let license_out = match target_company.as_ref() {
        Some(c) => Some(licensing::license_snapshot(&state.db, &state.settings, c).await?),
        None => None,
    };
    let grace = grace_for(&state, &valid_user, target_company.as_ref())?;

    Ok(Json(build_token_pair(
        &state,
        &valid_user,
        target_company.as_ref(),
        license_out,
        grace,
    )?))
}

async fn refresh(
    State(state): State<AppState>,
    headers: HeaderMap,
    JsonBody(payload): JsonBody<RefreshRequest>,
) -> Result<Json<TokenPair>, AppError> {
    let claims = decode_token(&state.settings, &payload.refresh_token, Some("refresh"))
        .map_err(|_| {
            AppError::unauthorized("Refresh token inválido o vencido.", "INVALID_REFRESH_TOKEN")
        })?;

    if is_token_revoked(&state.db, &state.cache, Some(&claims.jti)).await? {
        return Err(AppError::unauthorized("Sesión revocada.", "TOKEN_REVOKED"));
    }

    let user_id = Uuid::parse_str(&claims.sub).map_err(|_| {
        AppError::unauthorized("Refresh token inválido.", "INVALID_REFRESH_TOKEN")
    })?;

    let Some(user) = get_user_by_id(&state.db, user_id).await?.filter(|u| u.is_active) else {
        return Err(AppError::unauthorized(
            "Usuario inexistente o desactivado.",
            "USER_DISABLED",
        ));
    };

    let company = licensing::get_company_by_id(&state.db, user.company_id).await?;
    let license_header = headers
        .get("X-License-Key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim()
        .to_string();

    if !license_header.is_empty() {
        let Some(c) = company.as_ref().filter(|c| c.license_key == license_header) else {
            return Err(AppError::forbidden(
                "La licencia no corresponde al usuario.",
                "CROSS_TENANT",
            ));
        };
        licensing::assert_subscription_valid(c, &state.settings.report_timezone)?;
    }

    // Rotate refresh token durably
    revoke_token(
        &state.db,
        &state.cache,
        Some(&claims.jti),
        token_expiry(&claims),
    )
    .await?;

    let license_out = match company.as_ref() {
        Some(c) => Some(licensing::license_snapshot(&state.db, &state.settings, c).await?),
        None => None,
    };
    let grace = if !license_header.is_empty() {
        grace_for(&state, &user, company.as_ref())?
    } else {
        None
    };

    Ok(Json(build_token_pair(
        &state,
        &user,
        company.as_ref(),
        license_out,
        grace,
    )?))
}

async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    AuthUser(_user): AuthUser,
    JsonBody(payload): JsonBody<LogoutRequest>,
) -> Result<Json<Message>, AppError> {
    if let Some(refresh) = payload.refresh_token.as_deref()
        && let Ok(claims) = decode_token(&state.settings, refresh, Some("refresh"))
    {
        let _ = revoke_token(
            &state.db,
            &state.cache,
            Some(&claims.jti),
            token_expiry(&claims),
        )
        .await;
    }

    if let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok())
        && let Some(tok) = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
        && let Ok(claims) = decode_token(&state.settings, tok.trim(), Some("access"))
    {
        let _ = revoke_token(
            &state.db,
            &state.cache,
            Some(&claims.jti),
            token_expiry(&claims),
        )
        .await;
    }

    Ok(Json(Message::ok("Sesión cerrada correctamente.")))
}

async fn me(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> Result<Json<Value>, AppError> {
    let company = licensing::get_company_by_id(&state.db, user.company_id).await?;
    let license = match company.as_ref() {
        Some(c) => Some(licensing::license_snapshot(&state.db, &state.settings, c).await?),
        None => None,
    };
    Ok(Json(json!({
        "user": user_public(&user),
        "company": company.as_ref().map(company_public),
        "license": license,
    })))
}

async fn change_pin(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    JsonBody(payload): JsonBody<ChangePinRequest>,
) -> Result<Json<Message>, AppError> {
    payload.validate()?;
    let scope_id = user.id.to_string();
    let window = state.settings.pin_lockout_minutes * 60;

    let limit = state
        .cache
        .check_rate_limit(
            "change-pin",
            &scope_id,
            state.settings.pin_max_attempts,
            window,
        )
        .await;
    if !limit.allowed {
        return Err(AppError::too_many_requests(
            "Demasiados intentos. Espere antes de reintentar.",
            "PIN_LOCKOUT",
            limit.retry_after,
        ));
    }

    if !verify_pin_async(payload.current_pin.clone(), user.pin_hash.clone()).await {
        state
            .cache
            .register_failed_attempt("change-pin", &scope_id, window as u64)
            .await;
        return Err(AppError::bad_request(
            "El PIN actual no es correcto.",
            "INVALID_CURRENT_PIN",
        ));
    }

    if payload.current_pin == payload.new_pin {
        return Err(AppError::bad_request(
            "El PIN nuevo debe ser distinto al actual.",
            "PIN_UNCHANGED",
        ));
    }

    let new_hash = hash_pin_async(payload.new_pin.clone())
        .await
        .map_err(|_| AppError::internal("No se pudo actualizar el PIN."))?;
    state
        .db
        .execute(
            "UPDATE users SET pin_hash = $1, updated_at = $2 WHERE id = $3",
            &[
                DbParam::Text(new_hash),
                DbParam::DateTime(utcnow()),
                DbParam::Uuid(user.id),
            ],
        )
        .await?;
    state.cache.reset_rate_limit("change-pin", &scope_id).await;

    Ok(Json(Message::ok("PIN actualizado correctamente.")))
}

async fn heartbeat(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> Result<Json<HeartbeatResponse>, AppError> {
    let company = licensing::get_company_by_id(&state.db, user.company_id)
        .await?
        .ok_or_else(|| AppError::forbidden("Empresa no encontrada.", "COMPANY_NOT_FOUND"))?;
    licensing::assert_subscription_valid(&company, &state.settings.report_timezone)?;

    let (grace_token, grace_expires_at) = create_grace_token(
        &state.settings,
        company.id,
        &company.license_key,
        &company.name,
        company.max_trucks,
    )
    .map_err(|_| AppError::internal("Error generando grace token."))?;

    let license = licensing::license_snapshot(&state.db, &state.settings, &company).await?;
    Ok(Json(HeartbeatResponse {
        server_time_utc: utcnow(),
        license,
        grace_token,
        grace_expires_at,
    }))
}
