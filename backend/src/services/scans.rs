//! Scan processing: live scans and atomic offline batch synchronization with per-item SAVEPOINTs.

use std::collections::HashSet;

use axum::http::StatusCode;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::core::config::Settings;
use crate::core::geo::{haversine_m, implied_speed_kmh, iso_utc, local_today, utcnow};
use crate::db::{DbParam, DbPool, DbTx, is_unique_violation};
use crate::error::AppError;
use crate::models::{
    Company, DetailStatus, RouteStatus, ScanAction, SecurityEventType, SyncBatch, User,
};
use crate::schemas::mobile::{ScanRequest, SyncItemResult};
use crate::services::audit::{PendingSecurityEvent, persist_security_events_tx};
use crate::services::pod::evidence_url_is_valid_tx;

#[derive(Debug, Clone)]
pub struct ScanError {
    pub status: StatusCode,
    pub code: String,
    pub message: String,
    pub security_events: Vec<PendingSecurityEvent>,
}

impl ScanError {
    pub fn new(status: StatusCode, code: &str, message: &str) -> Self {
        Self {
            status,
            code: code.to_string(),
            message: message.to_string(),
            security_events: Vec::new(),
        }
    }

    pub fn with_events(mut self, events: Vec<PendingSecurityEvent>) -> Self {
        self.security_events = events;
        self
    }

    pub fn into_app_error(self) -> AppError {
        AppError::new(self.status, self.message, self.code)
    }
}

#[derive(Debug, Clone)]
pub struct ScanOutcome {
    pub scan_uuid: String,
    pub duplicate: bool,
    pub action: ScanAction,
    pub detail_status: DetailStatus,
    pub route_id: Uuid,
    pub route_detail_id: Uuid,
    pub product_barcode: String,
    pub product_description: String,
    pub message: String,
    pub route_completed: bool,
    pub flags: Map<String, Value>,
    pub security_events: Vec<PendingSecurityEvent>,
}

struct RouteRow {
    id: Uuid,
    status: RouteStatus,
    started_at: Option<chrono::DateTime<Utc>>,
}

use chrono::Utc;

async fn resolve_driver_route(
    tx: &mut DbTx<'_>,
    company_id: Uuid,
    driver: &User,
    route_id: Option<Uuid>,
    tz_name: &str,
) -> Result<RouteRow, Result<ScanError, sqlx::Error>> {
    if let Some(rid) = route_id {
        let route = tx
            .fetch_optional(
                "SELECT id, truck_id, status, started_at FROM routes WHERE id = $1 AND company_id = $2",
                &[DbParam::Uuid(rid), DbParam::Uuid(company_id)],
            )
            .await
            .map_err(Err)?;
        let Some(route) = route else {
            return Err(Ok(ScanError::new(
                StatusCode::NOT_FOUND,
                "ROUTE_NOT_FOUND",
                "La ruta indicada no existe.",
            )));
        };
        let truck_id = route.get_uuid("truck_id");
        let truck = tx
            .fetch_optional(
                "SELECT assigned_driver_id FROM trucks WHERE id = $1",
                &[DbParam::Uuid(truck_id)],
            )
            .await
            .map_err(Err)?;
        let assigned = truck.and_then(|t| t.get_opt_uuid("assigned_driver_id"));
        if assigned != Some(driver.id) {
            return Err(Ok(ScanError::new(
                StatusCode::FORBIDDEN,
                "NOT_YOUR_ROUTE",
                "La ruta no está asignada a este conductor.",
            )));
        }
        return Ok(RouteRow {
            id: route.get_uuid("id"),
            status: RouteStatus::from_db(&route.get_str("status")),
            started_at: route.get_opt_datetime("started_at"),
        });
    }

    let truck = tx
        .fetch_optional(
            "SELECT id FROM trucks
             WHERE company_id = $1 AND assigned_driver_id = $2 AND is_active = $3
             LIMIT 1",
            &[
                DbParam::Uuid(company_id),
                DbParam::Uuid(driver.id),
                DbParam::Bool(true),
            ],
        )
        .await
        .map_err(Err)?;
    let Some(truck) = truck else {
        return Err(Ok(ScanError::new(
            StatusCode::CONFLICT,
            "NO_TRUCK_ASSIGNED",
            "No tiene un camión asignado. Contacte a su central.",
        )));
    };
    let truck_id = truck.get_uuid("id");

    let route = tx
        .fetch_optional(
            "SELECT id, status, started_at FROM routes
             WHERE company_id = $1 AND truck_id = $2 AND route_date = $3
             LIMIT 1",
            &[
                DbParam::Uuid(company_id),
                DbParam::Uuid(truck_id),
                DbParam::Date(local_today(tz_name)),
            ],
        )
        .await
        .map_err(Err)?;
    let Some(route) = route else {
        return Err(Ok(ScanError::new(
            StatusCode::CONFLICT,
            "NO_ROUTE_TODAY",
            "No tiene ruta asignada para hoy.",
        )));
    };
    Ok(RouteRow {
        id: route.get_uuid("id"),
        status: RouteStatus::from_db(&route.get_str("status")),
        started_at: route.get_opt_datetime("started_at"),
    })
}

