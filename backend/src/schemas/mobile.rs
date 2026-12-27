//! Mobile API schemas: scans, offline batch sync and PoD.

use chrono::{DateTime, NaiveDateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::error::AppError;
use crate::models::{RejectionReasonCode, ScanAction};

fn default_action() -> ScanAction {
    ScanAction::Deliver
}

fn deserialize_utc_datetime<'de, D>(deserializer: D) -> Result<DateTime<Utc>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = String::deserialize(deserializer)?;
    if let Ok(dt) = DateTime::parse_from_rfc3339(&raw) {
        return Ok(dt.with_timezone(&Utc));
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(&raw, fmt) {
            return Ok(naive.and_utc());
        }
    }
    Err(serde::de::Error::custom(format!(
        "Invalid ISO-8601 datetime: {raw}"
    )))
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScanRequest {
    pub scan_uuid: String,
    pub qr_code: String,
    #[serde(default = "default_action")]
    pub action: ScanAction,
    pub latitude: f64,
    pub longitude: f64,
    #[serde(default)]
    pub gps_accuracy_m: Option<f64>,
    #[serde(default)]
    pub is_mocked_location: bool,
    #[serde(deserialize_with = "deserialize_utc_datetime")]
    pub scan_timestamp_utc: DateTime<Utc>,
    #[serde(default)]
    pub route_id: Option<Uuid>,
    #[serde(default)]
    pub rejection_reason: Option<RejectionReasonCode>,
    #[serde(default)]
    pub rejection_notes: Option<String>,
    #[serde(default)]
    pub pod_signature_url: Option<String>,
    #[serde(default)]
    pub pod_photo_url: Option<String>,
}

impl ScanRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        let su_len = self.scan_uuid.chars().count();
        if !(8..=64).contains(&su_len) {
            return Err(AppError::validation(
                "scan_uuid",
                "Debe tener entre 8 y 64 caracteres",
            ));
        }
        let qr_len = self.qr_code.chars().count();
        if !(1..=255).contains(&qr_len) {
            return Err(AppError::validation(
                "qr_code",
                "Debe tener entre 1 y 255 caracteres",
            ));
        }
        if !self.latitude.is_finite() || !(-90.0..=90.0).contains(&self.latitude) {
            return Err(AppError::validation("latitude", "Debe estar entre -90 y 90"));
        }
        if !self.longitude.is_finite() || !(-180.0..=180.0).contains(&self.longitude) {
            return Err(AppError::validation("longitude", "Debe estar entre -180 y 180"));
        }
        if let Some(acc) = self.gps_accuracy_m
            && (!acc.is_finite() || !(0.0..=10000.0).contains(&acc))
        {
            return Err(AppError::validation(
                "gps_accuracy_m",
                "Debe estar entre 0 y 10000",
            ));
        }
        if let Some(n) = &self.rejection_notes
            && n.chars().count() > 500
        {
            return Err(AppError::validation("rejection_notes", "Máximo 500 caracteres"));
        }
        if let Some(u) = &self.pod_signature_url
            && u.chars().count() > 500
        {
            return Err(AppError::validation("pod_signature_url", "Máximo 500 caracteres"));
        }
        if let Some(u) = &self.pod_photo_url
            && u.chars().count() > 500
        {
            return Err(AppError::validation("pod_photo_url", "Máximo 500 caracteres"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResponse {
    pub accepted: bool,
    pub duplicate: bool,
    pub code: Option<String>,
    pub message: String,
    pub product_description: Option<String>,
    pub detail_status: Option<String>,
    pub route_completed: bool,
    pub flags: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SyncBatchRequest {
    pub items: Vec<ScanRequest>,
    #[serde(default)]
    pub batch_reference: Option<String>,
}

impl SyncBatchRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.items.is_empty() || self.items.len() > 500 {
            return Err(AppError::validation(
                "items",
                "Debe contener entre 1 y 500 ítems",
            ));
        }
        if let Some(r) = &self.batch_reference
            && r.chars().count() > 64
        {
            return Err(AppError::validation("batch_reference", "Máximo 64 caracteres"));
        }
        for item in &self.items {
            item.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncItemResult {
    pub scan_uuid: String,
    pub qr_code: String,
    pub accepted: bool,
    pub duplicate: bool,
    pub code: Option<String>,
    pub message: String,
    pub product_description: Option<String>,
    pub detail_status: Option<String>,
    pub route_completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncBatchResponse {
    pub batch_id: Uuid,
    pub received: i32,
    pub accepted: i32,
    pub rejected: i32,
    pub duplicates: i32,
    pub results: Vec<SyncItemResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PodUploadResponse {
    pub url: String,
    pub kind: String,
    pub size_bytes: usize,
    pub sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PodAttachRequest {
    pub scan_uuid: String,
    #[serde(default)]
    pub pod_signature_url: Option<String>,
    #[serde(default)]
    pub pod_photo_url: Option<String>,
}

impl PodAttachRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        let len = self.scan_uuid.chars().count();
        if !(8..=64).contains(&len) {
            return Err(AppError::validation(
                "scan_uuid",
                "Debe tener entre 8 y 64 caracteres",
            ));
        }
        if let Some(u) = &self.pod_signature_url
            && u.chars().count() > 500
        {
            return Err(AppError::validation("pod_signature_url", "Máximo 500 caracteres"));
        }
        if let Some(u) = &self.pod_photo_url
            && u.chars().count() > 500
        {
            return Err(AppError::validation("pod_photo_url", "Máximo 500 caracteres"));
        }
        Ok(())
    }
}
