//! Idempotent demo tenant seeding + daily demo date refresh.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use rand::Rng;
use serde_json::json;
use uuid::Uuid;

use crate::core::geo::{local_date, local_today, utcnow};
use crate::core::security::hash_pin;
use crate::db::{DbParam, DbPool, DbTx, schema};
use crate::models::{
    DetailStatus, RejectionReasonCode, Role, RouteStatus, ScanAction, SecurityEventType,
    SubscriptionStatus,
};

pub const DEMO_COMPANY_NAME: &str = "Distribuidora Costa Oriental, C.A.";
pub const DEMO_TAX_ID: &str = "J-30845672-1";
pub const DEMO_LICENSE_KEY: &str = "RUTA-4F7Q-2MX9-BN38";
pub const DEMO_MAX_TRUCKS: i32 = 12;
pub const DEMO_DEVICE_UUID: &str = "DEMO-TABLET-0001";
pub const DEMO_PENDING_PLATE: &str = "P84LS6V";
pub const DEMO_PENDING_LINES: usize = 6;

const CABIMAS_LAT: f64 = 10.3990;
const CABIMAS_LON: f64 = -71.4360;

const DEMO_PRODUCTS: &[(&str, &str, &str, f64, Option<&str>)] = &[
    ("7592001000019", "Leche entera UHT 1L x12", "BOX", 12.500, Some("COLD")),
    ("7592001000026", "Agua mineral 600 ml x24", "PACK", 14.400, None),
    ("7592001000033", "Arroz premium 5 kg", "BAG", 5.000, None),
    ("7592001000040", "Aceite de girasol 1L x15", "BOX", 13.900, Some("FRAGILE")),
    ("7592001000057", "Azúcar refinada 2.5 kg x10", "BAG", 2.500, None),
    ("7592001000064", "Café molido 500 g x20", "BOX", 10.000, None),
    ("7592001000071", "Galletas surtidas x30", "BOX", 6.300, Some("DELICATE")),
    ("7592001000088", "Jabón de baño x48", "BOX", 8.700, None),
    ("7592001000095", "Detergente en polvo 900 g x12", "BOX", 9.800, None),
    ("7592001000101", "Harina de maíz precocida 1 kg x20", "BOX", 20.000, Some("HEAVY")),
    ("7592001000118", "Papel higiénico x24 rollos", "PACK", 11.200, None),
    ("7592001000125", "Atún en aceite 170 g x24", "BOX", 8.900, None),
];

const DEMO_USERS: &[(&str, &str, &str, Role)] = &[
    ("13598742", "1234", "Yasmín Bracho", Role::Admin),
    ("15874230", "2345", "Norkys Villalobos", Role::Warehouse),
    ("20148379", "3456", "Jhonny Pirela", Role::Driver),
    ("18376452", "4567", "Ender Fuenmayor", Role::Driver),
    ("14209876", "5678", "Alcides Urdaneta", Role::Driver),
];

const DEMO_TRUCKS: &[(&str, &str, Option<&str>)] = &[
    ("P84LS6V", "Chevrolet NHR 2024", Some("20148379")),
    ("B23MC7V", "Renault Kangoo 2023", Some("18376452")),
    ("G56RD9V", "JAC X200 2025", Some("14209876")),
    ("A91FB4V", "Toyota Hilux 2022", None),
];

const DEMO_REJECTION_REASONS: &[RejectionReasonCode] = &[
    RejectionReasonCode::ClientRejected,
    RejectionReasonCode::Damaged,
    RejectionReasonCode::NoOneHome,
    RejectionReasonCode::WrongItem,
];

const LICENSE_ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

pub fn generate_license_key() -> String {
    let mut rng = rand::rng();
    let mut parts = Vec::with_capacity(3);
    for _ in 0..3 {
        let group: String = (0..4)
            .map(|_| {
                let idx = rng.random_range(0..LICENSE_ALPHABET.len());
                LICENSE_ALPHABET[idx] as char
            })
            .collect();
        parts.push(group);
    }
    format!("RUTA-{}", parts.join("-"))
}