pub enum ProcessScanErr {
    Business(ScanError),
    Db(sqlx::Error),
}

impl From<sqlx::Error> for ProcessScanErr {
    fn from(err: sqlx::Error) -> Self {
        Self::Db(err)
    }
}

impl From<ScanError> for ProcessScanErr {
    fn from(err: ScanError) -> Self {
        Self::Business(err)
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn process_scan_tx(
    tx: &mut DbTx<'_>,
    settings: &Settings,
    company: &Company,
    driver: &User,
    device_uuid: &str,
    payload: &ScanRequest,
    via_offline_batch: bool,
    sync_batch_id: Option<Uuid>,
) -> Result<ScanOutcome, ProcessScanErr> {
    // 1. Idempotency check
    let existing = tx
        .fetch_optional(
            "SELECT company_id, route_detail_id, action FROM delivery_logs WHERE scan_uuid = $1",
            &[DbParam::Text(payload.scan_uuid.clone())],
        )
        .await?;
    if let Some(ex) = existing {
        if ex.get_uuid("company_id") != company.id {
            return Err(ProcessScanErr::Business(ScanError::new(
                StatusCode::CONFLICT,
                "SCAN_UUID_CONFLICT",
                "Conflicto de identificador de escaneo.",
            )));
        }
        let rd_id = ex.get_uuid("route_detail_id");
        let action = ScanAction::from_db(&ex.get_str("action"));
        let rd_row = tx
            .fetch_optional(
                "SELECT rd.status, rd.route_id, p.barcode_qr, p.description
                 FROM route_details rd
                 JOIN products p ON p.id = rd.product_id
                 WHERE rd.id = $1",
                &[DbParam::Uuid(rd_id)],
            )
            .await?;
        let (detail_status, route_id, barcode, desc) = match rd_row {
            Some(r) => (
                DetailStatus::from_db(&r.get_str("status")),
                r.get_uuid("route_id"),
                r.get_str("barcode_qr"),
                r.get_str("description"),
            ),
            None => (
                DetailStatus::InTruck,
                Uuid::new_v4(),
                payload.qr_code.clone(),
                String::new(),
            ),
        };
        return Ok(ScanOutcome {
            scan_uuid: payload.scan_uuid.clone(),
            duplicate: true,
            action,
            detail_status,
            route_id,
            route_detail_id: rd_id,
            product_barcode: barcode,
            product_description: desc,
            message: "Escaneo ya sincronizado previamente (idempotente).".to_string(),
            route_completed: false,
            flags: Map::new(),
            security_events: Vec::new(),
        });
    }

    // 2. Evidence ownership validation
    for (url_opt, kind) in [
        (&payload.pod_signature_url, "signature"),
        (&payload.pod_photo_url, "photo"),
    ] {
        if let Some(url) = url_opt.as_deref().filter(|s| !s.is_empty())
            && !evidence_url_is_valid_tx(tx, company.id, url, kind).await?
        {
            return Err(ProcessScanErr::Business(ScanError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "INVALID_POD_URL",
                "URL de evidencia no válida.",
            )));
        }
    }

    let now = utcnow();
    let mut flags = Map::new();
    let mut events: Vec<PendingSecurityEvent> = Vec::new();

    // 3. Anti-fraud: mock GPS
    if payload.is_mocked_location {
        events.push(PendingSecurityEvent {
            event_type: SecurityEventType::MockGps,
            user_id: Some(driver.id),
            device_uuid: Some(device_uuid.to_string()),
            latitude: Some(payload.latitude),
            longitude: Some(payload.longitude),
            detail: Some(json!({
                "qr_code": payload.qr_code,
                "scan_uuid": payload.scan_uuid,
            })),
        });
        return Err(ProcessScanErr::Business(
            ScanError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "MOCK_LOCATION_DETECTED",
                "Ubicación GPS falsa detectada. Desactive las apps de ubicación simulada.",
            )
            .with_events(events),
        ));
    }

