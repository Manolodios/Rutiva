//! Admin and Platform schemas matching Python Pydantic models.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::core::security::is_valid_pin_format;
use crate::error::AppError;
use crate::models::{DetailStatus, Role, RouteStatus, SecurityEventType, SubscriptionStatus};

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

pub fn normalize_handling_tag(raw: Option<&str>) -> Result<Option<String>, AppError> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let upper = s.to_uppercase();
    match upper.as_str() {
        "FRAGILE" | "HEAVY" | "COLD" | "DELICATE" => Ok(Some(upper)),
        _ => Err(AppError::validation(
            "handling_tag",
            "Etiqueta inválida (use FRAGILE, HEAVY, COLD o DELICATE)",
        )),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductBrief {
    pub id: Uuid,
    pub barcode_qr: String,
    pub description: String,
    pub unit: String,
    pub weight: f64,
    pub handling_tag: Option<String>,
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
    #[serde(default)]
    pub handling_tag: Option<String>,
}

impl ProductCreate {
    pub fn validate(&self) -> Result<(), AppError> {
        let b_len = self.barcode_qr.chars().count();
        if !(1..=255).contains(&b_len) {
            return Err(AppError::validation(
                "barcode_qr",
                "Debe tener entre 1 y 255 caracteres",
            ));
        }
        let d_len = self.description.chars().count();
        if !(1..=300).contains(&d_len) {
            return Err(AppError::validation(
                "description",
                "Debe tener entre 1 y 300 caracteres",
            ));
        }
        if self.unit.chars().count() > 20 {
            return Err(AppError::validation("unit", "Máximo 20 caracteres"));
        }
        if !self.weight.is_finite() || self.weight < 0.0 {
            return Err(AppError::validation("weight", "Debe ser mayor o igual a 0"));
        }
        normalize_handling_tag(self.handling_tag.as_deref())?;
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
    pub handling_tag: PatchField<String>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

impl ProductUpdate {
    pub fn validate(&self) -> Result<(), AppError> {
        if let Some(b) = &self.barcode_qr {
            let len = b.chars().count();
            if !(1..=255).contains(&len) {
                return Err(AppError::validation(
                    "barcode_qr",
                    "Debe tener entre 1 y 255 caracteres",
                ));
            }
        }
        if let Some(d) = &self.description {
            let len = d.chars().count();
            if !(1..=300).contains(&len) {
                return Err(AppError::validation(
                    "description",
                    "Debe tener entre 1 y 300 caracteres",
                ));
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
        if let PatchField::Value(tag) = &self.handling_tag {
            normalize_handling_tag(Some(tag.as_str()))?;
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
    pub handling_tag: Option<String>,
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
    #[serde(default)]
    pub destination_label: Option<String>,
    #[serde(default)]
    pub destination_lat: Option<f64>,
    #[serde(default)]
    pub destination_lng: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BulkAssignRequest {
    pub items: Vec<RouteDetailAssign>,
}

impl BulkAssignRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.items.is_empty() || self.items.len() > 2000 {
            return Err(AppError::validation(
                "items",
                "Debe contener entre 1 y 2000 ítems",
            ));
        }
        for item in &self.items {
            if !(1..=100_000).contains(&item.assigned_quantity) {
                return Err(AppError::validation(
                    "assigned_quantity",
                    "Debe estar entre 1 y 100000",
                ));
            }
            if let Some(label) = &item.destination_label
                && label.chars().count() > 200
            {
                return Err(AppError::validation(
                    "destination_label",
                    "Máximo 200 caracteres",
                ));
            }
            if let Some(lat) = item.destination_lat
                && (!lat.is_finite() || !(-90.0..=90.0).contains(&lat))
            {
                return Err(AppError::validation(
                    "destination_lat",
                    "Debe estar entre -90 y 90",
                ));
            }
            if let Some(lng) = item.destination_lng
                && (!lng.is_finite() || !(-180.0..=180.0).contains(&lng))
            {
                return Err(AppError::validation(
                    "destination_lng",
                    "Debe estar entre -180 y 180",
                ));
            }
            if item.destination_lat.is_some() != item.destination_lng.is_some() {
                return Err(AppError::validation(
                    "destination_lat",
                    "Debe indicar tanto latitud como longitud",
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
    pub destination_label: Option<String>,
    pub destination_lat: Option<f64>,
    pub destination_lng: Option<f64>,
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
            return Err(AppError::validation(
                "name",
                "Debe tener entre 2 y 200 caracteres",
            ));
        }
        let tax_len = self.tax_id.chars().count();
        if !(3..=50).contains(&tax_len) {
            return Err(AppError::validation(
                "tax_id",
                "Debe tener entre 3 y 50 caracteres",
            ));
        }
        if !(1..=10_000).contains(&self.max_trucks) {
            return Err(AppError::validation(
                "max_trucks",
                "Debe estar entre 1 y 10000",
            ));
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
            return Err(AppError::validation(
                "admin_pin",
                "El PIN debe tener 4 dígitos",
            ));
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
            return Err(AppError::validation(
                "max_trucks",
                "Debe estar entre 1 y 10000",
            ));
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
    pub routes_count: i64,
    pub routes_today: i64,
    pub scans_7d: i64,
    pub security_events_7d: i64,
    pub last_activity_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompanyProfileUpdate {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub tax_id: Option<String>,
    #[serde(default)]
    pub subscription_status: Option<SubscriptionStatus>,
    #[serde(default)]
    pub expiration_date: Option<NaiveDate>,
    #[serde(default)]
    pub max_trucks: Option<i32>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

impl CompanyProfileUpdate {
    pub fn validate(&self) -> Result<(), AppError> {
        if let Some(name) = &self.name {
            let len = name.trim().chars().count();
            if !(2..=200).contains(&len) {
                return Err(AppError::validation(
                    "name",
                    "Debe tener entre 2 y 200 caracteres",
                ));
            }
        }
        if let Some(tax) = &self.tax_id {
            let len = tax.trim().chars().count();
            if !(3..=50).contains(&len) {
                return Err(AppError::validation(
                    "tax_id",
                    "Debe tener entre 3 y 50 caracteres",
                ));
            }
        }
        if let Some(m) = self.max_trucks
            && !(1..=10_000).contains(&m)
        {
            return Err(AppError::validation(
                "max_trucks",
                "Debe estar entre 1 y 10000",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct BulkRenewRequest {
    pub company_ids: Vec<Uuid>,
    pub months: i32,
}

impl BulkRenewRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.company_ids.is_empty() || self.company_ids.len() > 200 {
            return Err(AppError::validation(
                "company_ids",
                "Seleccione entre 1 y 200 empresas",
            ));
        }
        if !(1..=60).contains(&self.months) {
            return Err(AppError::validation(
                "months",
                "Los meses deben estar entre 1 y 60",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BulkRenewResult {
    pub updated: usize,
    pub companies: Vec<CompanyOut>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformTotals {
    pub companies: i64,
    pub users: i64,
    pub active_users: i64,
    pub trucks: i64,
    pub active_trucks: i64,
    pub max_trucks_capacity: i64,
    pub products: i64,
    pub routes_total: i64,
    pub routes_today: i64,
    pub routes_in_progress: i64,
    pub scans_total: i64,
    pub scans_today: i64,
    pub scans_7d: i64,
    pub deliveries_7d: i64,
    pub rejections_7d: i64,
    pub security_events_7d: i64,
    pub devices_total: i64,
    pub devices_active: i64,
    pub devices_blocked: i64,
    pub pod_files_count: i64,
    pub pod_storage_bytes: i64,
    pub sync_batches_7d: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformDailyPoint {
    pub date: String,
    pub deliveries: i64,
    pub rejections: i64,
    pub loads: i64,
    pub security_events: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformCompanyRank {
    pub id: Uuid,
    pub name: String,
    pub tax_id: String,
    pub trucks_count: i64,
    pub max_trucks: i32,
    pub active_devices: i64,
    pub routes_today: i64,
    pub scans_7d: i64,
    pub security_events_7d: i64,
    pub last_activity_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformSecurityCount {
    pub event_type: SecurityEventType,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformSystemInfo {
    pub version: String,
    pub environment: String,
    pub database_engine: String,
    pub database_ok: bool,
    pub cache_backend: String,
    pub report_timezone: String,
    pub device_ttl_days: i64,
    pub max_upload_mb: usize,
    pub seed_demo_data: bool,
    pub demo_read_only: bool,
    pub revoked_tokens_count: i64,
    pub server_time_utc: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformOverviewOut {
    pub totals: PlatformTotals,
    pub daily_activity: Vec<PlatformDailyPoint>,
    pub top_companies: Vec<PlatformCompanyRank>,
    pub security_breakdown: Vec<PlatformSecurityCount>,
    pub system: PlatformSystemInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanyDetailStats {
    pub products_count: i64,
    pub routes_total: i64,
    pub routes_today: i64,
    pub routes_in_progress: i64,
    pub scans_total: i64,
    pub scans_7d: i64,
    pub deliveries_7d: i64,
    pub rejections_7d: i64,
    pub security_events_30d: i64,
    pub pod_files_count: i64,
    pub pod_storage_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformTruckItem {
    pub id: Uuid,
    pub license_plate: String,
    pub model: Option<String>,
    pub is_active: bool,
    pub assigned_driver_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformRouteItem {
    pub id: Uuid,
    pub route_date: NaiveDate,
    pub status: RouteStatus,
    pub truck_plate: Option<String>,
    pub driver_name: Option<String>,
    pub assigned_units: i64,
    pub delivered_units: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformCompanyDetailOut {
    pub company: CompanyOut,
    pub stats: CompanyDetailStats,
    pub users: Vec<UserOut>,
    pub trucks: Vec<PlatformTruckItem>,
    pub devices: Vec<DeviceOut>,
    pub recent_routes: Vec<PlatformRouteItem>,
    pub recent_security_events: Vec<SecurityEventOut>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformUserItem {
    pub id: Uuid,
    pub company_id: Uuid,
    pub company_name: String,
    pub user_cedula: String,
    pub full_name: String,
    pub role: Role,
    pub is_active: bool,
    pub last_login_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformDeviceItem {
    pub id: Uuid,
    pub company_id: Uuid,
    pub company_name: String,
    pub device_uuid: String,
    pub platform: Option<String>,
    pub app_version: Option<String>,
    pub is_active: bool,
    pub is_within_ttl: bool,
    pub first_seen_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub user: Option<UserBrief>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformSecurityEventItem {
    pub id: Uuid,
    pub company_id: Uuid,
    pub company_name: String,
    pub event_type: SecurityEventType,
    pub created_at: DateTime<Utc>,
    pub device_uuid: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub detail: Option<Value>,
    pub user: Option<UserBrief>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ImpersonateRequest {
    #[serde(default)]
    pub user_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UnlockRateLimitRequest {
    pub scope: String,
    pub key: String,
}

impl UnlockRateLimitRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        if !matches!(
            self.scope.as_str(),
            "pin-login" | "login-ip" | "platform-key"
        ) {
            return Err(AppError::validation(
                "scope",
                "Debe ser pin-login, login-ip o platform-key",
            ));
        }
        if self.key.trim().is_empty() || self.key.trim().len() > 128 {
            return Err(AppError::validation(
                "key",
                "Ingrese una cédula o dirección IP válida",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurgeTokensOut {
    pub purged: u64,
    pub remaining: i64,
}
