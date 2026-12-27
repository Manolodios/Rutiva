//! Dashboard analytics: KPIs, hourly/weekly charts, live map, and recent activity.

use std::collections::HashMap;

use chrono::{Duration, NaiveDate, Timelike};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::core::geo::{iso_utc, local_day_start_utc, local_today, parse_tz, utcnow};
use crate::db::{DbParam, DbPool, in_placeholders};
use crate::models::{Company, DetailStatus, RouteStatus};

pub async fn dashboard_summary(
    db: &DbPool,
    company: &Company,
    tz_name: &str,
    day: Option<NaiveDate>,
) -> Result<Value, sqlx::Error> {
    let day = day.unwrap_or_else(|| local_today(tz_name));
    let company_id = company.id;

    let route_rows = db
        .fetch_all(
            "SELECT status, COUNT(*) AS cnt
             FROM routes
             WHERE company_id = $1 AND route_date = $2
             GROUP BY status",
            &[DbParam::Uuid(company_id), DbParam::Date(day)],
        )
        .await?;

    let mut routes_by_status: HashMap<String, i64> = HashMap::new();
    let mut routes_total = 0i64;
    for r in route_rows {
        let st = r.get_str("status");
        let cnt = r.get_i64("cnt");
        routes_total += cnt;
        routes_by_status.insert(st, cnt);
    }

    let route_id_rows = db
        .fetch_all(
            "SELECT id FROM routes WHERE company_id = $1 AND route_date = $2",
            &[DbParam::Uuid(company_id), DbParam::Date(day)],
        )
        .await?;
    let route_ids: Vec<Uuid> = route_id_rows.iter().map(|r| r.get_uuid("id")).collect();

    let mut assigned = 0i64;
    let mut delivered = 0i64;
    let mut rejected = 0i64;
    let mut in_truck = 0i64;
    let mut returns_pending = 0i64;

    if !route_ids.is_empty() {
        let placeholders = in_placeholders(1, route_ids.len());
        let params: Vec<DbParam> = route_ids.iter().copied().map(DbParam::Uuid).collect();
        let rows = db
            .fetch_all(
                &format!(
                    "SELECT status,
                            COALESCE(SUM(assigned_quantity), 0) AS sum_assigned,
                            COALESCE(SUM(delivered_quantity), 0) AS sum_delivered,
                            COUNT(*) AS cnt,
                            COALESCE(SUM(CASE WHEN return_required = {} THEN 1 ELSE 0 END), 0) AS sum_returns
                     FROM route_details
                     WHERE route_id IN ({placeholders})
                     GROUP BY status",
                    if db.is_postgres() { "TRUE" } else { "1" }
                ),
                &params,
            )
            .await?;

        for r in rows {
            assigned += r.get_i64("sum_assigned");
            delivered += r.get_i64("sum_delivered");
            let cnt = r.get_i64("cnt");
            let rets = r.get_i64("sum_returns");
            match DetailStatus::from_db(&r.get_str("status")) {
                DetailStatus::Rejected => {
                    rejected += cnt;
                    returns_pending += rets;
                }
                DetailStatus::InTruck => {
                    in_truck += cnt;
                }
                DetailStatus::Delivered => {}
            }
        }
    }

    let completion_pct = if assigned > 0 {
        ((delivered as f64 / assigned as f64) * 1000.0).round() / 10.0
    } else {
        0.0
    };

    let trucks_total = db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM trucks WHERE company_id = $1 AND is_active = $2",
            &[DbParam::Uuid(company_id), DbParam::Bool(true)],
        )
        .await?
        .get_i64("cnt");

    let active_trucks = *routes_by_status
        .get(RouteStatus::InProgress.as_str())
        .unwrap_or(&0);

    let drivers_total = db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM users
             WHERE company_id = $1 AND is_active = $2 AND role = 'DRIVER'",
            &[DbParam::Uuid(company_id), DbParam::Bool(true)],
        )
        .await?
        .get_i64("cnt");

    let day_start = local_day_start_utc(Some(day), tz_name);
    let day_end = day_start + Duration::days(1);
    let drivers_active_today = db
        .fetch_one(
            "SELECT COUNT(DISTINCT driver_id) AS cnt FROM delivery_logs
             WHERE company_id = $1
               AND server_timestamp_utc >= $2
               AND server_timestamp_utc < $3",
            &[
                DbParam::Uuid(company_id),
                DbParam::DateTime(day_start),
                DbParam::DateTime(day_end),
            ],
        )
        .await?
        .get_i64("cnt");

    let products_total = db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM products WHERE company_id = $1 AND is_active = $2",
            &[DbParam::Uuid(company_id), DbParam::Bool(true)],
        )
        .await?
        .get_i64("cnt");

    let team_total = db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM users
             WHERE company_id = $1 AND is_active = $2 AND role <> 'ADMIN'",
            &[DbParam::Uuid(company_id), DbParam::Bool(true)],
        )
        .await?
        .get_i64("cnt");

    let routes_ever = db
        .fetch_one(
            "SELECT COUNT(*) AS cnt FROM routes WHERE company_id = $1",
            &[DbParam::Uuid(company_id)],
        )
        .await?
        .get_i64("cnt");

    let setup_complete =
        trucks_total > 0 && products_total > 0 && team_total > 0 && routes_ever > 0;

    let since = utcnow() - Duration::hours(24);
    let sec_rows = db
        .fetch_all(
            "SELECT event_type, COUNT(*) AS cnt
             FROM security_events
             WHERE company_id = $1 AND created_at >= $2
             GROUP BY event_type",
            &[DbParam::Uuid(company_id), DbParam::DateTime(since)],
        )
        .await?;
    let mut alerts_by_type = Map::new();
    let mut alerts_total = 0i64;
    for r in sec_rows {
        let et = r.get_str("event_type");
        let cnt = r.get_i64("cnt");
        alerts_total += cnt;
        alerts_by_type.insert(et, json!(cnt));
    }

    let weekly = weekly_stats(db, company_id, 7).await?;
    let hourly = hourly_stats(db, company_id, day, tz_name).await?;
    let activity = recent_activity(db, company_id, 12).await?;

    Ok(json!({
        "date": day.format("%Y-%m-%d").to_string(),
        "routes": {
            "total": routes_total,
            "pending": *routes_by_status.get("PENDING").unwrap_or(&0),
            "in_progress": *routes_by_status.get("IN_PROGRESS").unwrap_or(&0),
            "completed": *routes_by_status.get("COMPLETED").unwrap_or(&0),
        },
        "trucks": {
            "total": trucks_total,
            "active_on_route": active_trucks,
        },
        "drivers": {
            "total": drivers_total,
            "active_today": drivers_active_today,
        },
        "deliveries": {
            "assigned": assigned,
            "delivered": delivered,
            "rejected": rejected,
            "in_truck": in_truck,
            "returns_pending": returns_pending,
            "completion_pct": completion_pct,
        },
        "alerts": {
            "security_events_24h": alerts_total,
            "by_type": Value::Object(alerts_by_type),
        },
        "setup": {
            "trucks": trucks_total,
            "products": products_total,
            "team": team_total,
            "routes": routes_ever,
            "complete": setup_complete,
        },
        "weekly": weekly,
        "hourly": hourly,
        "recent_activity": activity,
    }))
}