    // 4. Timestamp sanity
    let scan_ts = payload.scan_timestamp_utc;
    let skew_seconds = (scan_ts - now).num_milliseconds() as f64 / 1000.0;
    if skew_seconds > (settings.max_timestamp_future_minutes * 60) as f64 {
        let mins = ((skew_seconds / 60.0) * 10.0).round() / 10.0;
        flags.insert("timestamp_future_minutes".to_string(), json!(mins));
        events.push(PendingSecurityEvent {
            event_type: SecurityEventType::TimestampSkew,
            user_id: Some(driver.id),
            device_uuid: Some(device_uuid.to_string()),
            latitude: None,
            longitude: None,
            detail: Some(json!({
                "device_utc": iso_utc(scan_ts),
                "server_utc": iso_utc(now),
            })),
        });
    }
    let age_seconds = (now - scan_ts).num_milliseconds() as f64 / 1000.0;
    if age_seconds > (settings.max_offline_age_days * 86_400) as f64 {
        let stale_days = ((age_seconds / 86_400.0) * 10.0).round() / 10.0;
        flags.insert("stale_days".to_string(), json!(stale_days));
        events.push(PendingSecurityEvent {
            event_type: SecurityEventType::StaleScan,
            user_id: Some(driver.id),
            device_uuid: Some(device_uuid.to_string()),
            latitude: None,
            longitude: None,
            detail: Some(json!({
                "device_utc": iso_utc(scan_ts),
                "server_utc": iso_utc(now),
            })),
        });
    }

    // 5. Route & catalog resolution
    let mut route = match resolve_driver_route(
        tx,
        company.id,
        driver,
        payload.route_id,
        &settings.report_timezone,
    )
    .await
    {
        Ok(r) => r,
        Err(Ok(se)) => return Err(ProcessScanErr::Business(se)),
        Err(Err(db_err)) => return Err(ProcessScanErr::Db(db_err)),
    };

    if route.status == RouteStatus::Completed {
        return Err(ProcessScanErr::Business(ScanError::new(
            StatusCode::CONFLICT,
            "ROUTE_COMPLETED",
            "La ruta de hoy ya fue completada.",
        )));
    }

    let barcode = payload.qr_code.trim();
    let product_row = tx
        .fetch_optional(
            "SELECT id, barcode_qr, description FROM products
             WHERE company_id = $1 AND barcode_qr = $2 AND is_active = $3",
            &[
                DbParam::Uuid(company.id),
                DbParam::Text(barcode.to_string()),
                DbParam::Bool(true),
            ],
        )
        .await?;
    let Some(product_row) = product_row else {
        return Err(ProcessScanErr::Business(ScanError::new(
            StatusCode::NOT_FOUND,
            "ITEM_NOT_FOUND",
            "Código no pertenece al catálogo de la empresa.",
        )));
    };
    let product_id = product_row.get_uuid("id");
    let product_barcode = product_row.get_str("barcode_qr");
    let product_description = product_row.get_str("description");