struct ScanClock {
    cursor: DateTime<Utc>,
    index: usize,
}

impl ScanClock {
    fn new(start: DateTime<Utc>) -> Self {
        Self {
            cursor: start,
            index: 0,
        }
    }

    fn tick(&mut self) -> DateTime<Utc> {
        let value = self.cursor;
        self.cursor += Duration::minutes(4);
        self.index += 1;
        value
    }
}

async fn insert_demo_scan(
    tx: &mut DbTx<'_>,
    company_id: Uuid,
    detail_id: Uuid,
    driver_id: Uuid,
    clock: &mut ScanClock,
    action: ScanAction,
    rejection: Option<RejectionReasonCode>,
) -> Result<(), sqlx::Error> {
    let when = clock.tick();
    let offset = 0.0016 * (clock.index as f64 + 1.0);
    let server_ts = when + Duration::seconds(if clock.index.is_multiple_of(5) { 45 } else { 6 });
    let accuracy = ((4.5 + (clock.index % 5) as f64 * 1.6) * 10.0).round() / 10.0;
    let via_offline = clock.index % 5 == 4;
    let scan_uuid = Uuid::new_v4().simple().to_string();
    let now = utcnow();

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
            DbParam::Uuid(company_id),
            DbParam::Uuid(detail_id),
            DbParam::Uuid(driver_id),
            DbParam::Text(scan_uuid),
            DbParam::Text(action.as_str().to_string()),
            DbParam::DateTime(when),
            DbParam::DateTime(server_ts),
            DbParam::F64(CABIMAS_LAT - offset),
            DbParam::F64(CABIMAS_LON + offset),
            DbParam::OptF64(Some(accuracy)),
            DbParam::Text(DEMO_DEVICE_UUID.to_string()),
            DbParam::Bool(false),
            DbParam::Bool(true),
            DbParam::Bool(via_offline),
            DbParam::Json(None),
            DbParam::OptText(None),
            DbParam::OptText(None),
            DbParam::OptText(rejection.map(|r| r.as_str().to_string())),
            DbParam::OptText(None),
            DbParam::OptUuid(None),
            DbParam::DateTime(now),
            DbParam::DateTime(now),
        ],
    )
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn insert_demo_route(
    tx: &mut DbTx<'_>,
    company_id: Uuid,
    truck_id: Uuid,
    driver_id: Uuid,
    created_by_id: Uuid,
    product_ids: &[Uuid],
    route_date: NaiveDate,
    status: RouteStatus,
    started_at: Option<DateTime<Utc>>,
    delivered: usize,
    rejected: usize,
    in_truck: usize,
    catalogue_offset: usize,
    notes: Option<&str>,
) -> Result<Uuid, sqlx::Error> {
    let total = delivered + rejected + in_truck;
    let route_id = Uuid::new_v4();
    let now = utcnow();
    let completed_at = if status == RouteStatus::Completed {
        started_at.map(|s| s + Duration::hours(2))
    } else {
        None
    };

    tx.execute(
        "INSERT INTO routes (
            id, company_id, truck_id, route_date, status, started_at, completed_at,
            notes, created_by_id, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        &[
            DbParam::Uuid(route_id),
            DbParam::Uuid(company_id),
            DbParam::Uuid(truck_id),
            DbParam::Date(route_date),
            DbParam::Text(status.as_str().to_string()),
            DbParam::OptDateTime(started_at),
            DbParam::OptDateTime(completed_at),
            DbParam::OptText(notes.map(|s| s.to_string())),
            DbParam::OptUuid(Some(created_by_id)),
            DbParam::DateTime(now),
            DbParam::DateTime(now),
        ],
    )
    .await?;

    let mut details: Vec<(Uuid, i32, DetailStatus, Option<RejectionReasonCode>)> = Vec::new();
    for position in 0..total {
        let detail_id = Uuid::new_v4();
        let product_id = product_ids[(catalogue_offset + position) % product_ids.len()];
        let assigned_qty = 1 + (position % 2) as i32;

        let (d_status, delivered_qty, return_req, rejection) = if started_at.is_none() {
            (DetailStatus::InTruck, 0, false, None)
        } else if position < delivered {
            (DetailStatus::Delivered, assigned_qty, false, None)
        } else if position < delivered + rejected {
            let r = DEMO_REJECTION_REASONS[position % DEMO_REJECTION_REASONS.len()];
            (DetailStatus::Rejected, 0, true, Some(r))
        } else {
            (DetailStatus::InTruck, 0, false, None)
        };

        let created_ts = now + Duration::milliseconds(position as i64);
        tx.execute(
            "INSERT INTO route_details (
                id, company_id, route_id, product_id, assigned_quantity, delivered_quantity,
                status, return_required, rejection_reason, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            &[
                DbParam::Uuid(detail_id),
                DbParam::Uuid(company_id),
                DbParam::Uuid(route_id),
                DbParam::Uuid(product_id),
                DbParam::I32(assigned_qty),
                DbParam::I32(delivered_qty),
                DbParam::Text(d_status.as_str().to_string()),
                DbParam::Bool(return_req),
                DbParam::OptText(rejection.map(|r| r.as_str().to_string())),
                DbParam::DateTime(created_ts),
                DbParam::DateTime(created_ts),
            ],
        )
        .await?;

        details.push((detail_id, assigned_qty, d_status, rejection));
    }

    if let Some(start) = started_at {
        let mut clock = ScanClock::new(start);
        for (detail_id, assigned_qty, d_status, rejection) in details {
            for _ in 0..assigned_qty {
                insert_demo_scan(
                    tx,
                    company_id,
                    detail_id,
                    driver_id,
                    &mut clock,
                    ScanAction::Load,
                    None,
                )
                .await?;
            }
            if d_status == DetailStatus::Delivered {
                for _ in 0..assigned_qty {
                    insert_demo_scan(
                        tx,
                        company_id,
                        detail_id,
                        driver_id,
                        &mut clock,
                        ScanAction::Deliver,
                        None,
                    )
                    .await?;
                }
            } else if d_status == DetailStatus::Rejected {
                insert_demo_scan(
                    tx,
                    company_id,
                    detail_id,
                    driver_id,
                    &mut clock,
                    ScanAction::Reject,
                    rejection,
                )
                .await?;
            }
        }
    }

    Ok(route_id)
}

