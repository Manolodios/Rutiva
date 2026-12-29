//! Driver portal read-only queries scoped to the signed-in driver.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::core::geo::{iso_utc, local_day_start_utc, local_today};
use crate::db::{DbParam, DbPool, in_placeholders};
use crate::models::{DetailStatus, User};
use crate::services::manifest::{build_today_manifest, get_driver_truck};

const SCAN_LIMIT: i64 = 30;

fn empty_counts() -> Value {
    json!({
        "lines": 0,
        "assigned_units": 0,
        "delivered_units": 0,
        "rejected_lines": 0,
        "in_truck_lines": 0,
        "completion_pct": 0.0,
    })
}

async fn counts_bulk(db: &DbPool, route_ids: &[Uuid]) -> Result<HashMap<Uuid, Value>, sqlx::Error> {
    let mut map: HashMap<Uuid, (i64, i64, i64, i64, i64)> = HashMap::new();
    if route_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let placeholders = in_placeholders(1, route_ids.len());
    let params: Vec<DbParam> = route_ids.iter().copied().map(DbParam::Uuid).collect();
    let rows = db
        .fetch_all(
            &format!(
                "SELECT route_id, status, COUNT(*) AS cnt,
                        COALESCE(SUM(assigned_quantity), 0) AS sum_assigned,
                        COALESCE(SUM(delivered_quantity), 0) AS sum_delivered
                 FROM route_details
                 WHERE route_id IN ({placeholders})
                 GROUP BY route_id, status"
            ),
            &params,
        )
        .await?;

    for r in rows {
        let rid = r.get_uuid("route_id");
        let entry = map.entry(rid).or_insert((0, 0, 0, 0, 0));
        let cnt = r.get_i64("cnt");
        entry.0 += cnt;
        entry.1 += r.get_i64("sum_assigned");
        entry.2 += r.get_i64("sum_delivered");
        match DetailStatus::from_db(&r.get_str("status")) {
            DetailStatus::Rejected => entry.3 += cnt,
            DetailStatus::InTruck => entry.4 += cnt,
            DetailStatus::Delivered => {}
        }
    }

    let mut out = HashMap::new();
    for (rid, (lines, assigned, delivered, rejected, in_truck)) in map {
        let pct = if assigned > 0 {
            ((delivered as f64 / assigned as f64) * 1000.0).round() / 10.0
        } else {
            0.0
        };
        out.insert(
            rid,
            json!({
                "lines": lines,
                "assigned_units": assigned,
                "delivered_units": delivered,
                "rejected_lines": rejected,
                "in_truck_lines": in_truck,
                "completion_pct": pct,
            }),
        );
    }
    Ok(out)
}

fn pending_summary(items: &[Value]) -> Value {
    let mut lines = 0i64;
    let mut units = 0i64;
    for item in items {
        if item.get("status").and_then(Value::as_str) == Some("IN_TRUCK") {
            lines += 1;
            units += item
                .get("remaining_quantity")
                .and_then(Value::as_i64)
                .unwrap_or(0);
        }
    }
    json!({ "lines": lines, "units": units })
}

pub async fn recent_scans(
    db: &DbPool,
    company_id: Uuid,
    driver_id: Uuid,
    tz_name: &str,
    day: Option<NaiveDate>,
    limit: i64,
) -> Result<Vec<Value>, sqlx::Error> {
    let start = local_day_start_utc(day, tz_name);
    let rows = db
        .fetch_all(
            "SELECT dl.id, dl.action, p.description AS product_desc, p.barcode_qr,
                    dl.quantity, dl.scan_timestamp_utc, dl.server_timestamp_utc,
                    dl.via_offline_batch, dl.is_mocked_location, dl.latitude, dl.longitude,
                    dl.rejection_reason, dl.flags
             FROM delivery_logs dl
             JOIN route_details rd ON rd.id = dl.route_detail_id
             JOIN products p ON p.id = rd.product_id
             WHERE dl.company_id = $1
               AND dl.driver_id = $2
               AND dl.scan_timestamp_utc >= $3
             ORDER BY dl.scan_timestamp_utc DESC
             LIMIT $4",
            &[
                DbParam::Uuid(company_id),
                DbParam::Uuid(driver_id),
                DbParam::DateTime(start),
                DbParam::I64(limit),
            ],
        )
        .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.get_uuid("id").to_string(),
                "action": r.get_str("action"),
                "product": r.get_str("product_desc"),
                "barcode": r.get_str("barcode_qr"),
                "quantity": r.get_i32("quantity"),
                "at": iso_utc(r.get_datetime("scan_timestamp_utc")),
                "synced_at": iso_utc(r.get_datetime("server_timestamp_utc")),
                "offline": r.get_bool("via_offline_batch"),
                "mock_gps": r.get_bool("is_mocked_location"),
                "latitude": r.get_f64("latitude"),
                "longitude": r.get_f64("longitude"),
                "rejection_reason": r.get_opt_str("rejection_reason"),
                "flags": r.get_json("flags").unwrap_or_else(|| json!({})),
            })
        })
        .collect())
}