    let detail_row = tx
        .fetch_optional(
            "SELECT id, assigned_quantity, delivered_quantity, status, return_required, rejection_reason
             FROM route_details
             WHERE route_id = $1 AND product_id = $2",
            &[DbParam::Uuid(route.id), DbParam::Uuid(product_id)],
        )
        .await?;
    let Some(detail_row) = detail_row else {
        events.push(PendingSecurityEvent {
            event_type: SecurityEventType::ManifestMismatch,
            user_id: Some(driver.id),
            device_uuid: Some(device_uuid.to_string()),
            latitude: Some(payload.latitude),
            longitude: Some(payload.longitude),
            detail: Some(json!({
                "barcode": barcode,
                "route_id": route.id.to_string(),
            })),
        });
        return Err(ProcessScanErr::Business(
            ScanError::new(
                StatusCode::CONFLICT,
                "ITEM_NOT_IN_MANIFEST",
                "El producto no pertenece a su ruta asignada.",
            )
            .with_events(events),
        ));
    };

    let detail_id = detail_row.get_uuid("id");
    let assigned_quantity = detail_row.get_i32("assigned_quantity");
    let mut delivered_quantity = detail_row.get_i32("delivered_quantity");
    let mut detail_status = DetailStatus::from_db(&detail_row.get_str("status"));

    // 6. State machine
    let action = payload.action;
    match action {
        ScanAction::Load => {
            if detail_status.is_terminal() {
                return Err(ProcessScanErr::Business(
                    ScanError::new(
                        StatusCode::CONFLICT,
                        "ITEM_ALREADY_FINALIZED",
                        "El ítem ya fue entregado o rechazado.",
                    )
                    .with_events(events),
                ));
            }
        }
        ScanAction::Deliver => {
            if detail_status == DetailStatus::Delivered {
                events.push(PendingSecurityEvent {
                    event_type: SecurityEventType::DuplicateScan,
                    user_id: Some(driver.id),
                    device_uuid: Some(device_uuid.to_string()),
                    latitude: None,
                    longitude: None,
                    detail: Some(json!({
                        "barcode": barcode,
                        "route_detail_id": detail_id.to_string(),
                    })),
                });
                return Err(ProcessScanErr::Business(
                    ScanError::new(
                        StatusCode::CONFLICT,
                        "ALREADY_DELIVERED",
                        "Este ítem ya fue marcado como entregado.",
                    )
                    .with_events(events),
                ));
            }
            if detail_status == DetailStatus::Rejected {
                return Err(ProcessScanErr::Business(ScanError::new(
                    StatusCode::CONFLICT,
                    "ITEM_REJECTED",
                    "El ítem fue rechazado; devuélvalo a la central.",
                )));
            }
        }
        ScanAction::Reject => {
            if payload.rejection_reason.is_none() {
                return Err(ProcessScanErr::Business(ScanError::new(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "REJECTION_REASON_REQUIRED",
                    "Debe indicar el motivo del rechazo.",
                )));
            }
            if detail_status == DetailStatus::Delivered {
                return Err(ProcessScanErr::Business(ScanError::new(
                    StatusCode::CONFLICT,
                    "ALREADY_DELIVERED",
                    "Ítem ya entregado; no puede rechazarse.",
                )));
            }
            if detail_status == DetailStatus::Rejected {
                return Err(ProcessScanErr::Business(ScanError::new(
                    StatusCode::CONFLICT,
                    "ITEM_ALREADY_REJECTED",
                    "El ítem ya fue rechazado.",
                )));
            }
        }
    }

