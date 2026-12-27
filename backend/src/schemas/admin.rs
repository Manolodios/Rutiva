//! Admin and Platform schemas matching Python Pydantic models.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::core::security::is_valid_pin_format;
use crate::error::AppError;
use crate::models::{
    DetailStatus, Role, RouteStatus, SecurityEventType, SubscriptionStatus,
};

// ------------------------------------------------------------------ shared --
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TruckBrief {
    pub id: Uuid,
    pub license_plate: String,
    pub model: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserBrief {
    pub id: Uuid,
    pub user_cedula: String,
    pub full_name: String,
    pub role: Role,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductBrief {
    pub id: Uuid,
    pub barcode_qr: String,
    pub description: String,
    pub unit: String,
    pub weight: f64,
}

// ------------------------------------------------------------------ trucks --
#[derive(Debug, Clone, Deserialize)]
pub struct TruckCreate {
    pub license_plate: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub assigned_driver_id: Option<Uuid>,
}

impl TruckCreate {
    pub fn validate(&self) -> Result<(), AppError> {
        let len = self.license_plate.chars().count();
        if !(2..=20).contains(&len) {
            return Err(AppError::validation(
                "license_plate",
                "Debe tener entre 2 y 20 caracteres",
            ));
        }
        if let Some(m) = &self.model
            && m.chars().count() > 100
        {
            return Err(AppError::validation("model", "Máximo 100 caracteres"));
        }
        Ok(())
    }
}

/// Helper to distinguish omitted JSON field from explicit `null` on PATCH.
#[derive(Debug, Clone, Default)]
pub enum PatchField<T> {
    #[default]
    Missing,
    Null,
    Value(T),
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for PatchField<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Option::<T>::deserialize(deserializer).map(|opt| match opt {
            Some(v) => PatchField::Value(v),
            None => PatchField::Null,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct TruckUpdate {
    #[serde(default)]
    pub license_plate: Option<String>,
    #[serde(default)]
    pub model: PatchField<String>,
    #[serde(default)]
    pub assigned_driver_id: PatchField<Uuid>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

impl TruckUpdate {
    pub fn validate(&self) -> Result<(), AppError> {
        if let Some(p) = &self.license_plate {
            let len = p.chars().count();
            if !(2..=20).contains(&len) {
                return Err(AppError::validation(
                    "license_plate",
                    "Debe tener entre 2 y 20 caracteres",
                ));
            }
        }
        if let PatchField::Value(m) = &self.model
            && m.chars().count() > 100
        {
            return Err(AppError::validation("model", "Máximo 100 caracteres"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TruckOut {
    pub id: Uuid,
    pub license_plate: String,
    pub model: Option<String>,
    pub is_active: bool,
    pub assigned_driver: Option<UserBrief>,
    pub has_route_today: bool,
    pub route_status_today: Option<RouteStatus>,
}

// ------------------------------------------------------------------- users --
#[derive(Debug, Clone, Deserialize)]
pub struct UserCreate {
    pub user_cedula: String,
    pub full_name: String,
    pub role: Role,
    pub pin: String,
}

impl UserCreate {
    pub fn validate(&self) -> Result<(), AppError> {
        let c_len = self.user_cedula.chars().count();
        if !(3..=32).contains(&c_len) {
            return Err(AppError::validation(
                "user_cedula",
                "Debe tener entre 3 y 32 caracteres",
            ));
        }
        let n_len = self.full_name.chars().count();
        if !(3..=200).contains(&n_len) {
            return Err(AppError::validation(
                "full_name",
                "Debe tener entre 3 y 200 caracteres",
            ));
        }
        if !is_valid_pin_format(&self.pin) {
            return Err(AppError::validation("pin", "El PIN debe tener 4 dígitos"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct UserUpdate {
    #[serde(default)]
    pub full_name: Option<String>,
    #[serde(default)]
    pub role: Option<Role>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

impl UserUpdate {
    pub fn validate(&self) -> Result<(), AppError> {
        if let Some(n) = &self.full_name {
            let len = n.chars().count();
            if !(3..=200).contains(&len) {
                return Err(AppError::validation(
                    "full_name",
                    "Debe tener entre 3 y 200 caracteres",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct PinResetRequest {
    pub pin: String,
}

impl PinResetRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        if !is_valid_pin_format(&self.pin) {
            return Err(AppError::validation("pin", "El PIN debe tener 4 dígitos"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserOut {
    pub id: Uuid,
    pub user_cedula: String,
    pub full_name: String,
    pub role: Role,
    pub is_active: bool,
    pub last_login_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

// ---------------------------------------------------------------- products --
fn default_unit() -> String {
    "UNIT".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProductCreate {
    pub barcode_qr: String,
    pub description: String,
    #[serde(default = "default_unit")]
    pub unit: String,
    #[serde(default)]
    pub weight: f64,
}

impl ProductCreate {
    pub fn validate(&self) -> Result<(), AppError> {
        let b_len = self.barcode_qr.chars().count();
        if !(1..=255).contains(&b_len) {
            return Err(AppError::validation("barcode_qr", "Debe tener entre 1 y 255 caracteres"));
        }
        let d_len = self.description.chars().count();
        if !(1..=300).contains(&d_len) {
            return Err(AppError::validation("description", "Debe tener entre 1 y 300 caracteres"));
        }
        if self.unit.chars().count() > 20 {
            return Err(AppError::validation("unit", "Máximo 20 caracteres"));
        }
        if !self.weight.is_finite() || self.weight < 0.0 {
            return Err(AppError::validation("weight", "Debe ser mayor o igual a 0"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProductUpdate {
    #[serde(default)]
    pub barcode_qr: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub weight: Option<f64>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

impl ProductUpdate {
    pub fn validate(&self) -> Result<(), AppError> {
        if let Some(b) = &self.barcode_qr {
            let len = b.chars().count();
            if !(1..=255).contains(&len) {
                return Err(AppError::validation("barcode_qr", "Debe tener entre 1 y 255 caracteres"));
            }
        }
        if let Some(d) = &self.description {
            let len = d.chars().count();
            if !(1..=300).contains(&len) {
                return Err(AppError::validation("description", "Debe tener entre 1 y 300 caracteres"));
            }
        }
        if let Some(u) = &self.unit
            && u.chars().count() > 20
        {
            return Err(AppError::validation("unit", "Máximo 20 caracteres"));
        }
        if let Some(w) = self.weight
            && (!w.is_finite() || w < 0.0)
        {
            return Err(AppError::validation("weight", "Debe ser mayor o igual a 0"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductOut {
    pub id: Uuid,
    pub barcode_qr: String,
    pub description: String,
    pub unit: String,
    pub weight: f64,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResult {
    pub total_rows: usize,
    pub created: usize,
    pub updated: usize,
    pub errors: Vec<String>,
}

// ------------------------------------------------------------------ routes --
#[derive(Debug, Clone, Deserialize)]
pub struct RouteCreate {
    pub truck_id: Uuid,
    pub route_date: NaiveDate,
    #[serde(default)]
    pub driver_id: Option<Uuid>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl RouteCreate {
    pub fn validate(&self) -> Result<(), AppError> {
        if let Some(n) = &self.notes
            && n.chars().count() > 500
        {
            return Err(AppError::validation("notes", "Máximo 500 caracteres"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RouteCounts {
    pub lines: i64,
    pub assigned_units: i64,
    pub delivered_units: i64,
    pub rejected_lines: i64,
    pub in_truck_lines: i64,
    pub completion_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteOut {
    pub id: Uuid,
    pub route_date: NaiveDate,
    pub status: RouteStatus,
    pub notes: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub truck: Option<TruckBrief>,
    pub driver: Option<UserBrief>,
    pub counts: RouteCounts,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RouteDetailAssign {
    pub product_id: Uuid,
    pub assigned_quantity: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BulkAssignRequest {
    pub items: Vec<RouteDetailAssign>,
}

impl BulkAssignRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.items.is_empty() || self.items.len() > 2000 {
            return Err(AppError::validation("items", "Debe contener entre 1 y 2000 ítems"));
        }
        for item in &self.items {
            if !(1..=100_000).contains(&item.assigned_quantity) {
                return Err(AppError::validation(
                    "assigned_quantity",
                    "Debe estar entre 1 y 100000",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteDetailItem {
    pub id: Uuid,
    pub product: ProductBrief,
    pub status: DetailStatus,
    pub assigned_quantity: i32,
    pub delivered_quantity: i32,
    pub return_required: bool,
    pub rejection_reason: Option<String>,
    pub last_scan_at: Option<DateTime<Utc>>,
    pub pod_signature_url: Option<String>,
    pub pod_photo_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteFullOut {
    #[serde(flatten)]
    pub base: RouteOut,
    pub details: Vec<RouteDetailItem>,
}

// ----------------------------------------------------------------- devices --
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceOut {
    pub id: Uuid,
    pub device_uuid: String,
    pub platform: Option<String>,
    pub app_version: Option<String>,
    pub is_active: bool,
    pub first_seen_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub user: Option<UserBrief>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicenseOut {
    pub license_key: String,
    pub company_name: String,
    pub tax_id: String,
    pub subscription_status: SubscriptionStatus,
    pub expiration_date: String,
    pub days_remaining: i64,
    pub expiring_soon: bool,
    pub expired: bool,
    pub max_trucks: i32,
    pub active_devices: i64,
    pub device_ttl_days: i64,
    pub devices: Vec<DeviceOut>,
}

// --------------------------------------------------------------- security --
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityEventOut {
    pub id: Uuid,
    pub event_type: SecurityEventType,
    pub created_at: DateTime<Utc>,
    pub device_uuid: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub detail: Option<Value>,
    pub user: Option<UserBrief>,
}

// --------------------------------------------------------------- platform --
fn default_max_trucks() -> i32 {
    5
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompanyCreateRequest {
    pub name: String,
    pub tax_id: String,
    #[serde(default = "default_max_trucks")]
    pub max_trucks: i32,
    pub expiration_date: NaiveDate,
    pub admin_cedula: String,
    pub admin_full_name: String,
    pub admin_pin: String,
}

impl CompanyCreateRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        let name_len = self.name.chars().count();
        if !(2..=200).contains(&name_len) {
            return Err(AppError::validation("name", "Debe tener entre 2 y 200 caracteres"));
        }
        let tax_len = self.tax_id.chars().count();
        if !(3..=50).contains(&tax_len) {
            return Err(AppError::validation("tax_id", "Debe tener entre 3 y 50 caracteres"));
        }
        if !(1..=10_000).contains(&self.max_trucks) {
            return Err(AppError::validation("max_trucks", "Debe estar entre 1 y 10000"));
        }
        let ced_len = self.admin_cedula.chars().count();
        if !(3..=32).contains(&ced_len) {
            return Err(AppError::validation(
                "admin_cedula",
                "Debe tener entre 3 y 32 caracteres",
            ));
        }
        let fn_len = self.admin_full_name.chars().count();
        if !(3..=200).contains(&fn_len) {
            return Err(AppError::validation(
                "admin_full_name",
                "Debe tener entre 3 y 200 caracteres",
            ));
        }
        if !is_valid_pin_format(&self.admin_pin) {
            return Err(AppError::validation("admin_pin", "El PIN debe tener 4 dígitos"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanyCreatedOut {
    pub company_id: Uuid,
    pub name: String,
    pub license_key: String,
    pub expiration_date: NaiveDate,
    pub max_trucks: i32,
    pub admin_user_id: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompanyLicenseUpdate {
    #[serde(default)]
    pub subscription_status: Option<SubscriptionStatus>,
    #[serde(default)]
    pub expiration_date: Option<NaiveDate>,
    #[serde(default)]
    pub max_trucks: Option<i32>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

impl CompanyLicenseUpdate {
    pub fn validate(&self) -> Result<(), AppError> {
        if let Some(m) = self.max_trucks
            && !(1..=10_000).contains(&m)
        {
            return Err(AppError::validation("max_trucks", "Debe estar entre 1 y 10000"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanyOut {
    pub id: Uuid,
    pub name: String,
    pub tax_id: String,
    pub license_key: String,
    pub subscription_status: SubscriptionStatus,
    pub expiration_date: NaiveDate,
    pub max_trucks: i32,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub active_devices: i64,
    pub users_count: i64,
    pub trucks_count: i64,
}