pub async fn driver_pending_routes(
    db: &DbPool,
    settings: &crate::core::config::Settings,
    company_id: Uuid,
    driver_id: Uuid,
    tz_name: &str,
    exclude_route_id: Option<&str>,
    limit: i64,
) -> Result<Vec<Value>, sqlx::Error> {
    let Some(truck) = get_driver_truck(db, company_id, driver_id).await? else {
        return Ok(Vec::new());
    };
    let today = local_today(tz_name);
    let rows = db
        .fetch_all(
            "SELECT id, route_date, status, notes, started_at, completed_at
             FROM routes
             WHERE company_id = $1
               AND truck_id = $2
               AND status IN ('PENDING', 'IN_PROGRESS')
               AND route_date >= $3
             ORDER BY route_date ASC, created_at ASC
             LIMIT $4",
            &[
                DbParam::Uuid(company_id),
                DbParam::Uuid(truck.id),
                DbParam::Date(today),
                DbParam::I64(limit),
            ],
        )
        .await?;

    let route_ids: Vec<Uuid> = rows.iter().map(|r| r.get_uuid("id")).collect();
    let counts_map = counts_bulk(db, &route_ids).await?;

    let mut out = Vec::new();
    for r in rows {
        let rid = r.get_uuid("id");
        let rid_str = rid.to_string();
        if exclude_route_id == Some(rid_str.as_str()) {
            continue;
        }
        let counts = counts_map
            .get(&rid)
            .cloned()
            .unwrap_or_else(empty_counts);
        out.push(json!({
            "id": rid_str,
            "route_date": r.get_date("route_date").format("%Y-%m-%d").to_string(),
            "status": r.get_str("status"),
            "notes": crate::core::crypto::decrypt_opt_text(
                settings,
                company_id,
                "route_notes",
                r.get_opt_str("notes"),
            ),
            "started_at": r.get_opt_datetime("started_at").map(iso_utc),
            "completed_at": r.get_opt_datetime("completed_at").map(iso_utc),
            "truck": {
                "id": truck.id.to_string(),
                "license_plate": truck.license_plate,
                "model": truck.model,
            },
            "counts": counts,
        }));
    }
    Ok(out)
}

pub async fn driver_today(
    db: &DbPool,
    settings: &crate::core::config::Settings,
    company_id: Uuid,
    driver: &User,
    tz_name: &str,
) -> Result<Value, sqlx::Error> {
    let day = local_today(tz_name);
    let mut data =
        build_today_manifest(db, settings, company_id, driver, tz_name, Some(day)).await?;

    let exclude_id = data
        .get("route")
        .and_then(|r| r.get("id"))
        .and_then(Value::as_str)
        .map(|s| s.to_string());

    if let Some(items) = data.get_mut("items").and_then(Value::as_array_mut) {
        for item in items.iter_mut() {
            let assigned = item
                .get("assigned_quantity")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let delivered = item
                .get("delivered_quantity")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            if let Some(obj) = item.as_object_mut() {
                obj.insert(
                    "remaining_quantity".to_string(),
                    json!((assigned - delivered).max(0)),
                );
            }
        }
    }

    let pending = data
        .get("items")
        .and_then(Value::as_array)
        .map(|a| pending_summary(a))
        .unwrap_or_else(|| json!({"lines": 0, "units": 0}));

    let pending_routes = driver_pending_routes(
        db,
        settings,
        company_id,
        driver.id,
        tz_name,
        exclude_id.as_deref(),
        10,
    )
    .await?;

    let scans = recent_scans(db, company_id, driver.id, tz_name, Some(day), SCAN_LIMIT).await?;
    let last_position = scans.iter().find_map(|s| {
        let lat = s.get("latitude")?.as_f64()?;
        let lon = s.get("longitude")?.as_f64()?;
        Some(json!({
            "latitude": lat,
            "longitude": lon,
            "at": s.get("at"),
            "action": s.get("action"),
        }))
    });

    if let Some(obj) = data.as_object_mut() {
        obj.insert("day".to_string(), json!(day.format("%Y-%m-%d").to_string()));
        obj.insert("pending".to_string(), pending);
        obj.insert("pending_routes".to_string(), Value::Array(pending_routes));
        obj.insert("scans".to_string(), Value::Array(scans));
        obj.insert(
            "last_position".to_string(),
            last_position.unwrap_or(Value::Null),
        );
    }

    Ok(data)
}