pub async fn ensure_demo_pending_route_tx(
    tx: &mut DbTx<'_>,
    company_id: Uuid,
    day: NaiveDate,
) -> Result<bool, sqlx::Error> {
    let truck_row = tx
        .fetch_optional(
            "SELECT id FROM trucks WHERE company_id = $1 AND license_plate = $2",
            &[
                DbParam::Uuid(company_id),
                DbParam::Text(DEMO_PENDING_PLATE.to_string()),
            ],
        )
        .await?;
    let Some(truck_row) = truck_row else {
        return Ok(false);
    };
    let truck_id = truck_row.get_uuid("id");

    let exists = tx
        .fetch_optional(
            "SELECT id FROM routes WHERE company_id = $1 AND truck_id = $2 AND route_date = $3",
            &[
                DbParam::Uuid(company_id),
                DbParam::Uuid(truck_id),
                DbParam::Date(day),
            ],
        )
        .await?;
    if exists.is_some() {
        return Ok(false);
    }

    let prod_rows = tx
        .fetch_all(
            "SELECT id FROM products WHERE company_id = $1 ORDER BY created_at",
            &[DbParam::Uuid(company_id)],
        )
        .await?;
    if prod_rows.is_empty() {
        return Ok(false);
    }
    let product_ids: Vec<Uuid> = prod_rows.iter().map(|r| r.get_uuid("id")).collect();

    let admin_row = tx
        .fetch_optional(
            "SELECT id FROM users WHERE company_id = $1 AND role = 'ADMIN' LIMIT 1",
            &[DbParam::Uuid(company_id)],
        )
        .await?;
    let created_by_id = admin_row.map(|r| r.get_uuid("id"));

    let route_id = Uuid::new_v4();
    let now = utcnow();
    tx.execute(
        "INSERT INTO routes (
            id, company_id, truck_id, route_date, status, started_at, completed_at,
            notes, created_by_id, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, 'PENDING', $5, $6, $7, $8, $9, $10)",
        &[
            DbParam::Uuid(route_id),
            DbParam::Uuid(company_id),
            DbParam::Uuid(truck_id),
            DbParam::Date(day),
            DbParam::OptDateTime(None),
            DbParam::OptDateTime(None),
            DbParam::OptText(Some(
                "Ruta Cabimas · salida 7:00 a. m. (programada).".to_string(),
            )),
            DbParam::OptUuid(created_by_id),
            DbParam::DateTime(now),
            DbParam::DateTime(now),
        ],
    )
    .await?;

    for position in 0..DEMO_PENDING_LINES {
        let created_ts = now + Duration::milliseconds(position as i64);
        tx.execute(
            "INSERT INTO route_details (
                id, company_id, route_id, product_id, assigned_quantity, delivered_quantity,
                status, return_required, rejection_reason, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, 0, 'IN_TRUCK', $6, $7, $8, $9)",
            &[
                DbParam::Uuid(Uuid::new_v4()),
                DbParam::Uuid(company_id),
                DbParam::Uuid(route_id),
                DbParam::Uuid(product_ids[position % product_ids.len()]),
                DbParam::I32(1 + (position % 2) as i32),
                DbParam::Bool(false),
                DbParam::OptText(None),
                DbParam::DateTime(created_ts),
                DbParam::DateTime(created_ts),
            ],
        )
        .await?;
    }

    tracing::info!("Ruta programada demo creada para {}.", day.format("%Y-%m-%d"));
    Ok(true)
}

