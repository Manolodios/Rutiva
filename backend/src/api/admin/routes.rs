//! Admin routes & manifest management (/api/v1/admin/routes/*).

use std::collections::{HashMap, HashSet};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::AppState;
use crate::api::deps::ActiveStaffUser;
use crate::core::geo::{local_today, utcnow};
use crate::db::{DbParam, DbPool, DbRow, in_placeholders};
use crate::error::{AppError, JsonBody, PathParam, QueryParams};
use crate::models::{DetailStatus, Role, RouteStatus};
use crate::schemas::Message;
use crate::schemas::admin::{
    BulkAssignRequest, ImportResult, ProductBrief, RouteCounts, RouteCreate, RouteDetailItem,
    RouteFullOut, RouteOut, TruckBrief, UserBrief,
};
use crate::services::imports::{self, ImportErr};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_routes).post(create_route))
        .route("/manifest-template.csv", get(download_manifest_template))
        .route("/{route_id}", get(get_route).delete(delete_route))
        .route("/{route_id}/details", post(bulk_assign))
        .route("/{route_id}/details/{detail_id}", delete(remove_detail))
        .route(
            "/{route_id}/details/import",
            post(import_manifest).layer(DefaultBodyLimit::max(10 * 1024 * 1024)),
        )
        .route("/{route_id}/dispatch", post(dispatch_route))
}

async fn route_counts(db: &DbPool, route_id: Uuid) -> Result<RouteCounts, sqlx::Error> {
    let rows = db
        .fetch_all(
            "SELECT status, COUNT(*) AS lines,
                    COALESCE(SUM(assigned_quantity), 0) AS assigned,
                    COALESCE(SUM(delivered_quantity), 0) AS delivered
             FROM route_details
             WHERE route_id = $1
             GROUP BY status",
            &[DbParam::Uuid(route_id)],
        )
        .await?;

    let mut counts = RouteCounts::default();
    for r in rows {
        let lines = r.get_i64("lines");
        counts.lines += lines;
        counts.assigned_units += r.get_i64("assigned");
        counts.delivered_units += r.get_i64("delivered");
        match DetailStatus::from_db(&r.get_str("status")) {
            DetailStatus::Rejected => counts.rejected_lines += lines,
            DetailStatus::InTruck => counts.in_truck_lines += lines,
            DetailStatus::Delivered => {}
        }
    }
    counts.completion_pct = if counts.assigned_units > 0 {
        ((counts.delivered_units as f64 / counts.assigned_units as f64) * 1000.0).round() / 10.0
    } else {
        0.0
    };
    Ok(counts)
}

fn route_out_from_row(
    r: &DbRow,
    counts: RouteCounts,
    settings: &crate::core::config::Settings,
    company_id: Uuid,
) -> RouteOut {
    let truck = r.get_opt_uuid("truck_id").map(|tid| TruckBrief {
        id: tid,
        license_plate: r.get_str("license_plate"),
        model: r.get_opt_str("truck_model"),
        is_active: r.get_bool("truck_active"),
    });
    let driver = r.get_opt_uuid("driver_id").map(|did| UserBrief {
        id: did,
        user_cedula: r.get_str("driver_cedula"),
        full_name: r.get_str("driver_name"),
        role: Role::from_db(&r.get_str("driver_role")),
    });
    RouteOut {
        id: r.get_uuid("id"),
        route_date: r.get_date("route_date"),
        status: RouteStatus::from_db(&r.get_str("status")),
        notes: crate::core::crypto::decrypt_opt_text(
            settings,
            company_id,
            "route_notes",
            r.get_opt_str("notes"),
        ),
        started_at: r.get_opt_datetime("started_at"),
        completed_at: r.get_opt_datetime("completed_at"),
        created_at: r.get_datetime("created_at"),
        truck,
        driver,
        counts,
    }
}

