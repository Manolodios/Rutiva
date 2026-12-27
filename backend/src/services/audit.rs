//! Security-event collection helpers (persisted outside savepoint rollbacks).

use serde_json::Value;
use uuid::Uuid;

use crate::core::geo::utcnow;
use crate::db::{DbParam, DbPool, DbTx};
use crate::models::SecurityEventType;

#[derive(Debug, Clone)]
pub struct PendingSecurityEvent {
    pub event_type: SecurityEventType,
    pub detail: Option<Value>,
    pub user_id: Option<Uuid>,
    pub device_uuid: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

pub async fn persist_security_events_pool(
    db: &DbPool,
    company_id: Uuid,
    events: &[PendingSecurityEvent],
) -> Result<usize, sqlx::Error> {
    if events.is_empty() {
        return Ok(0);
    }
    let now = utcnow();
    for ev in events {
        db.execute(
            "INSERT INTO security_events (
                id, company_id, event_type, user_id, device_uuid,
                latitude, longitude, detail, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            &[
                DbParam::Uuid(Uuid::new_v4()),
                DbParam::Uuid(company_id),
                DbParam::Text(ev.event_type.as_str().to_string()),
                DbParam::OptUuid(ev.user_id),
                DbParam::OptText(ev.device_uuid.clone()),
                DbParam::OptF64(ev.latitude),
                DbParam::OptF64(ev.longitude),
                DbParam::Json(ev.detail.clone()),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await?;
    }
    Ok(events.len())
}

pub async fn persist_security_events_tx(
    tx: &mut DbTx<'_>,
    company_id: Uuid,
    events: &[PendingSecurityEvent],
) -> Result<usize, sqlx::Error> {
    if events.is_empty() {
        return Ok(0);
    }
    let now = utcnow();
    for ev in events {
        tx.execute(
            "INSERT INTO security_events (
                id, company_id, event_type, user_id, device_uuid,
                latitude, longitude, detail, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            &[
                DbParam::Uuid(Uuid::new_v4()),
                DbParam::Uuid(company_id),
                DbParam::Text(ev.event_type.as_str().to_string()),
                DbParam::OptUuid(ev.user_id),
                DbParam::OptText(ev.device_uuid.clone()),
                DbParam::OptF64(ev.latitude),
                DbParam::OptF64(ev.longitude),
                DbParam::Json(ev.detail.clone()),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await?;
    }
    Ok(events.len())
}