pub async fn hourly_stats(
    db: &DbPool,
    company_id: Uuid,
    day: NaiveDate,
    tz_name: &str,
) -> Result<Vec<Value>, sqlx::Error> {
    let day_start = local_day_start_utc(Some(day), tz_name);
    let day_end = day_start + Duration::days(1);
    let rows = db
        .fetch_all(
            "SELECT server_timestamp_utc, action
             FROM delivery_logs
             WHERE company_id = $1
               AND server_timestamp_utc >= $2
               AND server_timestamp_utc < $3",
            &[
                DbParam::Uuid(company_id),
                DbParam::DateTime(day_start),
                DbParam::DateTime(day_end),
            ],
        )
        .await?;

    let tz = parse_tz(tz_name);
    let mut deliver = [0i64; 24];
    let mut reject = [0i64; 24];

    for r in rows {
        let action = r.get_str("action");
        if action != "DELIVER" && action != "REJECT" {
            continue;
        }
        let ts = r.get_datetime("server_timestamp_utc");
        let hour = ts.with_timezone(&tz).hour() as usize;
        if hour < 24 {
            if action == "DELIVER" {
                deliver[hour] += 1;
            } else {
                reject[hour] += 1;
            }
        }
    }

    Ok((0..24)
        .map(|h| {
            json!({
                "hour": h,
                "DELIVER": deliver[h],
                "REJECT": reject[h],
            })
        })
        .collect())
}