pub async fn driver_history(
    db: &DbPool,
    settings: &crate::core::config::Settings,
    company_id: Uuid,
    driver_id: Uuid,
    tz_name: &str,
    days: i64,
) -> Result<Value, sqlx::Error> {
    let today = local_today(tz_name);
    let since = today - Duration::days(days.max(1) - 1);

    let rows = db
        .fetch_all(
            "SELECT r.id, r.route_date, r.status, r.notes, r.started_at, r.completed_at,
                    t.id AS truck_id, t.license_plate, t.model
             FROM routes r
             JOIN trucks t ON t.id = r.truck_id
             WHERE r.company_id = $1
               AND t.assigned_driver_id = $2
               AND r.route_date >= $3
               AND r.route_date <= $4
             ORDER BY r.route_date DESC, r.created_at DESC",
            &[
                DbParam::Uuid(company_id),
                DbParam::Uuid(driver_id),
                DbParam::Date(since),
                DbParam::Date(today),
            ],
        )
        .await?;

    let route_ids: Vec<Uuid> = rows.iter().map(|r| r.get_uuid("id")).collect();
    let counts_map = counts_bulk(db, &route_ids).await?;

    let mut payload = Vec::with_capacity(rows.len());
    let mut total_assigned = 0i64;
    let mut total_delivered = 0i64;

    for r in rows {
        let rid = r.get_uuid("id");
        let counts = counts_map
            .get(&rid)
            .cloned()
            .unwrap_or_else(empty_counts);
        total_assigned += counts
            .get("assigned_units")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        total_delivered += counts
            .get("delivered_units")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        payload.push(json!({
            "id": rid.to_string(),
            "route_date": r.get_date("route_date").format("%Y-%m-%d").to_string(),
            "status": r.get_str("status"),
            "notes": crate::core::crypto::decrypt_opt_text(
                settings,
                company_id,
                "route_notes",
                r.get_opt_str("notes"),
            ),
            "started_at": r.get_opt_datetime("started_at").map(iso_utc),
            "completed_at": r.get_opt_datetime("completed_at").map(iso_utc),
            "truck": {
                "id": r.get_uuid("truck_id").to_string(),
                "license_plate": r.get_str("license_plate"),
                "model": r.get_opt_str("model"),
            },
            "counts": counts,
        }));
    }

    let truck = get_driver_truck(db, company_id, driver_id).await?.map(|t| {
        json!({
            "id": t.id.to_string(),
            "license_plate": t.license_plate,
            "model": t.model,
        })
    });

    let total_pct = if total_assigned > 0 {
        ((total_delivered as f64 / total_assigned as f64) * 1000.0).round() / 10.0
    } else {
        0.0
    };

    Ok(json!({
        "days": days,
        "since": since.format("%Y-%m-%d").to_string(),
        "truck": truck,
        "routes": payload,
        "totals": {
            "routes": payload.len(),
            "assigned_units": total_assigned,
            "delivered_units": total_delivered,
            "completion_pct": total_pct,
        }
    }))
}