    // 7. Teleport / speed anomaly heuristic
    let prev_row = tx
        .fetch_optional(
            "SELECT scan_timestamp_utc, latitude, longitude FROM delivery_logs
             WHERE driver_id = $1
             ORDER BY scan_timestamp_utc DESC
             LIMIT 1",
            &[DbParam::Uuid(driver.id)],
        )
        .await?;
    if let Some(prev) = prev_row {
        let prev_ts = prev.get_datetime("scan_timestamp_utc");
        let delta_s = (scan_ts - prev_ts).num_milliseconds() as f64 / 1000.0;
        if delta_s > 0.0 {
            let distance_m = haversine_m(
                prev.get_f64("latitude"),
                prev.get_f64("longitude"),
                payload.latitude,
                payload.longitude,
            );
            let speed = implied_speed_kmh(distance_m, delta_s);
            if speed > settings.max_implied_speed_kmh {
                let speed_r = (speed * 10.0).round() / 10.0;
                let dist_r = (distance_m * 10.0).round() / 10.0;
                let delta_r = (delta_s * 10.0).round() / 10.0;
                flags.insert("implied_speed_kmh".to_string(), json!(speed_r));
                events.push(PendingSecurityEvent {
                    event_type: SecurityEventType::SpeedAnomaly,
                    user_id: Some(driver.id),
                    device_uuid: Some(device_uuid.to_string()),
                    latitude: Some(payload.latitude),
                    longitude: Some(payload.longitude),
                    detail: Some(json!({
                        "implied_speed_kmh": speed_r,
                        "distance_m": dist_r,
                        "delta_seconds": delta_r,
                    })),
                });
            }
        }
    }

    if let Some(acc) = payload.gps_accuracy_m {
        flags.insert("gps_accuracy_m".to_string(), json!(acc));
    }

    // 8. Apply mutations
    if route.status == RouteStatus::Pending {
        route.status = RouteStatus::InProgress;
        let started = route.started_at.unwrap_or(scan_ts);
        route.started_at = Some(started);
        tx.execute(
            "UPDATE routes SET status = 'IN_PROGRESS', started_at = $1, updated_at = $2 WHERE id = $3",
            &[
                DbParam::DateTime(started),
                DbParam::DateTime(now),
                DbParam::Uuid(route.id),
            ],
        )
        .await?;
    }

    match action {
        ScanAction::Load => {}
        ScanAction::Deliver => {
            delivered_quantity = (delivered_quantity + 1).min(assigned_quantity);
            if delivered_quantity >= assigned_quantity {
                detail_status = DetailStatus::Delivered;
            }
            let has_real_coords = payload.latitude != 0.0 || payload.longitude != 0.0;
            let opt_lat = has_real_coords.then_some(payload.latitude);
            let opt_lng = has_real_coords.then_some(payload.longitude);
            tx.execute(
                "UPDATE route_details
                 SET delivered_quantity = $1,
                     status = $2,
                     destination_lat = COALESCE(destination_lat, $3),
                     destination_lng = COALESCE(destination_lng, $4),
                     updated_at = $5
                 WHERE id = $6",
                &[
                    DbParam::I32(delivered_quantity),
                    DbParam::Text(detail_status.as_str().to_string()),
                    DbParam::OptF64(opt_lat),
                    DbParam::OptF64(opt_lng),
                    DbParam::DateTime(now),
                    DbParam::Uuid(detail_id),
                ],
            )
            .await?;
        }
        ScanAction::Reject => {
            detail_status = DetailStatus::Rejected;
            let detail_rejection_reason = payload.rejection_reason.map(|r| r.as_str().to_string());
            tx.execute(
                "UPDATE route_details
                 SET status = 'REJECTED', return_required = $1, rejection_reason = $2, updated_at = $3
                 WHERE id = $4",
                &[
                    DbParam::Bool(true),
                    DbParam::OptText(detail_rejection_reason),
                    DbParam::DateTime(now),
                    DbParam::Uuid(detail_id),
                ],
            )
            .await?;
        }
    }

    let flags_val = if flags.is_empty() {
        None
    } else {
        Some(Value::Object(flags.clone()))
    };