async fn get_tenant_route_row(
    db: &DbPool,
    company_id: Uuid,
    route_id: Uuid,
) -> Result<DbRow, AppError> {
    let row = db
        .fetch_optional(
            "SELECT r.id, r.route_date, r.status, r.notes, r.started_at, r.completed_at, r.created_at,
                    t.id AS truck_id, t.license_plate, t.model AS truck_model, t.is_active AS truck_active,
                    t.assigned_driver_id,
                    u.id AS driver_id, u.user_cedula AS driver_cedula, u.full_name AS driver_name,
                    u.role AS driver_role
             FROM routes r
             LEFT JOIN trucks t ON t.id = r.truck_id
             LEFT JOIN users u ON u.id = t.assigned_driver_id
             WHERE r.id = $1 AND r.company_id = $2",
            &[DbParam::Uuid(route_id), DbParam::Uuid(company_id)],
        )
        .await?;
    row.ok_or_else(|| AppError::not_found("Ruta no encontrada.", "ROUTE_NOT_FOUND"))
}

#[derive(Debug, Deserialize)]
struct ListRoutesQuery {
    day: Option<NaiveDate>,
    date_from: Option<NaiveDate>,
    date_to: Option<NaiveDate>,
    status: Option<RouteStatus>,
}

async fn list_routes(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    QueryParams(q): QueryParams<ListRoutesQuery>,
) -> Result<Json<Vec<RouteOut>>, AppError> {
    if let (Some(from), Some(to)) = (q.date_from, q.date_to)
        && to < from
    {
        return Err(AppError::unprocessable(
            "date_to debe ser >= date_from.",
            "INVALID_DATE_RANGE",
        ));
    }

    let mut sql = String::from(
        "SELECT r.id, r.route_date, r.status, r.notes, r.started_at, r.completed_at, r.created_at,
                t.id AS truck_id, t.license_plate, t.model AS truck_model, t.is_active AS truck_active,
                u.id AS driver_id, u.user_cedula AS driver_cedula, u.full_name AS driver_name,
                u.role AS driver_role
         FROM routes r
         LEFT JOIN trucks t ON t.id = r.truck_id
         LEFT JOIN users u ON u.id = t.assigned_driver_id
         WHERE r.company_id = $1",
    );
    let mut params = vec![DbParam::Uuid(user.company_id)];

    if q.date_from.is_some() || q.date_to.is_some() {
        if let Some(from) = q.date_from {
            let idx = params.len() + 1;
            sql.push_str(&format!(" AND r.route_date >= ${idx}"));
            params.push(DbParam::Date(from));
        }
        if let Some(to) = q.date_to {
            let idx = params.len() + 1;
            sql.push_str(&format!(" AND r.route_date <= ${idx}"));
            params.push(DbParam::Date(to));
        }
    } else {
        let day = q
            .day
            .unwrap_or_else(|| local_today(&state.settings.report_timezone));
        let idx = params.len() + 1;
        sql.push_str(&format!(" AND r.route_date = ${idx}"));
        params.push(DbParam::Date(day));
    }

    if let Some(st) = q.status {
        let idx = params.len() + 1;
        sql.push_str(&format!(" AND r.status = ${idx}"));
        params.push(DbParam::Text(st.as_str().to_string()));
    }

    sql.push_str(" ORDER BY r.route_date, r.created_at");
    let rows = state.db.fetch_all(&sql, &params).await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let rid = r.get_uuid("id");
        let counts = route_counts(&state.db, rid).await?;
        out.push(route_out_from_row(
            r,
            counts,
            &state.settings,
            user.company_id,
        ));
    }
    Ok(Json(out))
}