pub async fn weekly_stats(
    db: &DbPool,
    company_id: Uuid,
    days: i64,
) -> Result<Vec<Value>, sqlx::Error> {
    let now = utcnow();
    let since = now - Duration::days(days - 1);
    let rows = db
        .fetch_all(
            "SELECT server_timestamp_utc, action
             FROM delivery_logs
             WHERE company_id = $1 AND server_timestamp_utc >= $2",
            &[DbParam::Uuid(company_id), DbParam::DateTime(since)],
        )
        .await?;

    let mut order: Vec<String> = Vec::with_capacity(days as usize);
    let mut counts: HashMap<String, [i64; 3]> = HashMap::new();
    for offset in (0..days).rev() {
        let d = (now - Duration::days(offset)).date_naive().format("%Y-%m-%d").to_string();
        counts.insert(d.clone(), [0, 0, 0]);
        order.push(d);
    }

    for r in rows {
        let day_key = r
            .get_datetime("server_timestamp_utc")
            .date_naive()
            .format("%Y-%m-%d")
            .to_string();
        if let Some(entry) = counts.get_mut(&day_key) {
            match r.get_str("action").as_str() {
                "DELIVER" => entry[0] += 1,
                "REJECT" => entry[1] += 1,
                "LOAD" => entry[2] += 1,
                _ => {}
            }
        }
    }

    Ok(order
        .into_iter()
        .map(|d| {
            let c = counts[&d];
            json!({
                "date": d,
                "DELIVER": c[0],
                "REJECT": c[1],
                "LOAD": c[2],
            })
        })
        .collect())
}

pub async fn recent_activity(
    db: &DbPool,
    company_id: Uuid,
    limit: i64,
) -> Result<Vec<Value>, sqlx::Error> {
    let rows = db
        .fetch_all(
            "SELECT dl.id, dl.action, p.description AS product_desc, p.barcode_qr,
                    u.full_name AS driver_name, dl.server_timestamp_utc, dl.scan_timestamp_utc,
                    dl.via_offline_batch, dl.flags, dl.latitude, dl.longitude, dl.rejection_reason
             FROM delivery_logs dl
             JOIN route_details rd ON rd.id = dl.route_detail_id
             JOIN products p ON p.id = rd.product_id
             JOIN users u ON u.id = dl.driver_id
             WHERE dl.company_id = $1
             ORDER BY dl.server_timestamp_utc DESC
             LIMIT $2",
            &[DbParam::Uuid(company_id), DbParam::I64(limit)],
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
                "driver": r.get_str("driver_name"),
                "at": iso_utc(r.get_datetime("server_timestamp_utc")),
                "scan_at": iso_utc(r.get_datetime("scan_timestamp_utc")),
                "offline": r.get_bool("via_offline_batch"),
                "flags": r.get_json("flags").unwrap_or_else(|| json!({})),
                "latitude": r.get_f64("latitude"),
                "longitude": r.get_f64("longitude"),
                "rejection_reason": r.get_opt_str("rejection_reason"),
            })
        })
        .collect())
}