    let encrypted_rejection_notes = crate::core::crypto::encrypt_opt_text(
        settings,
        company.id,
        "rejection_notes",
        payload.rejection_notes.as_deref(),
    )
    .map_err(|_| {
        ScanError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "ENCRYPTION_ERROR",
            "No se pudo cifrar las notas de rechazo.",
        )
    })?;

    tx.execute(
        "INSERT INTO delivery_logs (
            id, company_id, route_detail_id, driver_id, scan_uuid, action, quantity,
            scan_timestamp_utc, server_timestamp_utc, latitude, longitude, gps_accuracy_m,
            device_uuid, is_mocked_location, synced_with_server, via_offline_batch,
            flags, pod_signature_url, pod_photo_url, rejection_reason, rejection_notes,
            sync_batch_id, created_at, updated_at
        ) VALUES (
            $1, $2, $3, $4, $5, $6, 1,
            $7, $8, $9, $10, $11,
            $12, $13, $14, $15,
            $16, $17, $18, $19, $20,
            $21, $22, $23
        )",
        &[
            DbParam::Uuid(Uuid::new_v4()),
            DbParam::Uuid(company.id),
            DbParam::Uuid(detail_id),
            DbParam::Uuid(driver.id),
            DbParam::Text(payload.scan_uuid.clone()),
            DbParam::Text(action.as_str().to_string()),
            DbParam::DateTime(scan_ts),
            DbParam::DateTime(now),
            DbParam::F64(payload.latitude),
            DbParam::F64(payload.longitude),
            DbParam::OptF64(payload.gps_accuracy_m),
            DbParam::Text(device_uuid.to_string()),
            DbParam::Bool(payload.is_mocked_location),
            DbParam::Bool(true),
            DbParam::Bool(via_offline_batch),
            DbParam::Json(flags_val),
            DbParam::OptText(payload.pod_signature_url.clone()),
            DbParam::OptText(payload.pod_photo_url.clone()),
            DbParam::OptText(payload.rejection_reason.map(|r| r.as_str().to_string())),
            DbParam::OptText(encrypted_rejection_notes),
            DbParam::OptUuid(sync_batch_id),
            DbParam::DateTime(now),
            DbParam::DateTime(now),
        ],
    )
    .await?;

    // 9. Route completion check
    let open_row = tx
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM route_details
             WHERE route_id = $1 AND status NOT IN ('DELIVERED', 'REJECTED')",
            &[DbParam::Uuid(route.id)],
        )
        .await?;
    let mut route_completed = false;
    if open_row.get_i64("cnt") == 0 {
        tx.execute(
            "UPDATE routes SET status = 'COMPLETED', completed_at = $1, updated_at = $2 WHERE id = $3",
            &[
                DbParam::DateTime(now),
                DbParam::DateTime(now),
                DbParam::Uuid(route.id),
            ],
        )
        .await?;
        route_completed = true;
    }

    Ok(ScanOutcome {
        scan_uuid: payload.scan_uuid.clone(),
        duplicate: false,
        action,
        detail_status,
        route_id: route.id,
        route_detail_id: detail_id,
        product_barcode,
        product_description,
        message: "Escaneo registrado.".to_string(),
        route_completed,
        flags,
        security_events: events,
    })
}