async fn create_route(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    JsonBody(payload): JsonBody<RouteCreate>,
) -> Result<(StatusCode, Json<RouteOut>), AppError> {
    payload.validate()?;

    let truck_row = state
        .db
        .fetch_optional(
            "SELECT id, license_plate, is_active FROM trucks WHERE id = $1 AND company_id = $2",
            &[DbParam::Uuid(payload.truck_id), DbParam::Uuid(user.company_id)],
        )
        .await?;
    let Some(truck_row) = truck_row else {
        return Err(AppError::not_found(
            "Camión no encontrado.",
            "TRUCK_NOT_FOUND",
        ));
    };
    if !truck_row.get_bool("is_active") {
        return Err(AppError::unprocessable(
            "El camión está desactivado.",
            "TRUCK_INACTIVE",
        ));
    }
    let plate = truck_row.get_str("license_plate");

    if let Some(driver_id) = payload.driver_id {
        let drv = state
            .db
            .fetch_optional(
                "SELECT id FROM users
                 WHERE id = $1 AND company_id = $2 AND role = 'DRIVER' AND is_active = $3",
                &[
                    DbParam::Uuid(driver_id),
                    DbParam::Uuid(user.company_id),
                    DbParam::Bool(true),
                ],
            )
            .await?;
        if drv.is_none() {
            return Err(AppError::unprocessable(
                "Conductor inválido.",
                "INVALID_DRIVER",
            ));
        }
        state
            .db
            .execute(
                "UPDATE trucks SET assigned_driver_id = $1, updated_at = $2 WHERE id = $3",
                &[
                    DbParam::OptUuid(Some(driver_id)),
                    DbParam::DateTime(utcnow()),
                    DbParam::Uuid(payload.truck_id),
                ],
            )
            .await?;
    }

    if state
        .db
        .fetch_optional(
            "SELECT id FROM routes WHERE company_id = $1 AND truck_id = $2 AND route_date = $3",
            &[
                DbParam::Uuid(user.company_id),
                DbParam::Uuid(payload.truck_id),
                DbParam::Date(payload.route_date),
            ],
        )
        .await?
        .is_some()
    {
        return Err(AppError::conflict(
            format!(
                "El camión {plate} ya tiene ruta el {}.",
                payload.route_date.format("%Y-%m-%d")
            ),
            "ROUTE_EXISTS",
        ));
    }

    let route_id = Uuid::new_v4();
    let now = utcnow();
    let notes = payload
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let encrypted_notes = crate::core::crypto::encrypt_opt_text(
        &state.settings,
        user.company_id,
        "route_notes",
        notes,
    )
    .map_err(|_| AppError::internal("No se pudo cifrar las notas de la ruta."))?;

    state
        .db
        .execute(
            "INSERT INTO routes (
                id, company_id, truck_id, route_date, status, started_at, completed_at,
                notes, created_by_id, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, 'PENDING', $5, $6, $7, $8, $9, $10)",
            &[
                DbParam::Uuid(route_id),
                DbParam::Uuid(user.company_id),
                DbParam::Uuid(payload.truck_id),
                DbParam::Date(payload.route_date),
                DbParam::OptDateTime(None),
                DbParam::OptDateTime(None),
                DbParam::OptText(encrypted_notes),
                DbParam::OptUuid(Some(user.id)),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await?;

    let row = get_tenant_route_row(&state.db, user.company_id, route_id).await?;
    let counts = route_counts(&state.db, route_id).await?;
    Ok((
        StatusCode::CREATED,
        Json(route_out_from_row(
            &row,
            counts,
            &state.settings,
            user.company_id,
        )),
    ))
}

async fn load_route_full(
    db: &DbPool,
    settings: &crate::core::config::Settings,
    company_id: Uuid,
    route_id: Uuid,
) -> Result<RouteFullOut, AppError> {
    let route_row = get_tenant_route_row(db, company_id, route_id).await?;
    let counts = route_counts(db, route_id).await?;
    let base = route_out_from_row(&route_row, counts, settings, company_id);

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
    let mut pod_signature: HashMap<Uuid, String> = HashMap::new();
    let mut pod_photo: HashMap<Uuid, String> = HashMap::new();

    if !detail_ids.is_empty() {
        let ph = in_placeholders(1, detail_ids.len());
        let params: Vec<DbParam> = detail_ids.iter().copied().map(DbParam::Uuid).collect();

        let ts_rows = db
            .fetch_all(
                &format!(
                    "SELECT route_detail_id, MAX(scan_timestamp_utc) AS last_ts
                     FROM delivery_logs
                     WHERE route_detail_id IN ({ph})
                     GROUP BY route_detail_id"
                ),
                &params,
            )
            .await?;
        for r in ts_rows {
            if let Some(ts) = r.get_opt_datetime("last_ts") {
                last_scan.insert(r.get_uuid("route_detail_id"), ts);
            }
        }

        let pod_rows = db
            .fetch_all(
                &format!(
                    "SELECT route_detail_id, pod_signature_url, pod_photo_url
                     FROM delivery_logs
                     WHERE route_detail_id IN ({ph})
                       AND (pod_signature_url IS NOT NULL OR pod_photo_url IS NOT NULL)
                     ORDER BY scan_timestamp_utc ASC"
                ),
                &params,
            )
            .await?;
        for r in pod_rows {
            let did = r.get_uuid("route_detail_id");
            if let Some(sig) = r.get_opt_str("pod_signature_url").filter(|s| !s.is_empty()) {
                pod_signature.insert(did, sig);
            }
            if let Some(photo) = r.get_opt_str("pod_photo_url").filter(|s| !s.is_empty()) {
                pod_photo.insert(did, photo);
            }
        }
    }

    let details = detail_rows
        .into_iter()
        .map(|d| {
            let did = d.get_uuid("id");
            RouteDetailItem {
                id: did,
                product: ProductBrief {
                    id: d.get_uuid("product_id"),
                    barcode_qr: d.get_str("barcode_qr"),
                    description: d.get_str("description"),
                    unit: d.get_str("unit"),
                    weight: d.get_f64("weight"),
                    handling_tag: d.get_opt_str("handling_tag"),
                },
                status: DetailStatus::from_db(&d.get_str("status")),
                assigned_quantity: d.get_i32("assigned_quantity"),
                delivered_quantity: d.get_i32("delivered_quantity"),
                return_required: d.get_bool("return_required"),
                rejection_reason: d.get_opt_str("rejection_reason"),
                destination_label: d.get_opt_str("destination_label"),
                destination_lat: d.get_opt_f64("destination_lat"),
                destination_lng: d.get_opt_f64("destination_lng"),
                last_scan_at: last_scan.get(&did).copied(),
                pod_signature_url: pod_signature.get(&did).cloned(),
                pod_photo_url: pod_photo.get(&did).cloned(),
            }
        })
        .collect();

    Ok(RouteFullOut { base, details })
}

async fn get_route(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    PathParam(route_id): PathParam<Uuid>,
) -> Result<Json<RouteFullOut>, AppError> {
    Ok(Json(
        load_route_full(&state.db, &state.settings, user.company_id, route_id).await?,
    ))
}

async fn delete_route(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    PathParam(route_id): PathParam<Uuid>,
) -> Result<Json<Message>, AppError> {
    let row = get_tenant_route_row(&state.db, user.company_id, route_id).await?;
    if RouteStatus::from_db(&row.get_str("status")) != RouteStatus::Pending {
        return Err(AppError::conflict(
            "Solo se pueden eliminar rutas PENDING.",
            "ROUTE_LOCKED",
        ));
    }
    state
        .db
        .execute(
            "DELETE FROM routes WHERE id = $1 AND company_id = $2",
            &[DbParam::Uuid(route_id), DbParam::Uuid(user.company_id)],
        )
        .await?;
    Ok(Json(Message::ok("Ruta eliminada.")))
}

async fn bulk_assign(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    PathParam(route_id): PathParam<Uuid>,
    JsonBody(payload): JsonBody<BulkAssignRequest>,
) -> Result<Json<Vec<RouteDetailItem>>, AppError> {
    payload.validate()?;
    let route_row = get_tenant_route_row(&state.db, user.company_id, route_id).await?;
    if RouteStatus::from_db(&route_row.get_str("status")) != RouteStatus::Pending {
        return Err(AppError::conflict(
            "El manifiesto solo puede editarse mientras la ruta está PENDING.",
            "ROUTE_LOCKED",
        ));
    }

    let product_ids: Vec<Uuid> = payload.items.iter().map(|i| i.product_id).collect();
    let ph = in_placeholders(2, product_ids.len());
    let mut params = vec![DbParam::Uuid(user.company_id)];
    for pid in &product_ids {
        params.push(DbParam::Uuid(*pid));
    }
    let found_rows = state
        .db
        .fetch_all(
            &format!("SELECT id FROM products WHERE company_id = $1 AND id IN ({ph})"),
            &params,
        )
        .await?;
    let found_set: HashSet<Uuid> = found_rows.into_iter().map(|r| r.get_uuid("id")).collect();
    let missing: Vec<String> = product_ids
        .iter()
        .filter(|pid| !found_set.contains(pid))
        .take(5)
        .map(|u| u.to_string())
        .collect();
    if !missing.is_empty() {
        return Err(AppError::unprocessable(
            format!("Productos no encontrados: {}", missing.join(", ")),
            "PRODUCT_NOT_FOUND",
        ));
    }

    let mut tx = state.db.begin().await?;
    let existing_rows = tx
        .fetch_all(
            "SELECT id, product_id FROM route_details WHERE route_id = $1",
            &[DbParam::Uuid(route_id)],
        )
        .await?;
    let mut existing: HashMap<Uuid, Uuid> = existing_rows
        .into_iter()
        .map(|r| (r.get_uuid("product_id"), r.get_uuid("id")))
        .collect();

    let now = utcnow();
    for item in &payload.items {
        let dest_label = item
            .destination_label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let mut dest_lat = item.destination_lat;
        let mut dest_lng = item.destination_lng;

        // If office entered a destination/client name without coordinates,
        // automatically reuse the GPS pin captured on a previous delivery to that destination.
        if dest_lat.is_none()
            && dest_lng.is_none()
            && let Some(label) = &dest_label
            && let Some(prev) = tx
                .fetch_optional(
                    "SELECT destination_lat, destination_lng
                     FROM route_details
                     WHERE company_id = $1
                       AND LOWER(destination_label) = LOWER($2)
                       AND destination_lat IS NOT NULL
                       AND destination_lng IS NOT NULL
                     ORDER BY updated_at DESC
                     LIMIT 1",
                    &[DbParam::Uuid(user.company_id), DbParam::Text(label.clone())],
                )
                .await?
        {
            dest_lat = prev.get_opt_f64("destination_lat");
            dest_lng = prev.get_opt_f64("destination_lng");
        }

        if let Some(&detail_id) = existing.get(&item.product_id) {
            tx.execute(
                "UPDATE route_details
                 SET assigned_quantity = $1,
                     destination_label = COALESCE($2, destination_label),
                     destination_lat = COALESCE($3, destination_lat),
                     destination_lng = COALESCE($4, destination_lng),
                     updated_at = $5
                 WHERE id = $6",
                &[
                    DbParam::I32(item.assigned_quantity),
                    DbParam::OptText(dest_label),
                    DbParam::OptF64(dest_lat),
                    DbParam::OptF64(dest_lng),
                    DbParam::DateTime(now),
                    DbParam::Uuid(detail_id),
                ],
            )
            .await?;
        } else {
            let detail_id = Uuid::new_v4();
            tx.execute(
                "INSERT INTO route_details (
                    id, company_id, route_id, product_id, assigned_quantity, delivered_quantity,
                    status, return_required, rejection_reason,
                    destination_label, destination_lat, destination_lng,
                    created_at, updated_at
                ) VALUES ($1, $2, $3, $4, $5, 0, 'IN_TRUCK', $6, $7, $8, $9, $10, $11, $12)",
                &[
                    DbParam::Uuid(detail_id),
                    DbParam::Uuid(user.company_id),
                    DbParam::Uuid(route_id),
                    DbParam::Uuid(item.product_id),
                    DbParam::I32(item.assigned_quantity),
                    DbParam::Bool(false),
                    DbParam::OptText(None),
                    DbParam::OptText(dest_label),
                    DbParam::OptF64(dest_lat),
                    DbParam::OptF64(dest_lng),
                    DbParam::DateTime(now),
                    DbParam::DateTime(now),
                ],
            )
            .await?;
            existing.insert(item.product_id, detail_id);
        }
    }
    tx.commit().await?;

    let full = load_route_full(&state.db, &state.settings, user.company_id, route_id).await?;
    Ok(Json(full.details))
}

