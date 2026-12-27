//! License guard middleware for `/api/v1/mobile/*`.

use axum::{
    extract::{Request, State},
    middleware::Next,
    response::{IntoResponse, Response},
};
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::services::licensing;

#[derive(Debug, Clone, Copy)]
pub struct LicenseCompanyId(pub Uuid);

pub async fn license_guard_middleware(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Response {
    let guarded_prefix = format!("{}/mobile", state.settings.api_v1_prefix);
    if !req.uri().path().starts_with(&guarded_prefix) {
        return next.run(req).await;
    }

    let license_key = req
        .headers()
        .get("X-License-Key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim()
        .to_string();
    let device_uuid = req
        .headers()
        .get("X-Device-UUID")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim()
        .to_string();

    if license_key.is_empty() || device_uuid.is_empty() {
        return AppError::bad_request(
            "Las cabeceras X-License-Key y X-Device-UUID son obligatorias.",
            "MISSING_LICENSE_HEADERS",
        )
        .into_response();
    }

    let company = match licensing::get_company_by_license(&state.db, &license_key).await {
        Ok(Some(c)) => c,
        Ok(None) => {
            return AppError::payment_required(
                "Licencia no válida o no registrada.",
                "INVALID_LICENSE_KEY",
            )
            .into_response();
        }
        Err(err) => return AppError::from(err).into_response(),
    };

    if let Err(err) = licensing::assert_subscription_valid(&company, &state.settings.report_timezone)
    {
        return err.into_response();
    }

    let platform = req
        .headers()
        .get("X-Device-Platform")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let app_version = req
        .headers()
        .get("X-App-Version")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    if let Err(err) = licensing::register_device(
        &state.db,
        &state.settings,
        &company,
        &device_uuid,
        None,
        platform.as_deref(),
        app_version.as_deref(),
        true,
    )
    .await
    {
        return err.into_response();
    }

    req.extensions_mut().insert(LicenseCompanyId(company.id));
    next.run(req).await
}