pub async fn seed_demo(db: &DbPool, tz_name: &str) -> Result<bool, sqlx::Error> {
    let row = db
        .fetch_one("SELECT COUNT(*) AS cnt FROM companies", &[])
        .await?;
    let existing = row.get_i64("cnt");
    if existing > 0 {
        tracing::info!("Seed skipped: {existing} company(ies) already present.");
        return Ok(false);
    }

    let mut tx = db.begin().await?;
    let now = utcnow();
    let today = local_today(tz_name);
    let company_id = Uuid::new_v4();

    tx.execute(
        "INSERT INTO companies (
            id, name, tax_id, license_key, subscription_status, expiration_date,
            max_trucks, is_active, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        &[
            DbParam::Uuid(company_id),
            DbParam::Text(DEMO_COMPANY_NAME.to_string()),
            DbParam::Text(DEMO_TAX_ID.to_string()),
            DbParam::Text(DEMO_LICENSE_KEY.to_string()),
            DbParam::Text(SubscriptionStatus::Active.as_str().to_string()),
            DbParam::Date(today + Duration::days(365)),
            DbParam::I32(DEMO_MAX_TRUCKS),
            DbParam::Bool(true),
            DbParam::DateTime(now),
            DbParam::DateTime(now),
        ],
    )
    .await?;

    let mut users: HashMap<&str, Uuid> = HashMap::new();
    for (cedula, pin, full_name, role) in DEMO_USERS {
        let uid = Uuid::new_v4();
        let pin_hash = hash_pin(pin).unwrap_or_default();
        tx.execute(
            "INSERT INTO users (
                id, company_id, user_cedula, pin_hash, full_name, role,
                is_active, last_login_at, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            &[
                DbParam::Uuid(uid),
                DbParam::Uuid(company_id),
                DbParam::Text((*cedula).to_string()),
                DbParam::Text(pin_hash),
                DbParam::Text((*full_name).to_string()),
                DbParam::Text(role.as_str().to_string()),
                DbParam::Bool(true),
                DbParam::OptDateTime(None),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await?;
        users.insert(cedula, uid);
    }

    let mut trucks: HashMap<&str, Uuid> = HashMap::new();
    for (plate, model, driver_cedula) in DEMO_TRUCKS {
        let tid = Uuid::new_v4();
        let driver_id = driver_cedula.and_then(|c| users.get(c).copied());
        tx.execute(
            "INSERT INTO trucks (
                id, company_id, license_plate, model, assigned_driver_id,
                is_active, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            &[
                DbParam::Uuid(tid),
                DbParam::Uuid(company_id),
                DbParam::Text((*plate).to_string()),
                DbParam::OptText(Some((*model).to_string())),
                DbParam::OptUuid(driver_id),
                DbParam::Bool(true),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await?;
        trucks.insert(plate, tid);
    }

    let mut product_ids: Vec<Uuid> = Vec::with_capacity(DEMO_PRODUCTS.len());
    for (idx, (barcode, description, unit, weight, handling_tag)) in
        DEMO_PRODUCTS.iter().enumerate()
    {
        let pid = Uuid::new_v4();
        let ts = now + Duration::milliseconds(idx as i64);
        tx.execute(
            "INSERT INTO products (
                id, company_id, barcode_qr, description, unit, weight, handling_tag,
                is_active, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            &[
                DbParam::Uuid(pid),
                DbParam::Uuid(company_id),
                DbParam::Text((*barcode).to_string()),
                DbParam::Text((*description).to_string()),
                DbParam::Text((*unit).to_string()),
                DbParam::Decimal(*weight),
                DbParam::OptText(handling_tag.map(ToString::to_string)),
                DbParam::Bool(true),
                DbParam::DateTime(ts),
                DbParam::DateTime(ts),
            ],
        )
        .await?;
        product_ids.push(pid);
    }

    let created_by = users["15874230"];

    // Today's 3 routes
    insert_demo_route(
        &mut tx,
        company_id,
        trucks["P84LS6V"],
        users["20148379"],
        created_by,
        &product_ids,
        today,
        RouteStatus::InProgress,
        Some(now - Duration::hours(2) - Duration::minutes(20)),
        3,
        1,
        4,
        0,
        Some("Ruta Cabimas · 8 paradas, 3 entregas confirmadas, 1 rechazo."),
    )
    .await?;

    insert_demo_route(
        &mut tx,
        company_id,
        trucks["B23MC7V"],
        users["18376452"],
        created_by,
        &product_ids,
        today,
        RouteStatus::Completed,
        Some(now - Duration::hours(9)),
        5,
        1,
        0,
        3,
        Some("Ruta Maracaibo · jornada cerrada sin novedades."),
    )
    .await?;

    insert_demo_route(
        &mut tx,
        company_id,
        trucks["G56RD9V"],
        users["14209876"],
        created_by,
        &product_ids,
        today,
        RouteStatus::Pending,
        None,
        0,
        0,
        6,
        6,
        Some("Ruta Costa Oriental · carga programada para la tarde."),
    )
    .await?;

    // Past 6 days (deterministic pattern for charts & reports)
    let hist_delivered = [5usize, 6, 4, 7, 5, 6, 4, 5, 6, 7, 5, 4];
    let hist_rejected = [1usize, 0, 1, 2, 1, 0, 1, 1, 0, 2, 1, 1];
    for days_ago in 1..=6i64 {
        let day = today - Duration::days(days_ago);
        for (slot, plate) in ["P84LS6V", "B23MC7V"].iter().enumerate() {
            let cedula = if slot == 0 { "20148379" } else { "18376452" };
            let idx = ((days_ago as usize - 1) * 2 + slot) % hist_delivered.len();
            let start = Utc
                .from_utc_datetime(&day.and_hms_opt(12, 30, 0).unwrap());
            insert_demo_route(
                &mut tx,
                company_id,
                trucks[plate],
                users[cedula],
                created_by,
                &product_ids,
                day,
                RouteStatus::Completed,
                Some(start),
                hist_delivered[idx],
                hist_rejected[idx],
                0,
                ((days_ago as usize) * 2 + slot) % product_ids.len(),
                None,
            )
            .await?;
        }
    }

    // Tomorrow's scheduled pending route
    ensure_demo_pending_route_tx(&mut tx, company_id, today + Duration::days(1)).await?;

    // Demo device
    tx.execute(
        "INSERT INTO devices (
            id, company_id, device_uuid, user_id, platform, app_version,
            first_seen_at, last_seen_at, is_active, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, 'android', '1.0.2', $5, $6, $7, $8, $9)",
        &[
            DbParam::Uuid(Uuid::new_v4()),
            DbParam::Uuid(company_id),
            DbParam::Text(DEMO_DEVICE_UUID.to_string()),
            DbParam::OptUuid(Some(users["20148379"])),
            DbParam::OptDateTime(Some(now - Duration::days(26))),
            DbParam::OptDateTime(Some(now - Duration::minutes(18))),
            DbParam::Bool(true),
            DbParam::DateTime(now),
            DbParam::DateTime(now),
        ],
    )
    .await?;

    // Demo security events
    let security_trail = [
        (
            SecurityEventType::MockGps,
            95i64,
            json!({"motivo": "Ubicación simulada durante una entrega"}),
        ),
        (
            SecurityEventType::TimestampSkew,
            610,
            json!({"desfase_segundos": 42}),
        ),
        (
            SecurityEventType::ManifestMismatch,
            1320,
            json!({"qr_escaneado": "7592001000999"}),
        ),
        (
            SecurityEventType::DuplicateScan,
            2900,
            json!({"intentos": 2}),
        ),
        (
            SecurityEventType::PinLockout,
            4400,
            json!({"intentos_fallidos": 5}),
        ),
    ];
    for (event_type, minutes_ago, detail) in security_trail {
        let ts = now - Duration::minutes(minutes_ago);
        tx.execute(
            "INSERT INTO security_events (
                id, company_id, event_type, user_id, device_uuid,
                latitude, longitude, detail, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            &[
                DbParam::Uuid(Uuid::new_v4()),
                DbParam::Uuid(company_id),
                DbParam::Text(event_type.as_str().to_string()),
                DbParam::OptUuid(Some(users["20148379"])),
                DbParam::OptText(Some(DEMO_DEVICE_UUID.to_string())),
                DbParam::OptF64(Some(CABIMAS_LAT - 0.012)),
                DbParam::OptF64(Some(CABIMAS_LON + 0.012)),
                DbParam::Json(Some(detail)),
                DbParam::DateTime(ts),
                DbParam::DateTime(ts),
            ],
        )
        .await?;
    }

    tx.commit().await?;
    tracing::info!("Datos de demostración creados: {DEMO_COMPANY_NAME} ({DEMO_LICENSE_KEY})");
    Ok(true)
}

async fn shift_company_dates(
    tx: &mut DbTx<'_>,
    company_id: Uuid,
    delta_days: i64,
) -> Result<u64, sqlx::Error> {
    let delta = Duration::days(delta_days);
    let mut updated = 0u64;

    // companies
    if let Some(row) = tx
        .fetch_optional(
            "SELECT expiration_date, created_at, updated_at FROM companies WHERE id = $1",
            &[DbParam::Uuid(company_id)],
        )
        .await?
    {
        tx.execute(
            "UPDATE companies SET expiration_date = $1, created_at = $2, updated_at = $3 WHERE id = $4",
            &[
                DbParam::Date(row.get_date("expiration_date") + delta),
                DbParam::DateTime(row.get_datetime("created_at") + delta),
                DbParam::DateTime(row.get_datetime("updated_at") + delta),
                DbParam::Uuid(company_id),
            ],
        )
        .await?;
        updated += 1;
    }

    // routes
    let routes = tx
        .fetch_all(
            "SELECT id, route_date, started_at, completed_at, created_at, updated_at FROM routes WHERE company_id = $1",
            &[DbParam::Uuid(company_id)],
        )
        .await?;
    for r in routes {
        tx.execute(
            "UPDATE routes SET route_date = $1, started_at = $2, completed_at = $3, created_at = $4, updated_at = $5 WHERE id = $6",
            &[
                DbParam::Date(r.get_date("route_date") + delta),
                DbParam::OptDateTime(r.get_opt_datetime("started_at").map(|t| t + delta)),
                DbParam::OptDateTime(r.get_opt_datetime("completed_at").map(|t| t + delta)),
                DbParam::DateTime(r.get_datetime("created_at") + delta),
                DbParam::DateTime(r.get_datetime("updated_at") + delta),
                DbParam::Uuid(r.get_uuid("id")),
            ],
        )
        .await?;
        updated += 1;
    }

    // delivery_logs
    let logs = tx
        .fetch_all(
            "SELECT id, scan_timestamp_utc, server_timestamp_utc, created_at, updated_at FROM delivery_logs WHERE company_id = $1",
            &[DbParam::Uuid(company_id)],
        )
        .await?;
    for r in logs {
        tx.execute(
            "UPDATE delivery_logs SET scan_timestamp_utc = $1, server_timestamp_utc = $2, created_at = $3, updated_at = $4 WHERE id = $5",
            &[
                DbParam::DateTime(r.get_datetime("scan_timestamp_utc") + delta),
                DbParam::DateTime(r.get_datetime("server_timestamp_utc") + delta),
                DbParam::DateTime(r.get_datetime("created_at") + delta),
                DbParam::DateTime(r.get_datetime("updated_at") + delta),
                DbParam::Uuid(r.get_uuid("id")),
            ],
        )
        .await?;
        updated += 1;
    }

    // devices
    let devices = tx
        .fetch_all(
            "SELECT id, first_seen_at, last_seen_at, created_at, updated_at FROM devices WHERE company_id = $1",
            &[DbParam::Uuid(company_id)],
        )
        .await?;
    for r in devices {
        tx.execute(
            "UPDATE devices SET first_seen_at = $1, last_seen_at = $2, created_at = $3, updated_at = $4 WHERE id = $5",
            &[
                DbParam::OptDateTime(r.get_opt_datetime("first_seen_at").map(|t| t + delta)),
                DbParam::OptDateTime(r.get_opt_datetime("last_seen_at").map(|t| t + delta)),
                DbParam::DateTime(r.get_datetime("created_at") + delta),
                DbParam::DateTime(r.get_datetime("updated_at") + delta),
                DbParam::Uuid(r.get_uuid("id")),
            ],
        )
        .await?;
        updated += 1;
    }

    // users
    let users = tx
        .fetch_all(
            "SELECT id, last_login_at, created_at, updated_at FROM users WHERE company_id = $1",
            &[DbParam::Uuid(company_id)],
        )
        .await?;
    for r in users {
        tx.execute(
            "UPDATE users SET last_login_at = $1, created_at = $2, updated_at = $3 WHERE id = $4",
            &[
                DbParam::OptDateTime(r.get_opt_datetime("last_login_at").map(|t| t + delta)),
                DbParam::DateTime(r.get_datetime("created_at") + delta),
                DbParam::DateTime(r.get_datetime("updated_at") + delta),
                DbParam::Uuid(r.get_uuid("id")),
            ],
        )
        .await?;
        updated += 1;
    }

    // simple created_at/updated_at tables
    for table in [
        "route_details",
        "sync_batches",
        "security_events",
        "trucks",
        "products",
    ] {
        let rows = tx
            .fetch_all(
                &format!("SELECT id, created_at, updated_at FROM {table} WHERE company_id = $1"),
                &[DbParam::Uuid(company_id)],
            )
            .await?;
        for r in rows {
            tx.execute(
                &format!("UPDATE {table} SET created_at = $1, updated_at = $2 WHERE id = $3"),
                &[
                    DbParam::DateTime(r.get_datetime("created_at") + delta),
                    DbParam::DateTime(r.get_datetime("updated_at") + delta),
                    DbParam::Uuid(r.get_uuid("id")),
                ],
            )
            .await?;
            updated += 1;
        }
    }

    Ok(updated)
}

pub async fn refresh_demo_dates(
    db: &DbPool,
    tz_name: &str,
    target: Option<NaiveDate>,
) -> Result<i64, sqlx::Error> {
    let target = target.unwrap_or_else(|| local_today(tz_name));
    let company_row = db
        .fetch_optional(
            "SELECT id FROM companies WHERE license_key = $1",
            &[DbParam::Text(DEMO_LICENSE_KEY.to_string())],
        )
        .await?;
    let Some(company_row) = company_row else {
        tracing::info!("Demo refresh omitido: no existe la empresa demo.");
        return Ok(0);
    };
    let company_id = company_row.get_uuid("id");

    let latest_scan_row = db
        .fetch_optional(
            "SELECT MAX(scan_timestamp_utc) AS latest FROM delivery_logs WHERE company_id = $1",
            &[DbParam::Uuid(company_id)],
        )
        .await?;
    let mut latest = latest_scan_row
        .and_then(|r| r.get_opt_datetime("latest"))
        .map(|dt| local_date(dt, tz_name));

    if latest.is_none() {
        let latest_route_row = db
            .fetch_optional(
                "SELECT MAX(route_date) AS latest FROM routes WHERE company_id = $1 AND route_date <= $2",
                &[DbParam::Uuid(company_id), DbParam::Date(target)],
            )
            .await?;
        latest = latest_route_row.and_then(|r| r.get_opt_date("latest"));
    }

    let Some(latest) = latest else {
        return Ok(0);
    };

    let days = (target - latest).num_days();
    if days <= 0 {
        let mut tx = db.begin().await?;
        ensure_demo_pending_route_tx(&mut tx, company_id, target + Duration::days(1)).await?;
        tx.commit().await?;
        tracing::info!(
            "Datos de demostración ya al día ({}).",
            latest.format("%Y-%m-%d")
        );
        return Ok(0);
    }

    // Two-pass shift inside ONE atomic transaction avoids UNIQUE(truck_id, route_date)
    // collisions during row-by-row updates AND prevents stranding dates on crash.
    let far = 9000i64;
    let mut tx = db.begin().await?;
    shift_company_dates(&mut tx, company_id, far).await?;
    let rows = shift_company_dates(&mut tx, company_id, days - far).await?;
    ensure_demo_pending_route_tx(&mut tx, company_id, target + Duration::days(1)).await?;
    tx.commit().await?;

    tracing::info!(
        "Datos de demostración movidos {days} día(s) hasta {} ({rows} filas).",
        target.format("%Y-%m-%d")
    );
    Ok(days)
}

pub async fn init_db(
    db: &DbPool,
    tz_name: &str,
    seed: bool,
    refresh_demo: bool,
) -> Result<(), sqlx::Error> {
    schema::create_tables(db).await?;
    if seed {
        seed_demo(db, tz_name).await?;
    }
    if refresh_demo {
        refresh_demo_dates(db, tz_name, None).await?;
    }
    Ok(())
}