async fn remove_detail(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    PathParam((route_id, detail_id)): PathParam<(Uuid, Uuid)>,
) -> Result<Json<Message>, AppError> {
    let route_row = get_tenant_route_row(&state.db, user.company_id, route_id).await?;
    if RouteStatus::from_db(&route_row.get_str("status")) != RouteStatus::Pending {
        return Err(AppError::conflict(
            "El manifiesto solo puede editarse mientras la ruta está PENDING.",
            "ROUTE_LOCKED",
        ));
    }

    let affected = state
        .db
        .execute(
            "DELETE FROM route_details WHERE id = $1 AND route_id = $2 AND company_id = $3",
            &[
                DbParam::Uuid(detail_id),
                DbParam::Uuid(route_id),
                DbParam::Uuid(user.company_id),
            ],
        )
        .await?;
    if affected == 0 {
        return Err(AppError::not_found(
            "Ítem no encontrado en el manifiesto.",
            "DETAIL_NOT_FOUND",
        ));
    }
    Ok(Json(Message::ok("Ítem eliminado del manifiesto.")))
}

async fn download_manifest_template(_staff: ActiveStaffUser) -> Response {
    let mut resp = (StatusCode::OK, imports::MANIFEST_CSV_TEMPLATE).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"rutiva_manifiesto_plantilla.csv\""),
    );
    resp
}

