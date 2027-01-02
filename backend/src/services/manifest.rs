//! Driver manifest payload for today's route.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::core::geo::{iso_utc, local_today};
use crate::db::{DbParam, DbPool, in_placeholders};
use crate::models::{DetailStatus, Truck, User};

pub async fn get_driver_truck(
    db: &DbPool,
    company_id: Uuid,
    driver_id: Uuid,
) -> Result<Option<Truck>, sqlx::Error> {
    let row = db
        .fetch_optional(
            "SELECT id, company_id, license_plate, model, assigned_driver_id,
                    is_active, created_at, updated_at
             FROM trucks
             WHERE company_id = $1 AND assigned_driver_id = $2 AND is_active = $3
             LIMIT 1",
            &[
                DbParam::Uuid(company_id),
                DbParam::Uuid(driver_id),
                DbParam::Bool(true),
            ],
        )
        .await?;
    Ok(row.map(|r| Truck {
        id: r.get_uuid("id"),
        company_id: r.get_uuid("company_id"),
        license_plate: r.get_str("license_plate"),
        model: r.get_opt_str("model"),
        assigned_driver_id: r.get_opt_uuid("assigned_driver_id"),
        is_active: r.get_bool("is_active"),
        created_at: r.get_datetime("created_at"),
        updated_at: r.get_datetime("updated_at"),
    }))
}

pub async fn build_today_manifest(
    db: &DbPool,
    settings: &crate::core::config::Settings,
    company_id: Uuid,
    driver: &User,
    tz_name: &str,
    day: Option<NaiveDate>,
) -> Result<Value, sqlx::Error> {
    let day = day.unwrap_or_else(|| local_today(tz_name));
    let truck = get_driver_truck(db, company_id, driver.id).await?;

    let route_row = match &truck {
        Some(t) => {
            db.fetch_optional(
                "SELECT id, route_date, status, started_at, completed_at, notes
                 FROM routes
                 WHERE company_id = $1 AND truck_id = $2 AND route_date = $3
                 LIMIT 1",
                &[
                    DbParam::Uuid(company_id),
                    DbParam::Uuid(t.id),
                    DbParam::Date(day),
                ],
            )
            .await?
        }
        None => None,
    };

    let Some(route_row) = route_row else {
        let truck_json = truck.map(|t| {
            json!({
                "id": t.id.to_string(),
                "license_plate": t.license_plate,
                "model": t.model,
            })
        });
        return Ok(json!({
            "route": null,
            "counts": {
                "lines": 0,
                "assigned_units": 0,
                "delivered_units": 0,
                "rejected_lines": 0,
                "in_truck_lines": 0,
                "completion_pct": 0.0,
            },
            "items": [],
            "truck": truck_json,
            "message": "No tiene ruta asignada para hoy.",
        }));
    };
    let truck = truck.expect("route_row is Some only when truck is Some");

    let route_id = route_row.get_uuid("id");
    let detail_rows = db
        .fetch_all(
            "SELECT rd.id, rd.status, rd.assigned_quantity, rd.delivered_quantity,
                    rd.return_required, rd.rejection_reason,
                    rd.destination_label, rd.destination_lat, rd.destination_lng,
                    p.id AS product_id, p.barcode_qr, p.description, p.unit, p.weight,
                    p.handling_tag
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

    let mut items = Vec::with_capacity(detail_rows.len());
    let mut assigned_units = 0i64;
    let mut delivered_units = 0i64;
    let mut rejected_lines = 0i64;
    let mut in_truck_lines = 0i64;

    for d in &detail_rows {
        let did = d.get_uuid("id");
        let status = DetailStatus::from_db(&d.get_str("status"));
        let assigned = d.get_i32("assigned_quantity");
        let delivered = d.get_i32("delivered_quantity");
        assigned_units += assigned as i64;
        delivered_units += delivered as i64;
        match status {
            DetailStatus::Rejected => rejected_lines += 1,
            DetailStatus::InTruck => in_truck_lines += 1,
            DetailStatus::Delivered => {}
        }
        items.push(json!({
            "route_detail_id": did.to_string(),
            "status": status.as_str(),
            "assigned_quantity": assigned,
            "delivered_quantity": delivered,
            "return_required": d.get_bool("return_required"),
            "rejection_reason": d.get_opt_str("rejection_reason"),
            "destination_label": d.get_opt_str("destination_label"),
            "destination_lat": d.get_opt_f64("destination_lat"),
            "destination_lng": d.get_opt_f64("destination_lng"),
            "last_scan_at": last_scan.get(&did).map(|dt| iso_utc(*dt)),
            "product": {
                "id": d.get_uuid("product_id").to_string(),
                "barcode_qr": d.get_str("barcode_qr"),
                "description": d.get_str("description"),
                "unit": d.get_str("unit"),
                "weight": d.get_f64("weight"),
                "handling_tag": d.get_opt_str("handling_tag"),
            }
        }));
    }

    let completion = if assigned_units > 0 {
        ((delivered_units as f64 / assigned_units as f64) * 1000.0).round() / 10.0
    } else {
        0.0
    };

    Ok(json!({
        "route": {
            "id": route_id.to_string(),
            "route_date": route_row.get_date("route_date").format("%Y-%m-%d").to_string(),
            "status": route_row.get_str("status"),
            "started_at": route_row.get_opt_datetime("started_at").map(iso_utc),
            "completed_at": route_row.get_opt_datetime("completed_at").map(iso_utc),
            "notes": crate::core::crypto::decrypt_opt_text(
                settings,
                company_id,
                "route_notes",
                route_row.get_opt_str("notes"),
            ),
            "truck": {
                "id": truck.id.to_string(),
                "license_plate": truck.license_plate,
                "model": truck.model,
            }
        },
        "counts": {
            "lines": items.len(),
            "assigned_units": assigned_units,
            "delivered_units": delivered_units,
            "rejected_lines": rejected_lines,
            "in_truck_lines": in_truck_lines,
            "completion_pct": completion,
        },
        "items": items,
        "truck": null,
        "message": null,
    }))
}
