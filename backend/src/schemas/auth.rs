//! Auth schemas matching Python Pydantic models.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::security::is_valid_pin_format;
use crate::error::AppError;
use crate::models::{Role, SubscriptionStatus};

#[derive(Debug, Clone, Deserialize)]
pub struct LoginRequest {
    pub cedula: String,
    pub pin: String,
    #[serde(default)]
    pub device_uuid: Option<String>,
    #[serde(default)]
    pub platform: Option<String>,
    #[serde(default)]
    pub app_version: Option<String>,
}

impl LoginRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        let len = self.cedula.chars().count();
        if !(3..=32).contains(&len) {
            return Err(AppError::validation("cedula", "Debe tener entre 3 y 32 caracteres"));
        }
        if !is_valid_pin_format(&self.pin) {
            return Err(AppError::validation("pin", "El PIN debe tener exactamente 4 dígitos"));
        }
        if let Some(d) = &self.device_uuid
            && d.chars().count() > 64
        {
            return Err(AppError::validation("device_uuid", "Máximo 64 caracteres"));
        }
        if let Some(p) = &self.platform
            && p.chars().count() > 32
        {
            return Err(AppError::validation("platform", "Máximo 32 caracteres"));
        }
        if let Some(v) = &self.app_version
            && v.chars().count() > 32
        {
            return Err(AppError::validation("app_version", "Máximo 32 caracteres"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPublic {
    pub id: Uuid,
    pub user_cedula: String,
    pub full_name: String,
    pub role: Role,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanyPublic {
    pub id: Uuid,
    pub name: String,
    pub tax_id: String,
    pub license_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicenseStatusOut {
    pub license_key: String,
    pub company_name: String,
    pub subscription_status: SubscriptionStatus,
    pub expiration_date: String,
    pub days_remaining: i64,
    pub expiring_soon: bool,
    pub expired: bool,
    pub max_trucks: i32,
    pub active_devices: i64,
    pub device_ttl_days: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenPair {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub user: UserPublic,
    pub company: Option<CompanyPublic>,
    pub license: Option<LicenseStatusOut>,
    pub grace_token: Option<String>,
    pub grace_expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChangePinRequest {
    pub current_pin: String,
    pub new_pin: String,
}

impl ChangePinRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        if !is_valid_pin_format(&self.current_pin) {
            return Err(AppError::validation(
                "current_pin",
                "El PIN actual debe tener 4 dígitos",
            ));
        }
        if !is_valid_pin_format(&self.new_pin) {
            return Err(AppError::validation(
                "new_pin",
                "El PIN nuevo debe tener 4 dígitos",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct LogoutRequest {
    #[serde(default)]
    pub refresh_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeartbeatResponse {
    pub server_time_utc: DateTime<Utc>,
    pub license: LicenseStatusOut,
    pub grace_token: String,
    pub grace_expires_at: DateTime<Utc>,
}
