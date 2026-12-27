//! Domain enums and database entity structs.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SubscriptionStatus {
    Active,
    Suspended,
}

impl SubscriptionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Active => "ACTIVE",
            Self::Suspended => "SUSPENDED",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "SUSPENDED" => Self::Suspended,
            _ => Self::Active,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Role {
    Admin,
    Warehouse,
    Driver,
}

impl Role {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Admin => "ADMIN",
            Self::Warehouse => "WAREHOUSE",
            Self::Driver => "DRIVER",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "ADMIN" => Self::Admin,
            "WAREHOUSE" => Self::Warehouse,
            _ => Self::Driver,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RouteStatus {
    Pending,
    InProgress,
    Completed,
}

impl RouteStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::InProgress => "IN_PROGRESS",
            Self::Completed => "COMPLETED",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "IN_PROGRESS" => Self::InProgress,
            "COMPLETED" => Self::Completed,
            _ => Self::Pending,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DetailStatus {
    InTruck,
    Delivered,
    Rejected,
}

impl DetailStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InTruck => "IN_TRUCK",
            Self::Delivered => "DELIVERED",
            Self::Rejected => "REJECTED",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "DELIVERED" => Self::Delivered,
            "REJECTED" => Self::Rejected,
            _ => Self::InTruck,
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Delivered | Self::Rejected)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ScanAction {
    Load,
    Deliver,
    Reject,
}

impl ScanAction {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Load => "LOAD",
            Self::Deliver => "DELIVER",
            Self::Reject => "REJECT",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "LOAD" => Self::Load,
            "REJECT" => Self::Reject,
            _ => Self::Deliver,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RejectionReasonCode {
    Damaged,
    WrongItem,
    ClientRejected,
    NoOneHome,
    AddressNotFound,
    Other,
}

impl RejectionReasonCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Damaged => "DAMAGED",
            Self::WrongItem => "WRONG_ITEM",
            Self::ClientRejected => "CLIENT_REJECTED",
            Self::NoOneHome => "NO_ONE_HOME",
            Self::AddressNotFound => "ADDRESS_NOT_FOUND",
            Self::Other => "OTHER",
        }
    }

    pub fn from_db(s: &str) -> Option<Self> {
        match s {
            "DAMAGED" => Some(Self::Damaged),
            "WRONG_ITEM" => Some(Self::WrongItem),
            "CLIENT_REJECTED" => Some(Self::ClientRejected),
            "NO_ONE_HOME" => Some(Self::NoOneHome),
            "ADDRESS_NOT_FOUND" => Some(Self::AddressNotFound),
            "OTHER" => Some(Self::Other),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SecurityEventType {
    MockGps,
    SpeedAnomaly,
    TimestampSkew,
    StaleScan,
    PinLockout,
    DeviceLimit,
    CrossTenant,
    ManifestMismatch,
    DuplicateScan,
    Other,
}

impl SecurityEventType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::MockGps => "MOCK_GPS",
            Self::SpeedAnomaly => "SPEED_ANOMALY",
            Self::TimestampSkew => "TIMESTAMP_SKEW",
            Self::StaleScan => "STALE_SCAN",
            Self::PinLockout => "PIN_LOCKOUT",
            Self::DeviceLimit => "DEVICE_LIMIT",
            Self::CrossTenant => "CROSS_TENANT",
            Self::ManifestMismatch => "MANIFEST_MISMATCH",
            Self::DuplicateScan => "DUPLICATE_SCAN",
            Self::Other => "OTHER",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "MOCK_GPS" => Self::MockGps,
            "SPEED_ANOMALY" => Self::SpeedAnomaly,
            "TIMESTAMP_SKEW" => Self::TimestampSkew,
            "STALE_SCAN" => Self::StaleScan,
            "PIN_LOCKOUT" => Self::PinLockout,
            "DEVICE_LIMIT" => Self::DeviceLimit,
            "CROSS_TENANT" => Self::CrossTenant,
            "MANIFEST_MISMATCH" => Self::ManifestMismatch,
            "DUPLICATE_SCAN" => Self::DuplicateScan,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Company {
    pub id: Uuid,
    pub name: String,
    pub tax_id: String,
    pub license_key: String,
    pub subscription_status: SubscriptionStatus,
    pub expiration_date: NaiveDate,
    pub max_trucks: i32,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct User {
    pub id: Uuid,
    pub company_id: Uuid,
    pub user_cedula: String,
    pub pin_hash: String,
    pub full_name: String,
    pub role: Role,
    pub is_active: bool,
    pub last_login_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct Truck {
    pub id: Uuid,
    pub company_id: Uuid,
    pub license_plate: String,
    pub model: Option<String>,
    pub assigned_driver_id: Option<Uuid>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct Product {
    pub id: Uuid,
    pub company_id: Uuid,
    pub barcode_qr: String,
    pub description: String,
    pub unit: String,
    pub weight: f64,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct Route {
    pub id: Uuid,
    pub company_id: Uuid,
    pub truck_id: Uuid,
    pub route_date: NaiveDate,
    pub status: RouteStatus,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub notes: Option<String>,
    pub created_by_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct RouteDetail {
    pub id: Uuid,
    pub company_id: Uuid,
    pub route_id: Uuid,
    pub product_id: Uuid,
    pub assigned_quantity: i32,
    pub delivered_quantity: i32,
    pub status: DetailStatus,
    pub return_required: bool,
    pub rejection_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct Device {
    pub id: Uuid,
    pub company_id: Uuid,
    pub device_uuid: String,
    pub user_id: Option<Uuid>,
    pub platform: Option<String>,
    pub app_version: Option<String>,
    pub first_seen_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct PodFile {
    pub id: Uuid,
    pub company_id: Uuid,
    pub kind: String,
    pub content_type: String,
    pub size_bytes: i32,
    pub sha256: String,
    pub data: Vec<u8>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct SyncBatch {
    pub id: Uuid,
    pub company_id: Uuid,
    pub user_id: Uuid,
    pub device_uuid: String,
    pub received_count: i32,
    pub accepted_count: i32,
    pub rejected_count: i32,
    pub duplicate_count: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct DeliveryLog {
    pub id: Uuid,
    pub company_id: Uuid,
    pub route_detail_id: Uuid,
    pub driver_id: Uuid,
    pub scan_uuid: String,
    pub action: ScanAction,
    pub quantity: i32,
    pub scan_timestamp_utc: DateTime<Utc>,
    pub server_timestamp_utc: DateTime<Utc>,
    pub latitude: f64,
    pub longitude: f64,
    pub gps_accuracy_m: Option<f64>,
    pub device_uuid: String,
    pub is_mocked_location: bool,
    pub synced_with_server: bool,
    pub via_offline_batch: bool,
    pub flags: Option<Value>,
    pub pod_signature_url: Option<String>,
    pub pod_photo_url: Option<String>,
    pub rejection_reason: Option<RejectionReasonCode>,
    pub rejection_notes: Option<String>,
    pub sync_batch_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