async fn import_manifest(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    PathParam(route_id): PathParam<Uuid>,
    mut multipart: Multipart,
) -> Result<Json<ImportResult>, AppError> {
    let route_row = get_tenant_route_row(&state.db, user.company_id, route_id).await?;
    if RouteStatus::from_db(&route_row.get_str("status")) != RouteStatus::Pending {
        return Err(AppError::conflict(
            "El manifiesto solo puede editarse mientras la ruta está PENDING.",
            "ROUTE_LOCKED",
        ));
    }

    let mut filename = "manifest.csv".to_string();
    let mut content: Option<Vec<u8>> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| AppError::validation("file", "Error leyendo archivo"))?
    {
        if field.name() == Some("file") {
            if let Some(fname) = field.file_name() {
                filename = fname.to_string();
            }
            content = Some(
                field
                    .bytes()
                    .await
                    .map_err(|_| AppError::validation("file", "No se pudo leer el archivo"))?
                    .to_vec(),
            );
        }
    }
    let raw = content.ok_or_else(|| AppError::validation("file", "Campo file requerido"))?;
    if raw.len() > 8 * 1024 * 1024 {
        return Err(AppError::payload_too_large(
            "Archivo mayor a 8 MB.",
            "FILE_TOO_LARGE",
        ));
    }

    let parsed = imports::parse_manifest_file(&filename, &raw).map_err(|e| match e {
        ImportErr::Parse(m) => AppError::unprocessable(m, "IMPORT_PARSE_ERROR"),
        ImportErr::Row(m) => AppError::unprocessable(m, "IMPORT_ROW_ERROR"),
    })?;

    if parsed.rows.is_empty() {
        let msg = parsed
            .errors
            .first()
            .cloned()
            .unwrap_or_else(|| "No hay filas válidas.".to_string());
        return Err(AppError::unprocessable(msg, "IMPORT_EMPTY"));
    }

    let mut errors = parsed.errors;

    let mut tx = state.db.begin().await?;
    let prod_rows = tx
        .fetch_all(
            "SELECT id, barcode_qr FROM products WHERE company_id = $1",
            &[DbParam::Uuid(user.company_id)],
        )
        .await?;
    let products: HashMap<String, Uuid> = prod_rows
        .into_iter()
        .map(|r| (r.get_str("barcode_qr"), r.get_uuid("id")))
        .collect();

    let existing_rows = tx
        .fetch_all(
            "SELECT id, product_id FROM route_details WHERE route_id = $1",
            &[DbParam::Uuid(route_id)],
        )
        .await?;
    let mut existing: HashMap<Uuid, Uuid> = existing_rows
        .into_iter()
        .map(|r| (r.get_uuid("product_id"), r.get_uuid("id")))
        .collect();

    let mut created = 0usize;
    let mut updated = 0usize;
    let now = utcnow();

    for row in &parsed.rows {
        let Some(&pid) = products.get(&row.barcode_qr) else {
            errors.push(format!(
                "Fila {}: código no encontrado en catálogo: {}",
                row.row_number, row.barcode_qr
            ));
            continue;
        };
        if let Some(&did) = existing.get(&pid) {
            tx.execute(
                "UPDATE route_details SET assigned_quantity = $1, updated_at = $2 WHERE id = $3",
                &[
                    DbParam::I32(row.quantity),
                    DbParam::DateTime(now),
                    DbParam::Uuid(did),
                ],
            )
            .await?;
            updated += 1;
        } else {
            let did = Uuid::new_v4();
            tx.execute(
                "INSERT INTO route_details (
                    id, company_id, route_id, product_id, assigned_quantity, delivered_quantity,
                    status, return_required, rejection_reason, created_at, updated_at
                ) VALUES ($1, $2, $3, $4, $5, 0, 'IN_TRUCK', $6, $7, $8, $9)",
                &[
                    DbParam::Uuid(did),
                    DbParam::Uuid(user.company_id),
                    DbParam::Uuid(route_id),
                    DbParam::Uuid(pid),
                    DbParam::I32(row.quantity),
                    DbParam::Bool(false),
                    DbParam::OptText(None),
                    DbParam::DateTime(now),
                    DbParam::DateTime(now),
                ],
            )
            .await?;
            existing.insert(pid, did);
            created += 1;
        }
    }
    tx.commit().await?;

    errors.truncate(50);
    Ok(Json(ImportResult {
        total_rows: parsed.rows.len(),
        created,
        updated,
        errors,
    }))
}