pub async fn live_map(
    db: &DbPool,
    company_id: Uuid,
    tz_name: &str,
    day: Option<NaiveDate>,
) -> Result<Value, sqlx::Error> {
    let day = day.unwrap_or_else(|| local_today(tz_name));
    let routes = db
        .fetch_all(
            "SELECT r.id AS route_id, r.status AS route_status,
                    t.id AS truck_id, t.license_plate, t.model,
                    u.id AS driver_id, u.full_name AS driver_name
             FROM routes r
             LEFT JOIN trucks t ON t.id = r.truck_id
             LEFT JOIN users u ON u.id = t.assigned_driver_id
             WHERE r.company_id = $1 AND r.route_date = $2
             ORDER BY r.created_at",
            &[DbParam::Uuid(company_id), DbParam::Date(day)],
        )
        .await?;

    let mut trucks = Vec::with_capacity(routes.len());
    let now = utcnow();

    for route in routes {
        let route_id = route.get_uuid("route_id");
        let detail_rows = db
            .fetch_all(
                "SELECT status, COUNT(*) AS cnt,
                        COALESCE(SUM(assigned_quantity), 0) AS sum_assigned,
                        COALESCE(SUM(delivered_quantity), 0) AS sum_delivered
                 FROM route_details
                 WHERE route_id = $1
                 GROUP BY status",
                &[DbParam::Uuid(route_id)],
            )
            .await?;

        let mut in_truck = 0i64;
        let mut delivered_lines = 0i64;
        let mut rejected = 0i64;
        let mut assigned = 0i64;
        let mut delivered = 0i64;
        for dr in detail_rows {
            assigned += dr.get_i64("sum_assigned");
            delivered += dr.get_i64("sum_delivered");
            let cnt = dr.get_i64("cnt");
            match DetailStatus::from_db(&dr.get_str("status")) {
                DetailStatus::InTruck => in_truck += cnt,
                DetailStatus::Delivered => delivered_lines += cnt,
                DetailStatus::Rejected => rejected += cnt,
            }
        }

        let last_log = db
            .fetch_optional(
                "SELECT dl.latitude, dl.longitude, dl.server_timestamp_utc, dl.action, dl.is_mocked_location
                 FROM delivery_logs dl
                 JOIN route_details rd ON rd.id = dl.route_detail_id
                 WHERE rd.route_id = $1
                 ORDER BY dl.server_timestamp_utc DESC
                 LIMIT 1",
                &[DbParam::Uuid(route_id)],
            )
            .await?;

        let last_position = last_log.map(|l| {
            let at = l.get_datetime("server_timestamp_utc");
            let age_min = (((now - at).num_milliseconds() as f64 / 60_000.0) * 10.0).round() / 10.0;
            json!({
                "latitude": l.get_f64("latitude"),
                "longitude": l.get_f64("longitude"),
                "at": iso_utc(at),
                "action": l.get_str("action"),
                "minutes_ago": age_min,
                "mock_gps": l.get_bool("is_mocked_location"),
            })
        });

        let driver = route.get_opt_uuid("driver_id").map(|did| {
            json!({
                "id": did.to_string(),
                "full_name": route.get_str("driver_name"),
            })
        });

        let completion_pct = if assigned > 0 {
            ((delivered as f64 / assigned as f64) * 1000.0).round() / 10.0
        } else {
            0.0
        };

        trucks.push(json!({
            "route_id": route_id.to_string(),
            "route_status": route.get_str("route_status"),
            "truck": {
                "id": route.get_opt_uuid("truck_id").map(|u| u.to_string()),
                "license_plate": route.get_opt_str("license_plate").unwrap_or_else(|| "—".to_string()),
                "model": route.get_opt_str("model"),
            },
            "driver": driver,
            "counts": {
                "in_truck": in_truck,
                "delivered": delivered_lines,
                "rejected": rejected,
            },
            "assigned_units": assigned,
            "delivered_units": delivered,
            "completion_pct": completion_pct,
            "last_position": last_position,
        }));
    }

    Ok(json!({
        "date": day.format("%Y-%m-%d").to_string(),
        "trucks": trucks,
    }))
}