pub async fn driver_route_detail(
    db: &DbPool,
    settings: &crate::core::config::Settings,
    company_id: Uuid,
    driver_id: Uuid,
    route_id: Uuid,
) -> Result<Option<Value>, sqlx::Error> {
    let route = db
        .fetch_optional(
            "SELECT r.id, r.route_date, r.status, r.notes, r.started_at, r.completed_at,
                    t.id AS truck_id, t.license_plate, t.model
             FROM routes r
             JOIN trucks t ON t.id = r.truck_id
             WHERE r.id = $1 AND r.company_id = $2 AND t.assigned_driver_id = $3",
            &[
                DbParam::Uuid(route_id),
                DbParam::Uuid(company_id),
                DbParam::Uuid(driver_id),
            ],
        )
        .await?;
    let Some(route) = route else {
        return Ok(None);
    };

    let detail_rows = db
        .fetch_all(
            "SELECT rd.id, rd.status, rd.assigned_quantity, rd.delivered_quantity,
                    rd.return_required, rd.rejection_reason,
                    p.id AS product_id, p.barcode_qr, p.description, p.unit, p.weight
             FROM route_details rd
             JOIN products p ON p.id = rd.product_id
             WHERE rd.route_id = $1
             ORDER BY rd.created_at",
            &[DbParam::Uuid(route_id)],
        )
        .await?;

    let detail_ids: Vec<Uuid> = detail_rows.iter().map(|r| r.get_uuid("id")).collect();
    let mut last_scan: HashMap<Uuid, DateTime<Utc>> = HashMap::new();
    if !detail_ids.is_empty() {
        let placeholders = in_placeholders(1, detail_ids.len());
        let params: Vec<DbParam> = detail_ids.iter().copied().map(DbParam::Uuid).collect();
        let scan_rows = db
            .fetch_all(
                &format!(
                    "SELECT route_detail_id, MAX(scan_timestamp_utc) AS last_ts
                     FROM delivery_logs
                     WHERE route_detail_id IN ({placeholders})
                     GROUP BY route_detail_id"
                ),
                &params,
            )
            .await?;
        for r in scan_rows {
            if let Some(ts) = r.get_opt_datetime("last_ts") {
                last_scan.insert(r.get_uuid("route_detail_id"), ts);
            }
        }
    }

    let items: Vec<Value> = detail_rows
        .iter()
        .map(|d| {
            let did = d.get_uuid("id");
            let assigned = d.get_i32("assigned_quantity");
            let delivered = d.get_i32("delivered_quantity");
            json!({
                "id": did.to_string(),
                "route_detail_id": did.to_string(),
                "status": d.get_str("status"),
                "assigned_quantity": assigned,
                "delivered_quantity": delivered,
                "remaining_quantity": (assigned - delivered).max(0),
                "return_required": d.get_bool("return_required"),
                "rejection_reason": d.get_opt_str("rejection_reason"),
                "last_scan_at": last_scan.get(&did).map(|dt| iso_utc(*dt)),
                "product": {
                    "id": d.get_uuid("product_id").to_string(),
                    "barcode_qr": d.get_str("barcode_qr"),
                    "description": d.get_str("description"),
                    "unit": d.get_str("unit"),
                    "weight": d.get_f64("weight"),
                }
            })
        })
        .collect();

    let counts = counts_bulk(db, &[route_id])
        .await?
        .remove(&route_id)
        .unwrap_or_else(empty_counts);
    let pending = pending_summary(&items);

    let route_payload = json!({
        "id": route_id.to_string(),
        "route_date": route.get_date("route_date").format("%Y-%m-%d").to_string(),
        "status": route.get_str("status"),
        "notes": crate::core::crypto::decrypt_opt_text(
            settings,
            company_id,
            "route_notes",
            route.get_opt_str("notes"),
        ),
        "started_at": route.get_opt_datetime("started_at").map(iso_utc),
        "completed_at": route.get_opt_datetime("completed_at").map(iso_utc),
        "truck": {
            "id": route.get_uuid("truck_id").to_string(),
            "license_plate": route.get_str("license_plate"),
            "model": route.get_opt_str("model"),
        },
        "counts": counts,
    });

    Ok(Some(json!({
        "route": route_payload,
        "counts": counts,
        "pending": pending,
        "items": items,
    })))
}