async fn dispatch_route(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    PathParam(route_id): PathParam<Uuid>,
) -> Result<Json<RouteOut>, AppError> {
    let row = get_tenant_route_row(&state.db, user.company_id, route_id).await?;
    if RouteStatus::from_db(&row.get_str("status")) != RouteStatus::Pending {
        return Err(AppError::conflict(
            "La ruta ya fue despachada.",
            "ROUTE_NOT_PENDING",
        ));
    }
    let counts = route_counts(&state.db, route_id).await?;
    if counts.lines == 0 {
        return Err(AppError::unprocessable(
            "El manifiesto está vacío.",
            "EMPTY_MANIFEST",
        ));
    }
    if row.get_opt_uuid("truck_id").is_none() || row.get_opt_uuid("assigned_driver_id").is_none() {
        return Err(AppError::unprocessable(
            "Asigne un conductor al camión antes de despachar.",
            "NO_DRIVER",
        ));
    }

    let now = utcnow();
    let started = row.get_opt_datetime("started_at").unwrap_or(now);
    state
        .db
        .execute(
            "UPDATE routes SET status = 'IN_PROGRESS', started_at = $1, updated_at = $2 WHERE id = $3",
            &[
                DbParam::DateTime(started),
                DbParam::DateTime(now),
                DbParam::Uuid(route_id),
            ],
        )
        .await?;

    let updated = get_tenant_route_row(&state.db, user.company_id, route_id).await?;
    let counts = route_counts(&state.db, route_id).await?;
    Ok(Json(route_out_from_row(
        &updated,
        counts,
        &state.settings,
        user.company_id,
    )))
}