pub async fn process_scan_batch(
    db: &DbPool,
    settings: &Settings,
    company: &Company,
    driver: &User,
    device_uuid: &str,
    items: &[ScanRequest],
) -> Result<(SyncBatch, Vec<SyncItemResult>), AppError> {
    let mut tx = db.begin().await?;
    let now = utcnow();
    let batch_id = Uuid::new_v4();
    let mut batch = SyncBatch {
        id: batch_id,
        company_id: company.id,
        user_id: driver.id,
        device_uuid: device_uuid.to_string(),
        received_count: items.len() as i32,
        accepted_count: 0,
        rejected_count: 0,
        duplicate_count: 0,
        created_at: now,
        updated_at: now,
    };

    tx.execute(
        "INSERT INTO sync_batches (
            id, company_id, user_id, device_uuid,
            received_count, accepted_count, rejected_count, duplicate_count,
            created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, 0, 0, 0, $6, $7)",
        &[
            DbParam::Uuid(batch.id),
            DbParam::Uuid(batch.company_id),
            DbParam::Uuid(batch.user_id),
            DbParam::Text(batch.device_uuid.clone()),
            DbParam::I32(batch.received_count),
            DbParam::DateTime(now),
            DbParam::DateTime(now),
        ],
    )
    .await?;

    let mut results = Vec::with_capacity(items.len());
    let mut seen_in_batch: HashSet<String> = HashSet::new();

    for (idx, item) in items.iter().enumerate() {
        if !seen_in_batch.insert(item.scan_uuid.clone()) {
            batch.duplicate_count += 1;
            results.push(SyncItemResult {
                scan_uuid: item.scan_uuid.clone(),
                qr_code: item.qr_code.clone(),
                accepted: true,
                duplicate: true,
                code: Some("DUPLICATE_IN_BATCH".to_string()),
                message: "Ítem duplicado dentro del mismo lote.".to_string(),
                product_description: None,
                detail_status: None,
                route_completed: false,
            });
            continue;
        }

        let sp = format!("sp_item_{idx}");
        tx.savepoint(&sp).await?;
        let res = process_scan_tx(
            &mut tx,
            settings,
            company,
            driver,
            device_uuid,
            item,
            true,
            Some(batch.id),
        )
        .await;

        match res {
            Ok(outcome) => {
                tx.release_savepoint(&sp).await?;
                if outcome.duplicate {
                    batch.duplicate_count += 1;
                } else {
                    batch.accepted_count += 1;
                }
                persist_security_events_tx(&mut tx, company.id, &outcome.security_events).await?;
                results.push(SyncItemResult {
                    scan_uuid: item.scan_uuid.clone(),
                    qr_code: item.qr_code.clone(),
                    accepted: true,
                    duplicate: outcome.duplicate,
                    code: if outcome.duplicate {
                        Some("ALREADY_SYNCED".to_string())
                    } else {
                        None
                    },
                    message: outcome.message,
                    product_description: Some(outcome.product_description),
                    detail_status: Some(outcome.detail_status.as_str().to_string()),
                    route_completed: outcome.route_completed,
                });
            }
            Err(ProcessScanErr::Business(se)) => {
                tx.rollback_to_savepoint(&sp).await?;
                batch.rejected_count += 1;
                persist_security_events_tx(&mut tx, company.id, &se.security_events).await?;
                results.push(SyncItemResult {
                    scan_uuid: item.scan_uuid.clone(),
                    qr_code: item.qr_code.clone(),
                    accepted: false,
                    duplicate: false,
                    code: Some(se.code),
                    message: se.message,
                    product_description: None,
                    detail_status: None,
                    route_completed: false,
                });
            }
            Err(ProcessScanErr::Db(db_err)) if is_unique_violation(&db_err) => {
                tx.rollback_to_savepoint(&sp).await?;
                batch.duplicate_count += 1;
                results.push(SyncItemResult {
                    scan_uuid: item.scan_uuid.clone(),
                    qr_code: item.qr_code.clone(),
                    accepted: true,
                    duplicate: true,
                    code: Some("ALREADY_SYNCED".to_string()),
                    message: "Escaneo ya sincronizado previamente.".to_string(),
                    product_description: None,
                    detail_status: None,
                    route_completed: false,
                });
            }
            Err(ProcessScanErr::Db(db_err)) => {
                let _ = tx.rollback().await;
                return Err(AppError::from(db_err));
            }
        }
    }

    tx.execute(
        "UPDATE sync_batches
         SET accepted_count = $1, rejected_count = $2, duplicate_count = $3, updated_at = $4
         WHERE id = $5",
        &[
            DbParam::I32(batch.accepted_count),
            DbParam::I32(batch.rejected_count),
            DbParam::I32(batch.duplicate_count),
            DbParam::DateTime(utcnow()),
            DbParam::Uuid(batch.id),
        ],
    )
    .await?;

    tx.commit().await?;
    Ok((batch, results))
}
